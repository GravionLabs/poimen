import { Injectable, inject } from "@angular/core";
import { BotDialogState } from "../bot-dialog/bot-dialog-state";
import { ItemOpener } from "../item-dialog/item-opener";
import { NewSpaces } from "./new-space";
import { SettingsStore } from "./settings";
import { SpaceActions } from "./space-actions";

const SORTS = {
  sortSpacesManual: "manual",
  sortSpacesByName: "name",
  sortSpacesByAttention: "attention",
  sortSpacesRecent: "recent",
} as const;

/** The palette commands about the spaces of the sidebar: create (also of a bot or from an item link), rename, pin, move and sort. */
@Injectable({ providedIn: "root" })
export class SpaceCommands {
  private readonly spaces = inject(SpaceActions);
  private readonly create = inject(NewSpaces);
  private readonly settings = inject(SettingsStore);
  private readonly bots = inject(BotDialogState);
  private readonly items = inject(ItemOpener);

  /** Runs `id` for the active space (`null`: none); `false` when `id` is not one of these. */
  run(id: string, active: string | null): boolean {
    if (id === "newSpace") this.create.askSpace(active);
    else if (id === "newWorktreeSpace") this.create.askWorktree(active);
    else if (id === "newBot") this.bots.ask();
    else if (id === "openItemLink") this.items.ask();
    else if (id === "renameSpace") {
      if (active) this.spaces.askRename(active);
    } else if (id === "pinSpace" || id === "unpinSpace") {
      if (active) this.spaces.setPinned(active, id === "pinSpace");
    } else if (id === "moveSpaceUp" || id === "moveSpaceDown") {
      if (active) this.spaces.shift(active, id === "moveSpaceUp" ? -1 : 1);
    } else if (Object.hasOwn(SORTS, id))
      void this.settings.setSidebarSort(SORTS[id as keyof typeof SORTS]);
    else if (id === "sortSpacesNow") this.spaces.sortNow();
    else return false;
    return true;
  }
}
