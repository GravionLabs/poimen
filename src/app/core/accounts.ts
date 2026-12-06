/**
 * An account of an agent CLI (`accounts` of the user settings, ADR 0031, #1351): a named
 * configuration directory. The agent starts with it through the variable of its harness
 * (`CLAUDE_CONFIG_DIR`); poimen keeps the name and the directory, never a token.
 */
export interface Account {
  /** The harness id (`claude`). */
  agent: string;
  name: string;
  /** As written in the settings; a leading `~` is the home directory. */
  dir: string;
}

/** The accounts of a settings answer (wire shape of `poimen_core::accounts`); malformed entries are skipped. */
export function parseAccounts(raw: unknown): Account[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((item): Account[] => {
    const r = typeof item === "object" && item !== null ? (item as Record<string, unknown>) : {};
    const [agent, name, dir] = [r["agent"], r["name"], r["dir"]];
    return typeof agent === "string" && typeof name === "string" && typeof dir === "string" && name
      ? [{ agent, name, dir }]
      : [];
  });
}

/** The accounts of the harness `agent`, in the order of the settings. */
export function accountsOf(accounts: readonly Account[], agent: string): Account[] {
  return accounts.filter((a) => a.agent === agent);
}

/** The options of the account select: the default directory first, then the named accounts. */
export function accountOptions(
  accounts: readonly Account[],
  agent: string,
): { label: string; value: string }[] {
  const named = accountsOf(accounts, agent);
  if (named.length === 0) return [];
  return [
    { label: "Default", value: "" },
    ...named.map((a) => ({ label: `${a.name} (${a.dir})`, value: a.name })),
  ];
}

/** The `account` argument of `agent_start` (`AccountChoice` of `backend.rs`). */
export interface AccountChoice {
  agent: string;
  name: string;
}

/** The `account` argument of `agent_start` for the picked name; `null` for the default. */
export function accountChoice(
  agent: string,
  name: string | null | undefined,
): AccountChoice | null {
  return name ? { agent, name } : null;
}
