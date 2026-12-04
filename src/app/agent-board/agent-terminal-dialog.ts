import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Input,
  Output,
  signal,
} from "@angular/core";
import { HxButton, HxTooltip } from "@gravionlabs/helix-ui";
import { agentName } from "../core/backend";
import { rowName, type Terminal } from "../core/snapshot";
import { TerminalView } from "../terminal-view/terminal-view";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";

/**
 * The live terminal of an agent card (#1371): attached as an observer. Typing needs the explicit
 * "Take control"; closing the dialog drops the stream and never ends the terminal.
 */
@Component({
  selector: "app-agent-terminal-dialog",
  imports: [DialogShell, TerminalView, HxButton, HxTooltip],
  changeDetection: ChangeDetectionStrategy.OnPush,
  templateUrl: "./agent-terminal-dialog.html",
  styleUrl: "./agent-terminal-dialog.css",
})
export class AgentTerminalDialog {
  @Input({ required: true }) pane!: Terminal;
  /** Escape, the backdrop, the close icon or "Close". */
  @Output() readonly closed = new EventEmitter<void>();
  /** "Open tab": the caller opens the space and focuses the terminal's tab. */
  @Output() readonly openTab = new EventEmitter<void>();
  /** Always starts as observer; only "Take control" asks for input. */
  protected readonly wanted = signal<"observe" | "control">("observe");
  protected get title(): string {
    return `${rowName(this.pane, undefined)} · ${agentName(this.pane.hook_agent ?? "agent")}`;
  }
}
