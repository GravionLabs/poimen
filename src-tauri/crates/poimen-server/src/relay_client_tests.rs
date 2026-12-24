use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::test_dir::TestDir;

const WEEK: Duration = Duration::from_secs(7 * 24 * 3600);

/// Runs `keep_connected` for a week of the mocked clock with attempts that end as `outcome`
/// says (by attempt number); the second each attempt started.
async fn attempts_in_a_week(outcome: impl Fn(usize) -> Attempt) -> Vec<u64> {
    let start = Instant::now();
    let seen = RefCell::new(Vec::new());
    let (_stop, stopped) = watch::channel(false);
    let run = keep_connected(
        |_| {
            let mut seen = seen.borrow_mut();
            seen.push(start.elapsed().as_secs());
            let result = outcome(seen.len());
            async move { result }
        },
        stopped,
    );
    assert!(tokio::time::timeout(WEEK, run).await.is_err());
    seen.into_inner()
}

#[tokio::test(start_paused = true)]
async fn the_reconnect_backs_off_to_a_minute_and_never_gives_up() {
    let at = attempts_in_a_week(|_| Attempt::Failed).await;
    assert_eq!(&at[..9], &[0, 1, 3, 7, 15, 31, 63, 123, 183]);
    // Every minute after that, to the end of the week: 6 + (604800 - 63) / 60 + 1 attempts.
    assert_eq!(at.len(), 10085);
    assert!(at.windows(2).skip(6).all(|w| w[1] - w[0] == 60));
    assert!(*at.last().unwrap() > WEEK.as_secs() - 60);
}

#[tokio::test(start_paused = true)]
async fn a_lost_stable_connection_starts_the_backoff_over() {
    let at = attempts_in_a_week(|n| {
        if n == 5 {
            Attempt::Lost
        } else {
            Attempt::Failed
        }
    })
    .await;
    assert_eq!(&at[..7], &[0, 1, 3, 7, 15, 16, 18]);
}

#[tokio::test(start_paused = true)]
async fn a_stop_ends_the_reconnect_during_its_wait() {
    let calls = Cell::new(0);
    let (stop, stopped) = watch::channel(false);
    let run = keep_connected(
        |_| {
            calls.set(calls.get() + 1);
            async { Attempt::Failed }
        },
        stopped,
    );
    let stopper = async {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        stop.send(true).unwrap();
    };
    let ((), ()) = tokio::join!(run, stopper);
    assert_eq!(calls.get(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_new_connection_starts_only_after_the_old_one_ended() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let open = Rc::new(Cell::new(0));
            let most = Rc::new(Cell::new(0));
            let started = Rc::new(RefCell::new(Vec::new()));
            let mut slot = Slot::new();
            for want in [Some("a"), Some("a"), Some("b"), None, Some("a")] {
                let (open, most, started) = (open.clone(), most.clone(), started.clone());
                slot.set(want, move |target, mut stop| {
                    started.borrow_mut().push(*target);
                    async move {
                        open.set(open.get() + 1);
                        most.set(most.get().max(open.get()));
                        let _ = stop.wait_for(|s| *s).await;
                        // Closing takes time, as a WebSocket close does.
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        open.set(open.get() - 1);
                    }
                })
                .await;
                tokio::task::yield_now().await;
            }
            assert_eq!(*started.borrow(), vec!["a", "b", "a"]);
            assert_eq!(most.get(), 1);
            assert_eq!(open.get(), 1);
            slot.set(None, |_, _| async {}).await;
            assert_eq!(open.get(), 0);
        })
        .await;
}

fn decide(text: Option<&str>, home: &Path, peers: bool) -> (Wanted, Vec<String>) {
    let mut notes = Vec::new();
    let wanted = wanted(text, home, peers, &mut |m| notes.push(m));
    (wanted, notes)
}

/// A home whose relay token file holds `token-of-the-test` with mode 0600.
fn home_with_token() -> TestDir {
    let home = TestDir::new("poimen-relay-client-");
    let path = home.join("relay-token");
    std::fs::write(&path, "token-of-the-test\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    home
}

const ON: &str =
    r#"{ "relay": { "url": "wss://relay.example.org", "tokenFile": "~/relay-token" } }"#;

#[test]
fn without_relay_url_nothing_connects() {
    let home = home_with_token();
    assert_eq!(decide(None, &home, true), (Wanted::Off, vec![]));
    assert_eq!(decide(Some("{}"), &home, true), (Wanted::Off, vec![]));
    let no_url = r#"{ "relay": { "tokenFile": "~/relay-token" } }"#;
    assert_eq!(decide(Some(no_url), &home, true), (Wanted::Off, vec![]));
}

#[test]
fn without_a_device_or_an_offer_nothing_connects() {
    let home = home_with_token();
    assert_eq!(decide(Some(ON), &home, false), (Wanted::Off, vec![]));
}

#[test]
fn a_configured_relay_with_a_device_connects_with_the_token() {
    let home = home_with_token();
    let (wanted, notes) = decide(Some(ON), &home, true);
    assert_eq!(notes, Vec::<String>::new());
    let Wanted::On(target) = wanted else {
        panic!("{wanted:?}")
    };
    assert_eq!(target.url, "wss://relay.example.org");
    assert_eq!(target.token.as_str(), "token-of-the-test");
    assert!(!format!("{target:?}").contains("token-of-the-test"));
}

#[test]
fn a_half_written_config_keeps_what_runs() {
    let home = home_with_token();
    assert_eq!(
        decide(Some("{ \"relay\": "), &home, true),
        (Wanted::Keep, vec![])
    );
}

#[test]
fn a_missing_token_file_is_off_with_a_note() {
    let home = TestDir::new("poimen-relay-client-");
    let (wanted, notes) = decide(Some(ON), &home, true);
    assert_eq!(wanted, Wanted::Off);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("no access token"), "{notes:?}");
}

// Frozen: the machine id is derived from the server key and is what a paired phone connects to;
// a change of the derivation would cut every paired phone off.
#[test]
fn the_machine_key_is_derived_from_the_server_key() {
    let server = StaticKey::from_private(&[7u8; 32]).unwrap();
    let public = machine_key(&server).verifying_key().to_bytes();
    assert_eq!(
        poimen_relay::wire::machine_id(&public),
        "231207bc97ce6e2cb42febf8c9ba7dc0cd540ea370fccb3d9de998701812eae3"
    );
    let other = StaticKey::from_private(&[8u8; 32]).unwrap();
    assert_ne!(machine_key(&other).verifying_key().to_bytes(), public);
}

#[test]
fn a_commented_config_is_read() {
    let home = home_with_token();
    let text = "// mine\n{ \"relay\": { /* r */ \"url\": \"wss://relay.example.org\", // u\n \"tokenFile\": \"~/relay-token\" } }";
    let (wanted, notes) = decide(Some(text), &home, true);
    assert!(matches!(wanted, Wanted::On(_)), "{notes:?}");
}
