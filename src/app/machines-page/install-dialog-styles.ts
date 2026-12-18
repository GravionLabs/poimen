/** The styles of the install dialogs of a machine: the facts, the commands and the steps. */
export const INSTALL_DIALOG_STYLES = `
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 4px 12px;
    margin: 0 0 8px;
  }
  .facts dt {
    font-weight: 600;
  }
  .facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .commands,
  .output {
    margin: 0;
    padding: 4px 8px;
    overflow-x: auto;
    user-select: all;
    border: 1px solid var(--h-content-border-color);
    border-radius: 4px;
  }
  .steps {
    list-style: none;
    padding: 0;
    margin: 8px 0;
  }
  [data-status="ok"] {
    color: var(--status-done);
  }
  [data-status="failed"] {
    color: var(--status-error);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
`;
