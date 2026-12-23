import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { BotDialogState } from "../bot-dialog/bot-dialog-state";
import { ItemOpener } from "../item-dialog/item-opener";
import { NewSpaces } from "./new-space";
import { SettingsStore } from "./settings";
import { SpaceActions } from "./space-actions";
import { SpaceCommands } from "./space-commands";

describe("SpaceCommands", () => {
  const spaces = {
    askRename: vi.fn(),
    setPinned: vi.fn(),
    shift: vi.fn(),
    sortNow: vi.fn(),
  };
  const create = { askSpace: vi.fn(), askWorktree: vi.fn() };
  const settings = { setSidebarSort: vi.fn(async () => undefined) };
  const bots = { ask: vi.fn() };
  const items = { ask: vi.fn() };
  let commands: SpaceCommands;

  beforeEach(() => {
    vi.clearAllMocks();
    commands = Injector.create({
      providers: [
        { provide: SpaceActions, useValue: spaces },
        { provide: NewSpaces, useValue: create },
        { provide: SettingsStore, useValue: settings },
        { provide: BotDialogState, useValue: bots },
        { provide: ItemOpener, useValue: items },
        SpaceCommands,
      ],
    }).get(SpaceCommands);
  });

  it("creates for the active space, also without one", () => {
    expect(commands.run("newSpace", "w1")).toBe(true);
    expect(commands.run("newWorktreeSpace", null)).toBe(true);
    expect(create.askSpace).toHaveBeenCalledWith("w1");
    expect(create.askWorktree).toHaveBeenCalledWith(null);
  });

  it("opens the new bot dialog", () => {
    expect(commands.run("newBot", null)).toBe(true);
    expect(bots.ask).toHaveBeenCalled();
  });

  it("asks for the link of an item", () => {
    expect(commands.run("openItemLink", null)).toBe(true);
    expect(items.ask).toHaveBeenCalled();
  });

  it("renames, pins and moves only with an active space", () => {
    for (const id of ["renameSpace", "pinSpace", "moveSpaceUp"]) {
      expect(commands.run(id, null)).toBe(true);
    }
    expect(spaces.askRename).not.toHaveBeenCalled();
    expect(spaces.setPinned).not.toHaveBeenCalled();
    expect(spaces.shift).not.toHaveBeenCalled();
    commands.run("renameSpace", "w1");
    commands.run("unpinSpace", "w1");
    commands.run("moveSpaceDown", "w1");
    expect(spaces.askRename).toHaveBeenCalledWith("w1");
    expect(spaces.setPinned).toHaveBeenCalledWith("w1", false);
    expect(spaces.shift).toHaveBeenCalledWith("w1", 1);
  });

  it("sorts", () => {
    commands.run("sortSpacesRecent", null);
    commands.run("sortSpacesNow", null);
    expect(settings.setSidebarSort).toHaveBeenCalledWith("recent");
    expect(spaces.sortNow).toHaveBeenCalled();
  });

  it("leaves other commands to the caller", () => {
    expect(commands.run("closeSpace", "w1")).toBe(false);
    expect(commands.run("toString", "w1")).toBe(false);
  });
});
