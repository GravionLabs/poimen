//! Tests of `headless.rs`.

use super::*;

fn call(argv: Vec<String>, input: Option<&str>) -> PrintCall {
    PrintCall {
        id: "codex".into(),
        argv,
        input: input.map(str::to_owned),
    }
}

#[test]
fn cutting_respects_character_boundaries() {
    assert_eq!(cut("aé", 2), "a");
}

#[test]
fn a_batch_shim_is_refused_only_on_windows_and_only_with_the_prompt_in_argv() {
    let by_argument = call(vec!["codex".into()], None);
    let by_stdin = call(vec!["codex".into()], Some("p"));
    let refused = batch_refusal(&by_argument, Path::new("bin/codex.CMD"), true).unwrap();
    assert!(
        refused.starts_with("codex is a .cmd shim and takes the prompt only as an argument; "),
        "{refused}"
    );
    assert!(batch_refusal(&by_argument, Path::new("codex.bat"), true).is_some());
    assert_eq!(
        batch_refusal(&by_argument, Path::new("codex.exe"), true),
        None
    );
    assert_eq!(
        batch_refusal(&by_argument, Path::new("codex.cmd"), false),
        None
    );
    assert_eq!(batch_refusal(&by_stdin, Path::new("codex.cmd"), true), None);
}

/// `run` of a call that carries everything in its argv.
#[cfg(unix)]
fn run(
    argv: &[String],
    dir: &str,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<String, String> {
    super::run(&call(argv.to_vec(), None), dir, cancelled, timeout)
}

#[cfg(unix)]
fn script(body: &str) -> (crate::test_dir::TestDir, Vec<String>) {
    let dir = crate::test_dir::TestDir::new("poimen-cm-");
    (dir, vec!["sh".into(), "-c".into(), body.into()])
}

#[cfg(unix)]
#[test]
fn runs_the_command_and_reports_a_failure() {
    let (dir, argv) = script("echo feat: x");
    let flag = AtomicBool::new(false);
    let out = run(&argv, dir.to_str().unwrap(), &flag, Duration::from_secs(5)).unwrap();
    assert_eq!(out.trim(), "feat: x");
    let (_, argv) = script("echo nope >&2; exit 3");
    let err = run(&argv, dir.to_str().unwrap(), &flag, Duration::from_secs(5)).unwrap_err();
    assert!(err.contains("nope"), "{err}");
}

#[cfg(unix)]
#[test]
fn the_input_reaches_the_command_on_stdin() {
    let (dir, argv) = script("cat");
    let prompt = format!("two\nlines; $(x)\n{}", "y".repeat(200_000));
    let flag = AtomicBool::new(false);
    let out = super::run(
        &call(argv, Some(&prompt)),
        dir.to_str().unwrap(),
        &flag,
        Duration::from_secs(30),
    )
    .unwrap();
    assert_eq!(out, prompt);
}

#[cfg(unix)]
#[test]
fn cancel_and_timeout_stop_the_command() {
    let (dir, argv) = script("sleep 30");
    let flag = AtomicBool::new(true);
    let err = run(&argv, dir.to_str().unwrap(), &flag, Duration::from_secs(5)).unwrap_err();
    assert_eq!(err, "Cancelled");
    let flag = AtomicBool::new(false);
    let err = run(
        &argv,
        dir.to_str().unwrap(),
        &flag,
        Duration::from_millis(100),
    )
    .unwrap_err();
    assert!(err.contains("timed out"), "{err}");
}

/// An npm-like shim `name` with `body` in a new directory.
#[cfg(windows)]
fn shim(name: &str, body: &str) -> (crate::test_dir::TestDir, String) {
    let dir = crate::test_dir::TestDir::new("poimen-cm-");
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    (dir, path.to_str().unwrap().to_owned())
}

#[cfg(windows)]
#[test]
fn a_cmd_shim_gets_a_multi_line_prompt_on_stdin() {
    let (dir, program) = shim("echo-prompt.cmd", "@more\r\n");
    let flag = AtomicBool::new(false);
    let out = run(
        &call(vec![program], Some("first line\nsecond line\n")),
        dir.to_str().unwrap(),
        &flag,
        Duration::from_secs(30),
    )
    .unwrap();
    // `more` ends its output with an empty line.
    assert_eq!(
        out.trim_end().lines().collect::<Vec<_>>(),
        ["first line", "second line"]
    );
}

#[cfg(windows)]
#[test]
fn a_cmd_shim_with_the_prompt_in_argv_is_refused_before_it_starts() {
    let (dir, program) = shim("marker.cmd", "@echo started> started\r\n");
    let flag = AtomicBool::new(false);
    let err = run(
        &call(vec![program, "a\nb".into()], None),
        dir.to_str().unwrap(),
        &flag,
        Duration::from_secs(30),
    )
    .unwrap_err();
    assert!(err.starts_with("codex is a .cmd shim"), "{err}");
    assert!(!dir.join("started").exists());
}
