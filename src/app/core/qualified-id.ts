const QUALIFIER = "::";

/** The id of `id` on `machine`: ids of two machines (and of this Mac) never collide. */
export function qualifyId(machine: string, id: string): string {
  return `${machine}${QUALIFIER}${id}`;
}

/** The machine and the machine's own id of an id from `qualifyId`; a local id has no machine. */
export function splitId(id: string): { machine?: string; id: string } {
  const at = id.lastIndexOf(QUALIFIER);
  return at < 0 ? { id } : { machine: id.slice(0, at), id: id.slice(at + QUALIFIER.length) };
}
