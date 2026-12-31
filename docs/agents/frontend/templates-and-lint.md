# Component templates and lint

- Specs run with JIT without the Angular resource transform, so `vitest.config.mts` inlines `templateUrl`, but not `styleUrl`.
- oxlint checks the TypeScript and ESLint only the `.html` templates, because oxlint cannot parse Angular templates.
- oxlint JS plugins are alpha, so oxlint, oxfmt and the plugin are pinned to exact versions.
- Not covered by oxlint: `no-octal` (a syntax error in modules anyway) and `no-useless-assignment` (false positive on a class field initializer).
