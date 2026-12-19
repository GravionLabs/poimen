import { ChangeDetectionStrategy, Component, HostListener, computed, inject } from "@angular/core";
import { TauriBridge } from "../../core/tauri";
import { ChipPicker } from "../chip-picker/chip-picker";
import { GithubIssues, formReady } from "../issues";
import { remoteImageHref, renderMarkdown } from "../markdown";
import { HxButton, HxSelectButton, HxField, HxInput } from "@gravionlabs/helix-ui";

/**
 * The form for a new issue (#341): title, Markdown body, labels and milestone. Opened by the "+" of
 * a repository group or "Add sub-issue" in the issue pane; the level label and title prefix are
 * preset from the parent and stay editable. State lives in `GithubIssues.form`.
 */
@Component({
  selector: "app-issue-form",
  templateUrl: "./issue-form.html",
  styleUrl: "./issue-form.css",
  imports: [HxButton, HxSelectButton, ChipPicker, HxField, HxInput],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class IssueFormPane {
  protected readonly viewModes = [
    { label: "Write", value: "write" },
    { label: "Preview", value: "preview" },
  ];
  protected readonly issues = inject(GithubIssues);
  private readonly bridge = inject(TauriBridge);
  protected readonly preview = computed(() => renderMarkdown(this.issues.form()?.body ?? ""));
  protected readonly ready = computed(() => {
    const f = this.issues.form();
    return f !== null && formReady(f);
  });

  /** Links in the preview open in the browser, never inside the app. */
  @HostListener("click", ["$event"])
  protected onPreviewClick(event: MouseEvent): void {
    const link = (event.target as HTMLElement).closest<HTMLAnchorElement>(".markdown a");
    if (!link) return;
    event.preventDefault();
    const image = remoteImageHref(link);
    if (image) void this.bridge.openUrl(image);
    else void this.issues.openUrl(link.getAttribute("href") ?? "");
  }

  protected addLabel(name: string): void {
    const f = this.issues.form();
    if (f) this.issues.patchForm({ labels: [...f.labels, name] });
  }

  protected removeLabel(name: string): void {
    const f = this.issues.form();
    if (f) this.issues.patchForm({ labels: f.labels.filter((l) => l !== name) });
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement | HTMLTextAreaElement).value;
  }
}
