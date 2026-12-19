import { ChangeDetectionStrategy, Component, computed, inject, Input, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect, HxTag } from "@gravionlabs/helix-ui";
import { AccountSetup, defaultAccountDir } from "../core/account-setup";
import { draftSlot } from "../core/editor-drafts";
import type { Account } from "../core/accounts";
import { agentName, HooksOffer, stateTag } from "../core/hooks-offer";
import { SettingsStore } from "../core/settings";
import type { HarnessInfo } from "../core/settings";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/** The longest account name (`MAX_NAME` of `poimen_core::accounts`). */
const MAX_NAME = 64;

interface Draft {
  agent: string;
  name: string;
  dir: string;
  /** The directory was typed: a new name no longer changes it. */
  dirTyped: boolean;
}

/**
 * Settings page "Accounts" (#1602, ADR 0031): the accounts per agent with the hook state of their
 * directories. "Add account" asks for a name and a directory, then `AccountSetup` creates it,
 * installs poimen's hooks and opens the login terminal; "Remove" takes the hooks out and leaves
 * the directory and its login.
 */
@Component({
  selector: "app-accounts-editor",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage, HxSelect, HxTag],
  templateUrl: "./accounts-editor.html",
  styleUrls: ["./editor-base.css", "./accounts-editor.css"],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AccountsEditor {
  private readonly store = inject(SettingsStore);
  private readonly hooks = inject(HooksOffer);
  protected readonly setup = inject(AccountSetup);
  protected readonly agentName = agentName;
  protected readonly stateTag = stateTag;

  private readonly _harnesses = signal<readonly HarnessInfo[]>([]);
  /** The harnesses of the Agents page's read; those with `accountEnv` take an account. */
  @Input() set harnesses(value: readonly HarnessInfo[]) {
    this._harnesses.set(value);
  }
  protected readonly agents = computed(() => this._harnesses().filter((h) => !!h.accountEnv));
  protected readonly agentOptions = computed(() =>
    this.agents().map((h) => ({ label: agentName(h.id), value: h.id })),
  );
  protected readonly accounts = computed(() => this.store.settings().accounts);
  protected readonly warnings = computed(() =>
    this.store.settings().warnings.filter((w) => w.startsWith("accounts")),
  );
  protected readonly draft = draftSlot<Draft>("accounts-editor", {
    unchanged: (d) => d.name === "" && !d.dirTyped,
  });
  protected readonly removing = signal<Account | null>(null);

  /** The hook state of an account's directory, from the last `hooks_status`. */
  protected hookState(account: Account): string | null {
    return (
      this.hooks.accounts().find((s) => s.agent === account.agent && s.account === account.name)
        ?.state ?? null
    );
  }

  protected envOf(agent: string): string {
    return this.agents().find((h) => h.id === agent)?.accountEnv ?? "";
  }

  /** Why the draft cannot be added, per field. */
  protected readonly errors = computed(() => {
    const d = this.draft();
    if (!d) return null;
    const name = d.name.trim();
    const dir = d.dir.trim();
    const taken = this.accounts().some((a) => a.agent === d.agent && a.name === name);
    return {
      name: !name
        ? "An account needs a name"
        : name.length > MAX_NAME
          ? `At most ${MAX_NAME} characters`
          : taken
            ? "Another account has this name"
            : null,
      dir: !dir
        ? "An account needs a directory"
        : dir === "~" || dir.startsWith("~/") || dir.startsWith("~\\") || isAbsolute(dir)
          ? null
          : "An absolute path or one that starts with ~",
    };
  });
  protected readonly valid = computed(() => {
    const e = this.errors();
    return !!e && e.name === null && e.dir === null && !!this.draft()?.agent;
  });

  protected openAdd(): void {
    const agent = this.agents()[0]?.id ?? "";
    this.draft.set({ agent, name: "", dir: "", dirTyped: false });
  }

  protected setAgent(agent: string | null): void {
    const d = this.draft();
    if (d && agent) this.draft.set(this.follow({ ...d, agent }));
  }

  protected setName(event: Event): void {
    const d = this.draft();
    if (d) this.draft.set(this.follow({ ...d, name: (event.target as HTMLInputElement).value }));
  }

  protected setDir(event: Event): void {
    const d = this.draft();
    if (d)
      this.draft.set({
        ...d,
        dir: (event.target as HTMLInputElement).value,
        dirTyped: true,
      });
  }

  protected async confirmAdd(): Promise<void> {
    const d = this.draft();
    if (!d || !this.valid() || this.setup.busy()) return;
    if (await this.setup.add(d.agent, d.name, d.dir)) this.draft.set(null);
  }

  protected async confirmRemove(): Promise<void> {
    const account = this.removing();
    if (!account || this.setup.busy()) return;
    if (await this.setup.remove(account)) this.removing.set(null);
  }

  /** The default directory follows the name until one is typed. */
  private follow(d: Draft): Draft {
    return d.dirTyped ? d : { ...d, dir: defaultAccountDir(d.agent, d.name) };
  }
}

function isAbsolute(dir: string): boolean {
  return dir.startsWith("/") || /^[A-Za-z]:[\\/]/.test(dir) || dir.startsWith("\\\\");
}
