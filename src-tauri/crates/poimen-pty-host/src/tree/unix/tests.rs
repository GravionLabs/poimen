use super::*;

/// The slack the kernel adds to the count of a null `proc_listallpids` call.
const SLACK: usize = 20;

#[test]
fn all_pids_lists_the_oldest_process() {
    // launchd is the last entry of the newest-first list: a cut list drops it first.
    assert!(all_pids().contains(&1));
}

#[test]
fn all_pids_lists_every_process() {
    // Processes may exit between the two looks, so one of a few tries has to match.
    let complete = (0..5).any(|_| {
        // SAFETY: a null buffer only asks for the count.
        let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        all_pids().len() >= (count as usize).saturating_sub(SLACK)
    });
    assert!(complete);
}

#[test]
fn a_full_buffer_is_read_again_with_more_room() {
    let all = [7, 6, 5, 4, 3];
    let pids = filled(2, |buffer| {
        let got = buffer.len().min(all.len());
        buffer[..got].copy_from_slice(&all[..got]);
        got
    });
    assert_eq!(pids, all);
}

#[test]
fn a_buffer_that_stays_full_is_given_up_after_a_few_tries() {
    let mut calls = 0;
    let pids = filled(1, |buffer| {
        calls += 1;
        buffer.len()
    });
    assert_eq!((calls, pids.len()), (4, 8));
}
