import { vi } from "vitest";
import { SETTLE_MS } from "./shown-request";

/** Lets the request on screen settle, so that the next click counts. */
export function settle(): void {
  const now = performance.now() + SETTLE_MS;
  vi.spyOn(performance, "now").mockReturnValue(now);
}
