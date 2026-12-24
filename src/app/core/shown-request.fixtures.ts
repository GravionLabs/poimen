import { vi } from "vitest";
import { SETTLE_MS } from "./shown-request";

/** Lets the request on screen settle, so that the next click counts. */
export function settle(): void {
  // One more: the difference of two fractions can come out just below the time.
  const now = performance.now() + SETTLE_MS + 1;
  vi.spyOn(performance, "now").mockReturnValue(now);
}
