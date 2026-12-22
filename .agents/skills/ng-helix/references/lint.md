# Lint preset: no raw controls, tokens only

The preset is the package `@gravionlabs/helix-lint` ([docs](https://github.com/GravionLabs/helix/blob/main/docs/LINT.md), ADR 0009 of GravionLabs/helix). Do not copy the `setup-oxc-husky` template; its token rules would override the preset.

```powershell
pnpm add -D @gravionlabs/helix-lint stylelint stylelint-config-standard-scss eslint @angular-eslint/template-parser
```

Versions up to 22.9.1 are empty placeholders that report nothing: install a newer one, and see a hex color and a raw `<select>` fail before you trust the run.

| Config                               | Import                              | Checks                                                                                      |
| ------------------------------------ | ----------------------------------- | ------------------------------------------------------------------------------------------- |
| `stylelint.config.mjs`               | `@gravionlabs/helix-lint/stylelint` | no hex, no `rgb()`/`hsl()`, `font-size` from `--h-font-size-*`, a keyword or `calc`/`clamp` |
| `eslint.config.mjs` (template check) | `@gravionlabs/helix-lint/eslint`    | `helix/no-raw-control` in `**/*.html`                                                       |

```js
// stylelint.config.mjs
export default {
  extends: ['stylelint-config-standard-scss', '@gravionlabs/helix-lint/stylelint'],
  ignoreFiles: ['dist/**'],
};
```

```js
// eslint.config.mjs
import helix from '@gravionlabs/helix-lint/eslint';
import { defineConfig } from 'eslint/config';

export default defineConfig({ ignores: ['dist/**'] }, helix);
```

- Existing configs (`setup-oxc-husky`): add the preset to them and keep their other rules. In `stylelint.config.mjs` remove `color-no-hex`, `function-disallowed-list`, `declaration-property-value-allowed-list` and the token-file override; in `eslint.config.mjs` add `helix` to the config list.
- Exceptions, token files with raw values included: `helixAllow({ files, rules, reason })`, exported by both imports. Stylelint: an entry of `overrides`; ESLint: a config object after `helix`. It throws without one of the three.
- `pnpm lint` runs both commands, `stylelint "**/*.{css,scss}"` and `eslint "**/*.html"` (`setup-oxc-husky` already runs the second one and `lint:styles`; give `lint:styles` this glob).
- Add both as fast checks to `.agents/config.json`:

```json
{
  "checks": [
    {
      "name": "stylelint",
      "command": "npx --no-install stylelint \"**/*.{css,scss}\"",
      "fast": true
    },
    {
      "name": "template-check",
      "command": "npx --no-install eslint \"**/*.html\"",
      "fast": true
    }
  ]
}
```
