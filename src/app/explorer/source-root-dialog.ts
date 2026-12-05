import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton, HxField, HxInput, HxMessage, HxSelect } from "@gravionlabs/helix-ui";
import { SettingsStore } from "../core/settings";
import {
  SOURCE_PROVIDERS,
  URL_HINT,
  tildePath,
  urlError,
  type SourceProvider,
  type SourceRoot,
} from "../core/source-roots-model";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * "Define as source root" of the explorer (#1715, ADR 0030): the provider and URL of the
 * organization whose repositories live in a folder. Saving adds the folder to `sourceRoots`, or
 * replaces its entry when it already is a root.
 */
@Component({
  selector: "app-source-root-dialog",
  imports: [DialogShell, HxButton, HxField, HxInput, HxMessage, HxSelect],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./source-root-dialog.html",
})
export class SourceRootDialog {
  private readonly store = inject(SettingsStore);

  @Input({ required: true }) folder = "";
  /** The entry of the folder when it already is a root. */
  @Input() existing: SourceRoot | null = null;
  @Output() readonly closed = new EventEmitter<void>();

  protected readonly providers = SOURCE_PROVIDERS;
  protected readonly provider = signal<SourceProvider | null>(null);
  protected readonly url = signal<string | null>(null);
  protected readonly failed = signal<string | null>(null);

  protected readonly providerValue = computed(
    () => this.provider() ?? this.existing?.provider ?? "github",
  );
  protected readonly urlValue = computed(() => this.url() ?? this.existing?.url ?? "");
  protected readonly error = computed(() => urlError(this.providerValue(), this.urlValue()));
  protected readonly placeholder = computed(() => URL_HINT[this.providerValue()]);

  protected setUrl(event: Event): void {
    this.url.set((event.target as HTMLInputElement).value);
  }

  protected async save(): Promise<void> {
    if (this.error() !== null) return;
    const roots = this.store.settings().sourceRoots;
    const path = this.existing?.path ?? tildePath(this.folder, this.store.settings().home);
    const entry: SourceRoot = {
      path,
      provider: this.providerValue(),
      url: this.urlValue().trim(),
    };
    const list = this.existing
      ? roots.map((r) => (r === this.existing ? entry : r))
      : [...roots, entry];
    if (await this.store.setSourceRoots(list)) this.closed.emit();
    else this.failed.set(this.store.writeError());
  }
}
