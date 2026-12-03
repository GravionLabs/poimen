import { HxAppToolbar } from "@gravionlabs/helix-desktop";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  input,
  output,
  signal,
} from "@angular/core";
import { PinnedScripts } from "../core/pinned-scripts";
import type { PinnedButton } from "../core/pinned-scripts-model";
import { nextTheme, type ThemeSetting } from "../core/settings";
import { ContextMenu } from "../ui/context-menu/context-menu";
import { plainGroups, type MenuGroup } from "../ui/context-menu/menu-model";

/** How many pinned scripts get a button of their own; the rest go to the overflow menu (#1317). */
export const INLINE_SCRIPTS = 4;

/** The pinned scripts that get a button and those that collapse into the overflow menu. */
export function splitScripts(
  buttons: readonly PinnedButton[],
  max: number = INLINE_SCRIPTS,
): { inline: readonly PinnedButton[]; overflow: readonly PinnedButton[] } {
  return { inline: buttons.slice(0, max), overflow: buttons.slice(max) };
}

/** The tooltip of a script button: why it is disabled, else its description. */
export function scriptTip(button: PinnedButton): string {
  return button.reason ?? button.description ?? "";
}

/** The entries of the overflow menu; a disabled one gives its reason. */
export function overflowGroups(overflow: readonly PinnedButton[]): MenuGroup[] {
  return plainGroups(
    overflow.map((b) => ({
      id: b.name,
      label: b.name,
      ...(b.reason ? { disabled: b.reason } : {}),
    })),
  );
}

/** Tooltip and accessible name of the theme button: the current value and what a click selects. */
export function themeLabel(theme: ThemeSetting): string {
  return `Theme: ${theme} (click for ${nextTheme(theme)})`;
}

/** Tooltip and accessible name of the disabled theme button: which color schema fixes it. */
export function fixedLabel(scheme: string): string {
  return `Theme fixed by color schema ${scheme}`;
}

/** Top bar of the window; holds the pinned scripts of the space and the theme button. */
@Component({
  selector: "app-toolbar",
  imports: [ContextMenu, HxAppToolbar, HxButton, HxTooltip],
  templateUrl: "./toolbar.html",
  styleUrl: "./toolbar.css",
  host: { style: "display: contents" },
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class Toolbar {
  readonly theme = input<ThemeSetting>("system");
  /** The color schema that fixes light or dark; the theme button is disabled while set. */
  readonly fixedBy = input<string | null>(null);
  /** The user clicked the theme button: carries the next theme. */
  readonly themeChange = output<ThemeSetting>();

  /** Whether the output panel is shown. */
  readonly outputOpen = input(false);
  /** The user clicked the Output button. */
  readonly outputToggle = output<void>();
  /** Whether the space panel on the right is shown. */
  readonly spacePanelOpen = input(false);
  /** The user clicked the Space panel button. */
  readonly spacePanelToggle = output<void>();

  private readonly pinned = inject(PinnedScripts);

  protected readonly split = computed(() => splitScripts(this.pinned.buttons()));
  protected readonly moreGroups = computed(() => overflowGroups(this.split().overflow));
  /** Where the overflow menu is open (below its button); `null` when closed. */
  protected readonly moreAt = signal<{ x: number; y: number } | null>(null);
  protected readonly tip = scriptTip;

  protected openMore(event: MouseEvent): void {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    this.moreAt.set({ x: box.left, y: box.bottom + 2 });
  }

  protected pickMore(name: string): void {
    this.moreAt.set(null);
    this.run(name);
  }

  /** Starts the pinned script `name` in the focused space, like the palette does (#1317). */
  protected run(name: string): void {
    this.pinned.run(name);
  }

  protected readonly label = themeLabel;
  protected readonly fixed = fixedLabel;
  protected readonly next = nextTheme;
}
