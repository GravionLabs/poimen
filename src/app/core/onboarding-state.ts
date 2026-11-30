/** The steps of the first-run setup and its persisted state (ADR 0022). */
export const SETUP_STEPS = [
  { id: "tools", label: "Tools" },
  { id: "agent", label: "Agent" },
  { id: "appearance", label: "Appearance" },
  { id: "integrations", label: "Integrations" },
  { id: "notifications", label: "Notifications" },
  { id: "space", label: "Space" },
] as const;

export type SetupStep = (typeof SETUP_STEPS)[number]["id"];

export type SetupOutcome = "completed" | "dismissed";

/** `onboarding` of the UI state; never in `config.json`. */
export interface OnboardingState {
  /** The step last shown. */
  lastStep: SetupStep;
  /** ISO 8601 time of the last close; absent: not closed yet. */
  closedAt?: string;
  /** Set together with `closedAt`. */
  outcome?: SetupOutcome;
}

const isStep = (value: unknown): value is SetupStep => SETUP_STEPS.some((s) => s.id === value);

/** The stored state; invalid values are dropped, an unknown `lastStep` resumes at `tools`. */
export function parseOnboarding(raw: unknown): OnboardingState | undefined {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return undefined;
  const { lastStep, closedAt, outcome } = raw as Record<string, unknown>;
  const state: OnboardingState = { lastStep: isStep(lastStep) ? lastStep : "tools" };
  if (typeof closedAt === "string" && !Number.isNaN(Date.parse(closedAt))) {
    state.closedAt = closedAt;
    if (outcome === "completed" || outcome === "dismissed") state.outcome = outcome;
  }
  return state;
}

/**
 * Whether setup opens by itself for the UI state as loaded: not closed yet, or a first start
 * (neither `onboarding` nor `defaultsSeeded`).
 */
export function setupDue(onboarding: OnboardingState | undefined, seeded: boolean): boolean {
  return onboarding ? onboarding.closedAt === undefined : !seeded;
}
