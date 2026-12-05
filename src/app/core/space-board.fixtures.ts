import type { Space, SpaceNode, Terminal } from "./snapshot";

/** A space node for the board specs; `machine` qualifies the id like the machines' snapshots do. */
export function boardNode(
  id: string,
  extra: Partial<Space> & {
    machine?: string;
    agents?: Terminal["agent_status"][];
    branch?: string;
    status?: string;
    status_order?: number;
  } = {},
): SpaceNode {
  const { agents = [], branch, machine, ...space } = extra;
  return {
    workspace: {
      space_id: machine ? `${machine}::${id}` : id,
      label: id,
      number: 1,
      agent_status: "idle",
      ...(machine ? { machine } : {}),
      ...space,
    },
    ...(branch ? { repo: { branch, worktree: false, common_dir: "/src/poimen/.git" } } : {}),
    rows: agents.map((status, i) => ({
      pane: {
        terminal_id: `${id}-t${i}`,
        space_id: id,
        hook_agent: "claude",
        agent_status: status,
      } as Terminal,
      tab: "tab",
      name: `agent ${i}`,
      worktree: false,
    })),
  };
}
