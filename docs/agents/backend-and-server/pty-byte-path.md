# PTY byte path: measurement

Read before you change the encoding, buffering or backpressure of PTY output, or propose binary frames.

## Backpressure

A slow reader must stall the PTY reader, never lose the client.
The host once dropped a client on a full queue; the reattach replayed only the 1 MiB ring, so a flood above 64 MiB left a gap.
Now the host keeps a backlog and stops reading the PTY while it is not empty, without holding the state lock, so input, resize and kill go on.
A remaining loss (an older host, a host without a server) is logged in `server.log` as `output lost`.

## Measurement

Local only, on one Linux machine with 16 CPUs; ssh, other machines, the Rust client and the app's Tauri Channel are not measured.
Output and input travel as base64 inside JSON lines on both hops.
Repeat it with `scripts/pty-flood-bench.sh [server-binary]`, which starts its own server and never touches the installed one.
Its Node client decodes after the timed window, so its CPU is the receive cost only.
Throughput is bytes received over the window, so a lossy run shows a lower figure.

- With backpressure, 100 MiB at load 11 to 13: 17.6 to 18.3 MiB/s over the Unix socket (three runs), 16.3 MiB/s through `poimen-server stdio`, all lossless.
- CPU per run of 100 MiB, measured before backpressure (release 0.55.0, load about 6): server 7.7 to 8.2 s, host 0.6 to 0.7 s, stdio bridge 0.13 s, client 0.4 s.

The codec share is estimated, not profiled, because `perf` cannot sample on that machine (`perf_event_paranoid` 4, no `CAP_PERFMON`).
`cargo run --release --manifest-path scripts/codec-share/Cargo.toml` times base64 and JSON alone on 100 MiB in 16 KiB records.
Per 100 MiB: host encode 0.18 s, server decode 0.08 s, server encode to the client 0.18 s.
That is about 3 percent of the server's CPU, 26 to 30 percent of the host's and about 5 percent of both together.
The loop runs warm without socket, scheduler or ring, so the live stream may cost more.

## Binary frames: no-go

They would remove at most about 5 percent of server and host CPU of a flood, and throughput is far above the output of an agent session.
Reopen the question when a profile with symbols shows a base64 and JSON share of the server above what the owner accepts.
