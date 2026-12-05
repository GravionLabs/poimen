import { Injectable, computed, inject, signal } from "@angular/core";
import { DEFAULT_BOARD_LANES } from "./board-lanes";
import { Machines } from "./machines";
import { RemoteSpaces } from "./remote-spaces";
import { SettingsStore } from "./settings";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import {
  laneOf,
  spaceCards,
  type BoardOverride,
  type BoardPlacement,
  type SpaceCard,
} from "./space-board";

/** What the backend answers for a server that does not know `space.set_status` (an older server). */
const UNKNOWN_METHOD = "unknown_method";

/**
 * The one write path of the space board (#1603, ADR 0028): a drag, the card menu, the keyboard and
 * the command palette all call {@link move}, which sends `space.set_status` and nothing else. The
 * card shows in its new lane at once; a failed write puts it back and keeps the error. The backend
 * owns the status: the snapshot is authoritative and replaces the optimistic placement.
 */
@Injectable({ providedIn: "root" })
export class SpaceBoardMove {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly machines = inject(Machines, { optional: true });
  private readonly remote = inject(RemoteSpaces, { optional: true });
  private readonly settings = inject(SettingsStore, { optional: true });
  private readonly actions = inject(SpaceActions, { optional: true });

  private readonly _overrides = signal<ReadonlyMap<string, BoardOverride>>(new Map());
  private readonly _readOnly = signal<ReadonlySet<string>>(new Set());
  private readonly _error = signal<string | null>(null);

  /** The message of the last failed write; cleared by the next move. */
  readonly error = this._error.asReadonly();
  readonly lanes = computed(() => this.settings?.settings().boardLanes ?? DEFAULT_BOARD_LANES);
  readonly cards = computed(() => spaceCards(this.store.allSpaces()));
  readonly placement = computed<BoardPlacement>(() => ({
    lanes: this.lanes(),
    readOnly: this._readOnly(),
    overrides: this._overrides(),
    machines: (this.machines?.machines() ?? []).map((m) => m.name),
  }));

  /** Why the card cannot be moved: an old server, or a machine that is not connected. */
  blockedReason(card: SpaceCard): string | null {
    if (!card.machine) return null;
    if (this._readOnly().has(card.machine)) {
      const version = this.store.appVersion();
      return `The poimen-server on ${card.machine} is too old for the board: update it${
        version ? ` to ${version} or newer` : ""
      }`;
    }
    return this.machines?.blockedReason(card.spaceId) ?? null;
  }

  /** The lane the card shows in now. */
  laneOf(card: SpaceCard): string {
    return laneOf(card, this.placement());
  }

  /** Moves the space of `spaceId` (the palette); `false` without such a space. */
  async moveSpace(spaceId: string, lane: string): Promise<boolean> {
    const card = this.cards().find((c) => c.spaceId === spaceId);
    return card ? this.move(card, lane) : false;
  }

  /**
   * Puts `card` into `lane`, before `before` (a card of the same server; the end of the lane
   * without). Resolves to whether the server took it.
   */
  async move(card: SpaceCard, lane: string, before?: SpaceCard | null): Promise<boolean> {
    this._error.set(null);
    const blocked = this.blockedReason(card);
    if (blocked) {
      this.fail(blocked);
      return false;
    }
    if (!this.lanes().some((l) => l.id === lane)) {
      this.fail(`There is no lane ${lane}.`);
      return false;
    }
    const sameServer = before && before.machine === card.machine && before.key !== card.key;
    const override: BoardOverride = {
      status: lane,
      ...(sameServer ? { before: before.key } : {}),
    };
    this._overrides.update((m) => new Map(m).set(card.key, override));
    try {
      await this.bridge.invoke("space_set_status", {
        spaceId: card.spaceId,
        status: lane,
        ...(sameServer ? { before: before.spaceId } : {}),
      });
    } catch (err) {
      this.drop(card.key);
      this.failed(card, String(err));
      return false;
    }
    try {
      await (card.machine ? this.remote?.refresh(card.machine) : this.store.refresh());
    } finally {
      this.drop(card.key);
    }
    return true;
  }

  private drop(key: string): void {
    this._overrides.update((m) => {
      const next = new Map(m);
      next.delete(key);
      return next;
    });
  }

  private failed(card: SpaceCard, message: string): void {
    if (card.machine && message.includes(UNKNOWN_METHOD)) {
      this._readOnly.update((s) => new Set(s).add(card.machine!));
      this.fail(this.blockedReason(card)!);
      return;
    }
    this.fail(`Could not move ${card.name}: ${message}`);
  }

  /** Keeps the message and shows it as a toast (a failed write, the style guide's feedback rule). */
  private fail(message: string): void {
    this._error.set(message);
    this.actions?.fail(message);
  }
}
