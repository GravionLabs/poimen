//! The watches of pull requests (#2583): the app reads and switches them on the local
//! poimen-server, which keeps and polls them.

use poimen_client::ClientError;
use poimen_client::protocol::{ErrorCode, PrWatchAck, PrWatchList, PrWatchSet};
use serde_json::Value;

/// The watches of the local server; none from an older server.
#[tauri::command]
pub async fn pr_watch_list() -> Result<PrWatchList, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let client = poimen_client::Client::default();
        list_of(client.request("pr_watch.list", serde_json::json!({})))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Removes the notes up to the `seq` the app has added to its notifications.
#[tauri::command]
pub async fn pr_watch_ack(up_to: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        poimen_client::Client::default()
            .request("pr_watch.ack", serde_json::json!(PrWatchAck { up_to }))
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Switches the watch of the space `space_id` on the pull request `number` on, without a number
/// off; answers the watches.
#[tauri::command]
pub async fn pr_watch_set(space_id: String, number: Option<u64>) -> Result<PrWatchList, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = poimen_client::Client::default()
            .request(
                "pr_watch.set",
                serde_json::json!(PrWatchSet { space_id, number }),
            )
            .map_err(|e| e.to_string())?;
        serde_json::from_value(result).map_err(|e| format!("pr_watch.set: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn list_of(answer: Result<Value, ClientError>) -> Result<PrWatchList, String> {
    match answer {
        Ok(result) => serde_json::from_value(result).map_err(|e| format!("pr_watch.list: {e}")),
        Err(ClientError::Server {
            code: ErrorCode::UnknownMethod,
            ..
        }) => Ok(PrWatchList::default()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_server_has_no_watches_and_other_errors_are_reported() {
        let error = |code| ClientError::Server {
            code,
            message: "no".into(),
        };
        let none = list_of(Err(error(ErrorCode::UnknownMethod)));
        assert_eq!(none, Ok(PrWatchList::default()));
        assert!(list_of(Err(error(ErrorCode::Internal))).is_err());
        assert!(list_of(Ok(serde_json::json!({"watches": 1}))).is_err());
        let one = list_of(Ok(serde_json::json!({"watches": [{"space_id": "s1",
            "host": "github.com", "repo": "o/r", "number": 7, "since_ms": 5}]})));
        assert_eq!(one.unwrap().watches[0].number, 7);
        let noted = list_of(Ok(serde_json::json!({"watches": [], "notes": [{"seq": 3,
            "at_ms": 5, "space_id": "s1", "space_name": "s", "host": "github.com",
            "repo": "o/r", "number": 7, "event": "review", "terminal_id": "t1"}]})));
        assert_eq!(noted.unwrap().notes[0].seq, 3);
    }
}
