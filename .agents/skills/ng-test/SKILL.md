---
name: ng-test
description: 'Angular test rules with Vitest and TestBed (components, signals, mocking, async). Use when writing or running tests in Angular.'
---

## Prerequisites

- Project root with `angular.json`; Angular 22.3+ with standalone components
- The `test` target uses the builder `@angular/build:unit-test` (Vitest is its default runner; `ng new` writes it, with `vitest`, `jsdom` and `"test": "ng test"`)
- A project below Angular 22.3 or still on Karma: report it and propose `ng update`; no fallback rules. Karma is deprecated for new projects; migrate with `ng generate @schematics/angular:refactor-jasmine-vitest` (specs) and the `ng update` migration `migrate-karma-to-vitest` (config)

## Test Runner

Defaults below; override: `implementation`.

- **Framework**: Vitest through the builder; `tsconfig.spec.json` has `types: ["vitest/globals"]`
- **Run all**: `<pm> test` (package manager from `detect-techstack`), that is `ng test`
- **Run single**: `ng test --include <path>`; `--filter <name>` narrows by test name
- **Targeted run** (per commit): `ng test --include <paths>` for the spec files of the changed paths; unknown mapping: the project's fast/unit script
- **Coverage**: `ng test --coverage`
- **Browser mode**: `ng test --browsers chromiumHeadless` with `@vitest/browser-playwright`
- **Own Vitest config**: a hand-written root `vitest.config.ts` only through the builder option `runnerConfig`; never run `npx vitest` directly

## Gotchas

- TestBed is zoneless by default: `await fixture.whenStable()` after state changes (`fixture.detectChanges()` for a synchronous pass); `TestBed.tick()` runs pending effects; `TestBed.getLastFixture()` returns the fixture the test created last
- Timers: `vi.useFakeTimers()`, pending work: `await fixture.whenStable()`
- `fakeAsync`/`tick()` only when the project still uses zone.js and loads the polyfill `zone.js/plugins/vitest-patch`
- `rxResource` resolves synchronously when its source does: no wait needed

## Review rules

Bar for a new test: `implementation` `references/test-quality.md`; catalog: `code-review` `references/test-antipatterns.md`. Forms here:

- 🔴 `expect(component).toBeTruthy()` as the only assertion (the generated "should create" test)
- 🔴 Only spy-call assertions (`toHaveBeenCalled…`) on an injected fake
- 🟡 Layout or interaction claimed from static markup or class strings (`classList.contains(…)`)
