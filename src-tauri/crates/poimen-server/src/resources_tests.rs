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
