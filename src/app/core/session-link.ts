/** The agent-events run and task a terminal's session was started for (`poimen session run --run --task`, #744, read by #745). */
export interface SessionLink {
  run?: string;
  task?: string;
  /** The latest assignment, what the agent reported with `report_done`, and its model: the last one its hooks reported (#1397), else its `--model` (#1575). */
  dispatch?: string;
  report?: { outcome: string; summary: string };
  model?: string;
  /** The check of the report by the project's `verify`; one of an earlier dispatch is left out. */
  verify?: { status: string; exit_code?: number };
}
