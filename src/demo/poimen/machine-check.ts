/**
 * The `machine_check` answer of a signed-out machine, with the ids and statuses `check::run`
 * sends (`poimen-server/src/check.rs`): `gh` is on PATH, the login is missing.
 */
export const MACHINE_CHECK = {
  version: "0.31.0",
  protocol: 1,
  checks: [
    { id: "server", status: "ok", detail: "poimen-server 0.31.0 (protocol 1)", fix: null },
    { id: "git", status: "ok", detail: "2.47.1", fix: null },
    { id: "gh", status: "ok", detail: null, fix: null },
    {
      id: "gh_auth",
      status: "missing",
      detail: "You are not logged into any GitHub hosts.",
      fix: "gh auth login",
    },
    { id: "claude", status: "ok", detail: "2.1.0", fix: null },
    {
      id: "copilot",
      status: "warning",
      detail: "copilot is not on PATH",
      fix: "npm install -g @github/copilot",
    },
  ],
};
