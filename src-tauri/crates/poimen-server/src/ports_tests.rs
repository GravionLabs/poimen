use super::*;

const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 4242 1 0000000000000000 100 0 0 10 0
   1: 0100007F:D431 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1000        0 4343 1 0000000000000000 20 4 30 10 -1
   2: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 0 1 0000000000000000 100 0 0 10 0
bad line
";

#[test]
fn proc_net_tcp_keeps_listening_sockets_with_an_inode() {
    assert_eq!(parse_proc_net_tcp(TCP), HashMap::from([(4242, 8080)]));
    let v6 = "header\n   0: 00000000000000000000000001000000:1435 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 77 1\n";
    assert_eq!(parse_proc_net_tcp(v6), HashMap::from([(77, 5173)]));
}

#[test]
fn socket_links_give_their_inode() {
    assert_eq!(socket_inode("socket:[4242]"), Some(4242));
    assert_eq!(socket_inode("pipe:[4242]"), None);
    assert_eq!(socket_inode("/dev/pts/3"), None);
}

#[test]
fn lsof_fields_give_the_ports_per_pid() {
    let out = "p100\nf4\nn*:3000\nf5\nn[::1]:3000\nf6\nn127.0.0.1:9229\np200\nf7\nn*:22\n";
    let ports = parse_lsof(out);
    assert_eq!(ports[&100], BTreeSet::from([3000, 9229]));
    assert_eq!(ports[&200], BTreeSet::from([22]));
}

#[test]
fn a_tree_unites_the_ports_of_its_processes() {
    let listeners = HashMap::from([
        (11, BTreeSet::from([8080])),
        (12, BTreeSet::from([3000, 8080])),
        (20, BTreeSet::from([22])),
    ]);
    let ports = ports_of_trees(&[(10, vec![10, 11, 12]), (30, vec![30])], &listeners);
    assert_eq!(ports[&10], vec![3000, 8080]);
    assert_eq!(ports[&30], Vec::<u16>::new());
}

#[test]
fn the_ports_are_read_at_most_every_10_seconds() {
    let mut cache = Cache::default();
    let start = Instant::now();
    let mut reads = 0;
    for secs in [0, 5, 9, 11, 15] {
        cache.ports(start + Duration::from_secs(secs), || {
            reads += 1;
            Some(Ports::new())
        });
    }
    assert_eq!(reads, 2);
}

#[test]
fn a_change_is_reported_once() {
    let mut cache = Cache::default();
    assert!(!cache.changed("t1", None));
    assert!(!cache.changed("t1", Some(&[])));
    assert!(cache.changed("t1", Some(&[3000])));
    assert!(!cache.changed("t1", Some(&[3000])));
    assert!(cache.changed("t1", Some(&[3000, 8080])));
    assert!(cache.changed("t1", Some(&[])));
    assert!(!cache.changed("t1", None));
    assert!(cache.changed("t1", Some(&[3000])));
    cache.retain(&HashSet::new());
    assert!(!cache.changed("t1", None));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_listener_of_this_process_is_found() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let me = std::process::id();
    let ports = read_ports(&[me]).expect("ports");
    assert!(ports[&me].contains(&port), "{ports:?}");
}

#[test]
fn an_agent_process_is_dropped_from_its_tree_but_not_its_children() {
    use crate::memory::Proc;
    use crate::processes::Row;
    let row = |ppid, command: &str| Row {
        proc: Proc {
            ppid,
            rss_kb: 0,
            cpu_seconds: 0.0,
        },
        command: command.to_owned(),
    };
    let rows = HashMap::from([
        (10, row(1, "zsh")),
        (11, row(10, "claude")),
        (12, row(11, "node")),
    ]);
    assert_eq!(without_agents(vec![10, 11, 12], &rows), vec![10, 12]);
}
