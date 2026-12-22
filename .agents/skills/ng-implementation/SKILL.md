---
name: ng-implementation
description: 'Angular 22.3+ implementation and review rules (standalone, signals, DI, forms). Use when writing or changing Angular code.'
license: MIT
metadata:
  requires: implementation
---

Paths to `references/` are relative to this skill's directory.

## Before writing code

- Run `ng version` first; conventions differ between majors. If it fails, use `npx @angular/cli@latest`. Below 22.3: report it and propose the upgrade (`references/version-notes.md`, Upgrades); do not upgrade in passing.
- Generate with `ng generate`, then `ng build` immediately and fix errors before continuing.
- Do not guess APIs: use the Angular CLI MCP server or angular.dev. If the MCP server is not configured → read `references/mcp.md`.
- If upgrading, or working with Signal Forms, Angular Aria, `linkedSignal`/`resource`, the router or removed and deprecated APIs → read `references/version-notes.md`.
- Style tokens (no raw colors or font sizes) with Stylelint → read `references/style-lint.md`.

The official `angular-developer` skill (dependency `angular/skills`) covers the basics. Only project conventions follow.

## Conventions

- Forms: Signal Forms (`@angular/forms/signals`, `form()`) for new forms; Reactive Forms stay in existing code, no rewrite in passing
- Feature state uses `@ngrx/signals`, not `@ngrx/store`
- No explicit `changeDetection` (OnPush is the default); `ChangeDetectionStrategy.Eager` only with the reason in a comment
- New singleton services with `@Service()`; existing `@Injectable({ providedIn: 'root' })` stay (`ng generate @angular/core:service` migrates on request)
- Host bindings and listeners in the `host` object, not `@HostBinding`/`@HostListener`; `[class]`/`[style]` bindings, not `ngClass`/`ngStyle`; no `CommonModule`
- `provideHttpClient()` without `withFetch()` (fetch is the default); `withXhr()` only for upload progress
- Styles: a new project uses plain CSS (`.css` files, `inlineStyleLanguage` and the schematic `style` are `css`); an existing project follows its `inlineStyleLanguage` and schematics, or its `AGENTS.md`. In a CSS project, SCSS only for a file that needs a Sass feature CSS lacks (`meta.load-css`), reason in a comment at its top. Under a selector list write nested rules out (nesting wraps the list in `:is()`, changing specificity)
- Formatting and lint: oxfmt + oxlint with `@angular-eslint/eslint-plugin` as a JS plugin, ESLint only for `.html` templates (`setup-oxc-husky`, ADR 0006 of GravionLabs/skills); projects not yet migrated keep Prettier + angular-eslint; never Biome
- Templates: an inline `template:` of at most 3 lines is allowed, a longer one goes to a `.html` file (`templateUrl`); the linter enforces it (ADR 0019 of GravionLabs/skills)
- `@gravionlabs/helix-ui` in `package.json` → load `ng-helix` (if missing: see `implementation`)

## File naming

The convention is the one `angular.json` declares in `schematics` (workspace root; `projects.<name>.schematics` overrides it), not the one the existing files happen to use. It decides what `ng generate` writes; each schematic counts on its own.

- No `type` (CLI default): no role suffix (`editor.ts`, class `Editor`; services and directives likewise)
- `"type"` of `@schematics/angular:component` (`"component"`), `:directive` (`"directive"`), `:service` (`"service"`): intentional suffixes (`editor.component.ts`, class `EditorComponent`; with `"addTypeToClassName": false` the suffix is in the file name only, class `Editor`)
- `"typeSeparator": "."` of `@schematics/angular:guard`, `:interceptor`, `:module`, `:pipe`, `:resolver`: `auth.guard.ts`; without it `auth-guard.ts`
- Drift (suffixed files, no declared `type`): follow an ADR of the project that decides it; without one add no suffixed file, report the drift once and ask
- Without suffixes, a name that collides with another class of the project or shadows a DOM/JS global (`Document`, `History`, `Location`, `Storage`, …) is named by intent (`DocumentStore`, `NavHistory`)
- One Angular class per file (a directive does not live in a component file)
- A rename between the two conventions is its own refactor, never part of a feature change

## Libraries

- `ng generate library <name> --prefix=<prefix>` inside the workspace
- `public-api.ts` is the single export surface; no deep imports
- `@angular/build:library` (generator default, no `ng-package.json`): the `exports` of the library `package.json` point to `src/public-api.ts`; the deprecated `@angular/build:ng-packagr`: `lib.entryFile` of `ng-package.json` does
- Verify with `ng build <lib>` before the task is complete

## Review rules

- 🟡 `ChangeDetectionStrategy.Eager` or `Default` without a reason
- 🟡 `withFetch()`, `@HostBinding`/`@HostListener`, `ngClass`/`ngStyle`, `CommonModule`
- 🟡 A removed API (`ComponentFactoryResolver`, `createNgModuleRef`, `provideRoutes`)
- 🟡 A new form built with Reactive Forms instead of Signal Forms
- Subscriptions cleaned up via `DestroyRef` / `takeUntilDestroyed`
- ARIA labels and `alt` text on interactive elements and images
- Library code exported only through `public-api.ts`
- 🟡 A new file or class named differently from what `angular.json` or the ADR of a drift case declares (File naming), or a class name that shadows a DOM/JS global
- Tests: review rules of `ng-test`
- `@gravionlabs/helix-ui` in `package.json` → apply the review rules of `ng-helix`

## Related Skills

- `ng-ag-grid` — AG Grid Enterprise integration
- `ng-create-project` — new application or workspace
