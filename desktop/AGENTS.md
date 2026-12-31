# Project guidance

Rules for working on the native desktop app in `desktop/`. Architecture,
project layout, scripts, environment variables, checks, and the live smoke
walkthrough live in [desktop/README.md](./README.md) and
[desktop/docs/PLAN.md](./docs/PLAN.md).

## Product and records

- This app is the native operator surface for events run by a non-profit youth
  organization, used on-site by 1–3 trusted operators. Everyone has access to
  every feature; do not add role-based feature restrictions. It shares the same
  Convex deployment, data, and Better Auth accounts as the Nuxt dashboard in
  the repository root; it is operator-only and does not serve the public
  customer preorder page.
- Stock and money records must be accurate and easy to review. A POS sale is
  committed only at explicit checkout, with stock and money recorded together.
  Before checkout, show items, quantities, total, and stock impact; prevent
  double submission, disable the action while saving, and provide a retry path
  with clear “not committed” feedback when connectivity fails. Keep the
  process-lifetime checkout retry/idempotency token across unconfirmed and
  rejected attempts and across sign-out or session expiry, and keep export task
  callbacks session-scoped.
- Confirm destructive or reconciliation actions with the affected product and
  quantity (sales revert, product delete/bulk delete, form order removal). Keep
  loading, empty, zero, partial, error, and disabled states distinct. Never show
  provisional zero-sales totals before data loads or treat partial paginated
  data as a total; show an error instead when a pagination walk hits its cap.
- Operators need a selected day's sales CSV for reconciliation and stock CSVs
  for all, filtered, or selected rows, plus preorder totals/orders CSVs. Export
  all of them as UTF-8 with BOM to Downloads (home fallback), disable the button
  while generating, show the saved path, and use `sales-YYYY-MM-DD.csv`,
  `stock-YYYY-MM-DD.csv`, `preorder-<form>-YYYY-MM-DD-totals.csv`, and
  `preorder-<form>-YYYY-MM-DD-orders.csv`.
- Live preorder forms read current product prices, so submissions do not need
  price snapshots. Shared Onigiri pricing comes from the
  `productCategoryPricing` row; seed data uses €3. Supply costs are tracked per
  product and per form item and totalled in the preparation view. Expected
  revenue per submission is not tracked. Shared Onigiri price changes always
  show the product and active preorder-form impact before saving and require
  explicit confirmation when an active preorder form exists or the impact count
  is truncated or unavailable, because saving reprices live forms; require an
  explicit regular price (never silently default an empty field) and block
  saving when shared pricing could not be loaded.
- Checkout re-prices against fresh product documents before the mutation and sends
  the confirmed expected total; Convex validates it atomically and rejects a
  mismatch before writing anything. Do not weaken validation, guards, or conflict
  checks to simplify a flow.

## Data maturity

- The shared backend is not in use yet and holds no production data. Do not add
  backfills, migrations, or compatibility shims for legacy rows; dev data may be
  reset or reseeded from the repository root with `bun run seed:dev` or
  `bun run seed:dev:reset` (see root README). When stored data on the dev
  deployment conflicts with the current schema or seed (for example, stale rows
  from an earlier schema), delete the conflicting dev data rather than adding
  migrations or compatibility code; old data has broken Vercel deployments
  before, so keep dev data consistent with the current schema. Ask before
  deleting data on any non-dev deployment.
- Backend schema, Convex functions, and deployment environment live at the
  repository root and are shared with the Nuxt app. This app talks to them
  through the Convex HTTP API and Better Auth; for desktop-scoped tasks, do not
  modify backend code or deployment config unless the task explicitly covers
  both surfaces.

## Scope and checkpoints

Follow the repository-wide scope, approval, commit, and reporting rules in
[../AGENTS.md](../AGENTS.md#scope-and-checkpoints). For desktop work, report
the Cargo checks run alongside the required branch, worktree, commit, and
uncommitted-file details.

## Interface

- Keep the interface in English; do not add localization infrastructure unless
  requested. Use concise, descriptive copy, clear status/error feedback, and
  make the next action and system state clear.
- This is a native desktop operator app targeting Windows/Linux, developed and
  verified on Linux. Design for a typical desktop window; there is no
  tablet/phone or public preorder surface in the native app. Review each page at
  relevant window sizes.
- Prefer GPUI Kit components where adopted: `open_window`/`Root`,
  `Input`/`InputState`, `Button`, `Toggle`, `Tag`, `Checkbox`, and
  `Notification` (use the shared helpers in `src/ui/widgets.rs` and
  `src/app.rs` instead of one-off variants). Ledger cards/tickets, stat cards,
  empty states, banners, and modal overlays remain custom-drawn in
  `src/ui/widgets.rs` and pages; use those shared widgets. Use the palette and
  fonts from
  `src/ui/theme.rs`; `theme::install` maps them onto GPUI Kit's theme so Kit
  controls and custom ledger surfaces stay coherent. Avoid hardcoding new
  palette colors outside the theme. Remaining Kit components (Dialog/
  AlertDialog for modals, Select, DataTable, date pickers, etc.) are known
  follow-ups; adopt them only when a task calls for it.
- Keep feature UI and styling local; pages own layout and shared components own
  their appearance. Extract shared components only when they are genuinely
  reused.
- Avoid decorative, continuously repainting animations. Purposeful success
  feedback is fine. Keyboard shortcuts are optional and must not trap focus.
- When visual polish conflicts with accurate stock or money records, prioritize
  accuracy and call out the tradeoff.
- Before reporting UI work as done, state which surfaces and window sizes (and
  platform) you checked. When screenshots or visual verification are requested,
  include before/after screenshots for UI changes; otherwise state what was not
  verified.

## Tooling

- Use Cargo for builds, tests, and dependency management; keep `Cargo.lock`
  updated and committed. Rust 1.100 or newer is required.
- Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test` before finishing. For faster inner-loop checks, run
  `cargo clippy-fast` (checks the app binary only); Clippy already type-checks,
  so avoid a separate `cargo check` pass. Live verification against the
  configured dev deployment uses the read-only `cargo run --example smoke` and
  the local app launch described in README/PLAN. If a check fails in untouched
  pre-existing code, report it as pre-existing and do not fix unrelated files
  as part of this change. Bun format/lint/test commands do not cover
  `desktop/`.
- Prove behavior directly (repro before/after, running the app, focused test);
  delete temporary repro tests unless they guard a realistic regression, and
  never weaken an assertion to make it pass.
- Stop an app process you started when finished unless the user asked you to
  leave it running.

## Build CPU limit

On machines where the T3 Rust build gate is installed
(`t3-rust-build-gate.service`, with script/config under `~/.local` and `~/.config`),
it pins every thread of `cargo`/`rustc`/build processes in this project to a
share of logical CPUs (default 50%, configurable through `cpu_percent` in
`~/.config/t3-rust-build-gate.json` without restarting; invalid live edits are
ignored). It also pins all `sccache` processes, including the shared daemon, so
other projects routed through it can be capped too. Builds are never paused
when other T3 Code threads run, so leave long builds running. Separately, repo
`desktop/.cargo/config.toml` caps parallel Cargo jobs at 4 for every contributor
and CI, and configures clang/mold with 4 linker threads for x86_64 Linux builds.
Changing `cpu_percent` updates only the gate's process-affinity cap, not those
job counts.

## Setting up a new worktree

A fresh worktree needs `.env`; follow [README.md](./README.md#quick-start).
Copy `.env` from the primary checkout (never commit it) or build it from the
repo root `.env.local` with `./scripts/sync-env.sh` from `desktop/` (or
`./desktop/scripts/sync-env.sh` from the repository root). Never commit
`.env`/`.env.local` or copy `target/` into the repository. Run
`./scripts/shared-target.sh` from `desktop/` to link the gitignored `target/` to
the per-user shared build cache; rerun it if `cargo clean` removed the symlink.

## Shared Convex deployment

- Work against the shared dev deployment from `.env`. Do not run
  `convex deploy`, change production environment variables, or touch production
  data without explicit approval.
- Convex environment changes apply without a redeploy. Keep local app config in
  `.env`; real environment variables override it.
- Non-loopback URLs must use `https://`; plain `http://` is accepted only for
  loopback hosts (`localhost`, `127.0.0.1`, `[::1]`).

## Verifying signed-in surfaces in dev

- Operator screens need a real Better Auth session. Sign in through the dev
  operator login in [README.md](./README.md#quick-start) (`ENABLE_DEV_TOOLS=true`
  and `DEV_AUTH_EMAIL`/`DEV_AUTH_PASSWORD` in `.env`, the same seeded operator
  the Nuxt app uses). Set `ENABLE_DEV_TOOLS`, `DEV_AUTH_EMAIL`, and
  `DEV_AUTH_PASSWORD` on the Convex deployment as well and run
  `bun run seed:dev` to create the operator (see root README); never set
  `ENABLE_DEV_TOOLS` on a production machine or deployment, and never commit
  `DEV_AUTH_PASSWORD` or `.env`.
- The session cookie is persisted under the per-user config directory (`0600`
  on Unix; a newly created directory is `0700`). Use sign-out or remove the
  session file to test a fresh login. Google sign-in also depends on the
  deployment's OAuth/trusted-origin setup described in README; dev operator
  login is the recommended local path.
- The desktop app has no browser surface; verify the native app and the
  read-only smoke example. The smoke example signs in as the dev operator,
  reads data, and signs out; for a session-restore check use
  `cargo run --example smoke -- --keep-session` from `desktop/`.
  Web-surface verification rules live in the root project's
  [AGENTS.md](../AGENTS.md#verifying-signed-in-web-surfaces-in-dev).

## Git

Follow the repository-wide Git rules in [../AGENTS.md](../AGENTS.md#git),
including branch base/naming, push policy, dual-push `origin`, cleanup
exceptions, and worktree constraints.

## Review feedback

Follow [../AGENTS.md](../AGENTS.md#review-feedback). Automated review comments
are advisory and out-of-scope suggestions belong in the final note.

## Delegation

Follow [../AGENTS.md](../AGENTS.md#delegation), including the authoring agent's
council review for its own change.
