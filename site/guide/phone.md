---
title: Phone and relay
---

> **The phone app is not published yet.** The relay and the machine's side ship with poimen: `poimen-relay` in the release, pairing in **Settings > Backend > Phones** and in [`poimen devices`](/guide/console#poimen-devices). No release carries the app; its source is in [`mobile/`](https://github.com/GravionLabs/poimen/tree/main/mobile), which describes how to build it. Until the app is in the stores, reach your agents from a phone through the [TUI over ssh](/guide/tui#attach-from-a-phone) and [notifications](/guide/installation#notifications-on-your-phone).

A phone with the poimen app shows your spaces and agents, answers an agent's question and prompts an idle agent, from any network. It does not reach your machine directly: the machine and the phone each connect outward to a **relay that you host**, and the relay joins the two connections. No port is opened on the machine. The project runs no relay for you.

<Screenshot src="settings-phones-dark.png" light="settings-phones-light.png" alt="Settings, Backend, Phones: the relay URL, the Pair a phone button and one paired phone with its approvals switch and a Revoke button" caption="Settings > Backend > Phones: the relay, pairing and the paired phones of this computer (demo data)." />

## What the relay sees

The phone and `poimen-server` encrypt everything end to end (the Noise protocol); the relay holds no key that decrypts it. It forwards the bytes unchanged and never writes them to its log or to disk.

| The relay sees | The relay does not see |
| --- | --- |
| The IP addresses of the machines and phones that connect (behind a reverse proxy: the proxy's) | Space and terminal names, agent status and messages |
| When each connection opens and closes, and how long it lasts | Your prompts and the answers to agent questions |
| How many bytes go each way and when | Terminal output (the phone never gets any) |
| Which phone talks to which machine (by the machine's id, a hash of its public key) | Your `gh` and agent credentials: they never leave the machine |
| The access token a machine presents | The keys of the phone and of the machine |

Whoever runs the relay can also drop or delay traffic, but cannot read or change it unnoticed. See [ADR 0037](https://github.com/GravionLabs/poimen/blob/main/docs/adr/0037-phone-app-and-relay.md) for the design.

## Run the relay

The relay is one static binary for Linux. Download `poimen-relay-<version>-x86_64-unknown-linux-musl.tar.gz` (or `aarch64-unknown-linux-musl`) from the [release](https://github.com/GravionLabs/poimen/releases/latest) onto a host that both your machine and your phone can reach, for example a small VPS.

1. Unpack it and put `poimen-relay` on the host, for example in `/usr/local/bin`.
2. Create the **access token**: only a machine that presents it may register at the relay. Phones do not need it.

   ```sh
   openssl rand -hex 32 > relay-token
   chmod 600 relay-token
   ```

3. Start the relay behind TLS, in one of two ways.

   With a certificate of its own (PEM files, for example from Let's Encrypt):

   ```sh
   poimen-relay --listen 0.0.0.0:443 --token-file /etc/poimen-relay/relay-token \
     --tls-cert /etc/poimen-relay/fullchain.pem --tls-key /etc/poimen-relay/privkey.pem
   ```

   Or plain on loopback behind a reverse proxy that terminates TLS and passes WebSocket upgrades on, such as Caddy:

   ```sh
   poimen-relay --listen 127.0.0.1:8443 --token-file /etc/poimen-relay/relay-token
   ```

   ```
   relay.example.com {
       reverse_proxy 127.0.0.1:8443
   }
   ```

4. Check the first line of its output: `poimen-relay: listening on 0.0.0.0:443 (TLS)`, or `(plain, TLS from a proxy)`.

The relay keeps nothing on disk and has no state to back up; a restart only makes machines and phones connect again. It logs events to stderr (`machine 1a2b3c4d5e6f registered`, `device refused: unknown machine`), never a payload. Run it under your service manager, for example a systemd unit with `ExecStart=` as above and `Restart=always`.

| Option | Default | What it does |
| --- | --- | --- |
| `--listen <addr>` | required | The address and port to listen on. |
| `--token-file <path>` | required | The file with the access token. |
| `--tls-cert <path>`, `--tls-key <path>` | none | The PEM certificate chain and key; both or neither. Without them a proxy must terminate TLS. |
| `--max-frame-bytes <n>` | `1048576` | The largest payload of one frame. |
| `--max-connections-per-ip <n>` | `32` | The most open connections from one address. Behind a proxy all clients share the proxy's address, so raise it there. |
| `--max-connections <n>` | `512` | The most open connections in all. Keep it below the limit of open files (`ulimit -n`). |
| `--heartbeat-secs <n>` | `20` | Seconds between pings. |
| `--idle-timeout-secs <n>` | `60` | A connection silent this long is closed. |

The relay answers WebSocket connections on `/v1/machine` and `/v1/device` only. Never run it without TLS on a public address: the access token travels in the first message.

## Connect a machine

Each machine connects to the relay by itself, with its own copy of the access token. On every machine that a phone should reach:

1. Copy the token into a file only you can read, such as `~/.config/poimen/relay-token`, and `chmod 600` it. The server refuses a token file that others can read.
2. Add `relay` to `~/.config/poimen/config.json`. The token itself never goes into the config, because the config can be exported and shared.

   ```json
   { "relay": { "url": "wss://relay.example.com", "tokenFile": "~/.config/poimen/relay-token" } }
   ```

   **Relay URL** in **Settings > Backend > Phones** writes only `relay.url`; add `tokenFile` by hand. `url` is `wss://` (`ws://` only to `localhost`, `127.0.0.1` or `[::1]`), without a query.

The server reads the setting every 2 seconds, so no restart is needed. It connects to the relay only while a phone is paired or a pairing code is open; with no phone it opens no connection.

## Pair a phone

Pairing is per machine: a phone paired with your computer does not reach a remote machine until you pair it there too.

1. On your computer open **Settings > Backend > Phones** and click **Pair a phone**. On a machine without the app run `poimen devices pair` (over ssh: `ssh -t host .local/bin/poimen devices pair`).
2. Scan the QR code with the poimen app on the phone. The code works once and expires after a few minutes; it holds a one-time secret, so do not share it.
3. poimen shows the phone's name and a check code. Confirm only if the phone shows the same code; otherwise reject.

The phone shows how long the code is still valid. **Cancel** on the phone ends the pairing there and keeps no machine; reject the request on the machine too. If you confirm it there after all, the machine lists a phone that does not use it: [revoke it](#revoke-a-lost-phone).

**May approve permission requests** (`poimen devices approvals <name> on`) lets the phone allow an agent's permission request, such as running a command. It is off for a new phone.

## Revoke a lost phone

A phone is paired with each machine on its own, so revoke it on **every machine** it was paired with. The relay's help is not needed: the server refuses the phone's key from then on and ends its connection at once.

- On your computer: **Settings > Backend > Phones**, **Revoke** next to the phone.
- On every other machine: `ssh host .local/bin/poimen devices list`, then `ssh host .local/bin/poimen devices revoke <id|name>`. Use the id when several phones share a name. A command over ssh often does not have `~/.local/bin`, where **Install** of the app puts `poimen`, on its `PATH`; with a package install write `poimen` instead.

The relay's access token is not on the phone, so a lost phone gives nobody access to the relay. Change the token only when a machine's copy may have leaked: write a new one into the relay's token file, restart the relay and update the token file on every machine.

## Remove a machine from the phone

**Remove** next to a machine in the phone's list, after a confirmation, makes the phone forget that machine: it ends the connection and drops what it knew of its spaces and agents. Using the machine again needs a new pairing.

Removing does **not** revoke the phone. Nothing is sent to the machine, which still lists the phone; revoke it there, in **Settings > Backend > Phones** or with `poimen devices revoke`. If you pair again without revoking, the phone connects at once, the machine keeps its earlier entry for it (with its approvals setting) and answers the confirmation with "this key is already paired".

A machine that revoked the phone shows **This machine no longer accepts this phone** after a few attempts. The phone keeps trying until you remove the machine; pairing with it again works as before. The machine gives no reason, so a machine that holds too many sessions can show the same for a while.

## What a phone can and cannot do

The server allows a phone a closed list of calls and refuses everything else.

| A phone can | A phone cannot |
| --- | --- |
| See the spaces, their terminals and the agent status with its message | See terminal output, type into a terminal, attach or take control |
| Answer an agent's open question with one of its choices | Start agents, shells or tasks |
| Prompt an agent that is idle (no control or invisible characters other than the joiner inside an emoji, no leading `!` or `/`) | Change settings, grants or confirmations |
| Approve a permission request, only with **May approve permission requests** on | Stop terminals or read files |

The app notifies when an agent turns **blocked** or **done**, but only while it runs or keeps its connection: on Android, a foreground service with an ongoing notification keeps the connection in the background when you allow it in the app's settings; on iOS, the app notifies while it is active or in its background time. A notification names the agent, its terminal, space and machine, never a message or a question. No push service is contacted. With the app closed, use [`notify`](/guide/installation#notifications-on-your-phone) to hear about a blocked or finished agent. A prompt or an answer still makes an agent act within its own permissions, so treat a paired phone like a key to your agents.

## When something goes wrong

The machine's side logs to `server.log` (see [Where are the logs?](/guide/faq#where-are-the-logs)), the relay to its stderr. The server checks its `relay` setting only while a phone is paired or a pairing code is open, so its messages appear only then.

| What you see | What to do |
| --- | --- |
| **Pair a phone** is disabled, "Set the relay URL first." | Enter the relay URL in **Settings > Backend > Phones**. |
| `server.log`: `relay.tokenFile must be the absolute or ~/ path of the access token file; the relay is off` | Add `relay.tokenFile` as an absolute or `~/` path; a relative path is refused too. |
| `server.log`: `no access token, the relay is off` | The token file must exist, not be empty and be readable only by you (`chmod 600`). |
| `server.log`: `relay.url must be a wss:// URL` | Use `wss://`; `ws://` works only to a loopback address. |
| Relay log: `machine refused: access token refused` | The machine's token file differs from the relay's; copy it again. |
| Relay log: `device refused: unknown machine` | The machine is not connected to the relay: check its `relay` setting and `server.log`. |
| Relay log: `TLS handshake failed` | Check the certificate and key, or that the proxy, not the relay, terminates TLS. |
| A phone is lost or stolen | [Revoke it](#revoke-a-lost-phone) on every machine. |
