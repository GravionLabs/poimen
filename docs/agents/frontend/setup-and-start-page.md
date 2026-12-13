# First-run setup and start page

Read before you touch the first-run setup or the empty start page.

## Decisions

- [ADR 0022](../../adr/0022-first-run-setup-without-network-calls.md): first-run setup: skippable local steps, no network call of its own; it says what each step may write.

## Notes

- Whether setup is due is decided from the UI state as loaded.
  A UI state that a test or a screenshot run starts from needs `defaultsSeeded: true`, or setup covers the app.
- The hooks dialog stays hidden while setup is open, and for the rest of a run in which setup opened by itself.
  The integrations step reuses the same offer.
- The check for a seeded layout also accepts the reordered layouts that the agent step writes.
- Native menu item ids are the palette command ids.
- The start page waits for the first snapshot, so it does not flash while loading.
