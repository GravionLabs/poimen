import { Injectable, computed, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";

/** The progress of `remote_files_send`: bytes of all files of the transfer. */
interface Progress {
  sent: number;
  total: number;
}

interface Transfer extends Progress {
  id: number;
  machine: string;
  what: string;
}

const percent = (p: Progress): number => (p.total > 0 ? Math.floor((p.sent / p.total) * 100) : 0);

/** The files on their way to a remote machine (#1013); the status bar shows {@link label}. */
@Injectable({ providedIn: "root" })
export class FileTransfers {
  private readonly bridge = inject(TauriBridge);
  private readonly active = signal<readonly Transfer[]>([]);
  private nextId = 0;

  /** The running transfers as one line; `null` while there is none. */
  readonly label = computed(() =>
    this.active().length === 0
      ? null
      : this.active()
          .map((t) => `Sending ${t.what} to ${t.machine}: ${percent(t)}%`)
          .join(", "),
  );

  /** Sends local files to `machine`; their paths there, or a rejection with the reason. */
  async send(machine: string, paths: readonly string[]): Promise<string[]> {
    const id = this.nextId++;
    const what =
      paths.length === 1 ? (paths[0].split(/[\\/]/).pop() ?? "") : `${paths.length} files`;
    this.active.update((list) => [...list, { id, machine, what, sent: 0, total: 0 }]);
    const onProgress = this.bridge.channel<Progress>(({ sent, total }) =>
      this.active.update((list) => list.map((t) => (t.id === id ? { ...t, sent, total } : t))),
    );
    try {
      return await this.bridge.invoke<string[]>("remote_files_send", {
        machine,
        paths,
        onProgress,
      });
    } finally {
      this.active.update((list) => list.filter((t) => t.id !== id));
    }
  }
}
