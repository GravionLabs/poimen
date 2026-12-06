import { Injectable, inject, signal } from "@angular/core";
import type { Account } from "./accounts";
import { EditorTabs } from "./editor-tabs";
import { HooksOffer } from "./hooks-offer";
import { PaneActions } from "./pane-actions";
import { splitId } from "./qualified-id";
import { SettingsStore } from "./settings";
import { TauriBridge } from "./tauri";

/** The answer of `account_add` (`accounts.rs`): the account directory as a path. */
interface AddedAccount {
  dir: string;
}

/** The directory an account gets by default: `~/.<agent>-<name as a slug>`. */
export function defaultAccountDir(agent: string, name: string): string {
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug ? `~/.${agent}-${slug}` : "";
}

/**
 * "Add account" and "Remove" of the Accounts settings page (#1602, ADR 0031). Adding creates the
 * directory, installs poimen's hooks into it, writes the account and opens a terminal that runs
 * the CLI with the account's directory, so the user logs in there; poimen reads no credential.
 * Removing takes poimen's hooks out of the directory and never deletes it.
 */
@Injectable({ providedIn: "root" })
export class AccountSetup {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SettingsStore);
  private readonly hooks = inject(HooksOffer);
  private readonly panes = inject(PaneActions);
  private readonly tabs = inject(EditorTabs);

  private readonly _busy = signal(false);
  private readonly _error = signal<string | null>(null);
  readonly busy = this._busy.asReadonly();
  /** Why the last add, login or remove failed; cleared by the next one. */
  readonly error = this._error.asReadonly();

  /**
   * Adds the account and opens its login terminal; `false` when the account was not added. A
   * login terminal that does not open leaves the account added and says so in `error`.
   */
  async add(agent: string, name: string, dir: string): Promise<boolean> {
    const account: Account = { agent, name: name.trim(), dir: dir.trim() };
    let path = "";
    const added = await this.run(async () => {
      path = (await this.bridge.invoke<AddedAccount>("account_add", { ...account })).dir;
      this.store.patch({
        accounts: [...this.store.settings().accounts, account],
      });
      void this.hooks.refresh();
    });
    if (!added) return false;
    try {
      await this.login(account, path);
    } catch (err) {
      const reason = err instanceof Error ? err.message : String(err);
      this._error.set(
        `The account ${account.name} is added, but its login did not start: ${reason}`,
      );
    }
    return true;
  }

  /** Removes poimen's hooks from the account directory and the account from the settings. */
  async remove(account: Account): Promise<boolean> {
    return this.run(async () => {
      await this.bridge.invoke("account_remove", {
        agent: account.agent,
        name: account.name,
      });
      this.store.patch({
        accounts: this.store
          .settings()
          .accounts.filter((a) => a.agent !== account.agent || a.name !== account.name),
      });
      void this.hooks.refresh();
    });
  }

  /**
   * Opens a terminal in `dir` (a tab of the space containing it, else a new space) and runs the
   * CLI of the account there. The account stays added when this fails; `error` says why.
   */
  async login(account: Account, dir: string): Promise<void> {
    const pane = await this.panes.openTerminalIn(dir);
    if (!pane || splitId(pane.terminal_id).machine) {
      throw new Error(this.panes.error() ?? "Cannot open a terminal on this computer to log in.");
    }
    this.tabs.open(pane.terminal_id, true);
    await this.bridge.invoke("account_login", {
      terminalId: pane.terminal_id,
      agent: account.agent,
      name: account.name,
    });
  }

  private async run(step: () => Promise<void>): Promise<boolean> {
    if (this._busy()) return false;
    this._busy.set(true);
    this._error.set(null);
    try {
      await step();
      return true;
    } catch (err) {
      this._error.set(err instanceof Error ? err.message : String(err));
      return false;
    } finally {
      this._busy.set(false);
    }
  }
}
