/** Badges and texts of pull requests and their checks: pure helpers, split from pulls.ts. */
import type { Checks, Pull } from "./pulls";

/** A small colored label; the tone picks a helix-ui color token in the stylesheet. */
export interface Badge {
  label: string;
  tone: "success" | "danger" | "warning" | "primary" | "neutral";
}

/** Review decision as a badge; none for a draft (it has its own badge) or without a decision. */
export function reviewBadge(pull: Pick<Pull, "isDraft" | "reviewDecision">): Badge | null {
  if (pull.isDraft) return null;
  switch (pull.reviewDecision) {
    case "APPROVED":
      return { label: "Approved", tone: "success" };
    case "CHANGES_REQUESTED":
      return { label: "Changes requested", tone: "danger" };
    case "REVIEW_REQUIRED":
      return { label: "Review required", tone: "warning" };
    default:
      return null;
  }
}

/** The `hx-tag` severity of a badge tone. */
export function tagSeverity(tone: Badge["tone"]) {
  return tone === "warning" ? "warn" : tone === "neutral" ? "secondary" : tone;
}

/** One check state with its count, shown as an icon and a number. */
export interface CheckBadge {
  kind: "passed" | "failed" | "pending";
  count: number;
  icon: string;
  label: string;
}

/** The non-empty check counts as icons; nothing without checks. */
export function checkBadges(checks: Checks): CheckBadge[] {
  if (checks.state === "none") return [];
  const all: CheckBadge[] = [
    { kind: "passed", count: checks.passed, icon: "✓", label: "passed" },
    { kind: "failed", count: checks.failed, icon: "✗", label: "failed" },
    { kind: "pending", count: checks.pending, icon: "●", label: "pending" },
  ];
  return all.filter((c) => c.count > 0);
}

/** Short text for the check counts, empty without checks. */
export function checksText(checks: Checks): string {
  if (checks.state === "none") return "";
  const parts = [`${checks.passed} passed`];
  if (checks.failed) parts.push(`${checks.failed} failed`);
  if (checks.pending) parts.push(`${checks.pending} pending`);
  return parts.join(", ");
}

/** Age as `5m`, `3h`, `2d`, `6w`, `4mo` or `2y`; empty for an unreadable date. */
export function ageText(createdAt: string, now: number): string {
  const then = Date.parse(createdAt);
  if (Number.isNaN(then)) return "";
  const minutes = Math.max(0, Math.floor((now - then) / 60_000));
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  if (days < 14) return `${days}d`;
  if (days < 60) return `${Math.floor(days / 7)}w`;
  if (days < 730) return `${Math.floor(days / 30)}mo`;
  return `${Math.floor(days / 365)}y`;
}
