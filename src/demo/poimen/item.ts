import type { ItemPreview, ItemTarget } from "../../app/item-dialog/item-opener";
import { HOME } from "./data";

/** The item every link of the demo names, with its pull request and the reason of the handover. */
export const ITEM_TARGET: ItemTarget = { repo: "acme/poimen", issue: 1109, pr: 1112 };

export const ITEM_PREVIEW: ItemPreview = {
  repo: "acme/poimen",
  issue: {
    number: 1109,
    title: "A demo backend for the screenshots",
    state: "OPEN",
    url: "https://github.com/acme/poimen/issues/1109",
  },
  pull: {
    number: 1112,
    title: "feat(demo): a demo backend for the screenshots",
    state: "OPEN",
    branch: "feat/1109-demo-backend",
  },
  reason: {
    author: "partition-bot",
    text:
      "Handed over to a person by the partition dispatcher: two fix rounds did not turn the e2e " +
      "check green.\n\nThe last review asks for a decision about the fixed clock.",
  },
  dir: `${HOME}/code/poimen`,
  label: "#1109 A demo backend for the screenshots",
  start: {
    agent: "claude",
    mode: "agent",
    argv: ["claude", "Take over issue #1109"],
    command: "claude 'Take over issue #1109'",
  },
  problems: [],
};
