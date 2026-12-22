//! The connection to a host: its `hello` within a deadline, and the start of a new one.

use super::*;

/// A connected host and what its `hello` said.
pub(super) struct Hello {
    pub conn: Conn,
    pub lines: BufReader<Conn>,
    pub seq: u64,
    pub size: Size,
    pub version: String,
    pub child_pid: Option<u32>,
}

/// Connects to the host at `endpoint` and reads its `hello`; `TimedOut` after `timeout`. On a
/// thread: a host may accept and never answer, and a pipe has no read timeout.
pub(super) fn hello_within(endpoint: &Path, timeout: Duration) -> io::Result<Hello> {
    let (tx, rx) = mpsc::channel();
    let target = endpoint.to_path_buf();
    thread::spawn(move || {
        let _ = tx.send(hello_of(&target));
    });
    rx.recv_timeout(timeout).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("no hello within {} ms", timeout.as_millis()),
        ))
    })
}

fn hello_of(endpoint: &Path) -> io::Result<Hello> {
    let conn = Conn::connect(endpoint)?;
    let mut lines = BufReader::new(conn.clone());
    let mut line = String::new();
    lines.read_line(&mut line)?;
    match poimen_protocol::host::parse_host_line(&line) {
        Ok(HostMessage::Hello {
            seq,
            size,
            version,
            child_pid,
            ..
        }) => Ok(Hello {
            conn,
            lines,
            seq,
            size,
            version,
            child_pid,
        }),
        _ => Err(io::Error::other(format!("no hello: {:?}", line.trim_end()))),
    }
}

/// Connects to the host, reads its `hello` within `timeout` and attaches after record `since`.
pub(super) fn attach(endpoint: &Path, since: u64, timeout: Duration) -> io::Result<Hello> {
    let hello = hello_within(endpoint, timeout)?;
    // A host behind `since` is another one than the one read so far.
    if hello.seq < since {
        return Err(io::Error::other(format!(
            "the host at {} is at seq {}, behind {since}",
            endpoint.display(),
            hello.seq
        )));
    }
    (&hello.conn).write_all(&to_line(&ClientMessage::Attach { since }))?;
    Ok(hello)
}

/// Starts the host of a terminal and attaches to it. It may take up to [`START_TIMEOUT`] for the
/// process and again for the connection: never called with the server's `inner` lock held. `Err`
/// with a message for `terminal.create` when the host cannot be started or reached.
pub(crate) fn connect(host: &PtyHost, spec: &Spec<'_>) -> Result<Connected, String> {
    let endpoint = endpoint_for(spec.socket, spec.terminal_id);
    prepare_endpoint(&endpoint)?;
    let start = start_line(spec, endpoint.clone());
    // The host's stderr: `hosts/<id>.log`, kept when the host vanishes (see `Reader::run`).
    let host_log = crate::log::open(&crate::log::host_path(&endpoint));
    let process = launch(host, spec, &start, host_log)?;
    let attached = attach(&endpoint, 0, START_TIMEOUT);
    if let Some(mut child) = process {
        if attached.is_err() {
            let _ = child.kill();
        }
        // Reaped when it ends; the host outlives a connection, never its own child.
        thread::spawn(move || {
            let _ = child.wait();
        });
    }
    let hello = attached.map_err(|e| format!("could not reach the host: {e}"))?;
    Ok(Connected(Some(Source {
        endpoint,
        log: spec.log.to_path_buf(),
        conn: hello.conn,
        lines: hello.lines,
        replay_until: 0,
        read_from: 0,
        version: hello.version,
        child_pid: hello.child_pid,
    })))
}

/// A new host nobody reads yet. Dropped without [`follow`](Self::follow) it is ended: its terminal
/// was closed while it started.
pub(crate) struct Connected(Option<Source>);

impl Connected {
    /// Reads the host: `on_output` gets the output in order (`live` false for a replay, see
    /// [`Chunk::Replay`]), `on_exit` the exit code (`None`: unknown, or the host is gone) once all
    /// output before it was handed on. Called under the lock the terminal is listed with, so
    /// nothing the host reports comes before the terminal.
    pub fn follow(
        mut self,
        on_output: impl FnMut(&[u8], bool, u64) + Send + 'static,
        on_exit: impl FnOnce(Option<u32>) + Send + 'static,
    ) -> Handle {
        let source = self.0.take().expect("a host is followed once");
        follow(source, on_output, on_exit)
    }
}

impl Drop for Connected {
    fn drop(&mut self) {
        if let Some(source) = self.0.take() {
            follow(source, |_, _, _| {}, |_| {}).kill();
        }
    }
}
