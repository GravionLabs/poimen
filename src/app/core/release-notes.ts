import { inject, type Provider } from "@angular/core";
import {
  HX_APP_INFO,
  HX_RELEASE_NOTES_BACKEND,
  HX_RELEASE_NOTES_LINK_OPENER,
  HxReleaseNotesService,
  provideHxReleaseNotes,
  type HxReleaseNote,
  type HxReleaseNotesBackend,
} from "@gravionlabs/helix-app";
import { TauriBridge } from "./tauri";

/** The page of all releases: the button of the dialog opens it in the system browser. */
export const RELEASES_URL = "https://github.com/GravionLabs/poimen/releases";

/** The notes come from the command `release_notes`; the repository is fixed there. */
export function poimenReleaseNotesBackend(bridge: TauriBridge): HxReleaseNotesBackend {
  return { list: (since) => bridge.invoke<HxReleaseNote[]>("release_notes", { since }) };
}

/** The release notes of Helix with poimen's backend; its links open in the system browser. */
export const POIMEN_RELEASE_NOTES_PROVIDERS: Provider[] = [
  provideHxReleaseNotes({ releasesUrl: RELEASES_URL, key: "poimen.release-notes" }),
  {
    provide: HX_RELEASE_NOTES_BACKEND,
    useFactory: () => poimenReleaseNotesBackend(inject(TauriBridge)),
  },
  {
    provide: HX_RELEASE_NOTES_LINK_OPENER,
    useFactory: () => {
      const bridge = inject(TauriBridge);
      return (url: string) => bridge.openUrl(url);
    },
  },
];

/**
 * Offers the notes once after an update. Call it once at the start, in an injection context. An rc
 * build offers none: the list has no pre-releases.
 */
export function announceReleaseNotes(): void {
  if (inject(HX_APP_INFO).channel !== "rc") void inject(HxReleaseNotesService).announce();
}
