use super::*;
use crate::history::{Checkpoint, History, Limits};
use crate::test_dir::TestDir;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn temp(name: &str) -> TestDir {
    TestDir::new(name)
}

fn history(dir: &Path) -> History {
    History::start(
        dir.join("history"),
        Limits::default(),
        dir.join("server.log"),
    )
}

fn checkpoint_of(e: &Emulator, seq: u64) -> Checkpoint {
    let (cols, rows) = e.size();
    Checkpoint {
        seq,
        cols,
        rows,
        grid: e.snapshot(),
    }
}

fn text(e: &Emulator) -> String {
    String::from_utf8_lossy(&e.snapshot()).into_owned()
}

#[test]
fn a_log_without_a_checkpoint_replays_from_its_start() {
    let dir = temp("start");
    let h = history(&dir);
    h.output_at("t", b"one\r\n", 1);
    h.resize("t", 50, 10);
    h.output_at("t", b"two", 2);
    h.flush();
    let r = rebuild(&dir.join("history").join("t"), (20, 5), 100).unwrap();
    assert_eq!(r.seq, 2);
    assert_eq!(r.emulator.size(), (50, 10));
    let s = text(&r.emulator);
    assert!(s.contains("one") && s.contains("two"), "{s:?}");
}

#[test]
fn a_logged_resize_to_one_column_is_replayed() {
    let dir = temp("one-column");
    let h = history(&dir);
    h.output_at("t", "😀😀😀".as_bytes(), 1);
    h.resize("t", 1, 5);
    h.output_at("t", "😀".as_bytes(), 2);
    h.flush();
    let path = dir.join("history").join("t");
    let (seq, size) = crate::test_dir::within_deadline(move || {
        let r = rebuild(&path, (20, 5), 100).unwrap();
        (r.seq, r.emulator.size())
    });
    assert_eq!(seq, 2);
    assert_eq!(size, (2, 5));
}

#[test]
fn a_one_column_checkpoint_of_an_older_server_is_restored() {
    let dir = temp("one-column-checkpoint");
    let h = history(&dir);
    h.checkpoint(
        "t",
        &Checkpoint {
            seq: 1,
            cols: 1,
            rows: 5,
            grid: b"\x1bcQ\r\nZ".to_vec(),
        },
    );
    h.flush();
    let r = rebuild(&dir.join("history").join("t"), (20, 5), 100).unwrap();
    assert_eq!(r.seq, 1);
    assert_eq!(r.emulator.size(), (2, 5));
    let s = text(&r.emulator);
    assert!(s.contains('Q') && s.contains('Z'), "{s:?}");
}

#[test]
fn the_newest_checkpoint_is_the_start_and_the_records_after_it_are_replayed() {
    let dir = temp("newest");
    let h = history(&dir);
    let mut e = Emulator::new(20, 5, 100);
    e.feed(b"first");
    h.output_at("t", b"first", 1);
    h.checkpoint("t", &checkpoint_of(&e, 1));
    e.feed(b" second");
    h.output_at("t", b" second", 2);
    h.checkpoint("t", &checkpoint_of(&e, 2));
    h.output_at("t", b" third", 3);
    h.flush();
    let r = rebuild(&dir.join("history").join("t"), (20, 5), 100).unwrap();
    assert_eq!(r.seq, 3);
    assert!(text(&r.emulator).contains("first second third"));
}

#[test]
fn an_invalid_checkpoint_falls_back_to_the_previous_one_else_to_the_start() {
    let dir = temp("invalid");
    let h = history(&dir);
    let mut e = Emulator::new(20, 5, 100);
    h.checkpoint("t", &checkpoint_of(&e, 0));
    e.feed(b"alpha");
    h.output_at("t", b"alpha", 1);
    h.checkpoint("t", &checkpoint_of(&e, 1));
    h.output_at("t", b" beta", 2);
    // Two ways to be invalid: no size, and a grid that is not a snapshot.
    h.checkpoint(
        "t",
        &Checkpoint {
            seq: 2,
            cols: 0,
            rows: 0,
            grid: Vec::new(),
        },
    );
    h.output_at("t", b" gamma", 3);
    h.checkpoint(
        "t",
        &Checkpoint {
            seq: 3,
            cols: 20,
            rows: 5,
            grid: b"garbage".to_vec(),
        },
    );
    h.flush();
    let path = dir.join("history").join("t");
    let r = rebuild(&path, (20, 5), 100).unwrap();
    assert_eq!(r.seq, 3);
    assert!(text(&r.emulator).contains("alpha beta gamma"));

    // Every checkpoint invalid: from the start, with the size the caller knows.
    let h = history(&dir);
    h.output_at("u", b"plain", 1);
    h.checkpoint(
        "u",
        &Checkpoint {
            seq: 1,
            cols: 0,
            rows: 0,
            grid: Vec::new(),
        },
    );
    h.flush();
    let r = rebuild(&dir.join("history").join("u"), (33, 7), 100).unwrap();
    assert_eq!(r.emulator.size(), (33, 7));
    assert!(text(&r.emulator).contains("plain"));
}

#[test]
fn a_damaged_or_missing_log_never_fails() {
    let dir = temp("damaged");
    assert!(rebuild(&dir.join("none"), (20, 5), 100).is_none());
    let h = history(&dir);
    let mut e = Emulator::new(20, 5, 100);
    e.feed(b"kept");
    h.checkpoint("t", &checkpoint_of(&e, 1));
    h.output_at("t", b" more", 2);
    h.flush();
    let path = dir.join("history").join("t");
    let mut data = std::fs::read(&path).unwrap();
    // A flipped bit in the last record and a torn tail after it.
    let last = data.len() - 3;
    data[last] ^= 0xff;
    data.extend_from_slice(b"\x05\x00");
    std::fs::write(&path, &data).unwrap();
    let r = rebuild(&path, (20, 5), 100).unwrap();
    assert!(text(&r.emulator).contains("kept"));
    std::fs::write(&path, b"not a log at all").unwrap();
    assert!(rebuild(&path, (20, 5), 100).is_none());
}

#[test]
fn a_restored_checkpoint_answers_no_query_and_raises_no_signal() {
    let mut e = Emulator::new(20, 5, 100);
    e.feed(b"\x1b]7501;state=working\x07$ ");
    e.take_signals();
    let restored = restore(&checkpoint_of(&e, 1), 100).unwrap();
    let mut restored = restored;
    assert!(restored.take_signals().is_empty());
    assert!(restored.take_answers(&Colors::default()).all.is_empty());
}

#[test]
fn output_without_its_seq_at_the_end_is_left_to_the_ring() {
    let dir = temp("torn-pair");
    let h = history(&dir);
    h.output_at("t", b"one", 1);
    // What a crash between the output frame and its seq frame leaves.
    h.output("t", b" torn");
    h.flush();
    let r = rebuild(&dir.join("history").join("t"), (20, 5), 100).unwrap();
    assert_eq!(r.seq, 1);
    assert!(!text(&r.emulator).contains("torn"));
}

#[test]
fn dropped_records_after_the_checkpoint_make_the_log_unusable_but_before_it_do_not() {
    let dir = temp("hole");
    let path = dir.join("history").join("t");
    std::fs::create_dir_all(dir.join("history")).unwrap();
    let e = Emulator::new(20, 5, 100);
    let h = history(&dir);
    h.output_at("t", b"a", 1);
    h.flush();
    let mut data = std::fs::read(&path).unwrap();
    data.extend(crate::history::frame(&[crate::history::KIND_HOLE]));
    std::fs::write(&path, &data).unwrap();
    assert!(rebuild(&path, (20, 5), 100).is_none());
    // A checkpoint after the hole is the grid itself, whatever the log lost.
    let h = history(&dir);
    h.checkpoint("t", &checkpoint_of(&e, 9));
    h.flush();
    assert_eq!(rebuild(&path, (20, 5), 100).unwrap().seq, 9);
}

#[test]
fn two_rebuilds_run_at_the_same_time() {
    let dir = temp("overlap");
    let h = history(&dir);
    h.output_at("a", b"first", 1);
    h.output_at("b", b"second", 2);
    h.flush();
    let paths = ["a", "b"].map(|id| dir.join("history").join(id));
    let (begun_a, a_began) = std::sync::mpsc::channel();
    let (begun_b, b_began) = std::sync::mpsc::channel();
    // Each rebuild says that it has begun and then waits for the other one.
    let sides = [
        (begun_a, Mutex::new(b_began)),
        (begun_b, Mutex::new(a_began)),
    ];
    let jobs: Vec<_> = paths.iter().zip(sides).collect();
    let done = in_parallel(&jobs, 2, |(path, (begun, other))| {
        begun.send(()).unwrap();
        let waited = other.lock().unwrap().recv_timeout(Duration::from_secs(10));
        (waited.is_ok(), rebuild(path, (20, 5), 100))
    });
    let done: Vec<_> = done.into_iter().map(Option::unwrap).collect();
    assert!(done[0].0 && done[1].0, "the rebuilds did not overlap");
    let screens: Vec<_> = done
        .iter()
        .map(|(_, r)| text(&r.as_ref().unwrap().emulator))
        .collect();
    assert!(screens[0].contains("first") && screens[1].contains("second"));
}

#[test]
fn results_are_in_the_order_of_the_items_and_a_panic_costs_only_its_own() {
    let (release, released) = std::sync::mpsc::channel();
    let released = Mutex::new(released);
    let done = in_parallel(&[0, 1, 2, 3], 2, |&item| {
        match item {
            // Ends last: the others are done before it.
            0 => released
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .expect("the others run beside it"),
            2 => panic!("a failed rebuild"),
            3 => release.send(()).unwrap(),
            _ => {}
        }
        item * 10
    });
    assert_eq!(done, [Some(0), Some(10), None, Some(30)]);
}

#[test]
fn no_more_rebuilds_run_at_once_than_there_are_workers() {
    let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let done = in_parallel(&[(); 32], 3, |()| {
        most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        std::thread::yield_now();
        running.fetch_sub(1, Ordering::SeqCst);
    });
    assert_eq!(done.len(), 32);
    assert!(most.load(Ordering::SeqCst) <= 3);
    assert!(in_parallel(&[] as &[()], 3, |()| {}).is_empty());
}
