//! The text rules of `prompt_agent` (#2521): a refused text types nothing, asks nobody and makes
//! no dispatch. The characters are the table test of `poimen_protocol::prompt_text`.

use poimen_client::protocol::{AttachMode, decode_bytes};

use super::*;

/// An idle agent of `space` whose program writes back every byte it gets, once the returned
/// attachment has seen it ready.
fn echo_agent(f: &Fixture, space: &str) -> (String, poimen_client::Attachment) {
    let id = f
        .client
        .create_terminal(&TerminalCreate {
            space_id: space.to_owned(),
            command: Some(vec![
                "sh".into(),
                "-c".into(),
                "stty raw -echo; printf 'rea''dy'; exec cat".into(),
            ]),
            ..Default::default()
        })
        .unwrap()
        .id;
    report(&f.client, &id, 1, AgentStatus::Idle);
    let mut att = f.client.attach(&id, AttachMode::Observe, false).unwrap();
    att.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut screen =
        String::from_utf8_lossy(&decode_bytes(&att.info.snapshot).unwrap()).into_owned();
    while !screen.contains("ready") {
        screen.push_str(&output(&mut att));
    }
    (id, att)
}

fn output(att: &mut poimen_client::Attachment) -> String {
    loop {
        if let Event::TerminalOutput { data, .. } =
            att.next_record().expect("terminal output in time")
        {
            return String::from_utf8_lossy(&decode_bytes(&data).unwrap()).into_owned();
        }
    }
}

fn prompt(f: &Fixture, terminal: &str, prompt: &str) -> Value {
    call(
        &f.client,
        &env(Some(&f.caller), None, WAIT),
        "prompt_agent",
        json!({"terminal": terminal, "text": prompt}),
    )
}

#[test]
fn a_refused_text_types_nothing_and_a_slash_command_stays_unchanged() {
    let f = fixture("text");
    let (target, mut att) = echo_agent(&f, &f.own_space);
    for (refused, why) in [
        ("stop\x1b", "control character U+001B at position 5"),
        ("\x03", "U+0003 at position 1"),
        ("go\x03", "control character U+0003 at position 3"),
        ("go\rrm", "control character U+000D at position 3"),
        ("/clear\x1b", "control character U+001B at position 7"),
        (
            "/model\u{202e}x",
            "invisible format character U+202E at position 7",
        ),
        (
            "a\u{200d}b",
            "invisible format character U+200D at position 2",
        ),
        ("!rm -rf ~", "starts with `!`"),
        (" \n\t!ls", "starts with `!`"),
    ] {
        let r = prompt(&f, &target, refused);
        assert_eq!(r["isError"], true, "{refused:?}: {r}");
        assert!(text(&r).contains(why), "{refused:?}: {r}");
    }
    let listed = f.client.list_terminals(None).unwrap();
    let dispatch = &listed.iter().find(|t| t.id == target).unwrap().dispatch;
    assert_eq!(*dispatch, None);

    let command = "/compact \u{1f468}\u{200d}\u{1f469}";
    work_soon(&f.client, &target);
    let r = prompt(&f, &target, command);
    assert_eq!(r["isError"], Value::Null, "{r}");
    assert_eq!(r["structuredContent"]["dispatch"], Value::Null, "{r}");
    // Writes are in order: had a refused text been typed, it would come first.
    let mut echoed = String::new();
    while !echoed.contains('\r') {
        echoed.push_str(&output(&mut att));
    }
    assert_eq!(echoed, format!("{command}\r"));
}

#[test]
fn a_refused_text_for_another_space_opens_no_dialog() {
    let f = fixture("textspace");
    let rx = app(&f.client);
    for refused in ["!ls", "a\u{200b}b"] {
        let r = prompt(&f, &f.other, refused);
        assert_eq!(r["isError"], true, "{r}");
    }
    // Events are in order: the first question is that of the accepted text.
    let asked = answer_next(&f.client, rx, false);
    let r = prompt(&f, &f.other, "hello");
    assert_eq!(r["isError"], true, "{r}");
    let (event, _rx) = asked.join().unwrap();
    let Event::AgentConfirmRequested { text: shown, .. } = event else {
        unreachable!()
    };
    assert_eq!(shown, "hello");
}
