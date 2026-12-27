//! The integration tests of `poimen-protocol` as one binary, one module per area: each file of its own in
//! `tests/` would link the whole crate again. A new test file gets its `mod` line here.

mod confirm;
mod events;
mod report_agent;
mod tone;
mod wire_shapes;
