//! When a new terminal takes input.

use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AttachMode, decode_bytes};

/// How long a new shell in a sandbox may take to show its prompt.
const READY_WAIT: Duration = Duration::from_secs(15);
/// How long its screen stays the same then.
const READY_QUIET: Duration = Duration::from_millis(400);

/// Waits until the shell of a new sandboxed terminal takes input: the sandbox starts first, and
/// until the shell reads its line itself the kernel cuts a long one (1024 bytes on macOS).
pub(super) fn wait_ready(client: &Client, terminal: &str) {
    let screen = || {
        let attached = client.attach(terminal, AttachMode::Observe, false).ok()?;
        decode_bytes(&attached.info.snapshot).ok()
    };
    let deadline = Instant::now() + READY_WAIT;
    let empty = screen();
    let (mut last, mut since) = (empty.clone(), Instant::now());
    while Instant::now() < deadline {
        let now = screen();
        if now != last {
            (last, since) = (now, Instant::now());
        } else if now != empty && since.elapsed() >= READY_QUIET {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
