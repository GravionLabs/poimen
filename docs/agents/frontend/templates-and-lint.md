# Component templates and lint

Read before you touch component templates or the lint and format setup.

- Templates are sibling `.html` files, so the template and accessibility lint rules see them (the oxlint rule `poimen/no-inline-template` enforces it).
  Specs run with JIT without the Angular resource transform, so `vitest.config.mts` inlines `templateUrl`, but not `styleUrl`.
- oxlint checks the TypeScript and ESLint only the `.html` templates, because oxlint cannot parse Angular templates.
  Suppress with `// oxlint-disable-next-line <rule>` or `<!-- eslint-disable-next-line <rule> -->`.
- oxlint JS plugins are alpha, so oxlint, oxfmt and the plugin are pinned to exact versions.
  `src/testing/lint-probe.spec.ts` expects every rule id from deliberate violations.
- An exception in `scripts/lint/helix-allow.json` needs a `reason`; prefer migrating the file and deleting the entry.
- Not covered by oxlint: `no-octal` (a syntax error in modules anyway) and `no-useless-assignment` (false positive on a class field initializer).
- The reformat commit of the switch to oxfmt is in `.git-blame-ignore-revs` (`git config blame.ignoreRevsFile .git-blame-ignore-revs`).
