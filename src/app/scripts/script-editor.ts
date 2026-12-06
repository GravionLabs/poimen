import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect, HxTag } from "@gravionlabs/helix-ui";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import * as script from "./script-doc";
import { ScriptEditorState, isDirty, type Draft } from "./script-editor-state";
import { placeErrors } from "./script-errors";
import { ScriptSourceEditor } from "./script-source-editor";

/**
 * The editor of one agent script in the Scripts tab (#1315): the frontmatter keys of ADR 0019 as a
 * form with the prompt, or the raw file ("Advanced"). Both show the text of the draft.
 */
@Component({
  selector: "app-script-editor",
  imports: [
    DialogShell,
    HxButton,
    HxField,
    HxInput,
    HxMessage,
    HxSelect,
    HxTag,
    ScriptSourceEditor,
  ],
  templateUrl: "./script-editor.html",
  styleUrl: "./script-editor.css",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ScriptEditor {
  protected readonly state = inject(ScriptEditorState);
  /** The edits of the template, each a change of the draft's text. */
  protected readonly doc = {
    replace: (value: string) => () => value,
    tools: (value: string) => (text: string) => script.setTools(text, value),
    prompt: (value: string) => (text: string) => script.setPrompt(text, value),
    output: (key: "target" | "path", value: string) => (text: string) =>
      script.setOutput(text, key, value),
    addInput: script.addInput,
    input: (name: string, key: "description" | "default", value: string) => (text: string) =>
      script.setInput(text, name, key, value),
    withoutInput: (name: string) => (text: string) => script.removeInput(text, name),
    addTrigger: script.addTrigger,
    trigger: (index: number, key: keyof script.TriggerRow, value: string) => (text: string) =>
      script.setTrigger(text, index, key, value),
    withoutTrigger: (index: number) => (text: string) => script.removeTrigger(text, index),
  };

  protected readonly draft = this.state.current;
  protected readonly dirty = computed(() => {
    const draft = this.draft();
    return draft !== null && isDirty(draft);
  });
  protected readonly advanced = signal(false);
  protected readonly form = computed(() => script.readForm(this.draft()?.text ?? ""));
  protected readonly errors = computed(() =>
    placeErrors(
      this.draft()?.errors ?? [],
      this.advanced() ? null : (this.form()?.inputs.map((i) => i.name) ?? null),
    ),
  );
  /** The script the delete confirmation is about. */
  protected readonly deleting = signal<Draft | null>(null);

  protected readonly targets = [
    { label: "Default (show)", value: "" },
    { label: "show", value: "show" },
    { label: "file", value: "file" },
    { label: "append", value: "append" },
    { label: "replace", value: "replace" },
  ];
  protected readonly requiredOptions = [
    { label: "Without a default", value: "" },
    { label: "Yes", value: "yes" },
    { label: "No", value: "no" },
  ];

  protected text(key: script.TextKey, value: string): void {
    this.state.edit((text) => script.setText(text, key, value));
  }

  protected required(name: string, value: unknown): void {
    const required = value === "yes" ? true : value === "no" ? false : null;
    this.state.edit((text) => script.setRequired(text, name, required));
  }

  /** An empty or taken name is not applied; the field shows the old one again. */
  protected rename(from: string, field: HTMLInputElement): void {
    const before = this.draft()?.text;
    this.state.edit((text) => script.renameInput(text, from, field.value));
    if (this.draft()?.text === before) field.value = from;
  }

  protected confirmDelete(): void {
    const draft = this.deleting();
    this.deleting.set(null);
    if (draft) void this.state.delete(draft);
  }
}
