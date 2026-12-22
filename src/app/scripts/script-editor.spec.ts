// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorView } from "@codemirror/view";
import { choose, optionLabels, shown } from "../../testing/select";
import { EditorTabs, SCRIPTS_TAB } from "../core/editor-tabs";
import { Machines } from "../core/machines";
import type { FieldError, ScriptList, ScriptRow } from "../core/scripts";
import type { Space, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { UnsavedChanges } from "../core/unsaved-changes";
import { expectFocusInside, press } from "../ui/dialog-shell/dialog-contract";
import { ScriptEditor } from "./script-editor";
import { ScriptsView } from "./scripts-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const A = "---\nname: a\ndescription: Does a\ntools: [Read]\n---\n\nPrompt.\n";
const DIR = "/work/app/.agents/scripts";
const path = (file: string) => `${DIR}/${file}`;

/** The project directory as the commands see it: file name to text. */
const files = new Map<string, string>();
/** What the next saves refuse. */
let refused: FieldError[] = [];

const row = (file: string): ScriptRow => ({
  path: path(file),
  fileName: file,
  name: file.replace(/\.md$/, ""),
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "trusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
});

function backend(): void {
  const file = (args?: Record<string, unknown>) => String(args!["file"]);
  tauri.answer("scripts_list", (): ScriptList => {
    return {
      projectDir: DIR,
      projectDirExists: true,
      userDir: "/home/u/scripts",
      project: [...files.keys()].sort().map(row),
      user: [],
      errors: [],
    };
  });
  tauri.answer("scripts_read", (a) => ({
    path: path(file(a)),
    text: files.get(file(a)) ?? null,
  }));
  tauri.answer("scripts_save", (a) => {
    const disk = files.get(file(a)) ?? null;
    if (disk !== a!["base"] && disk !== a!["text"]) return { status: "changed", disk };
    if (refused.length > 0) return { status: "invalid", errors: refused };
    files.set(file(a), String(a!["text"]));
    return { status: "saved" };
  });
  const add = (name: string, text: string) => {
    files.set(name, text);
    return { status: "created", file: name, path: path(name) };
  };
  tauri.answer("scripts_create", (a) => {
    const name = `${String(a!["name"]).replace(/\.md$/, "")}.md`;
    if (files.has(name))
      return {
        status: "refused",
        reason: `A file named ${name} exists already`,
      };
    return add(name, "---\nname: new\n---\n\nTemplate.\n");
  });
  tauri.answer("scripts_duplicate", (a) =>
    add(file(a).replace(".md", "-copy.md"), files.get(file(a))!),
  );
  tauri.answer("scripts_delete", (a) => void files.delete(file(a)));
}

const space: Space = {
  space_id: "app",
  label: "app",
  number: 1,
  agent_status: "unknown",
  cwd: "/work/app",
};

async function render(spaces: Space[] = [space]) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: { getItem: () => null, setItem: () => {} },
      },
      {
        provide: SpacesStore,
        useValue: {
          all: () => ({ spaces }),
          panes: signal(new Map<string, Terminal>()),
        },
      },
    ],
  });
  for (const [component, name] of [
    [ScriptsView, "scripts-view"],
    [ScriptEditor, "script-editor"],
  ] as const) {
    TestBed.overrideComponent(component, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync(`src/app/scripts/${name}.html`, "utf8"),
      },
    });
  }
  const editor = TestBed.inject(EditorTabs);
  editor.openSpace(spaces[0].space_id);
  TestBed.tick();
  editor.openScripts();
  const create = () => {
    const fixture = TestBed.createComponent(ScriptsView);
    document.body.append(fixture.nativeElement as Node);
    return fixture;
  };
  let fixture = create();
  const el = () => fixture.nativeElement as HTMLElement;
  const show = async () => {
    // The answers of the mocked commands are microtasks, a few per chained call.
    for (let i = 0; i < 4; i++) {
      fixture.detectChanges();
      await fixture.whenStable();
      await microtasks();
    }
    fixture.detectChanges();
  };
  const $ = <T extends Element = HTMLElement>(selector: string) => el().querySelector<T>(selector)!;
  const click = async (selector: string) => {
    $(selector).click();
    await show();
  };
  const type = async (selector: string, value: string, event = "input") => {
    const field = $<HTMLInputElement>(selector);
    field.value = value;
    field.dispatchEvent(new Event(event, { bubbles: true }));
    await show();
  };
  const open = async (name: string) => {
    const title = [...el().querySelectorAll<HTMLElement>("[data-testid=title]")].find(
      (t) => t.textContent!.trim() === name,
    )!;
    title.click();
    await show();
  };
  /** The tab is left and shown again. */
  const reopen = async () => {
    fixture.destroy();
    el().remove();
    fixture = create();
    await show();
  };
  const changed = async () => {
    tauri.emit("scripts", { dir: "/work/app" });
    await show();
  };
  await show();
  const raw = () => rawView().state.doc.toString();
  const rawView = () => EditorView.findFromDOM($("[data-testid=raw]"))!;
  /** Types into the editor of Advanced mode as the user does. */
  const typeRaw = async (value: string) => {
    const v = rawView();
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: value },
      userEvent: "input.type",
    });
    await show();
  };
  const value = (name: string) => $<HTMLInputElement>(`[name=${name}]`).value;
  return {
    el,
    $,
    click,
    type,
    typeRaw,
    open,
    reopen,
    changed,
    show,
    raw,
    value,
  };
}

const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? "";
async function microtasks(): Promise<void> {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

beforeEach(() => {
  document.body.replaceChildren();
  tauri.reset();
  files.clear();
  files.set("a.md", A);
  refused = [];
  backend();
});

describe("the script editor", () => {
  it("opens a script as a form with the prompt", async () => {
    const view = await render();
    await view.open("a");
    expect(view.value("name")).toBe("a");
    expect(view.value("description")).toBe("Does a");
    expect(view.value("tools")).toBe("Read");
    expect(view.value("prompt")).toBe("Prompt.");
    for (const name of ["harness", "model", "timeout", "path"]) expect(view.value(name)).toBe("");
    expect(view.$("[data-testid=unsaved]")).toBeNull();
    expect(tauri.calls("scripts_read")[0]).toEqual({
      dir: "/work/app",
      place: "project",
      file: "a.md",
    });
  });

  it("gives the prompt its rows of height, not the height of a one-line input", async () => {
    const view = await render();
    await view.open("a");
    expect(view.$<HTMLTextAreaElement>("[name=prompt]").rows).toBe(12);
    // jsdom has no layout: the global height rule of the one-line inputs is read from the stylesheet.
    const css = readFileSync("src/styles.css", "utf8");
    expect(css).toMatch(
      /:where\(\.hx-input\.hx-input-sm:not\(\.hx-input-group\):not\(textarea\)\) \{\s*height: var\(--control-height\)/,
    );
    expect(css).not.toMatch(/:not\(\.hx-input-group\)\) \{\s*height: var\(--control-height\)/);
    // The prompt field takes the height the form has left (no layout in jsdom: the rule is read).
    const editorCss = readFileSync("src/app/scripts/script-editor.css", "utf8");
    expect(editorCss).toMatch(/\.prompt \{[^}]*flex: 1/);
    expect(view.$("[data-testid=field-prompt]").classList).toContain("prompt");
  });

  it("keeps the form and the raw file in step, both ways", async () => {
    const view = await render();
    await view.open("a");
    await view.type("[name=model]", "sonnet");
    await view.type("[name=tools]", "Read\nGrep");
    await view.type("[name=prompt]", "Do it.");
    await view.click("[data-testid=add-input]");
    await view.type("[name=input-name]", "topic", "change");
    await view.type("[name=input-default]", "all");
    await view.click("[data-testid=add-trigger]");
    await choose(view.$("hx-select[name=target]"), "append", view.show);
    await view.type("[name=path]", "out.md");
    await view.click("[data-testid=advanced]");
    expect(view.raw()).toBe(
      "---\nname: a\ndescription: Does a\ntools: [Read, Grep]\nmodel: sonnet\ninputs:\n  topic:\n    default: all\ntriggers:\n  - schedule: 0 9 * * 1\n    timezone: UTC\noutput:\n  target: append\n  path: out.md\n---\n\nDo it.\n",
    );
    await view.typeRaw("---\nname: b\ntimeout: 90s\n---\n\nRaw.\n");
    await view.click("[data-testid=advanced]");
    expect(view.value("name")).toBe("b");
    expect(view.value("timeout")).toBe("90s");
    expect(view.value("prompt")).toBe("Raw.");
    expect(view.value("tools")).toBe("");
    expect(view.el().querySelectorAll("[data-testid=input]")).toHaveLength(0);
    expect(shown(view.$("hx-select[name=target]"))).toBe("Default (show)");
  });

  it("says that a file without readable frontmatter is edited under Advanced", async () => {
    files.set("a.md", "no frontmatter\n");
    const view = await render();
    await view.open("a");
    expect(text(view.$("[data-testid=no-form]"))).toContain("Advanced");
    await view.click("[data-testid=advanced]");
    expect(view.raw()).toBe("no frontmatter\n");
  });

  it("saves the text over what it read and keeps CRLF line endings", async () => {
    files.set("a.md", A.replace(/\n/g, "\r\n"));
    const view = await render();
    await view.open("a");
    await view.type("[name=description]", "New");
    expect(view.$("[data-testid=unsaved]")).not.toBeNull();
    await view.click("[data-testid=save]");
    expect(tauri.calls("scripts_save")).toEqual([
      {
        dir: "/work/app",
        place: "project",
        file: "a.md",
        base: A.replace(/\n/g, "\r\n"),
        text: A.replace("Does a", "New").replace(/\n/g, "\r\n"),
      },
    ]);
    expect(view.$("[data-testid=unsaved]")).toBeNull();
    expect(view.$("[data-testid=conflict]")).toBeNull();
  });

  it("shows each error of a refused save at its field and the others above the form", async () => {
    refused = [
      { key: "timeout", reason: "too long" },
      { key: "tools[0]", reason: "empty" },
      { key: "output.path", reason: "required" },
      { key: "inputs.topic.required", reason: "not a bool" },
      { key: "body", reason: "empty: the body is the prompt" },
      { key: "frontmatter", reason: "odd" },
    ];
    files.set("a.md", "---\ninputs: { topic: {} }\n---\n\nP.\n");
    const view = await render();
    await view.open("a");
    await view.type("[name=timeout]", "3h");
    await view.click("[data-testid=save]");
    const at = (id: string) => text(view.$(`[data-testid=${id}]`));
    expect(at("field-timeout")).toContain("timeout: too long");
    expect(at("field-tools")).toContain("tools[0]: empty");
    expect(at("field-path")).toContain("output.path: required");
    expect(at("input-error")).toBe("inputs.topic.required: not a bool");
    expect(at("field-prompt")).toContain("body: empty: the body is the prompt");
    expect(at("field-name")).not.toContain(":");
    expect([...view.el().querySelectorAll("[data-testid=form-error]")].map(text)).toEqual([
      "frontmatter: odd",
    ]);
    expect(view.$("[data-testid=unsaved]")).not.toBeNull();
    expect(files.get("a.md")).not.toContain("3h");
  });

  it("keeps unsaved changes when the list is read again and the tab is shown again", async () => {
    const view = await render();
    await view.open("a");
    await view.type("[name=description]", "Mine");
    await view.changed();
    expect(view.value("description")).toBe("Mine");
    await view.click("[data-testid=back]");
    expect(view.$("[data-testid=script] [data-testid=unsaved]")).not.toBeNull();
    await view.reopen();
    await view.open("a");
    expect(view.value("description")).toBe("Mine");
    expect(view.$("[data-testid=conflict]")).toBeNull();
  });

  it("shows a change on disk and overwrites nothing without a choice; Reload takes it", async () => {
    const view = await render();
    await view.open("a");
    await view.type("[name=description]", "Mine");
    files.set("a.md", A.replace("Does a", "Theirs"));
    await view.changed();
    expect(text(view.$("[data-testid=conflict]"))).toContain("Changed on disk");
    expect(view.value("description")).toBe("Mine");
    expect(view.$<HTMLButtonElement>("[data-testid=save]").disabled).toBe(true);
    await view.click("[data-testid=reload]");
    expect(view.value("description")).toBe("Theirs");
    expect(view.$("[data-testid=conflict]")).toBeNull();
    expect(view.$("[data-testid=unsaved]")).toBeNull();
    expect(tauri.calls("scripts_save")).toEqual([]);
  });

  it("keeps the user's text with Keep mine and writes it only on the next save", async () => {
    const view = await render();
    await view.open("a");
    await view.type("[name=description]", "Mine");
    const theirs = A.replace("Does a", "Theirs");
    files.set("a.md", theirs);
    // Seen by the save itself, without an event of the watch.
    await view.click("[data-testid=save]");
    expect(view.$("[data-testid=conflict]")).not.toBeNull();
    expect(files.get("a.md")).toBe(theirs);
    await view.click("[data-testid=keep-mine]");
    expect(files.get("a.md")).toBe(theirs);
    await view.click("[data-testid=save]");
    expect(files.get("a.md")).toContain("description: Mine");
  });

  it("closes a removed file on Reload and creates it again after Keep mine", async () => {
    const view = await render();
    await view.open("a");
    files.delete("a.md");
    await view.changed();
    expect(text(view.$("[data-testid=conflict]"))).toContain("the file was removed");
    await view.click("[data-testid=keep-mine]");
    await view.click("[data-testid=save]");
    expect(files.get("a.md")).toBe(A);
    files.delete("a.md");
    await view.changed();
    await view.click("[data-testid=reload]");
    expect(view.$("app-script-editor")).toBeNull();
  });

  it("duplicates a script and opens the copy", async () => {
    const view = await render();
    await view.open("a");
    await view.click("[data-testid=duplicate]");
    expect(tauri.calls("scripts_duplicate")).toEqual([
      { dir: "/work/app", place: "project", file: "a.md" },
    ]);
    expect(text(view.$("[data-testid=file]"))).toBe("a-copy.md");
  });

  it("asks before it deletes, with Cancel as the default", async () => {
    const view = await render();
    await view.open("a");
    const opener = view.$<HTMLButtonElement>("[data-testid=delete]");
    opener.focus();
    await view.click("[data-testid=delete]");
    expectFocusInside(view.el());
    expect(text(document.activeElement)).toBe("Cancel");
    press("Enter");
    await view.show();
    expect(tauri.calls("scripts_delete")).toEqual([]);
    press("Escape");
    await view.show();
    expect(view.$("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(files.has("a.md")).toBe(true);

    await view.click("[data-testid=delete]");
    await view.click("dialog .confirm");
    expect(tauri.calls("scripts_delete")).toEqual([
      { dir: "/work/app", place: "project", file: "a.md" },
    ]);
    expect(view.$("app-script-editor")).toBeNull();
    expect(view.el().querySelectorAll("[data-testid=script]")).toHaveLength(0);
  });
});

describe("unsaved scripts", () => {
  /** A script edited but not saved, with the app's question wired up. */
  async function edited() {
    const view = await render();
    const unsaved = TestBed.inject(UnsavedChanges);
    const tabs = TestBed.inject(EditorTabs);
    await view.open("a");
    await view.type("[name=description]", "Mine");
    return { view, unsaved, tabs };
  }

  it("asks on quit and saves before the app quits", async () => {
    const { view, unsaved } = await edited();
    expect(tauri.calls("set_unsaved").at(-1)).toEqual({ unsaved: true });
    tauri.emit("close-requested", undefined);
    await view.show();
    expect(unsaved.question()?.paths).toEqual([path("a.md")]);
    expect(tauri.calls("app_quit")).toEqual([]);
    unsaved.question()!.answer("save");
    await view.show();
    expect(files.get("a.md")).toContain("description: Mine");
    expect(tauri.calls("app_quit")).toHaveLength(1);
  });

  it("keeps the app open and shows the script when the save finds a change on disk", async () => {
    const { view, unsaved, tabs } = await edited();
    const theirs = A.replace("Does a", "Theirs");
    files.set("a.md", theirs);
    await view.click("[data-testid=back]");
    tabs.openSettings();
    tauri.emit("close-requested", undefined);
    await view.show();
    unsaved.question()!.answer("save");
    await view.show();
    expect(files.get("a.md")).toBe(theirs);
    expect(tauri.calls("app_quit")).toEqual([]);
    expect(tabs.activeId()).toBe(SCRIPTS_TAB);
    expect(view.$("[data-testid=conflict]")).not.toBeNull();
    expect(view.value("description")).toBe("Mine");
  });

  it("asks before the Scripts tab closes; Cancel keeps it, Discard drops the changes", async () => {
    const { view, unsaved, tabs } = await edited();
    tabs.close(SCRIPTS_TAB);
    expect(unsaved.question()?.paths).toEqual([path("a.md")]);
    unsaved.question()!.answer("cancel");
    await view.show();
    expect(tabs.openIds().has(SCRIPTS_TAB)).toBe(true);
    expect(view.value("description")).toBe("Mine");

    tabs.close(SCRIPTS_TAB);
    unsaved.question()!.answer("discard");
    await view.show();
    expect(tabs.openIds().has(SCRIPTS_TAB)).toBe(false);
    expect(tauri.calls("set_unsaved").at(-1)).toEqual({ unsaved: false });
    expect(tauri.calls("scripts_save")).toEqual([]);
  });
});

describe("new script", () => {
  it("creates the file in the chosen place and opens it", async () => {
    const view = await render();
    const opener = view.$<HTMLButtonElement>("[data-testid=new-script]");
    opener.focus();
    await view.click("[data-testid=new-script]");
    expectFocusInside(view.el());
    press("Escape");
    await view.show();
    expect(view.$("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);

    await view.click("[data-testid=new-script]");
    const place = view.$("hx-select[name=place]");
    expect(await optionLabels(place, view.show)).toEqual([
      "Project (.agents/scripts/)",
      "User directory",
    ]);
    await choose(place, "User directory", view.show);
    view.$<HTMLInputElement>("[name=file]").value = "new";
    view.$<HTMLFormElement>("dialog form").requestSubmit();
    await view.show();
    expect(tauri.calls("scripts_create")).toEqual([
      { dir: "/work/app", place: "user", name: "new" },
    ]);
    expect(view.$("dialog")).toBeNull();
    expect(text(view.$("[data-testid=file]"))).toBe("new.md");
  });

  it("refuses an existing file name at the field", async () => {
    const view = await render();
    await view.click("[data-testid=new-script]");
    view.$<HTMLInputElement>("[name=file]").value = "a.md";
    view.$<HTMLFormElement>("dialog form").requestSubmit();
    await view.show();
    expect(text(view.$("dialog hx-field:has([name=file])"))).toContain(
      "A file named a.md exists already",
    );
    expect(files.get("a.md")).toBe(A);
  });

  it("offers only the user directory for a remote space", async () => {
    tauri.answer("list_machines", () => [
      {
        name: "box",
        ssh: "box",
        reposDir: "~/x",
        state: "connected",
        serverVersion: "1",
      },
    ]);
    tauri.answer("scripts_remote_list", (): ScriptList => ({
      projectDir: "/srv/app/.agents/scripts",
      projectDirExists: true,
      userDir: null,
      project: [],
      user: [],
      errors: [],
    }));
    const view = await render([{ ...space, space_id: "box::far", machine: "box" }]);
    await TestBed.inject(Machines).refresh();
    await view.show();
    await view.click("[data-testid=new-script]");
    expect(await optionLabels(view.$("hx-select[name=place]"), view.show)).toEqual([
      "User directory",
    ]);
  });
});
