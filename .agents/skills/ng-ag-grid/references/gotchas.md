# AG Grid — Gotchas

## Options and row data

- Options marked `[Initial]` (e.g. `rowModelType`, `getRowId`, `detailRowAutoHeight`) are read once: a change needs a new grid (destroy and re-create)
- Set `getRowId` before using `applyTransaction`: without it, `update` and `remove` match rows by object reference, so a fresh object from the server matches nothing
- Set `getRowId` for SSRM refresh (`refreshServerSide`) and server-side transactions: without row IDs the grid loses selection and expanded groups

## Columns and editing

- An editable column with a `valueGetter` needs a `valueSetter` that writes the edit to the data and returns `true` if it changed
- Pivot mode shows aggregated rows only: **every** value column needs an `aggFunc`
- Cell range selection is the `cellSelection` option with `CellSelectionModule`; `enableRangeSelection` is deprecated

## Layout and theming

- `domLayout: 'autoHeight'` renders every row: never for grids > 1 000 rows
- The Theming API (`theme` option) is the default since AG Grid 33: do not also load the theme CSS files. An app that still styles with CSS files needs `theme: 'legacy'` (deprecated)

## Excel export

- The export ignores cell renderer output: it writes the raw value, or the `valueFormatter` result. Put display text into `valueFormatter`
- Styles come from `gridOptions.excelStyles`, matched by `id` through `ColDef.cellClass`; `cellStyle` and CSS are not exported
