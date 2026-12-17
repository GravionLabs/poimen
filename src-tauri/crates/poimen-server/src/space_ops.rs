//! The space requests: `space.create`, `space.apply_layout`, `space.rename`, `space.set_status`
//! (#1374, ADR 0028) and `space.close`, and the rank of a space within its board lane.

use std::sync::Arc;

use serde_json::json;

use poimen_protocol::{
    ErrorCode, Event, Space, SpaceApplyLayout, SpaceApplyLayoutResult, SpaceClose, SpaceCreate,
    SpaceCreateResult, SpaceCreated, SpaceRename, SpaceRepo, SpaceSetStatus, is_lane_id,
};

use crate::typing::type_commands;
use crate::{
    ApiResult, Inner, Shared, build_space, build_tabs, close_entry, create, lock, not_found,
    require_name,
};

/// `space.create`: an empty space (`layout: false`), or the space with the resolved layout built
/// in it, or the trust question with nothing created (see `create.rs`).
pub(crate) fn space_create(shared: &Arc<Shared>, p: SpaceCreate) -> ApiResult {
    let name = require_name(&p.name)?;
    let cwd = p.cwd.trim();
    if cwd.is_empty() {
        return Err((ErrorCode::InvalidParams, "cwd must not be empty".into()));
    }
    check_create(&p)?;
    if !p.layout {
        let mut inner = lock(&shared.inner);
        let space = Space {
            id: shared.new_id("s"),
            name,
            cwd: p.cwd.clone(),
            issue: p.issue,
            repos: p.repos,
            ..Default::default()
        };
        let space = push_space(shared, &mut inner, space, p.status.as_deref());
        shared.persist(&inner);
        shared.publish(Event::SpaceCreated {
            space: space.clone(),
        });
        return Ok(json!({ "space": space }));
    }
    let build = match create::prepare(
        shared.home.as_deref(),
        cwd,
        p.trust.as_ref(),
        create::Wanted::Resolved {
            root_command: p.command.as_deref(),
        },
        &create::program_available(),
    )? {
        create::Prepared::Ask(trust_required) => {
            return Ok(json!(SpaceCreateResult::TrustRequired { trust_required }));
        }
        create::Prepared::Build(build) => build,
    };
    let build = create::Build {
        env: p.env,
        issue: p.issue,
        status: p.status,
        repos: p.repos,
        ..build
    };
    let (mut created, typing) = build_space(shared, name, build)?;
    type_commands(typing, &mut created);
    Ok(json!(SpaceCreateResult::Created(created)))
}

/// `space.apply_layout`: the resolved layout of the space (or a preset of its project file)
/// built into the existing space as new tabs, or the trust question with nothing created.
pub(crate) fn space_apply_layout(shared: &Arc<Shared>, p: SpaceApplyLayout) -> ApiResult {
    let space_cwd = lock(&shared.inner).layout.space(&p.space_id)?.cwd.clone();
    let cwd = p
        .cwd
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .unwrap_or(space_cwd.trim())
        .to_owned();
    if cwd.is_empty() {
        return Err((ErrorCode::InvalidParams, "the space has no cwd".into()));
    }
    let wanted = match p.preset.as_deref() {
        Some(name) => create::Wanted::Preset(name),
        None => create::Wanted::Resolved { root_command: None },
    };
    let build = match create::prepare(
        shared.home.as_deref(),
        &cwd,
        p.trust.as_ref(),
        wanted,
        &create::program_available(),
    )? {
        create::Prepared::Ask(trust_required) => {
            return Ok(json!(SpaceApplyLayoutResult::TrustRequired {
                trust_required
            }));
        }
        create::Prepared::Build(build) => build,
    };
    let build = create::Build {
        env: p.env,
        ..build
    };
    let (mut applied, typing) = {
        let mut inner = lock(&shared.inner);
        // The space may have gone between the lookup and the build.
        inner.layout.space(&p.space_id)?;
        let built = build_tabs(shared, &mut inner, &p.space_id, build);
        shared.persist(&inner);
        let built = built?;
        let space = inner.layout.space(&p.space_id)?.clone();
        (
            SpaceCreated {
                space,
                tabs: built.tabs(&inner),
                warnings: built.warnings,
                setup_started: built.setup_started,
            },
            built.typing,
        )
    };
    type_commands(typing, &mut applied);
    Ok(json!(SpaceApplyLayoutResult::Applied(applied)))
}

/// `space.close`: ends the space's terminals and removes it with its tabs.
pub(crate) fn space_close(shared: &Shared, p: SpaceClose) -> ApiResult {
    let mut inner = lock(&shared.inner);
    inner.layout.space(&p.space_id)?;
    let (closing, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.terminals)
        .into_iter()
        .partition(|t| t.info.space_id == p.space_id);
    inner.terminals = keep;
    for entry in closing {
        close_entry(shared, entry);
    }
    for event in inner.layout.remove_space(&p.space_id)? {
        shared.publish(event);
    }
    shared.persist(&inner);
    shared.publish(Event::SpaceClosed {
        space_id: p.space_id,
    });
    Ok(json!({}))
}

/// The distance between two neighbors of a lane after a renumbering.
const GAP: u64 = 1024;

pub(super) fn space_rename(shared: &Shared, p: SpaceRename) -> ApiResult {
    let name = require_name(&p.name)?;
    let mut inner = lock(&shared.inner);
    let space = inner
        .layout
        .spaces
        .iter_mut()
        .find(|s| s.id == p.space_id)
        .ok_or_else(|| not_found("space", &p.space_id))?;
    space.name = name;
    let space = space.clone();
    shared.persist(&inner);
    shared.publish(Event::SpaceRenamed {
        space: space.clone(),
    });
    Ok(json!({ "space": space }))
}

/// The `invalid_params` failure of a status that is not a lane id.
pub(crate) fn check_lane_id(status: &str) -> Result<(), (ErrorCode, String)> {
    if is_lane_id(status) {
        Ok(())
    } else {
        Err((
            ErrorCode::InvalidParams,
            "status must be 1 to 32 characters of a-z, 0-9 and -".into(),
        ))
    }
}

/// Refuses a `space.create` whose issue, status or repositories are malformed.
fn check_create(p: &SpaceCreate) -> Result<(), (ErrorCode, String)> {
    let invalid = |text: &str| Err((ErrorCode::InvalidParams, text.into()));
    if p.issue.as_ref().is_some_and(|i| !i.is_valid()) {
        return invalid("issue needs a number and a URL");
    }
    if !p.repos.iter().all(SpaceRepo::is_valid) {
        return invalid("each of repos needs owner, repo, path and branch");
    }
    p.status.as_deref().map_or(Ok(()), check_lane_id)
}

/// `space.set_status`: the space goes into the lane `status`, before `before` when that is a
/// space of the lane, else at its end. Writes nothing else of the space; publishes
/// `space.changed` for it and for every space of the lane a renumbering changed.
pub(super) fn space_set_status(shared: &Shared, p: SpaceSetStatus) -> ApiResult {
    check_lane_id(&p.status)?;
    let mut inner = lock(&shared.inner);
    let spaces = &mut inner.layout.spaces;
    let target = spaces
        .iter()
        .position(|s| s.id == p.space_id)
        .ok_or_else(|| not_found("space", &p.space_id))?;
    let changed = place(spaces, target, &p.status, p.before.as_deref());
    let changed: Vec<Space> = changed.into_iter().map(|i| spaces[i].clone()).collect();
    shared.persist(&inner);
    for space in &changed {
        shared.publish(Event::SpaceChanged {
            space: space.clone(),
        });
    }
    Ok(json!({ "space": changed[0] }))
}

/// Adds a new space, at the end of the lane `status` when it has one; publishes `space.changed`
/// for the spaces of the lane a renumbering changed (the caller publishes `space.created`).
/// Returns the space as added.
pub(crate) fn push_space(
    shared: &Shared,
    inner: &mut Inner,
    space: Space,
    status: Option<&str>,
) -> Space {
    let spaces = &mut inner.layout.spaces;
    spaces.push(space);
    let target = spaces.len() - 1;
    if let Some(status) = status {
        for i in place(spaces, target, status, None) {
            if i != target {
                shared.publish(Event::SpaceChanged {
                    space: spaces[i].clone(),
                });
            }
        }
    }
    spaces[target].clone()
}

/// Sets status and rank of `spaces[target]`: a rank between its new neighbors in the lane, or a
/// renumbering of the lane when there is no gap (or a neighbor has no rank). Returns the indexes
/// of the spaces it changed, `target` first.
fn place(spaces: &mut [Space], target: usize, status: &str, before: Option<&str>) -> Vec<usize> {
    let mut lane: Vec<usize> = (0..spaces.len())
        .filter(|&i| i != target && spaces[i].status.as_deref() == Some(status))
        .collect();
    lane.sort_by_key(|&i| (spaces[i].status_order.is_none(), spaces[i].status_order, i));
    let at = before
        .and_then(|b| lane.iter().position(|&i| spaces[i].id == b))
        .unwrap_or(lane.len());
    let low = match at {
        0 => Some(0),
        _ => spaces[lane[at - 1]].status_order,
    };
    let high = match lane.get(at) {
        Some(&next) => spaces[next].status_order,
        None => low.and_then(|low| low.checked_add(2 * GAP)),
    };
    spaces[target].status = Some(status.to_owned());
    if let (Some(low), Some(high)) = (low, high)
        && high > low.saturating_add(1)
    {
        spaces[target].status_order = Some(low + (high - low) / 2);
        return vec![target];
    }
    lane.insert(at, target);
    let mut changed = vec![target];
    for (n, &i) in lane.iter().enumerate() {
        let rank = Some((n as u64 + 1) * GAP);
        if i == target {
            spaces[i].status_order = rank;
        } else if spaces[i].status_order != rank {
            spaces[i].status_order = rank;
            changed.push(i);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space(id: &str, status: Option<&str>, order: Option<u64>) -> Space {
        Space {
            id: id.into(),
            status: status.map(Into::into),
            status_order: order,
            ..Default::default()
        }
    }

    /// The ids of lane `status` in rank order.
    fn lane(spaces: &[Space], status: &str) -> Vec<String> {
        let mut lane: Vec<&Space> = spaces
            .iter()
            .filter(|s| s.status.as_deref() == Some(status))
            .collect();
        lane.sort_by_key(|s| s.status_order);
        lane.iter().map(|s| s.id.clone()).collect()
    }

    #[test]
    fn the_first_space_of_a_lane_gets_a_rank_and_nothing_else_changes() {
        let mut spaces = vec![space("s1", None, None), space("s2", None, None)];
        assert_eq!(place(&mut spaces, 0, "todo", None), [0]);
        assert_eq!(spaces[0].status.as_deref(), Some("todo"));
        assert_eq!(spaces[0].status_order, Some(GAP));
        assert_eq!(spaces[1], space("s2", None, None));
    }

    #[test]
    fn without_before_the_space_goes_to_the_end_of_the_lane() {
        let mut spaces = vec![
            space("s1", Some("todo"), Some(GAP)),
            space("s2", Some("todo"), Some(2 * GAP)),
            space("s3", Some("done"), Some(GAP)),
        ];
        assert_eq!(place(&mut spaces, 2, "todo", None), [2]);
        assert_eq!(lane(&spaces, "todo"), ["s1", "s2", "s3"]);
        assert!(lane(&spaces, "done").is_empty());
    }

    #[test]
    fn before_puts_the_space_between_its_neighbors() {
        let mut spaces = vec![
            space("s1", Some("todo"), Some(GAP)),
            space("s2", Some("todo"), Some(2 * GAP)),
            space("s3", None, None),
        ];
        assert_eq!(place(&mut spaces, 2, "todo", Some("s2")), [2]);
        assert_eq!(lane(&spaces, "todo"), ["s1", "s3", "s2"]);
        assert_eq!(place(&mut spaces, 1, "todo", Some("s1")), [1]);
        assert_eq!(lane(&spaces, "todo"), ["s2", "s1", "s3"]);
    }

    #[test]
    fn a_lane_without_a_gap_is_renumbered() {
        let mut spaces = vec![
            space("s1", Some("todo"), Some(5)),
            space("s2", Some("todo"), Some(6)),
            space("s3", Some("todo"), Some(7)),
            space("s4", Some("done"), Some(1)),
        ];
        let changed = place(&mut spaces, 3, "todo", Some("s2"));
        assert_eq!(changed, [3, 0, 1, 2]);
        assert_eq!(lane(&spaces, "todo"), ["s1", "s4", "s2", "s3"]);
        let ranks: Vec<_> = spaces.iter().map(|s| s.status_order).collect();
        assert_eq!(
            ranks,
            [Some(GAP), Some(3 * GAP), Some(4 * GAP), Some(2 * GAP)]
        );
    }

    #[test]
    fn a_rank_of_zero_or_one_before_the_first_leaves_no_gap() {
        let mut spaces = vec![space("s1", Some("todo"), Some(1)), space("s2", None, None)];
        assert_eq!(place(&mut spaces, 1, "todo", Some("s1")), [1, 0]);
        assert_eq!(lane(&spaces, "todo"), ["s2", "s1"]);
    }

    #[test]
    fn a_before_outside_the_lane_or_unknown_means_the_end() {
        let mut spaces = vec![
            space("s1", Some("todo"), Some(GAP)),
            space("s2", Some("done"), Some(GAP)),
            space("s3", None, None),
        ];
        place(&mut spaces, 2, "todo", Some("s2"));
        assert_eq!(lane(&spaces, "todo"), ["s1", "s3"]);
        place(&mut spaces, 1, "todo", Some("devbox/s1"));
        assert_eq!(lane(&spaces, "todo"), ["s1", "s3", "s2"]);
    }

    #[test]
    fn a_space_before_itself_stays_at_the_end_and_a_full_rank_renumbers() {
        let mut spaces = vec![space("s1", Some("todo"), Some(u64::MAX - 1))];
        assert_eq!(place(&mut spaces, 0, "todo", Some("s1")), [0]);
        assert_eq!(spaces[0].status_order, Some(GAP));
        let mut spaces = vec![
            space("s1", Some("todo"), Some(u64::MAX)),
            space("s2", None, None),
        ];
        assert_eq!(place(&mut spaces, 1, "todo", None), [1, 0]);
        assert_eq!(lane(&spaces, "todo"), ["s1", "s2"]);
    }

    #[test]
    fn a_hand_edited_lane_member_without_a_rank_is_ranked_by_a_renumbering() {
        let mut spaces = vec![
            space("s1", Some("todo"), None),
            space("s2", Some("todo"), Some(GAP)),
            space("s3", None, None),
        ];
        assert_eq!(place(&mut spaces, 2, "todo", None), [2, 0]);
        assert_eq!(lane(&spaces, "todo"), ["s2", "s1", "s3"]);
    }

    #[test]
    fn lane_ids_are_checked_for_their_form_only() {
        assert!(check_lane_id("never-heard-of").is_ok());
        let (code, _) = check_lane_id("Todo").unwrap_err();
        assert_eq!(code, ErrorCode::InvalidParams);
    }
}
