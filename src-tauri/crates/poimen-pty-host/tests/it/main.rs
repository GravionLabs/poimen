//! The integration tests of `poimen-pty-host` as one binary, one module per area: each file of its own in
//! `tests/` would link the whole crate again. A new test file gets its `mod` line here.

#[path = "../../../../test-support/server_dir.rs"]
mod server_dir;

mod backpressure;
mod host;
mod server;
mod tree;
