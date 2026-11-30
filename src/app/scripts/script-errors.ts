import type { FieldError } from "../core/scripts";

const KEYS = ["name", "description", "harness", "model", "tools", "timeout", "triggers"];

/** The control of the form that shows the errors of `key`; `null`: above the form. */
function slotOf(key: string, inputs: readonly string[]): string | null {
  if (key === "body") return "prompt";
  if (key === "output.path") return "path";
  if (key === "output" || key.startsWith("output.")) return "target";
  const input = /^inputs\.([^.]+)/.exec(key)?.[1];
  if (input !== undefined && inputs.includes(input)) return `inputs.${input}`;
  const head = key.split(/[.[]/)[0];
  if (head === "inputs") return "inputs";
  return KEYS.includes(head) ? head : null;
}

export interface PlacedErrors {
  /** Control to its errors, as `key: reason`. */
  fields: Readonly<Record<string, string>>;
  /** Errors that belong to no control. */
  top: readonly string[];
}

/** Puts each error of the library at its control; without a form (`null`) all go above it. */
export function placeErrors(
  errors: readonly FieldError[],
  inputs: readonly string[] | null,
): PlacedErrors {
  const fields: Record<string, string> = {};
  const top: string[] = [];
  for (const { key, reason } of errors) {
    const text = `${key}: ${reason}`;
    const slot = inputs && slotOf(key, inputs);
    if (!slot) top.push(text);
    else fields[slot] = fields[slot] ? `${fields[slot]}; ${text}` : text;
  }
  return { fields, top };
}
