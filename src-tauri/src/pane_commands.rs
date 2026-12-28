//! Commands of one pane that ask the backend of its machine (`on_routed`): its name, the
//! acknowledgement of its agent and the verify of its project.

use poimen_client::ClientError;
use poimen_client::protocol::verify::{TerminalVerify, VerifyStarted};
use serde_json::{Value, json};
use tauri::State;

use crate::backend::ServerBackend;
use crate::space_create::qualify_like;
use crate::space_status::UNKNOWN_METHOD;
use crate::{Shared, SharedMachines, on_routed};

/// Renames a pane; an empty label clears it.
#[tauri::command]
pub async fn pane_rename(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
    label: Option<String>,
) -> Result<(), String> {
    on_routed(
        backend.inner(),
        machines.inner(),
        &terminal_id,
        move |b, id| b.rename_terminal(id, label.as_deref()),
    )
    .await
}

/// Acknowledges the status of the agent of a pane (#1369): a done agent leaves the Done lane of
/// the agent board, on this Mac and in every other client of the server.
#[tauri::command]
pub async fn pane_mark_seen(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<(), String> {
    on_routed(
        backend.inner(),
        machines.inner(),
        &terminal_id,
        move |b, id| b.mark_seen(id),
    )
    .await
}

/// Runs the verify of the project of a pane on its server (`terminal.verify`), and answers
/// whether it started or why not. The id of the verify terminal is that of the pane's machine.
#[tauri::command]
pub async fn pane_verify(
    backend: State<'_, Shared>,
    machines: State<'_, SharedMachines>,
    terminal_id: String,
) -> Result<VerifyStarted, String> {
    let mut answer = on_routed(backend.inner(), machines.inner(), &terminal_id, |b, id| {
        verify(b, id)
    })
    .await?;
    answer.terminal = answer.terminal.map(|id| qualify_like(&terminal_id, id));
    Ok(answer)
}

fn verify(backend: &dyn ServerBackend, terminal_id: &str) -> Result<VerifyStarted, String> {
    let client = backend
        .agent_client()
        .ok_or("this backend cannot run a verify")?;
    let terminal_id = terminal_id.to_owned();
    let params = json!(TerminalVerify { terminal_id });
    verify_answer(client.request("terminal.verify", params))
}

/// The error is the server's own message, or [`UNKNOWN_METHOD`] alone for a server that predates
/// the request, which the frontend tells apart.
fn verify_answer(answer: Result<Value, ClientError>) -> Result<VerifyStarted, String> {
    match answer {
        Ok(value) => serde_json::from_value(value).map_err(|e| e.to_string()),
        Err(e) if e.is_unknown_method() => Err(UNKNOWN_METHOD.to_owned()),
        Err(ClientError::Server { message, .. }) => Err(message),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use poimen_client::protocol::ErrorCode;
    use poimen_client::protocol::verify::VerifyStart;

    use super::*;

    fn refused(code: ErrorCode, message: &str) -> Result<Value, ClientError> {
        let message = message.to_owned();
        Err(ClientError::Server { code, message })
    }

    #[test]
    fn the_answer_of_a_verify_tells_an_older_server_from_an_error() {
        let ok = verify_answer(Ok(json!({"state": "started", "terminal": "t2"}))).unwrap();
        assert_eq!(ok.state, VerifyStart::Started);
        assert_eq!(ok.terminal.as_deref(), Some("t2"));
        let older = verify_answer(refused(ErrorCode::UnknownMethod, "no"));
        assert_eq!(older.unwrap_err(), UNKNOWN_METHOD);
        let failed = verify_answer(refused(ErrorCode::Internal, "no host"));
        assert_eq!(failed.unwrap_err(), "no host");
    }
}
