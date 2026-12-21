use super::*;
use crate::processes::parse;

/// A fake table: the number behind the RSS is the load of the row in these tests.
fn table(ps: &str) -> (HashMap<u32, Row>, Loads) {
    let rows = parse(ps);
    let loads = rows
        .iter()
        .map(|(pid, row)| (*pid, row.proc.cpu_seconds))
        .collect();
    (rows, loads)
}

fn record(s: &mut Sampler, at_ms: u64, roots: &[(String, u32)], ps: &str) {
    let (rows, loads) = table(ps);
    s.record(at_ms, roots, &rows, &loads, NO_PSS);
}

/// A fake process table: terminal `a` has the child 10 with 11 and 12 below it, terminal `b`
/// the child 20.
const PS: &str = "    1     0  1000  0.0 init\n   10     1   200  1.5 zsh\n   11    10   300 40.0 node\n   12    11    50  0.5 rg\n   13    10    80  2.0 git\n   20     1   999 99.0 vim\n";

fn roots() -> Vec<(String, u32)> {
    vec![("a".into(), 10), ("b".into(), 20)]
}

const NO_PSS: fn(u32) -> Option<u64> = |_| None;

/// The sampler's loop with a fake table and clock: one round at `at_ms`, the table read only
/// when the sampler keeps running. Answers whether it does.
fn round(
    sampler: &mut Sampler,
    at_ms: u64,
    roots: &[(String, u32)],
    ps: &str,
    reads: &mut u32,
) -> bool {
    let known: HashSet<&str> = ["a", "b"].into();
    if !sampler.keep_running(roots, &known) {
        return false;
    }
    *reads += 1;
    record(sampler, at_ms, roots, ps);
    true
}

#[test]
fn a_sample_sums_the_tree_of_each_terminal() {
    let mut s = Sampler::default();
    record(&mut s, 1_000, &roots(), PS);
    let a = s.result("a");
    assert_eq!(a.samples.len(), 1);
    let sample = &a.samples[0];
    assert_eq!(sample.at_ms, 1_000);
    assert_eq!(sample.memory_bytes, (200 + 300 + 50 + 80) * 1024);
    assert_eq!(sample.memory_kind, MemoryKind::Rss);
    assert!((sample.cpu_percent - 44.0).abs() < 1e-9);
    assert_eq!(s.result("b").samples[0].memory_bytes, 999 * 1024);
    assert_eq!(a.interval_ms, 10_000);
    assert_eq!(a.capacity, 60);
}

#[test]
fn pss_counts_where_it_is_read() {
    let mut s = Sampler::default();
    let (rows, loads) = table(PS);
    s.record(0, &roots(), &rows, &loads, |pid| {
        (pid == 11).then_some(4096)
    });
    let sample = &s.result("a").samples[0];
    assert_eq!(sample.memory_kind, MemoryKind::Pss);
    assert_eq!(sample.memory_bytes, 4096 + (200 + 50 + 80) * 1024);
}

#[test]
fn the_ring_keeps_the_last_capacity_samples() {
    let mut s = Sampler::default();
    for i in 0..(CAPACITY as u64 + 5) {
        record(&mut s, i * 10_000, &roots(), PS);
    }
    let samples = s.result("a").samples;
    assert_eq!(samples.len(), CAPACITY);
    assert_eq!(samples[0].at_ms, 5 * 10_000);
    assert_eq!(samples[CAPACITY - 1].at_ms, (CAPACITY as u64 + 4) * 10_000);
}

#[test]
fn the_memory_peak_stays_with_its_time_and_three_largest_processes() {
    let mut s = Sampler::default();
    let high = "   10     1   200  1.0 zsh\n   11    10  9000  1.0 node\n   12    11   700  1.0 rg\n   13    10   100  1.0 git\n   14    10    10  1.0 cat\n";
    let low = "   10     1   200  1.0 zsh\n   11    10   300  1.0 node\n";
    record(&mut s, 1_000, &roots(), low);
    record(&mut s, 2_000, &roots(), high);
    record(&mut s, 3_000, &roots(), low);
    let peak = s.result("a").memory_peak.unwrap();
    assert_eq!(peak.sample.at_ms, 2_000);
    assert_eq!(
        peak.sample.memory_bytes,
        (200 + 9000 + 700 + 100 + 10) * 1024
    );
    let pids: Vec<u32> = peak.processes.iter().map(|p| p.pid).collect();
    assert_eq!(pids, vec![11, 12, 10]);
    // An equal height later is the last peak.
    record(&mut s, 4_000, &roots(), high);
    assert_eq!(s.result("a").memory_peak.unwrap().sample.at_ms, 4_000);
}

#[test]
fn the_cpu_peak_is_kept_apart_from_the_memory_peak() {
    let mut s = Sampler::default();
    let busy = "   10     1   100 80.0 zsh\n   11    10   100  5.0 node\n   12    10   100 50.0 cargo\n   13    10   100  1.0 rg\n";
    let big = "   10     1  5000  0.0 zsh\n";
    record(&mut s, 1_000, &roots(), busy);
    record(&mut s, 2_000, &roots(), big);
    let a = s.result("a");
    let cpu = a.cpu_peak.unwrap();
    assert_eq!(cpu.sample.at_ms, 1_000);
    let pids: Vec<u32> = cpu.processes.iter().map(|p| p.pid).collect();
    assert_eq!(pids, vec![10, 12, 11]);
    assert_eq!(a.memory_peak.unwrap().sample.at_ms, 2_000);
}

#[test]
fn nothing_is_sampled_without_a_child_process() {
    let mut s = Sampler::default();
    let mut reads = 0;
    assert!(s.claim(), "the first start claims the thread");
    assert!(!s.claim(), "a running sampler is not started twice");
    assert!(round(&mut s, 0, &roots(), PS, &mut reads));
    // The last child ended: the sampler stops before it reads the table.
    assert!(!round(&mut s, 10_000, &[], PS, &mut reads));
    assert!(!s.running());
    assert_eq!(reads, 1);
    assert_eq!(s.result("a").samples.len(), 1, "the history stays readable");
    // An idle server never reads the table and keeps no history.
    let mut idle = Sampler::default();
    let mut idle_reads = 0;
    assert!(idle.claim());
    assert!(!round(&mut idle, 0, &[], PS, &mut idle_reads));
    assert_eq!(idle_reads, 0);
    assert!(idle.result("a").samples.is_empty());
    assert!(idle.claim(), "a new child starts it again");
}

#[test]
fn an_idle_terminal_gets_no_sample_while_another_one_is_sampled() {
    let mut s = Sampler::default();
    let mut reads = 0;
    // `b`'s child ended; `a` still runs.
    round(&mut s, 0, &[("a".into(), 10)], PS, &mut reads);
    assert_eq!(s.result("a").samples.len(), 1);
    assert!(s.result("b").samples.is_empty());
    assert!(s.result("b").memory_peak.is_none());
}

#[test]
fn a_child_missing_from_the_table_records_nothing() {
    let mut s = Sampler::default();
    record(&mut s, 0, &[("a".into(), 77)], PS);
    assert!(s.result("a").samples.is_empty());
}

#[test]
fn the_history_of_a_closed_terminal_is_dropped() {
    let mut s = Sampler::default();
    record(&mut s, 0, &roots(), PS);
    let known: HashSet<&str> = ["b"].into();
    assert!(s.keep_running(&[("b".into(), 20)], &known));
    assert!(s.result("a").samples.is_empty());
    assert_eq!(s.result("b").samples.len(), 1);
}

#[test]
fn the_cpu_of_a_sample_is_at_most_all_cores() {
    let mut s = Sampler::default();
    let (rows, _) = table(PS);
    let loads = rows.keys().map(|pid| (*pid, max_load())).collect();
    s.record(0, &roots(), &rows, &loads, NO_PSS);
    let a = s.result("a");
    assert!(a.samples[0].cpu_percent <= max_load());
    assert!(a.cpu_peak.unwrap().sample.cpu_percent <= max_load());
}

#[test]
fn record_hands_back_the_samples_with_their_three_largest_processes() {
    let mut s = Sampler::default();
    let (rows, loads) = table(PS);
    let taken = s.record(7_000, &roots(), &rows, &loads, NO_PSS);
    assert_eq!(taken.len(), 2);
    let a = taken.iter().find(|t| t.terminal_id == "a").unwrap();
    assert_eq!(a.sample.at_ms, 7_000);
    assert_eq!(a.sample.memory_bytes, (200 + 300 + 50 + 80) * 1024);
    let pids: Vec<u32> = a.processes.iter().map(|p| p.pid).collect();
    assert_eq!(pids, vec![11, 10, 13]);
    // A child missing from the table hands back nothing.
    assert!(
        s.record(8_000, &[("a".into(), 77)], &rows, &loads, NO_PSS)
            .is_empty()
    );
}

#[test]
fn a_write_failure_is_reported_once_per_streak() {
    let mut s = Sampler::default();
    assert!(!s.write_result(true));
    assert!(s.write_result(false), "the first failure is logged");
    assert!(!s.write_result(false), "the next ones are not");
    assert!(!s.write_result(true));
    assert!(s.write_result(false), "a failure after a success is new");
}

fn sample(at_ms: u64) -> ResourceSample {
    ResourceSample {
        at_ms,
        memory_bytes: 2048,
        memory_kind: MemoryKind::Pss,
        cpu_percent: 12.5,
    }
}

#[test]
fn a_line_is_one_json_object_with_the_documented_fields() {
    let (rows, loads) = table(PS);
    let taken = Sampler::default().record(5_000, &roots(), &rows, &loads, NO_PSS);
    let a = taken.iter().find(|t| t.terminal_id == "a").unwrap();
    let context = Context {
        space_id: "s1".into(),
        cwd: "/work".into(),
        agent: Some("claude".into()),
        session_id: Some("sess-1".into()),
    };
    let text = resources_file::line("a", &context, &a.sample, &a.processes);
    assert!(!text.contains('\n'));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["v"], 1);
    assert_eq!(v["at_ms"], 5_000);
    assert_eq!(v["terminal_id"], "a");
    assert_eq!(v["space_id"], "s1");
    assert_eq!(v["cwd"], "/work");
    assert_eq!(v["agent"], "claude");
    assert_eq!(v["session_id"], "sess-1");
    assert_eq!(v["memory_bytes"], (200 + 300 + 50 + 80) * 1024);
    assert_eq!(v["memory_kind"], "rss");
    assert_eq!(v["processes"].as_array().unwrap().len(), 3);
    assert_eq!(v["processes"][0]["command"], "node");
}

#[test]
fn agent_and_session_are_absent_without_an_agent() {
    let text = resources_file::line("t", &Context::default(), &sample(1), &[]);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("agent").is_none() && v.get("session_id").is_none());
    assert_eq!(v["memory_kind"], "pss");
}

#[test]
fn a_full_samples_file_moves_to_dot_one_and_stays_below_its_cap() {
    let dir = crate::test_dir::TestDir::new("samples-rotate");
    let file = dir.join("resources.jsonl");
    let lines: Vec<String> = (0..4).map(|i| format!("{i:09}")).collect(); // 10 bytes each
    resources_file::append(&file, 25, &lines[..2]).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "000000000\n000000001\n"
    );
    // A third line would make 30 bytes: the file moves, a new one starts.
    resources_file::append(&file, 25, &lines[2..3]).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "000000002\n");
    let old = dir.join("resources.1.jsonl");
    assert_eq!(
        std::fs::read_to_string(&old).unwrap(),
        "000000000\n000000001\n"
    );
    // The next move replaces the older file: two files at most.
    resources_file::append(&file, 25, &lines[3..]).unwrap();
    resources_file::append(&file, 25, &lines[3..]).unwrap();
    resources_file::append(&file, 25, &lines[3..]).unwrap();
    assert!(std::fs::metadata(&file).unwrap().len() <= 25);
    assert!(std::fs::metadata(&old).unwrap().len() <= 25);
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn the_samples_file_is_private_and_appended_to() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::test_dir::TestDir::new("samples-private");
    let file = resources_file::path(&dir.join("server.json"));
    resources_file::append(&file, resources_file::MAX_FILE, &["a".into()]).unwrap();
    resources_file::append(&file, resources_file::MAX_FILE, &["b".into()]).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "a\nb\n");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_write_failure_is_an_error_for_the_caller_to_log() {
    let dir = crate::test_dir::TestDir::new("samples-fail");
    // The parent of the file is a regular file: the directory cannot be made.
    std::fs::write(dir.join("blocker"), "x").unwrap();
    let file = dir.join("blocker").join("resources.jsonl");
    assert!(resources_file::append(&file, 100, &["a".into()]).is_err());
}
