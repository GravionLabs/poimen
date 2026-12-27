//! The small space requests: `space.rename`, and `space.set_status` (#1374, ADR 0028), the board
//! lane and rank of a space. A server that predates `space.set_status` answers `unknown_method`
//! ([`ClientError::is_unknown_method`]).

use crate::{Client, ClientError, Endpoint, to_value};
use poimen_protocol::{ErrorCode, Space, SpaceRename, SpaceSetStatus};

impl Client {
    /// Whether the server is reached through a connector (another machine), so that its file
    /// system is not this process's.
    pub fn is_connector(&self) -> bool {
        matches!(self.endpoint, Endpoint::Connector(_))
    }

    pub fn rename_space(&self, space_id: &str, name: &str) -> Result<Space, ClientError> {
        let params = to_value(&SpaceRename {
            space_id: space_id.into(),
            name: name.into(),
        });
        self.typed("space.rename", params, Some("space"))
    }

    /// `space.set_status`: puts the space into the lane `status`, before the space `before` of
    /// this server, or at the end of the lane without it. Answers the space.
    pub fn set_space_status(
        &self,
        space_id: &str,
        status: &str,
        before: Option<&str>,
    ) -> Result<Space, ClientError> {
        let params = to_value(&SpaceSetStatus {
            space_id: space_id.to_owned(),
            status: status.to_owned(),
            before: before.map(str::to_owned),
        });
        self.typed("space.set_status", params, Some("space"))
    }
}

impl ClientError {
    /// Whether the server does not know the request (an older server).
    pub fn is_unknown_method(&self) -> bool {
        matches!(
            self,
            ClientError::Server {
                code: ErrorCode::UnknownMethod,
                ..
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_method_is_told_apart_from_other_errors() {
        let error = |code| ClientError::Server {
            code,
            message: "x".into(),
        };
        assert!(error(ErrorCode::UnknownMethod).is_unknown_method());
        assert!(!error(ErrorCode::InvalidParams).is_unknown_method());
        assert!(!ClientError::Protocol("x".into()).is_unknown_method());
    }
}
