import type { TrustRequest } from "../core/space-actions";

/**
 * The editable fields of `.poimen/config.json`; `layout` is the JSON text of the layout object and
 * `presets` the JSON text of the `presets` list (blank: none). The layout editor and "Advanced"
 * both edit these texts.
 */
export interface ConfigForm {
  setup: string;
  teardown: string;
  layout: string;
  presets: string;
}

/** The reply of `project_file`. */
export interface ProjectFile {
  root: string;
  exists: boolean;
  text: string;
}

export interface FieldError {
  field: string;
  message: string;
}

/** The reply of `project_save`. */
export interface SaveOutcome {
  saved: boolean;
  errors: FieldError[];
  trust: TrustRequest | null;
  store: string | null;
}

export const EMPTY_FORM: ConfigForm = { setup: "", teardown: "", layout: "", presets: "" };

/** The unsaved values of the form, and the file values they were typed against. */
export interface ProjectDraft {
  form: ConfigForm;
  base: ConfigForm;
  /** Fields the user and the file both changed, differently. */
  conflicts: readonly (keyof ConfigForm)[];
}

const FIELDS = Object.keys(EMPTY_FORM) as (keyof ConfigForm)[];

export function sameForm(a: ConfigForm, b: ConfigForm): boolean {
  return FIELDS.every((f) => a[f] === b[f]);
}

/**
 * The draft on the file as it is now: a field the user did not change takes the file's value.
 * `null` when nothing of the draft's own is left.
 */
export function rebaseDraft(draft: ProjectDraft, disk: ConfigForm): ProjectDraft | null {
  const form = { ...disk };
  const conflicts: (keyof ConfigForm)[] = [];
  for (const f of FIELDS) {
    if (draft.form[f] === draft.base[f]) continue;
    form[f] = draft.form[f];
    const changed = disk[f] !== draft.base[f] || draft.conflicts.includes(f);
    if (changed && disk[f] !== draft.form[f]) conflicts.push(f);
  }
  return sameForm(form, disk) ? null : { form, base: disk, conflicts };
}

/** The form values of a file text; unreadable text gives an empty form and the reason. */
export function formOf(text: string): { form: ConfigForm; error: string | null } {
  if (text.trim() === "") return { form: { ...EMPTY_FORM }, error: null };
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch (e) {
    return { form: { ...EMPTY_FORM }, error: `The file is not valid JSON: ${String(e)}` };
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return { form: { ...EMPTY_FORM }, error: "The file is not a JSON object." };
  }
  const o = value as Record<string, unknown>;
  return {
    form: {
      setup: typeof o["setup"] === "string" ? o["setup"] : "",
      teardown: typeof o["teardown"] === "string" ? o["teardown"] : "",
      layout: o["layout"] === undefined ? "" : JSON.stringify(o["layout"], null, 2),
      presets: o["presets"] === undefined ? "" : JSON.stringify(o["presets"], null, 2),
    },
    error: null,
  };
}

/**
 * The patch for `project_save`: every field is sent (blank removes the key). A layout that is not
 * JSON is a field error here; its structure is checked by the backend.
 */
export function patchOf(form: ConfigForm): {
  patch: Record<string, unknown>;
  errors: FieldError[];
} {
  const errors: FieldError[] = [];
  const patch: Record<string, unknown> = { setup: form.setup, teardown: form.teardown };
  if (form.layout.trim() === "") {
    patch["layout"] = null;
  } else {
    try {
      patch["layout"] = JSON.parse(form.layout);
    } catch (e) {
      errors.push({ field: "layout", message: `Not valid JSON: ${String(e)}` });
    }
  }
  if (form.presets.trim() === "") {
    patch["presets"] = null;
  } else {
    try {
      patch["presets"] = JSON.parse(form.presets);
    } catch (e) {
      errors.push({ field: "presets", message: `Not valid JSON: ${String(e)}` });
    }
  }
  return { patch, errors };
}
