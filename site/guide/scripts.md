# Agent scripts

An agent script is a Markdown file that describes one headless agent run: the harness and model, the tools it may use, its inputs, where the output goes and a timeout in the frontmatter, and the prompt below.

## The Scripts tab

*Scripts* in the activity bar lists the scripts of the focused space and your own:

- **Project scripts** in `.agents/scripts/*.md` of the repository.
- **User scripts** in `~/.config/agent-scripts/scripts/` (Windows: `%APPDATA%\agent-scripts\scripts\`).

A project script replaces a user script with the same name. A script the tab cannot accept is marked *Invalid* with the reason.

<Screenshot src="scripts-dark.png" light="scripts-light.png" alt="The Scripts tab with three project scripts, one marked not trusted and one invalid and changed, and two user scripts, one of them hidden by a project script" caption="The Scripts tab: project scripts and user scripts with their state (demo data)." />

*New script* creates one from a template. A click on a title opens the editor: a form for the settings, or *Advanced* for the raw text. Saving checks the script and shows errors next to the field. If the file changed on disk meanwhile, you choose *Reload* or *Keep mine*.

On a remote space the tab shows only the user scripts of this machine.

## Trust

A project script comes from the repository, so each one is trusted by its content: *Not trusted* and *Changed* mark scripts that are not trusted as they are now. Saving a project script in poimen trusts what you saved. User scripts need no trust.

## Running a script

Starting a script from the app is not available yet. The release ships the `agent-scripts` command next to `poimen-server`:

```sh
agent-scripts list
agent-scripts run <name>
```

The command line does not check trust: read a project script before you run it.
