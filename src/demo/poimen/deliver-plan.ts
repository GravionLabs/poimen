import type { DeliverPlan, DeliverRequest } from "../../app/deliver/deliver-start";

/** The answer of `deliver_plan` for the one runner of the demo settings, which is installed. */
export function deliverPlan(args: Record<string, unknown> = {}): DeliverPlan {
  const { runner, target, watch } = args["request"] as DeliverRequest;
  const words = target.kind === "milestone" ? [`'${target.name}'`] : target.numbers.map(String);
  return {
    available: runner !== null,
    base: "release/next",
    command: runner ? [runner, ...words, ...(watch ? ["--watch"] : [])].join(" ") : "",
    error: null,
    tab: "deliver",
  };
}
