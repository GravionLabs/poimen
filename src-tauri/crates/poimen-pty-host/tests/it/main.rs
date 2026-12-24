//! The integration tests of `poimen-pty-host` as one binary, one module per area: each file of its own in
//! `tests/` would link the whole crate again. A new test file gets its `mod` line here.

#[path = "../../../../test-support/server_dir.rs"]
mod server_dir;
#[path = "../../../../test-support/test_env.rs"]
mod test_env;

mod backpressure;
mod host;
mod server;
mod tree;
