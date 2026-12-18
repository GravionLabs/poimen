use super::*;
use crate::lock;
use std::cell::Cell;
use std::time::Duration;

const PS: &str = "    1     0  1000  0:00 init\n   10     1   200  0:01 zsh\n   11    10   300 0:40,20 /usr/local/bin/node\n   12    11    50  0:00.40 tmux: server\n   20     1   999 1:39 other\nbad line\n   30     1   100 0:01\n";

fn loads() -> Loads {
    Loads::from([(11, 40.2)])
}

#[test]
fn parses_the_command_after_the_numbers() {
    let rows = parse(PS);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[&10].command, "zsh");
    assert_eq!(rows[&11].command, "node");
    assert!((rows[&11].proc.cpu_seconds - 40.2).abs() < 1e-9);
    assert_eq!(rows[&12].command, "tmux: server");
    assert!(
        !rows.contains_key(&30),
        "a row without a command is skipped"
    );
}

#[test]
fn lists_the_tree_root_first_with_rss_where_no_pss_is_read() {
    let rows = parse(PS);
    let list = list(&rows, &loads(), 10, |_| None);
    let pids: Vec<u32> = list.iter().map(|p| p.pid).collect();
    assert_eq!(pids[0], 10);
    let mut sorted = pids.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![10, 11, 12]);
    let node = list.iter().find(|p| p.pid == 11).unwrap();
    assert_eq!(
        *node,
        TerminalProcess {
            pid: 11,
            ppid: 10,
            command: "node".into(),
            memory_bytes: 300 * 1024,
            memory_kind: MemoryKind::Rss,
            cpu_percent: 40.2,
        }
    );
}

#[test]
fn the_pss_wins_where_it_is_read() {
    let rows = parse(PS);
    let list = list(&rows, &loads(), 10, |pid| (pid == 12).then_some(7 * 1024));
    let tmux = list.iter().find(|p| p.pid == 12).unwrap();
    assert_eq!(
        (tmux.memory_bytes, tmux.memory_kind),
        (7 * 1024, MemoryKind::Pss)
    );
    let zsh = &list[0];
    assert_eq!(
        (zsh.memory_bytes, zsh.memory_kind),
        (200 * 1024, MemoryKind::Rss)
    );
}

#[test]
fn an_unknown_root_lists_nothing() {
    assert!(list(&parse(PS), &loads(), 99, |_| None).is_empty());
}

#[test]
fn reads_the_pss_line_of_smaps_rollup() {
    let text = "55d0-7ffd ---p 00000000 00:00 0 [rollup]\nRss:  4096 kB\nPss:  1234 kB\nPss_Anon: 1000 kB\n";
    assert_eq!(parse_pss(text), Some(1234 * 1024));
    assert_eq!(parse_pss("Rss: 10 kB\n"), None);
    assert_eq!(parse_pss("Pss: x kB\n"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn the_real_table_and_pss_of_this_process() {
    let rows = read_rows().expect("ps");
    let me = std::process::id();
    let list = list(&rows, &loads(), me, pss_bytes);
    assert_eq!(list[0].pid, me);
    assert!(list[0].memory_bytes > 0);
    assert_eq!(list[0].memory_kind, MemoryKind::Pss);
}

#[test]
fn a_request_without_a_recent_record_reads_twice() {
    let cache = Mutex::default();
    let clock = Cell::new(Instant::now());
    // One request whose reads give these CPU times: the load, and how many reads and pauses.
    let request = |times: &[&str]| {
        let (mut reads, mut waits) = (0, 0);
        let got = measure(
            &cache,
            || clock.get(),
            || {
                let time = times[reads];
                reads += 1;
                Some(parse(&format!("10 1 200 {time} zsh\n")))
            },
            || {
                waits += 1;
                clock.set(clock.get() + MIN_INTERVAL);
            },
        );
        (got.unwrap().1[&10].round(), reads, waits)
    };
    assert_eq!(request(&["0:00", "0:00.10"]), (20.0, 2, 1));
    // A recent record: one read, against the last one.
    clock.set(clock.get() + Duration::from_secs(10));
    assert_eq!(request(&["0:01.10"]), (10.0, 1, 0));
    // An old one: two reads again.
    clock.set(clock.get() + crate::memory::MAX_AGE);
    assert_eq!(request(&["0:09", "0:09"]), (0.0, 2, 1));
}

/// Rows of one process (pid 10) with this CPU time.
fn zsh(time: &str) -> HashMap<u32, Row> {
    parse(&format!("10 1 200 {time} zsh\n"))
}

#[test]
fn no_other_reader_records_between_a_read_and_its_record() {
    let cache: Mutex<Cache> = Mutex::default();
    let clock = Cell::new(Instant::now());
    let seconds = |s| clock.get() + Duration::from_secs(s);
    lock(&cache).cpu.loads(clock.get(), [(10, 100.0)]);
    clock.set(seconds(10));
    let got = measure(
        &cache,
        || clock.get(),
        || {
            // Another reader records a newer table whenever the cache lets it, and this read
            // ends a second later.
            if let Ok(mut other) = cache.try_lock() {
                clock.set(seconds(1));
                other.cpu.loads(clock.get(), [(10, 106.0)]);
                clock.set(seconds(1));
            }
            Some(zsh("1:45"))
        },
        || panic!("the record is recent"),
    );
    // 5 s of CPU in 10 s, not the 105 s of the process's lifetime.
    assert_eq!(got.unwrap().1[&10].round(), 50.0);
}

#[test]
fn an_old_reading_behind_a_just_taken_one_is_not_recent() {
    let cache: Mutex<Cache> = Mutex::default();
    let clock = Cell::new(Instant::now());
    lock(&cache).cpu.loads(clock.get(), [(10, 0.0)]);
    clock.set(clock.get() + Duration::from_secs(3600));
    lock(&cache).cpu.loads(clock.get(), [(10, 36.0)]);
    clock.set(clock.get() + Duration::from_millis(1));
    let mut waits = 0;
    let got = measure(
        &cache,
        || clock.get(),
        || Some(zsh("0:36")),
        || {
            waits += 1;
            clock.set(clock.get() + MIN_INTERVAL);
        },
    );
    assert_eq!((got.unwrap().1[&10].round(), waits), (0.0, 1));
}
