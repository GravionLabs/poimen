/** `path` with a leading `~` replaced by the home directory. */
export function expandHome(path: string, home: string): string {
  const typed = path.trim();
  return home && /^~($|[\\/])/.test(typed) ? home + typed.slice(1) : typed;
}

/** `<parent>/<name>` with the separator `parent` uses. */
export function joinPath(parent: string, name: string): string {
  const separator = parent.includes("\\") && !parent.includes("/") ? "\\" : "/";
  return `${parent.replace(/[\\/]+$/, "")}${separator}${name}`;
}
