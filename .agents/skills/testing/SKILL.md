---
name: testing
description: 'Run and extend the Bun + convex-test suite, the Vitest edge-runtime check, Nuxt/Vue test conventions, and Rust desktop tests, applying the proof-vs-permanent-tests bar.'
---

# Testing

## Setup

- Default runner: `bun test` (Bun 1.5). It runs `convex-test` in memory and
  needs no deployment, no `.env.local`, and no network.
- `convex-test` runs Convex queries and mutations in memory. Bun 1.5's Vitest
  compatibility handles `import.meta.glob` and the `"vitest"` module API, so
  Convex tests need no hand-built module map.
- Runtime-fidelity check: `bun run test:edge` runs the Convex tests under
  Vitest (`vitest.config.ts`: `environment: "edge-runtime"`,
  `server.deps.inline: ["convex-test"]`). The edge-runtime V8 isolate is closer
  to Convex's default runtime than Bun's JSC, so Node-only globals or imports
  that would break on deploy fail here.
- Nuxt/Vue tests belong to Vitest: Vue SFCs need Vite transforms that
  `bun test` does not provide. Name them `*.nuxt.test.ts`; `bunfig.toml`'s
  `test.pathIgnorePatterns` keeps `bun test` from picking them up, and
  `bun run test:nuxt` runs them through `vitest.nuxt.config.ts`
  (`@vitejs/plugin-vue` + happy-dom, kept separate from the edge-runtime
  config). Place them under `test/nuxt/` so Nuxt's app scanners do not treat
  them as app middleware/components, and stub Nuxt auto-imports/components
  they touch instead of booting a full Nuxt app.
- `convex/test.setup.ts` exports the lazy module map passed to
  `convexTest(schema, modules)`.
- Native desktop tests use Cargo from `desktop/`: `cargo test` runs the Rust
  unit tests in `src/`, and `cargo fmt --check` plus
  `cargo clippy --all-targets -- -D warnings` are required checks. Bun's
  format/lint configs ignore `desktop/`, so Bun checks do not cover Rust.
  Live native checks need `desktop/.env` from
  `./desktop/scripts/sync-env.sh` and the seeded dev operator.

## Running

- Fast suite: `bun run test`
- One file: `bun run test convex/transactions.test.ts`
- One test: `bun run test -t "replaying a checkoutId"`
- Convex under edge runtime: `bun run test:edge`
- Nuxt/Vue tests (happy-dom): `bun run test:nuxt`
- Desktop Rust suite: `cd desktop && cargo test`
- Desktop lint/format: `cd desktop && cargo fmt --check && cargo clippy --all-targets -- -D warnings`
- Desktop live read-only smoke (signs in/out): `cd desktop && cargo run --example smoke`

## Extending

- Co-locate Convex tests as `convex/<module>.test.ts`; import `api` from
  `./_generated/api`, `schema` from `./schema`, and `modules` from
  `./test.setup`.
- Pure TypeScript tests can also use `bun test`; Vue/Nuxt tests follow the
  `*.nuxt.test.ts` Vitest convention above and run via `bun run test:nuxt`.
  Mount components with Vue directly (or add a test-utils dependency with the
  first mounting test) and use `vi.stubGlobal` (or explicit imports) for Nuxt
  auto-imports instead of booting Nuxt.
- Seed through the app's own mutations/queries where practical (for example
  `api.preorders.createForm`); use `t.run((ctx) => ctx.db.insert(...))` for
  fixtures the API cannot create.
- Call functions as an operator with `t.withIdentity({ subject, name })`, and
  without an identity when proving unauthenticated access is refused.
- Assert both the returned values and the database state via `t.run`, including
  the negative case: a rejected request must leave stock, sales, and totals
  unchanged.
- Desktop Rust tests live beside their modules under `desktop/src/` as
  `#[cfg(test)]` tests; keep the same proof bar. For native UI changes, launch
  the app from `desktop/` as described in `desktop/README.md` (no browser
  surface) and state which pages and window sizes were checked.

## Proof vs permanent tests

- Permanent tests guard stated invariants that a realistic change could break:
  checkout idempotency (`checkoutId` replay), stock/money accuracy, atomic
  rejects, revert restores stock, anonymous preorder submit idempotency, and
  removal totals.
- Keep only tests that would catch a realistic regression. Skip trivial
  getters, pure formatting, generated-output snapshots, and framework plumbing;
  fold overlapping cases into one focused test.
- For narrow fixes and UI polish, direct proof (repro before/after or running
  the app) is enough. Delete temporary repro tests unless they clear this bar.
  Native UI verification follows `desktop/AGENTS.md`: run the app or smoke
  example for direct proof, and keep Rust unit tests only when they guard a
  realistic regression.
- Never weaken an assertion to make it pass: a failing negative assertion is a
  real defect in the function, not the test.
