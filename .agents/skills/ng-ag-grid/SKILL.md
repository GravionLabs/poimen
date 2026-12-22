---
name: ng-ag-grid
description: 'Build or modify Angular components with AG Grid Enterprise. Use when a task mentions ag-grid.'
license: MIT
---

## Basic Rules

- Verify the version first: `npm ls ag-grid-angular ag-grid-enterprise` (both must match)
- Enterprise standard — use `AllEnterpriseModule`, never `AllCommunityModule` alone; cherry-pick modules in production to cut bundle size
- `LicenseManager.setLicenseKey()` **before** `ModuleRegistry.registerModules()`, both before any grid renders
- Add `AgGridAngular` to the component's `imports`
- Type rows: `GridOptions<T>`, `ColDef<T>`; set `getRowId` for stable row identity

## Look up an API

Never write an option, method or module from memory: names change between majors.

1. With the `ag-mcp` server configured: its tool `search_docs`.
2. Else read the docs of the installed version: take it from `npm ls ag-grid-angular`, then open `https://www.ag-grid.com/archive/<version>/angular-data-grid/`. The newest version is at `https://www.ag-grid.com/angular-data-grid/`.

## References

Load the file for the task at hand. Paths are relative to this skill's directory.

| File                    | Load when                                                             |
| ----------------------- | --------------------------------------------------------------------- |
| `references/setup.md`   | First-time setup, license, registering or cherry-picking, `ag-mcp`    |
| `references/gotchas.md` | Writing or reviewing columns, editing, row data, grouping, export, UI |
