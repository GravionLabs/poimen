/** How a split lays out its children: side by side (`row`) or stacked (`column`). */
export type SplitDirection = "row" | "column";

/** The layout of the editor area: a tree of splits whose leaves are editor groups. */
export type LayoutNode =
  | { kind: "group"; id: number }
  | {
      kind: "split";
      id: number;
      dir: SplitDirection;
      children: readonly LayoutNode[];
      sizes: readonly number[];
    };

/** Ids of the groups in reading order (left to right, top to bottom). */
export function groupIds(node: LayoutNode): number[] {
  return node.kind === "group" ? [node.id] : node.children.flatMap(groupIds);
}

/**
 * The group to the right of `groupId`: the first one of the next child in the nearest `row` split
 * that has one; `null` when there is none.
 */
export function rightGroup(node: LayoutNode, groupId: number): number | null {
  if (node.kind === "group") return null;
  const at = node.children.findIndex((child) => groupIds(child).includes(groupId));
  if (at < 0) return null;
  const inner = rightGroup(node.children[at], groupId);
  if (inner !== null) return inner;
  const next = node.dir === "row" ? node.children[at + 1] : undefined;
  return next ? groupIds(next)[0] : null;
}

function normalize(sizes: readonly number[]): number[] {
  const total = sizes.reduce((a, b) => a + b, 0);
  return total > 0 ? sizes.map((s) => s / total) : sizes.map(() => 1 / sizes.length);
}

/**
 * Puts a new group `newId` after group `groupId` in direction `dir`. The group is halved; inside a
 * split of the same direction the new group becomes a sibling, else a nested split (`splitId`) is made.
 */
export function splitGroup(
  node: LayoutNode,
  groupId: number,
  newId: number,
  dir: SplitDirection,
  splitId: number,
  ratio = 0.5,
): LayoutNode {
  const keep = ratio > 0 && ratio < 1 ? ratio : 0.5;
  if (node.kind === "group") {
    if (node.id !== groupId) return node;
    return {
      kind: "split",
      id: splitId,
      dir,
      children: [node, { kind: "group", id: newId }],
      sizes: [keep, 1 - keep],
    };
  }
  const at = node.children.findIndex((c) => c.kind === "group" && c.id === groupId);
  if (at >= 0 && node.dir === dir) {
    const children = [...node.children];
    children.splice(at + 1, 0, { kind: "group", id: newId });
    const sizes = [...node.sizes];
    sizes.splice(at, 1, node.sizes[at] * keep, node.sizes[at] * (1 - keep));
    return { ...node, children, sizes };
  }
  return {
    ...node,
    children: node.children.map((c) => splitGroup(c, groupId, newId, dir, splitId, ratio)),
  };
}

/** Removes a group; its space goes to the siblings and a split left with one child collapses. */
export function removeGroup(node: LayoutNode, groupId: number): LayoutNode | null {
  if (node.kind === "group") return node.id === groupId ? null : node;
  const kept: { child: LayoutNode; size: number }[] = [];
  node.children.forEach((child, i) => {
    const next = removeGroup(child, groupId);
    if (next) kept.push({ child: next, size: node.sizes[i] });
  });
  if (kept.length === 0) return null;
  if (kept.length === 1) return kept[0].child;
  return {
    ...node,
    children: kept.map((k) => k.child),
    sizes: normalize(kept.map((k) => k.size)),
  };
}

/** Replaces the sizes of the split `splitId`; a list of the wrong length is ignored. */
export function setSplitSizes(
  node: LayoutNode,
  splitId: number,
  sizes: readonly number[],
): LayoutNode {
  if (node.kind === "group") return node;
  if (node.id === splitId) {
    return sizes.length === node.children.length ? { ...node, sizes: normalize(sizes) } : node;
  }
  return { ...node, children: node.children.map((c) => setSplitSizes(c, splitId, sizes)) };
}

/**
 * Moves the divider after pane `index` by `delta` (a fraction of the whole), taking from and giving
 * to its two neighbors, neither below `min`.
 */
export function resizeSizes(
  sizes: readonly number[],
  index: number,
  delta: number,
  min = 0.1,
): number[] {
  if (index < 0 || index >= sizes.length - 1) return [...sizes];
  const pair = sizes[index] + sizes[index + 1];
  const floor = Math.min(min, pair / 2);
  const first = Math.min(Math.max(sizes[index] + delta, floor), pair - floor);
  const next = [...sizes];
  next[index] = first;
  next[index + 1] = pair - first;
  return next;
}

/** Whether `node` is a well-formed stored layout; the ids of its groups are pushed to `seen`. */
export function validLayout(node: unknown, seen: number[]): node is LayoutNode {
  if (typeof node !== "object" || node === null) return false;
  const n = node as Record<string, unknown>;
  if (!Number.isInteger(n["id"])) return false;
  if (n["kind"] === "group") {
    seen.push(n["id"] as number);
    return true;
  }
  const { children, sizes, dir } = n;
  return (
    n["kind"] === "split" &&
    (dir === "row" || dir === "column") &&
    Array.isArray(children) &&
    children.length >= 2 &&
    Array.isArray(sizes) &&
    sizes.length === children.length &&
    sizes.every((s) => typeof s === "number" && Number.isFinite(s) && s > 0) &&
    children.every((c) => validLayout(c, seen))
  );
}
