// A step of a view times out now and then on a slow runner (#2805). A second try on a fresh page tells that
// from a broken view, which fails both times.

/** Runs `attempt` again once when it throws; `log` gets the whole error of the first try, call log included. */
export async function withRetry(label, attempt, log = console.error) {
  try {
    return await attempt();
  } catch (err) {
    log(`${label}: failed, trying once more\n${err.message}`);
    return attempt();
  }
}
