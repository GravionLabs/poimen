use std::io::Write;
use std::sync::{Arc, Mutex};

/// Where the relay writes its log lines: events only, never a payload or a session id.
#[derive(Clone)]
pub struct Log(Arc<Mutex<Box<dyn Write + Send>>>);

impl Log {
    /// The log of the binary.
    pub fn stderr() -> Self {
        Self::to(std::io::stderr())
    }

    /// A log into any writer (a test captures it this way).
    pub fn to(writer: impl Write + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(Box::new(writer))))
    }

    pub(crate) fn line(&self, text: &str) {
        let mut writer = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(writer, "poimen-relay: {text}");
        let _ = writer.flush();
    }
}
