//! Maps the answers of `space.create` and `space.apply_layout` and the trust decision.

use poimen_client::protocol::{
    SpaceApplyLayoutResult, SpaceCreateResult, SpaceCreated, TrustAnswer, TrustRequired,
};

use crate::backend::LaidOut;
use crate::trust;

fn trust_request(t: TrustRequired) -> LaidOut {
    LaidOut::Trust(trust::TrustRequest {
        root: t.root,
        files: t.files,
        hash: t.hash,
        commands: t
            .commands
            .into_iter()
            .map(|c| trust::ListedCommand {
                what: c.what,
                command: c.command,
            })
            .collect(),
    })
}

fn built(created: SpaceCreated) -> LaidOut {
    LaidOut::Created {
        space_id: created.space.id,
        warnings: created.warnings,
        setup_started: created.setup_started,
    }
}

/// The neutral answer of `space.create`: the space, or the trust question for the dialog.
pub(super) fn laid_out(result: SpaceCreateResult) -> LaidOut {
    match result {
        SpaceCreateResult::TrustRequired { trust_required } => trust_request(trust_required),
        SpaceCreateResult::Created(created) => built(created),
    }
}

/// The neutral answer of `space.apply_layout`: the space it built into, or the trust question.
pub(super) fn applied(result: SpaceApplyLayoutResult) -> LaidOut {
    match result {
        SpaceApplyLayoutResult::TrustRequired { trust_required } => trust_request(trust_required),
        SpaceApplyLayoutResult::Applied(created) => built(created),
    }
}

pub(super) fn trust_answer(decision: &trust::Decision) -> TrustAnswer {
    match decision {
        trust::Decision::Trust { hash } => TrustAnswer::Trust { hash: hash.clone() },
        trust::Decision::Without => TrustAnswer::Without,
    }
}
