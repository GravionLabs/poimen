import { isIconName } from "../ui/icon/icon";

/** An icon name the configuration uses (`label_icons::IconUse`, `github_configured_icons`). */
export interface IconUse {
  at: string;
  label: string;
  icon: string;
}

/**
 * What is wrong with the label icons: the invalid entries of `config.json` among the settings
 * warnings, and the icon names outside the app's icon set.
 */
export function labelIconWarnings(settings: readonly string[], used: readonly IconUse[]): string[] {
  return [
    ...settings.filter((w) => /^github\.(leadingLabels|labelIcons)/.test(w)),
    ...used
      .filter((u) => !isIconName(u.icon))
      .map((u) => `${u.at}: unknown icon "${u.icon}" of ${u.label}; no icon is shown`),
  ];
}
