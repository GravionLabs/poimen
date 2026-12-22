import { inject } from "@angular/core";
import { UiState, type GithubPage } from "../core/ui-state";
import { AzurePulls } from "./azure-pulls";

/** What the name of the GitHub tab depends on: its provider and the page it shows. */
export interface GithubTab {
  /** Only Azure DevOps is known, so the tab is not named GitHub. */
  only(): boolean;
  page(): GithubPage;
}

export function injectGithubTab(): GithubTab {
  const azure = inject(AzurePulls);
  const ui = inject(UiState);
  return { only: () => azure.only(), page: () => ui.githubPage() };
}
