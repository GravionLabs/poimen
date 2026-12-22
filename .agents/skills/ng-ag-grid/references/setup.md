# AG Grid Enterprise — Setup

`ag-grid-angular` and `ag-grid-enterprise` must be the same version (`npm ls ag-grid-angular ag-grid-enterprise`).

## License and module order

In `main.ts` or `app.config.ts`, before the first grid is created (modules registered later are ignored):

```typescript
import { ModuleRegistry } from 'ag-grid-community';
import { AllEnterpriseModule, LicenseManager } from 'ag-grid-enterprise';

LicenseManager.setLicenseKey('YOUR_LICENSE_KEY'); // BEFORE registerModules
ModuleRegistry.registerModules([AllEnterpriseModule]);
```

Without a key the grid works but shows a watermark and a console warning. Integrated Charts and Sparklines need the chart module: `AllEnterpriseModule.with(AgChartsEnterpriseModule)` (from `ag-charts-enterprise`).

## Cherry-picking

Production: register only the modules in use, to cut bundle size.

- Always include the row model: `ClientSideRowModelModule` or `ServerSideRowModelModule`
- Each feature has its own module (e.g. `SetFilterModule`, `ExcelExportModule`, `RowGroupingModule`, `CellSelectionModule`); look up the module of an option in the docs
- Register `ValidationModule` in development only: it turns error codes into messages that name the missing module
- Grids with different feature sets take `[modules]` on `<ag-grid-angular>`

## AG Grid MCP server (`ag-mcp`)

Gives the assistant docs for the installed AG Grid version. Server block for the client config file (`.mcp.json` and the like):

```json
{ "mcpServers": { "ag-mcp": { "command": "npx", "args": ["-y", "ag-mcp@1.0.0"] } } }
```

The version is pinned: without one, npx runs whatever npm serves at each client start. No install, no `devDependencies` entry. If the file exists, merge: never overwrite other servers. File and root key per client: the MCP reference of `ng-implementation` (skill name, not a path).

Restart the client, then check that it lists the tool `search_docs` (Claude Code: `claude mcp list`).

- The server detects the version from `package.json`; in a monorepo, call `set_versions` (version and framework) if it picks the wrong package
- Prompts: `quick-start` (scaffold a grid), `upgrade-grid` (migration plan)
- Moving the pin: read the release notes (`npm view ag-mcp versions`), then change the version here and in every client config file of the project
