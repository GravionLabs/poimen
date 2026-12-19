//! The sandbox lines of `poimen doctor`: the checks of [`poimen_core::sandbox_checks`].

use std::path::Path;

pub use poimen_core::sandbox_checks::{Probe, ReadFile};

use super::collect::Runner;
use super::{Check, Status, check};

pub fn probe(
    os: &str,
    data_dir: Option<&Path>,
    path: &str,
    runner: &dyn Runner,
    read: &ReadFile<'_>,
) -> Probe {
    let run = |program: &Path, args: &[&str]| runner.run(program, args);
    poimen_core::sandbox_checks::probe(os, data_dir, path, &run, read)
}

pub fn checks(probe: &Probe, paths: bool) -> Vec<Check> {
    poimen_core::sandbox_checks::checks(probe, paths)
        .into_iter()
        .map(|c| {
            let status = if c.ok { Status::Ok } else { Status::Warning };
            Check {
                fix: c.fix,
                ..check(c.id, status, c.detail)
            }
        })
        .collect()
}
