use super::*;

const PS: &str = "    1     0  1000  0.0 init\n   10     1   200  1.5 zsh\n   11    10   300 40,2 /usr/local/bin/node\n   12    11    50  0.4 tmux: server\n   20     1   999 99.0 other\nbad line\n   30     1   100 1.0\n";

#[test]
fn parses_the_command_after_the_numbers() {
    let rows = parse(PS);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[&10].command, "zsh");
    assert_eq!(rows[&11].command, "node");
    assert_eq!(rows[&11].proc.cpu, 40.2);
    assert_eq!(rows[&12].command, "tmux: server");
    assert!(
        !rows.contains_key(&30),
        "a row without a command is skipped"
    );
}

#[test]
fn lists_the_tree_root_first_with_rss_where_no_pss_is_read() {
    let rows = parse(PS);
    let list = list(&rows, 10, |_| None);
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
    let list = list(&rows, 10, |pid| (pid == 12).then_some(7 * 1024));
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
    assert!(list(&parse(PS), 99, |_| None).is_empty());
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
    let list = list(&rows, me, pss_bytes);
    assert_eq!(list[0].pid, me);
    assert!(list[0].memory_bytes > 0);
    assert_eq!(list[0].memory_kind, MemoryKind::Pss);
}
