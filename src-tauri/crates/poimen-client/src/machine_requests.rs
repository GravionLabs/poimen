//! Requests about the machine of a server: `machine.check` and `file.write` (#1013).

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use poimen_protocol::{FileWrite, FileWriteResult, MachineCheckResult, encode_bytes};
use serde_json::Value;

use crate::{Client, ClientError, Connection, to_value};

/// The bytes of one `file.write`: small enough for a slow link to report progress.
const CHUNK: usize = 256 * 1024;
/// How long one chunk may take.
const CHUNK_TIMEOUT: Duration = Duration::from_secs(60);

impl Client {
    /// `machine.check`: what the machine of this server has for tasks, per check. A server that
    /// predates it answers `unknown_method`.
    pub fn machine_check(&self) -> Result<MachineCheckResult, ClientError> {
        self.typed("machine.check", Value::Null, None)
    }

    /// `file.write`: writes `bytes` as `name` into the cache directory of the server's machine and
    /// returns the path there. `progress` gets the bytes sent after each chunk. Every chunk goes
    /// over one connection (an ssh process on a remote machine). A server that predates it answers
    /// `unknown_method`.
    pub fn write_file(
        &self,
        name: &str,
        bytes: Vec<u8>,
        progress: &mut dyn FnMut(u64),
    ) -> Result<String, ClientError> {
        // Connector pipes have no I/O timeouts: the requests run on a thread of their own.
        let (tx, rx) = mpsc::channel();
        let (client, name) = (self.clone(), name.to_owned());
        thread::spawn(move || {
            let result = send_chunks(&client, &name, &bytes, |r| tx.send(Ok(r)).is_ok());
            if let Err(e) = result {
                let _ = tx.send(Err(e));
            }
        });
        loop {
            let answer = rx
                .recv_timeout(CHUNK_TIMEOUT)
                .map_err(|_| ClientError::Io(std::io::ErrorKind::TimedOut.into()))??;
            progress(answer.received);
            if let Some(path) = answer.path {
                return Ok(path);
            }
        }
    }
}

/// Sends `bytes` chunk by chunk; `answered` gets each answer and says whether to go on.
fn send_chunks(
    client: &Client,
    name: &str,
    bytes: &[u8],
    answered: impl Fn(FileWriteResult) -> bool,
) -> Result<(), ClientError> {
    let mut connection = Connection::open(&client.endpoint, &client.path, Some(CHUNK_TIMEOUT))?;
    let mut upload = None;
    let mut offset = 0;
    loop {
        let chunk = &bytes[offset..bytes.len().min(offset + CHUNK)];
        let params = to_value(&FileWrite {
            upload: upload.take(),
            name: name.to_owned(),
            size: bytes.len() as u64,
            offset: offset as u64,
            data: encode_bytes(chunk),
        });
        let result = connection.call("file.write", params)?;
        let answer: FileWriteResult = serde_json::from_value(result)
            .map_err(|e| ClientError::Protocol(format!("file.write: {e}")))?;
        offset += chunk.len();
        let complete = answer.path.is_some();
        if answer.received != offset as u64 || (offset == bytes.len()) != complete {
            return Err(ClientError::Protocol(
                "file.write: the server has another number of bytes".into(),
            ));
        }
        upload = Some(answer.upload.clone());
        if !answered(answer) || complete {
            return Ok(());
        }
    }
}
