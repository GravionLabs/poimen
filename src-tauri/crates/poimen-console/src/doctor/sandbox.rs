//! The sandbox lines of `poimen doctor`: the checks of [`poimen_core::sandbox_checks`].

use std::path::Path;

pub use poimen_core::sandbox_checks::Probe;

use super::collect::Runner;
use super::{Check, Status, check};

pub fn probe(os: &str, data_dir: Option<&Path>, path: &str, runner: &dyn Runner) -> Probe {
    poimen_core::sandbox_checks::probe(os, data_dir, path, &|program, args| {
        runner.run(program, args)
    })
}

pub fn checks(probe: &Probe, paths: bool) -> Vec<Check> {
    poimen_core::sandbox_checks::checks(probe, paths)
        .into_iter()
        .map(|c| {
            let status = if c.ok { Status::Ok } else { Status::Warning };
            check(c.id, status, c.detail)
        })
        .collect()
}
