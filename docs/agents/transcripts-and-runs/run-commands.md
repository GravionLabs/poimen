# Run commands

Read before you touch "Stop after this task", "Stop now", the answer of an attention or the writing of command files.

- The app is a controller of the runs of this computer and of machines: it writes command files next to the run file, never an event file.
- poimen never assumes a command took effect: it shows pending until the run's `command.*` events answer.
- A control appears only for a command type in `accepts` of a running run.
- Controls are keyed by the run, so a confirmation or a typed answer never goes to another run of the same subject.
- For a run on a machine that machine's server writes the file and checks `accepts` itself (`docs/protocol.md` "Run commands").
  A server that answered `unknown_method` is remembered with its version, so an updated server is asked again.
- Profile commands (`<profile>.<name>`) are not offered.
