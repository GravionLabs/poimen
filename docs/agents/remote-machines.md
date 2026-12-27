# Remote machines

Machines over SSH: `poimen-server stdio` on the machine, used by the app for spaces, files, runs and agent scripts.
Notes follow the rules in `docs/agents-md-refs/notes.md`.
Read the topic file before you touch its topic; the topic files name the ADRs of their topic.

- `remote-machines/targets-and-install.md`: before you touch which systems are a target, or install and update of the server from the app.
- `remote-machines/connections.md`: before you touch machine settings, the ssh connection, reconnect, connection sharing, failure hints or the relay client.
- `remote-machines/remote-spaces.md`: before you touch actions on remote spaces, their ids, events, runs, or pasted and dropped files.
- `remote-machines/scripts-and-schedules.md`: before you touch agent scripts or scheduled runs of a remote space.
- `remote-machines/phone-app.md`: before you touch `mobile/`, the phone app, its pairing or its sessions through the relay.

## Decisions

- [ADR 0008](../adr/0008-remote-machines-over-ssh.md): remote machines over `poimen-server stdio` through SSH, no open port, no stored secret.
- [ADR 0035](../adr/0035-windows-as-a-remote-machine.md): Windows is not a remote machine.
- [ADR 0037](../adr/0037-phone-app-and-relay.md): phone app (Tauri 2 mobile, Angular) over a self-hosted relay only, end to end with Noise (`snow`); no native push in v1; permission approval per device, off by default; relay admission by key proof plus access token.
