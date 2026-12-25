/** `notifications`: which status changes of agents are shown as system notifications. */
export interface SystemNotificationSettings {
  /** `false` turns every system notification off. */
  enabled: boolean;
  blocked: boolean;
  error: boolean;
  done: boolean;
  /** The text of a blocked notification also carries the question of the agent. */
  showQuestion: boolean;
}

export const DEFAULT_SYSTEM_NOTIFICATIONS: SystemNotificationSettings = {
  enabled: true,
  blocked: true,
  error: true,
  done: false,
  showQuestion: false,
};

/** The `systemNotifications` of the backend's settings; anything but a boolean is the default. */
export function parseSystemNotifications(v: unknown): SystemNotificationSettings {
  const r = v && typeof v === "object" ? (v as Record<string, unknown>) : {};
  const read = (key: keyof SystemNotificationSettings): boolean => {
    const value = r[key];
    return typeof value === "boolean" ? value : DEFAULT_SYSTEM_NOTIFICATIONS[key];
  };
  return {
    enabled: read("enabled"),
    blocked: read("blocked"),
    error: read("error"),
    done: read("done"),
    showQuestion: read("showQuestion"),
  };
}
