//! The subscription of [`Client::subscribe`](crate::Client::subscribe) and how to end it.

use super::{ClientError, Connection, Event, ServerLine, Stream};

/// The events of a subscribed connection; ends with an error when the connection drops (the
/// server stopped), after which the caller resubscribes and re-reads the lists.
pub struct EventStream {
    pub(super) conn: Connection,
}

impl Iterator for EventStream {
    type Item = Result<Event, ClientError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(event) = self.conn.pending.pop_front() {
                return Some(Ok(event));
            }
            match self.conn.read_line() {
                Ok(ServerLine::Event(event)) => return Some(Ok(event)),
                Ok(ServerLine::Response(_)) => {}
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

impl EventStream {
    /// A guard that ends the subscription when it is dropped, also while another thread is blocked
    /// reading the stream. A local named pipe (Windows) cannot be shut down: there the
    /// subscription ends with the next event after the reader's receiver is gone.
    pub fn close_on_drop(&self) -> CloseOnDrop {
        CloseOnDrop(self.conn.reader.get_ref().clone())
    }
}

/// Ends the connection of an [`EventStream`] when dropped.
pub struct CloseOnDrop(Stream);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        // Ended already, or nothing to shut down.
        let _ = self.0.shutdown();
    }
}
