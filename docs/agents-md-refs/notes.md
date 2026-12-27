# Notes in docs/agents/

Read before you change a file in `docs/agents/`, or when your change makes a note there wrong.

- An area file is an index: one line per topic with its reading condition; the topics live in `docs/agents/<area>/<topic>.md`.
- **A note goes to the topic file of its area only for what the code, a test or an ADR does not show**: a reason, a pitfall, a measurement, a decision without an ADR.
- No change log, no "added X", no issue or PR numbers (they belong in the PR).
- A note that restates a type, a file name, a call path or a rule that a check enforces is not written.
- When a change makes a note wrong, fix or delete it.
