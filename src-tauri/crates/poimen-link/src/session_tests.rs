use super::*;

/// A device and the server with an established session, and the device key the server saw.
fn established() -> (Session, Session, PublicKey) {
    let server = StaticKey::generate().unwrap();
    let device = StaticKey::generate().unwrap();
    let (start, first) = start_session(&device, &server.public()).unwrap();
    let offer = receive_session(&server, &first).unwrap();
    let seen = offer.device_key();
    let (server_session, answer) = offer.accept().unwrap();
    let device_session = start.finish(&answer).unwrap();
    assert_eq!(seen, device.public());
    (device_session, server_session, seen)
}

#[test]
fn both_ends_read_what_the_other_sealed() {
    let (mut device, mut server, _) = established();
    let sealed = device.seal(b"{\"method\":\"ping\"}\n").unwrap();
    assert_eq!(sealed.len(), 1);
    assert_eq!(server.open(&sealed[0]).unwrap(), b"{\"method\":\"ping\"}\n");
    let back = server.seal(b"pong").unwrap();
    assert_eq!(device.open(&back[0]).unwrap(), b"pong");
}

#[test]
fn a_sealed_message_does_not_show_its_plaintext() {
    let (mut device, _, _) = established();
    let sealed = device.seal(b"terminal.list").unwrap();
    let text = String::from_utf8_lossy(&sealed[0]);
    assert!(!text.contains("terminal.list"), "{text}");
}

#[test]
fn the_server_learns_the_device_key_before_it_answers() {
    let server = StaticKey::generate().unwrap();
    let device = StaticKey::generate().unwrap();
    let (_, first) = start_session(&device, &server.public()).unwrap();
    let offer = receive_session(&server, &first).unwrap();
    assert_eq!(offer.device_key(), device.public());
}

#[test]
fn a_first_message_for_another_server_is_refused() {
    let server = StaticKey::generate().unwrap();
    let other = StaticKey::generate().unwrap();
    let device = StaticKey::generate().unwrap();
    let (_, first) = start_session(&device, &other.public()).unwrap();
    assert_eq!(
        receive_session(&server, &first).err(),
        Some(SessionError::Handshake)
    );
}

#[test]
fn garbage_is_no_first_message() {
    let server = StaticKey::generate().unwrap();
    assert_eq!(
        receive_session(&server, b"{\"method\":\"ping\"}").err(),
        Some(SessionError::Handshake)
    );
    assert_eq!(
        receive_session(&server, &[]).err(),
        Some(SessionError::Handshake)
    );
}

#[test]
fn an_answer_of_another_responder_is_refused() {
    let server = StaticKey::generate().unwrap();
    let device = StaticKey::generate().unwrap();
    let (start, _) = start_session(&device, &server.public()).unwrap();
    // A second handshake with the same server: its answer belongs to other ephemeral keys.
    let (_, first) = start_session(&device, &server.public()).unwrap();
    let (_, answer) = receive_session(&server, &first).unwrap().accept().unwrap();
    assert_eq!(start.finish(&answer).err(), Some(SessionError::Handshake));
}

#[test]
fn a_repeated_message_is_refused() {
    let (mut device, mut server, _) = established();
    let sealed = device.seal(b"one").unwrap();
    assert_eq!(server.open(&sealed[0]).unwrap(), b"one");
    assert_eq!(server.open(&sealed[0]), Err(SessionError::Message));
}

#[test]
fn a_changed_message_is_refused() {
    let (mut device, mut server, _) = established();
    let mut sealed = device.seal(b"one").unwrap().remove(0);
    sealed[0] ^= 1;
    assert_eq!(server.open(&sealed), Err(SessionError::Message));
}

#[test]
fn a_reordered_message_is_refused() {
    let (mut device, mut server, _) = established();
    let _first = device.seal(b"one").unwrap().remove(0);
    let second = device.seal(b"two").unwrap().remove(0);
    assert_eq!(server.open(&second), Err(SessionError::Message));
}

#[test]
fn a_long_text_is_split_and_read_back_in_order() {
    let (mut device, mut server, _) = established();
    let text = vec![b'x'; MAX_PLAINTEXT + 10];
    let sealed = device.seal(&text).unwrap();
    assert_eq!(sealed.len(), 2);
    let mut back = server.open(&sealed[0]).unwrap();
    assert_eq!(back.len(), MAX_PLAINTEXT);
    back.extend(server.open(&sealed[1]).unwrap());
    assert_eq!(back, text);
    assert!(device.seal(&[]).unwrap().is_empty());
}
