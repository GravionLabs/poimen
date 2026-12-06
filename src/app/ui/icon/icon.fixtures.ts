import { Component } from "@angular/core";
import type { Fixture } from "../../../fixtures/fixture";
import { Icon, type IconName } from "./icon";

@Component({
  selector: "app-icon-states",
  imports: [Icon],
  template: `
    @for (name of names; track name) {
      <figure>
        <app-icon [name]="name" [size]="16" />
        <app-icon [name]="name" [size]="48" />
        <figcaption>{{ name }}</figcaption>
      </figure>
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-columns: repeat(4, 1fr);
      gap: var(--h-space-3);
      padding: var(--h-space-3);
      color: var(--h-text-color);
    }
    figure {
      display: grid;
      justify-items: center;
      gap: var(--h-space-1);
      margin: 0;
      font-size: var(--h-font-size-xs);
    }
  `,
})
class IconStates {
  protected readonly names: readonly IconName[] = [
    "pullRequest",
    "pullRequestDraft",
    "merge",
    "pullRequestClosed",
    "issue",
    "branch",
    "folder",
    "remote",
    "loader",
    "agentClaude",
    "agentCopilot",
    "agentOpencode",
    "agentCodex",
  ];
}

export const ICON_FIXTURES: readonly Fixture[] = [
  {
    id: "icon/states",
    title: "Icons: pull request, issue and activity states, agents",
    component: IconStates,
    viewport: { width: 520, height: 360 },
  },
];
