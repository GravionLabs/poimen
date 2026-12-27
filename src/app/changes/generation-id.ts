/**
 * The id of one text generation, by which `changes_generate_cancel` finds it. The backend keeps
 * the running ones of every Changes tab in one map, so the id is random and not a tab's count.
 * `getRandomValues`, unlike `randomUUID`, also exists outside a secure context.
 */
export function generationId(kind: "commit-message" | "pull-request"): string {
  const random = crypto.getRandomValues(new Uint32Array(4));
  return `${kind}-${Array.from(random, (n) => n.toString(16).padStart(8, "0")).join("")}`;
}
