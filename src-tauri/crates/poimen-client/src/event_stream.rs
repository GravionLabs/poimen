//! The subscription of [`Client::subscribe`](crate::Client::subscribe) and how to end it.

use super::{ClientError, Connection, Event, ServerLine, Stream};

/// The events of a subscribed connection; ends with an error when the connection drops (the
/// server stopped, or removed a subscriber that fell behind), after which the caller
/// resubscribes and re-reads the lists.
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
                // An error without an id is the server's last line: it ended the subscription.
                Ok(ServerLine::Response(r)) => {
                    if let (None, Some(e)) = (r.id, r.error) {
                        return Some(Err(ClientError::Server {
                            code: e.code,
                            message: e.message,
                        }));
                    }
                }
                Err(e) => return Some(Err(e)),
            }
        }
    }
}

impl EventStream {
    /// Reads the stream on a thread of its own, up to and including its first error, so a
    /// caller can wait with a deadline. The thread also ends when `send` returns false. Take
    /// [`close_on_drop`](Self::close_on_drop) first to end the subscription.
    pub fn forward(
        self,
        mut send: impl FnMut(Result<Event, ClientError>) -> bool + Send + 'static,
    ) {
        std::thread::spawn(move || {
            for event in self {
                let ended = event.is_err();
                if !send(event) || ended {
                    break;
                }
            }
        });
    }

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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::Client;
    use crate::test_socket::temp_socket;
    use poimen_protocol::ErrorCode;

    #[test]
    fn an_error_without_an_id_ends_the_events_with_it() {
        let (_dir, path) = temp_socket("fell-behind");
        let server = crate::tests::fake_server(
            &path,
            vec![
                r#"{"id":"$ID","result":{"subscribed":true}}"#.into(),
                r#"{"id":null,"error":{"code":"internal","message":"the subscription fell behind"}}"#
                    .into(),
            ],
        );
        let mut stream = Client::new(&path).subscribe().unwrap();
        match stream.next() {
            Some(Err(ClientError::Server { code, message })) => {
                assert_eq!(code, ErrorCode::Internal);
                assert_eq!(message, "the subscription fell behind");
            }
            other => panic!("{other:?}"),
        }
        server.join().unwrap();
    }
}
