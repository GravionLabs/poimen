//! A connected pair of in-process connections ([`super::Conn::pair`]): two bounded byte queues
//! with the semantics of a Unix socket pair on every platform. A shutdown wakes a reader blocked
//! on another handle and fails the peer's writes; the last handle of an end dropped is a
//! shutdown. Named pipes have neither, so a bridge inside the server cannot be a pipe.

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Bytes one direction holds before a write waits for the reader, as the pipe buffers.
const CAPACITY: usize = 64 * 1024;

#[derive(Debug, Default)]
struct Queue {
    bytes: VecDeque<u8>,
    /// The writing end shut down: the reader reads what is left, then end of file.
    write_closed: bool,
    /// The reading end shut down: writes fail, nothing more is read.
    read_closed: bool,
}

/// One direction, shared by the writing end and the reading end.
#[derive(Debug, Default)]
struct Half {
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Half {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn close_write(&self) {
        self.lock().write_closed = true;
        self.changed.notify_all();
    }

    fn close_read(&self) {
        let mut queue = self.lock();
        queue.read_closed = true;
        queue.bytes.clear();
        drop(queue);
        self.changed.notify_all();
    }

    /// Waits on `changed` until `deadline` (`None`: for ever); `false` when it passed.
    fn wait<'a>(
        &self,
        queue: MutexGuard<'a, Queue>,
        deadline: Option<Instant>,
    ) -> (MutexGuard<'a, Queue>, bool) {
        use std::sync::PoisonError;
        match deadline {
            None => (
                self.changed
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner),
                true,
            ),
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return (queue, false);
                }
                let (queue, _) = self
                    .changed
                    .wait_timeout(queue, left)
                    .unwrap_or_else(PoisonError::into_inner);
                (queue, true)
            }
        }
    }
}

/// One end of the pair: it reads `incoming` and writes `outgoing`.
#[derive(Debug)]
pub(super) struct End {
    incoming: Arc<Half>,
    outgoing: Arc<Half>,
    read_timeout: Mutex<Option<Duration>>,
    write_timeout: Mutex<Option<Duration>>,
}

pub(super) fn pair() -> (End, End) {
    let (a, b) = (Arc::new(Half::default()), Arc::new(Half::default()));
    (End::new(Arc::clone(&a), Arc::clone(&b)), End::new(b, a))
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "timed out")
}

fn deadline_of(timeout: &Mutex<Option<Duration>>) -> Option<Instant> {
    let timeout = *timeout
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    timeout.map(|t| Instant::now() + t)
}

fn checked(timeout: Option<Duration>) -> io::Result<Option<Duration>> {
    if timeout == Some(Duration::ZERO) {
        // As std's sockets: a zero timeout is refused.
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a zero timeout",
        ));
    }
    Ok(timeout)
}

impl End {
    fn new(incoming: Arc<Half>, outgoing: Arc<Half>) -> Self {
        Self {
            incoming,
            outgoing,
            read_timeout: Mutex::new(None),
            write_timeout: Mutex::new(None),
        }
    }

    pub(super) fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let deadline = deadline_of(&self.read_timeout);
        let mut queue = self.incoming.lock();
        loop {
            if queue.read_closed {
                return Ok(0);
            }
            if !queue.bytes.is_empty() {
                let n = buf.len().min(queue.bytes.len());
                for (slot, byte) in buf.iter_mut().zip(queue.bytes.drain(..n)) {
                    *slot = byte;
                }
                drop(queue);
                self.incoming.changed.notify_all();
                return Ok(n);
            }
            if queue.write_closed {
                return Ok(0);
            }
            let (next, in_time) = self.incoming.wait(queue, deadline);
            if !in_time {
                return Err(timed_out());
            }
            queue = next;
        }
    }

    pub(super) fn write(&self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let deadline = deadline_of(&self.write_timeout);
        let mut queue = self.outgoing.lock();
        loop {
            if queue.read_closed || queue.write_closed {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let room = CAPACITY.saturating_sub(queue.bytes.len());
            if room > 0 {
                let n = buf.len().min(room);
                queue.bytes.extend(&buf[..n]);
                drop(queue);
                self.outgoing.changed.notify_all();
                return Ok(n);
            }
            let (next, in_time) = self.outgoing.wait(queue, deadline);
            if !in_time {
                return Err(timed_out());
            }
            queue = next;
        }
    }

    pub(super) fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        *self
            .read_timeout
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = checked(timeout)?;
        Ok(())
    }

    pub(super) fn set_write_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        *self
            .write_timeout
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = checked(timeout)?;
        Ok(())
    }

    pub(super) fn shutdown(&self) {
        self.outgoing.close_write();
        self.incoming.close_read();
    }

    pub(super) fn shutdown_write(&self) {
        self.outgoing.close_write();
    }
}

impl Drop for End {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, BufRead, BufReader, Read, Write};
    use std::thread;
    use std::time::Duration;

    use super::super::Conn;

    #[test]
    fn bytes_cross_in_both_directions() {
        let (a, b) = Conn::pair();
        (&a).write_all(b"ping\n").unwrap();
        let mut line = String::new();
        BufReader::new(&b).read_line(&mut line).unwrap();
        assert_eq!(line, "ping\n");
        (&b).write_all(b"pong\n").unwrap();
        line.clear();
        BufReader::new(&a).read_line(&mut line).unwrap();
        assert_eq!(line, "pong\n");
    }

    #[test]
    fn a_shutdown_wakes_a_reader_blocked_on_another_handle() {
        let (a, _b) = Conn::pair();
        let reader = a.clone();
        let read = thread::spawn(move || (&reader).read(&mut [0; 8]));
        a.shutdown().unwrap();
        assert_eq!(read.join().unwrap().unwrap(), 0);
    }

    #[test]
    fn a_shutdown_ends_the_peer_after_what_was_sent() {
        let (a, b) = Conn::pair();
        (&a).write_all(b"last\n").unwrap();
        a.shutdown().unwrap();
        let mut text = String::new();
        (&b).read_to_string(&mut text).unwrap();
        assert_eq!(text, "last\n");
        let err = (&b).write_all(b"late").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn the_peer_reads_end_of_file_only_once_every_handle_is_gone() {
        let (a, b) = Conn::pair();
        let clone = a.clone();
        drop(a);
        // One handle is left: the end lives on.
        (&clone).write_all(b"x").unwrap();
        let mut one = [0; 8];
        assert_eq!((&b).read(&mut one).unwrap(), 1);
        drop(clone);
        assert_eq!((&b).read(&mut [0; 8]).unwrap(), 0);
        assert_eq!(
            (&b).write_all(b"x").unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn a_write_shutdown_still_lets_the_peer_answer() {
        let (a, b) = Conn::pair();
        (&a).write_all(b"request").unwrap();
        a.shutdown_write().unwrap();
        let mut text = String::new();
        (&b).read_to_string(&mut text).unwrap();
        assert_eq!(text, "request");
        (&b).write_all(b"answer").unwrap();
        let mut answer = [0; 6];
        (&a).read_exact(&mut answer).unwrap();
        assert_eq!(&answer, b"answer");
    }

    #[test]
    fn a_record_larger_than_the_buffer_passes_while_the_peer_reads() {
        let (a, b) = Conn::pair();
        let record = vec![7u8; 3 * super::CAPACITY + 5];
        let sent = record.clone();
        let writer = thread::spawn(move || (&a).write_all(&sent));
        let mut got = vec![0u8; record.len()];
        (&b).read_exact(&mut got).unwrap();
        writer.join().unwrap().unwrap();
        assert_eq!(got, record);
    }

    #[test]
    fn a_read_timeout_applies() {
        let (a, _b) = Conn::pair();
        a.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        let err = (&a).read(&mut [0; 1]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_write_timeout_applies_when_the_peer_reads_nothing() {
        let (a, _b) = Conn::pair();
        a.set_write_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let err = (&a).write_all(&vec![0u8; super::CAPACITY + 1]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_zero_timeout_is_refused() {
        let (a, _b) = Conn::pair();
        assert!(a.set_read_timeout(Some(Duration::ZERO)).is_err());
        assert!(a.set_write_timeout(Some(Duration::ZERO)).is_err());
    }
}
