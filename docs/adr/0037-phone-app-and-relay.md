# ADR 0037: A phone app and a self-hosted relay

- Status: Accepted (owner decision 2026-12-15)
- Date: 2026-12-07
- Issues: #1846, Feature #965
- Builds on: [ADR 0008](0008-remote-machines-over-ssh.md), [ADR 0012](0012-mcp-server-for-agent-sessions.md)
- Amends: [ADR 0008](0008-remote-machines-over-ssh.md), for a paired phone only

## Context

Feature #965 asks for a phone app that shows spaces and agents, notifies and lets the user answer, from any network.
ADR 0008 allows no open port and stores no secret, and a relay conflicts with the second.
Feature #959 reaches a phone without a cloud service: a webhook or command on `blocked` and `done`, and the `poimen` console over ssh.

This record states what a relay has to satisfy and what only the owner can decide.
It was written as Proposed; the owner accepted it on 2026-12-15 with the answers under `## Decision`.

## Decision

The owner's answers of 2026-12-15 (Feature #965, `## Decisions`):

- **Feature #965 is reopened**, and its PBIs are created under it.
- **App stack:** the phone app is built with Tauri 2 mobile, Angular and helix-ui, and shares the Rust crate `poimen-link`.
- **Secure channel:** the end-to-end channel is the Noise protocol through the `snow` crate: `XXpsk` for pairing, `IK` for sessions.
- **Push:** no native push in the first version. The phone shows local notifications while the app holds its connection; the existing notify hook (#959) stays the way to reach a phone otherwise.
- **Permission approval:** a phone may answer agent questions. Approving a permission request of an agent is a per-device setting, off by default.
- **Who hosts a relay:** self-host only; the project runs no reference relay.
- **Distribution:** the app is published in both public stores, Apple App Store and Google Play.
- **Relay admission:** a machine is admitted to a relay by proof of its key plus an access token set on the relay.

## Recommendation (before the decision)

The record proposed this before the owner decided; the decision above replaces it.

**Stay with #959 until it has been used.**
It was completed on 2026-12-07, so nobody knows yet what it lacks.
Take #965 up again with the gaps that use shows; then the conditions below apply.

## Options

| | #959 only | Web app over the user's VPN | Self-hosted relay | Hosted relay |
|---|---|---|---|---|
| From any network | With the user's VPN | With the user's VPN | Yes | Yes |
| Listener on the machine | The user's ssh server | A new one of poimen | None | None |
| New stored secret of poimen | None | Login of the web app | Device and server keys | Device and server keys |
| Who runs and pays | Nobody new | Nobody new | The user: relay; somebody: push gateway | The project |
| Notifications | The user's own service | Web push, or as #959 | Native push | Native push |
| Store accounts | None | None | Apple and Google | Apple and Google |
| Work | Done | Web client and its server | App, encryption, relay, push | The same, plus operation |

The web app breaks "no open port", and #965 excludes a browser client over an open TCP port.
A hosted relay does not meet the owner's condition unless the same relay can also be self-hosted, and it makes the project run a service.

## Conditions for a relay

### The owner's condition

**The relay is self-hostable and sees only ciphertext:** encryption is end to end between the phone and `poimen-server`.

- **No open port.** The machine and the phone both connect outward to the relay, which joins the two connections.
- The relay is not trusted with content. It holds no key that decrypts. It still sees addresses, times, sizes and which device talks to which machine, and it can drop or delay traffic.
- Each end authenticates the other, and a recorded message cannot be replayed. A later key leak does not open recorded traffic. This takes an established, reviewed protocol, not a construction of our own.
- `poimen-server` connects to a relay only after the user configured one. Each machine connects for itself.
- A push message carries no content, only that something waits; the phone fetches the rest through the relay.

### What of ADR 0008 it would amend

Kept: "No port is opened on the remote."
Kept: credentials of `gh` and of the agents stay on the machine and are never sent to the phone or the relay.
Amended, for a paired phone only:

- "The app never stores a key or a password."
- "Authentication is key-based and comes from `~/.ssh/config` (host, user, identity file, jump host)."
- "No port is opened on any remote, and no secret of the app is stored or sent to a remote. Access follows the SSH setup the user already maintains." The first clause stays; the rest changes.
- "A remote needs `poimen-server stdio` and nothing else from poimen."

The app and its ssh connections to machines work as before.

### Pairing, keys and revoking

1. On the machine the user starts pairing; the app or the console shows a **QR code** with the relay address, the server's public key and a one-time secret that expires within minutes.
2. The phone creates **a key pair of its own for each device** and sends the public key, encrypted to the server.
3. The user confirms on the machine, where the device name and a check code are shown that the phone shows too.

Keys are stored in two places:

- Phone: the private key in the platform's key store (iOS Keychain, Android Keystore), never in a backup.
- Machine: the server's private key and the list of paired device keys, in a file of `poimen-server` that only its user can read.

This **breaks ADR 0008's "no secret of the app is stored"**: poimen would create and keep long-term private keys.
Whoever reads the server's key can pose as the machine, and whoever can write the list can add a device.

**Revoking:** the user removes the device on the machine.
The server ends its session at once, refuses its key and forgets its push token; the relay's help is not needed.
A lost phone is revoked on every machine it was paired with.
A phone cannot pair or revoke devices.
**Removing a machine on the phone** is not revoking: the phone deletes its own entry of the machine and ends the connection, sends nothing, and keeps its device key, which is the one of all its pairings.
The machine still lists the phone until the user revokes it there.
A phone learns of a revoke only from the machine closing its new sessions without an answer, and shows that after three such attempts in a row.

### What a phone may call

`poimen-server` enforces a closed list for a device connection; everything not listed is refused.

| Allowed | Not allowed |
|---|---|
| List spaces and terminals | Terminal input, attach or control |
| Agent status and its message | Starting agents or shells |
| Notifications | Settings |
| Answer a question of an agent | Anything else, such as confirmations and grants (ADR 0012), stopping terminals or files; approving a permission request only where the device's setting allows it (off by default) |
| Prompt an agent | |

- **Answering** needs a new request: the server sends the question with its choices and accepts one of them for that question, and types it itself. A `blocked` agent takes no prompt today. Where a harness reports no choices, the phone only shows that the agent waits.
- **Prompting** follows `prompt_agent` of ADR 0012 (refused while the agent works or is blocked). Control characters are refused, and so is a text that the harness reads as a command (such as a leading `!` or `/`), because that would be terminal input or settings by another name.
- This does not make a phone harmless: a prompt makes an agent act within its permissions, and an answer can approve a command.

## What only the owner can do or decide

Still open after the decision:

- **Store accounts:** Apple Developer and Google Play, their fees and reviews.
- **Device tests** on real iOS and Android phones: pairing, mobile data, network changes, half-open connections, notifications while the app runs in the background.
- **Native push, if a later version adds it:** APNs and FCM keys belong to the publisher of the app, so a self-hoster of the relay cannot send native push alone: either the project runs a push gateway, which sees push tokens and times, or the user builds the app with keys of their own.

## Consequences

- ADR 0008 is amended by this record for a paired phone, as stated above; for the app and its ssh connections it holds unchanged.
- The protocol, the app, the relay and its operation each get their own PBIs under Feature #965.
- A relay holds one more secret: its access token, set by whoever hosts it and kept by each machine admitted to it.

## Alternatives

The four options are compared above.
A port of `poimen-server` open to the internet was not compared: ADR 0008 rejected a listener with tokens.
