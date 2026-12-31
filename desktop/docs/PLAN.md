# Native Otaku Dashboard — Plan (GPUI)

## Goal

Replace the Rust browser surface with a **native desktop operator app** for Windows/Linux,
sharing the existing Convex data and Better Auth accounts with the Nuxt deployment.
Operator-only scope: no customer-facing public preorder page in the native app.

## Decisions

- **Stack:** GPUI 0.3.0 + GPUI Kit 1.2.0 (`gpui-kit`), Rust 1.100+.
  - The earlier Rust web prototype (Axum + Askama) was removed from history and tags.
  - GPUI was chosen over the web surface because the user wanted a real native program.
  - Rust stable was updated from 1.99.1 to 1.100.1 because GPUI 0.3.0 requires it.
- **GPUI Kit:** adopted for initialization, bundled assets/theme, `open_window` (which
  wraps the view in Kit's `Root`), text inputs (`Input`/`InputState`), buttons, filter
  toggles, tags/badges, checkboxes, and notifications. `src/ui/theme.rs` maps the
  ledger palette/fonts onto Kit's semantic and component tokens through
  `theme::install`. Ledger cards/tickets, stat cards, empty states, banners, and modal
  overlays remain custom-drawn; Kit dialogs/selects/date pickers/tables are still
  follow-ups.
  Rationale: GPUI Kit 1.2.0 pins GPUI 0.3.0 and replaces the riskiest hand-rolled
  controls while keeping the ledger look.
- **Auth:** native app talks to Better Auth directly.
  - Dev operator: email/password env credentials → captured session cookie → Convex JWT.
  - Google: system browser + loopback-only OTT callback with random `state` verification
    (`http://localhost:3000/native/callback` by default; deployment must trust the origin
    via `ENABLE_DEV_AUTH_ORIGINS=true` or `AUTH_ALLOWED_HOSTS`) → cookie → JWT, with a
    cancel control while waiting.
  - Session cookie persisted in the user config directory with 0600 permissions on Unix;
    a newly created config directory is 0700. Sign-out clears local state immediately and
    sends the remote sign-out on the background executor. Non-loopback URLs require HTTPS.
  - Passkeys: not native (browser WebAuthn); use the web surface if needed.
- **Scope:** operator-only desktop app. Forms still copy public preorder links using a
  configurable web base URL (`PREORDER_PUBLIC_URL`), but the native app does not serve the
  customer-facing page. Convex functions/schema/env are not modified.
- **Atomic mutation guards:** checkout sends a confirmed `expectedTotal` that Convex
  validates before writing; product updates require `expectedUpdatedAt` (and
  `expectedAmount` when stock changes); product and preorder-form creation use client
  `createToken` idempotency keys with fingerprints so unchanged retries do not insert
  duplicates.
- **Build CPU limit:** `t3-rust-build-gate.service` pins every thread of
  `cargo`/`rustc`/build processes to ~50% of logical CPUs (configurable live in
  `~/.config/t3-rust-build-gate.json`) instead of pausing them while another T3
  Code thread is running; all `sccache` processes, including the shared daemon,
  are pinned too. Repo `desktop/.cargo/config.toml` separately caps Cargo
  parallelism at 4 jobs and mold at 4 threads for contributors and CI; live
  `cpu_percent` changes only the gate's affinity cap.
- **Packaging:** Linux AppImage targeting Arch x86_64 (staged AppDir, embedded fonts/logo,
  pinned checksum-verified appimagetool, `SOURCE_DATE_EPOCH` from git) and Windows x86_64
  MSI via WiX v5 + GitHub Actions Windows runner (static MSVC CRT, Start Menu shortcut,
  env example + README installed). Installers never ship `.env`; the app defaults to the
  production deployment and release builds load `otaku-dashboard.env` overrides from the
  per-user config directory or portable next-to-exe paths (debug builds also read the
  working directory). No Ubuntu/deb or macOS packaging;
  auto-update and code signing are follow-ups.

## Modules

- `core/`: config, blocking Convex/Better Auth client, session persistence, models,
  integer-cent formatting/cart math, CSV export.
- `ui/`: GPUI Kit input wrapper, theme palette, custom ledger widgets.
- `pages/`: dashboard, inventory, POS, sales, preorder forms (operator).
- `app.rs`: auth state, navigation, 5-second polling loop, login/shell, toasts.
- `main.rs`: GPUI Kit init, fonts, assets, window open through Kit `Root`.

## Milestones / status

1. Replace the earlier Rust web prototype with a native app; remove the prototype from the repository — done.
2. Update Rust toolchain to 1.100.1 — done.
3. Core layer + native auth + all operator screens — written; `cargo check` passes.
4. Switch UI foundation to GPUI Kit (inputs/buttons/shell) — migrated; compile check
   passes with gpui-kit 1.2.0.
5. Build, launch, visually verify, functional smoke-test against the live dev deployment,
   fix findings — done on Linux/Wayland (dev login, saved-session restore, inventory
   create/edit/delete, shared pricing panel, POS cart/helper toggle/checkout, sales
   receipts/CSV/revert, forms list/review/builder/copy link/exports; sign-out).
   Fixed: field layout in modals, POS helper-price text wrapping, sales header overflow
   at narrow widths, revert-modal text wrapping, modal height for the product form.
6. Theming pass (optional follow-up), README/docs, cleanup old web files, tests/clippy,
   commit — done (fmt, clippy -D warnings, unit tests covering cart, config, auth
   callbacks, session storage, CSV export, formatting/CSV escaping, POS/sales page
   helpers, checkout request body, and theme tokens, plus the `sync-env.sh`
   integration test and live smoke example; GPUI rendering and modal/network flows
   are not unit-tested).
7. Council review (Luna + Haiku) of the native app — done; fixes applied for loopback-only
   Google callback binding + random `state`, HTTPS for remote URLs, config Debug redaction,
   async sign-out + sign-out blocked mid-checkout, sales/forms stale-response races,
   Onigiri shared-price failure/default handling, keeping checkout retry tokens on rejected
   attempts, (re)scrollable product modal, past-close Enable guard, remote sign-out for
   rejected/banned logins, session temp-file/dir hardening, smaller default window, docs
   accuracy, and safe `sync-env.sh` quoting.
8. GPUI Kit component/theming pass — aligned Kit palette/fonts with the ledger theme and
   migrated buttons, filter/category toggles, tags/badges, checkboxes, and toast
   notifications to Kit components. Ledger cards/tickets, stat cards, empty states,
   banners, and modal overlays remain custom-drawn; Kit Dialog/AlertDialog/Select/
   DataTable/date pickers remain follow-ups.
9. Packaging/installers: Arch AppImage + Windows MSI scripts, CI workflow (Linux
   fmt/clippy/test checks gate packaging on manual dispatch and `desktop-v*` tags), runtime env
   loading from the user config dir, embedded logo/icon; local checks pass, the AppImage
   was built/verified locally, and both installers have built successfully in CI.

## Verification

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; the
  `Desktop installers` workflow runs the same Linux checks before packaging.
- Launch native app on the local Wayland session, screenshot, verify login/dashboard/
  inventory/POS/sales/forms and key interactions against the dev Convex deployment.
- The read-only smoke example signs in as the dev operator, reads data, and signs
  out; for a session-restore check run `cargo run --example smoke -- --keep-session`
  from `desktop/`.

## Out of scope / follow-ups

- Public customer preorder page in native app (web companion only via copied link).
- Passkey native support and production multi-origin auth backend changes.
- Google OAuth client redirect-URI registration for the Convex site callback (external
  Google Cloud Console step; see README). Dev operator login and trusted-origin auth
  setup are verified working.
- Auto-update and code signing (installers/AppImage/MSI are set up; see README). macOS
  and Ubuntu/deb packaging are out of scope.
- Checkout retry tokens are in-memory/in-session only; losing the process discards them.
- Council follow-ups left for later: polling cost/caching (products/pricing-impact every
  5 s) and startup retry after a network failure restoring a saved session.
- Unit-test gaps: GPUI rendering and modal/network-backed page flows have no unit tests;
  pure page helpers, CSV export (`core/export.rs`), and `sync-env.sh` are covered.
