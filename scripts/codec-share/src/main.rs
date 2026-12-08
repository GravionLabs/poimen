// Times the codec work of the PTY byte path over 100 MiB in 16 KiB chunks (the host read size), with the
// repository's own encode_bytes/decode_bytes, parse_host_line and the Event serde. Run: cargo run --release --manifest-path scripts/codec-share/Cargo.toml
use poimen_protocol::host::{HostMessage, parse_host_line};
use poimen_protocol::{Event, decode_bytes, encode_bytes};
use std::time::Instant;

const TOTAL: usize = 100 * 1024 * 1024;
const CHUNK: usize = 16 * 1024;

fn main() {
    let chunk: Vec<u8> = (0..CHUNK).map(|i| b"poimen flood 1615 the quick brown fox "[i % 38]).collect();
    let n = TOTAL / CHUNK;

    // Host side: base64 encode and the host line (what read_output does per read).
    let t = Instant::now();
    let mut host_lines = Vec::with_capacity(n);
    for seq in 0..n as u64 {
        let line = serde_json::to_string(&HostMessage::Output { seq, bytes: encode_bytes(&chunk) }).unwrap();
        host_lines.push(line);
    }
    let host_encode_serialize = t.elapsed().as_secs_f64();

    // Server, host hop: parse the host line and decode its base64.
    let t = Instant::now();
    let mut total = 0usize;
    for line in &host_lines {
        match parse_host_line(line).unwrap() {
            HostMessage::Output { bytes, .. } => total += decode_bytes(&bytes).unwrap().len(),
            _ => unreachable!(),
        }
    }
    let server_host_hop = t.elapsed().as_secs_f64();
    assert_eq!(total, n * CHUNK);

    // Server, client hop: base64 encode the bytes and serialize the stream record.
    let t = Instant::now();
    let mut client_lines = Vec::with_capacity(n);
    for seq in 0..n as u64 {
        let ev = Event::TerminalOutput { terminal_id: "t1".into(), seq, data: encode_bytes(&chunk) };
        client_lines.push(serde_json::to_string(&ev).unwrap());
    }
    let server_client_hop = t.elapsed().as_secs_f64();

    // Receiving client (Rust): parse the record and decode it; reported apart, not in the server's CPU.
    let t = Instant::now();
    for line in &client_lines {
        match serde_json::from_str::<Event>(line).unwrap() {
            Event::TerminalOutput { data, .. } => {
                let _ = decode_bytes(&data).unwrap();
            }
            _ => unreachable!(),
        }
    }
    let client_decode = t.elapsed().as_secs_f64();

    println!(
        "{{\"host_encode_serialize\":{host_encode_serialize:.3},\"server_host_hop_parse_decode\":{server_host_hop:.3},\"server_client_hop_encode_serialize\":{server_client_hop:.3},\"client_parse_decode\":{client_decode:.3},\"records\":{n}}}"
    );
}
