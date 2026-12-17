import { TauriBridge } from "./tauri";
import type { AppChannel } from "./backend";

/**
 * Version, channel and whether the build updates itself, read from the backend (`app_version`,
 * `app_channel`, `app_updates`). Updates count as on unless the backend says `false`.
 */
export async function readAppInfo(
  bridge: Pick<TauriBridge, "invoke">,
): Promise<{ version: string; channel: AppChannel; updates: boolean }> {
  const [version, channel, updates] = await Promise.all([
    bridge.invoke<string | undefined>("app_version").catch(() => undefined),
    bridge.invoke<string | undefined>("app_channel").catch(() => undefined),
    bridge.invoke<boolean | undefined>("app_updates").catch(() => undefined),
  ]);
  return {
    version: version ?? "",
    channel: channel === "rc" ? "rc" : "stable",
    updates: updates !== false,
  };
}
