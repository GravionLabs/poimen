//! The user-defined status of a space (#1374, ADR 0028): the id of a board lane and the rank of
//! the space within it, owned by the server and written only by `space.set_status`.

use serde::{Deserialize, Serialize};

/// The longest lane id.
pub const LANE_ID_MAX: usize = 32;

/// Whether `id` has the form of a lane id: `[a-z0-9-]`, 1 to [`LANE_ID_MAX`] characters. The
/// server checks the form and nothing else; it does not know the lanes.
pub fn is_lane_id(id: &str) -> bool {
    (1..=LANE_ID_MAX).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `space.set_status`: puts the space into the lane `status`, before the space `before` of the
/// same server, or at the end of the lane without it. Answers `{space}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceSetStatus {
    pub space_id: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Space, SpaceCreate};
    use serde_json::json;

    #[test]
    fn a_space_without_a_status_reads_as_the_default_lane_and_writes_nothing() {
        let old: Space = serde_json::from_value(json!({"id":"s1","name":"a","cwd":"/x"})).unwrap();
        assert_eq!((old.status.as_deref(), old.status_order), (None, None));
        let wire = serde_json::to_value(&old).unwrap();
        assert_eq!((wire.get("status"), wire.get("status_order")), (None, None));

        let create: SpaceCreate = serde_json::from_value(json!({"name":"a","cwd":"/x"})).unwrap();
        assert_eq!(create.status, None);
        assert_eq!(serde_json::to_value(&create).unwrap().get("status"), None);
    }

    #[test]
    fn a_space_with_a_status_and_rank_round_trips() {
        let wire = json!({"id":"s1","name":"a","cwd":"/x","tabs":[],
            "status":"in-review","status_order":2048});
        let space: Space = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(space.status.as_deref(), Some("in-review"));
        assert_eq!(space.status_order, Some(2048));
        assert_eq!(serde_json::to_value(&space).unwrap(), wire);

        let create: SpaceCreate =
            serde_json::from_value(json!({"name":"a","cwd":"/x","status":"in-progress"})).unwrap();
        assert_eq!(create.status.as_deref(), Some("in-progress"));
        assert_eq!(
            serde_json::to_value(&create).unwrap()["status"],
            "in-progress"
        );
    }

    #[test]
    fn unknown_fields_of_a_newer_server_are_ignored() {
        let space: Space = serde_json::from_value(json!({"id":"s1","name":"a","cwd":"/x",
            "status":"done","status_order":1,"status_since":5,"lane":{"x":1}}))
        .unwrap();
        assert_eq!(space.status.as_deref(), Some("done"));
        let set: SpaceSetStatus = serde_json::from_value(
            json!({"space_id":"s1","status":"done","before":"s2","after":"s3"}),
        )
        .unwrap();
        assert_eq!(set.before.as_deref(), Some("s2"));
    }

    #[test]
    fn set_status_params_parse_with_and_without_before() {
        let end: SpaceSetStatus =
            serde_json::from_value(json!({"space_id":"s1","status":"todo"})).unwrap();
        assert_eq!(end.before, None);
        assert_eq!(
            serde_json::to_value(&end).unwrap(),
            json!({"space_id":"s1","status":"todo"})
        );
        assert!(serde_json::from_value::<SpaceSetStatus>(json!({"space_id":"s1"})).is_err());
        assert!(serde_json::from_value::<SpaceSetStatus>(json!({"status":"todo"})).is_err());
    }

    #[test]
    fn before_is_a_bare_space_id_of_the_same_server() {
        // A client addresses a remote card by (machine, space id) and sends only the space id
        // to that machine's server; a qualified key is just an id this server does not know,
        // which the server places at the end of the lane.
        let set: SpaceSetStatus =
            serde_json::from_value(json!({"space_id":"s1","status":"todo","before":"devbox/s7"}))
                .unwrap();
        assert_eq!(set.before.as_deref(), Some("devbox/s7"));
        assert!(
            serde_json::from_value::<SpaceSetStatus>(
                json!({"space_id":"s1","status":"todo","before":7})
            )
            .is_err()
        );
    }

    #[test]
    fn a_lane_id_is_a_short_lowercase_slug() {
        for valid in [
            "todo",
            "in-progress",
            "a",
            "2",
            "-",
            &"x".repeat(LANE_ID_MAX),
        ] {
            assert!(is_lane_id(valid), "{valid}");
        }
        let too_long = "x".repeat(LANE_ID_MAX + 1);
        for invalid in [
            "",
            "In-Progress",
            "in progress",
            "in_progress",
            "ä",
            "todo\n",
            too_long.as_str(),
        ] {
            assert!(!is_lane_id(invalid), "{invalid:?}");
        }
    }
}
