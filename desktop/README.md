# Otaku Dashboard — Native Desktop (Rust + GPUI)

A native desktop operator app for Anitoria Trier event operations, built in Rust with
**GPUI 0.3** and **GPUI Kit 1.2**. It lives in `desktop/` alongside the Nuxt
dashboard at the repository root and shares the **same Convex deployment, data, and
Better Auth accounts**, so both surfaces work from one ledger.

The earlier Rust browser prototype and its history/tag were removed once the native
app replaced it.

## Scope

Operator-only desktop app:

- Sign in with the seeded dev operator or Google via the system browser.
- Dashboard: today’s revenue, completed sales, items sold, recent sales, inventory
  snapshot.
- Inventory: search, supplier/category/stock filters, sort, selection, create/edit/delete
  (single and bulk), shared Onigiri pricing with impact, CSV exports to Downloads.
- Point of sale: category filters, helper pricing, cart with stock impact, fresh server
  quote, explicit confirmation, expected-total check, idempotent checkout, in-session
  interrupted checkout recovery, duplicate-safe retry.
- Sales: day navigation, receipts, totals, revert with confirmation and stock restore,
  CSV export to Downloads.
- Preorder forms: create forms with a menu builder, enable/disable, copy public link,
  prep totals, supply cost summary with per-form item supply-cost editing (including
  clear-to-unknown), submitted orders, order removal, totals/orders CSV exports. The
  customer-facing `/preorder/<slug>` page itself is **not** part of the native app; the
  app copies links for the existing web surface (configured by `PREORDER_PUBLIC_URL`).
- Appearance: header **Theme** picker offering Ticket / print, Phantom · Bold,
  Phantom · Calm, and Nuxt UI default, with System / Light / Dark appearance.
  Preferences persist in `appearance.conf` under the per-user config directory;
  colors and fonts are generated from `../design/tokens.json`.

## Stack

- **GPUI 0.3.0 + GPUI Kit 1.2.0** (pins GPUI 0.3.0), native Windows/Linux/macOS
  rendering. Targets Windows/Linux; developed and verified on Linux.
- **GPUI Kit** provides app initialization, bundled assets/theme, `open_window` (which
  wraps the view in Kit’s `Root`), text inputs (`Input`/`InputState`), buttons,
  filter toggles, tags/badges, checkboxes, and notifications. `theme::install`
  maps the ledger palette and fonts onto Kit’s semantic/component tokens. Ledger
  cards/tickets, stat cards, empty states, banners, and modal overlays stay
  custom-drawn; Kit dialogs/selects/date pickers/tables are not adopted yet.
- **Convex HTTP API** for reads/writes; **Better Auth** endpoints on the Convex site for
  native login and cookie → JWT exchange. No Convex functions, schema, or deployment
  changes are required for dev operator login; Google sign-in needs the external OAuth
  client redirect URI and deployment trusted-origin settings described below.
- Blocking `reqwest` calls run on GPUI’s background executor; UI state updates on the
  foreground thread.

## Requirements

- **Rust 1.100 or newer** (GPUI 0.3.0 uses `str::trim_prefix` stabilized in 1.100).
  This machine was updated to Rust 1.100.1.
- Linux: GPUI native dependencies (X11/Wayland dev packages, graphics driver), as listed
  in the GPUI installation docs. Windows: MSVC C++ Build Tools + Windows SDK.
- For local dev against the shared dev deployment, access to the repo root
  `.env.local`. Normal builds use the built-in production deployment.
- A free loopback port for Google native sign-in (default `3000`).

## Quick start

```sh
# From desktop/ (or run ./desktop/scripts/sync-env.sh from the repo root).

# Run the native desktop app. It connects to the production backend by default.
cargo run

# Local development against the shared dev deployment: build the gitignored
# .env from the repo root .env.local (needs python3; secrets are hidden from
# output), then run cargo run.
./scripts/sync-env.sh
```

On the login screen, click **Continue as dev operator** when `ENABLE_DEV_TOOLS=true` and
`DEV_AUTH_EMAIL` / `DEV_AUTH_PASSWORD` are set on the Convex deployment and in `.env`
(the same seeded dev operator the Nuxt app uses; run `bun run seed:dev` from the repository
root to create it, and see root README "Convex deployment environment" for the deployment
variables). The session cookie is saved under the per-user config directory
(`~/.config/otaku-dashboard/session.json` on Linux, `%APPDATA%`-equivalent on Windows) so
the next start restores the session automatically.

### Environment

All deployment variables are optional: without them the app uses the production
deployment that backs the web app (`https://accomplished-horse-719.convex.cloud`,
`https://accomplished-horse-719.convex.site`, site origin `https://www.lilbitgay.de`).
Set them only to override the deployment (for example, local dev). When `CONVEX_URL`
overrides the backend, `AUTH_ORIGIN` and `PREORDER_PUBLIC_URL` default to the old
`http://localhost:3001` dev origin unless `SITE_URL` or the variables themselves are set.

| Variable | Purpose |
| --- | --- |
| `CONVEX_URL` | Convex deployment URL (`https://….convex.cloud`); default `https://accomplished-horse-719.convex.cloud`. |
| `CONVEX_SITE_URL` | Convex HTTP site URL (`https://….convex.site`) for Better Auth; default `https://accomplished-horse-719.convex.site` (derived from an explicit `.convex.cloud` `CONVEX_URL` when unset). |
| `AUTH_ORIGIN` | Trusted Better Auth origin used for server-side auth calls; default `SITE_URL` / `https://www.lilbitgay.de` (or `http://localhost:3001` when `CONVEX_URL` is overridden). |
| `PREORDER_PUBLIC_URL` | Base URL used when copying a preorder form’s public link; default `SITE_URL` / `https://www.lilbitgay.de` (or `http://localhost:3001` when `CONVEX_URL` is overridden). |
| `NATIVE_AUTH_CALLBACK_URL` | Loopback HTTP URL the native Google flow listens on; default `http://localhost:3000/native/callback`. Host must be `localhost`, `127.0.0.1`, or `[::1]`. |
| `ENABLE_DEV_TOOLS`, `DEV_AUTH_EMAIL`, `DEV_AUTH_PASSWORD` | Dev operator login. Never set these on a production machine; disabled when `AUTH_ORIGIN` is `lilbitgay.de` or a subdomain, or when `CONVEX_URL`/`CONVEX_SITE_URL` point at the production deployment. |
| `OTAKU_CONFIG_DIR` | Optional override for the session storage directory. |

`.env` and `.env.local` are gitignored. Installed (release) builds also read
`otaku-dashboard.env` from the per-user config directory
(`~/.config/otaku-dashboard/` on Linux, `%APPDATA%\otaku-dashboard\` on Windows), then
next to the executable; debug builds additionally read the working directory and its
parents first. See [Packaging and installers](#packaging-and-installers). Real environment
variables override env files. Non-loopback URLs must use `https://`; plain `http://` is
accepted only for loopback hosts (`localhost`, `127.0.0.1`, `[::1]`).

## Native auth model

Unlike the web app, the native app talks to Better Auth directly (no browser cookies in
an embedded webview) and captures the first-party session cookie itself:

- **Dev operator:** `POST {CONVEX_SITE_URL}/api/auth/sign-in/email` with the env
  credentials; captures `Set-Cookie`; exchanges the cookie at
  `GET /api/auth/convex/token` for a Convex JWT; loads `auth:getCurrentUser`; persists the
  cookie (file mode `0600` on Unix; a newly created config dir is `0700`) in the app config
  directory. Rejected/banned accounts are signed out remotely as well as locally.
- **Google:** opens Google in the system browser. The app listens only on a loopback
  callback (`http://localhost:3000/native/callback` by default), asks Better Auth for the
  Google redirect URL with that callback plus a random `state` query parameter, and
  requires that exact `state` on the incoming callback before accepting the `ott`
  one-time token (or error). The `ott` is verified server-side at
  `/api/auth/cross-domain/one-time-token/verify`, then the session cookie is captured and
  exchanged for a JWT. A **Cancel Google sign-in** button is shown while waiting.
  - The callback origin must be trusted by the Convex auth deployment. That requires
    `ENABLE_DEV_AUTH_ORIGINS=true` on the deployment (or the origin listed in
    `AUTH_ALLOWED_HOSTS`) in addition to the dev site origin; do not assume
    `http://localhost:3000` is trusted without checking that deployment setting.
  - The callback URL must be free (another app on port 3000 will block it; set
    `NATIVE_AUTH_CALLBACK_URL` to a free trusted loopback origin if needed).
- **Sign out** clears local state and the saved cookie immediately, then sends
  `/api/auth/sign-out` on the background executor (best-effort) and returns to the
  sign-in screen. Sign-out is blocked while any mutation (checkout, product/pricing
  save or delete, sale revert, preorder form save/toggle/removal) is in flight, and
  session-scoped callbacks discard late responses after sign-out or auth expiry so an
  old request cannot touch a newer session.
- **Session expiry:** Convex “not authenticated” responses trigger one token refresh; if
  the cookie is also rejected, the app returns to sign-in with a clear message.
- **No passkey button in the native app:** WebAuthn platform prompts are a browser API;
  use the existing web surface for passkey sign-in if needed.

### Google sign-in setup needed on the shared dev deployment

Better Auth runs on the Convex site, so the native app asks it directly for a Google
URL whose redirect URI is
`https://amiable-emu-392.convex.site/api/auth/callback/google`. Clicking Google in the
native app reaches Google, but the **current shared dev deployment's Google OAuth
client** rejects that callback with `redirect_uri_mismatch`: the client has the web
app's callback URIs registered, not the Convex site callback used by direct/native
auth. That is external OAuth configuration shared with the Nuxt app, not a native
code issue. (Verified on 2026-12-24: the shared dev deployment already has
`ENABLE_DEV_AUTH_ORIGINS=true`, `SITE_URL=http://localhost:3001`, and the loopback
origin `http://localhost:3000` is accepted, so no Convex deployment env change is
needed for the default callback.)

To enable Google login:

1. In Google Cloud Console → APIs & Services → Credentials → the OAuth 2.0 client used
   by the deployment’s `GOOGLE_CLIENT_ID`, add
   `https://amiable-emu-392.convex.site/api/auth/callback/google` as an Authorized
   redirect URI (or set a Google client ID/secret on Convex whose client authorizes
   it). This is the one remaining required step and needs Google Cloud Console access.
2. For any other deployment/machine, ensure the `NATIVE_AUTH_CALLBACK_URL` origin is
   trusted by the auth deployment (`ENABLE_DEV_AUTH_ORIGINS=true` with the default dev
   host, or the host:port in `AUTH_ALLOWED_HOSTS`). Also keep `AUTH_ORIGIN` set to a
   trusted origin for the desktop’s server-side Better Auth calls
   (`scripts/sync-env.sh` sets it from `SITE_URL`; default `http://localhost:3001`).
3. Keep port 3000 free while signing in, or set a free loopback
   `NATIVE_AUTH_CALLBACK_URL` whose origin is trusted. The callback listener uses both
   IPv4 and IPv6 loopback when the URL host is `localhost`.

Dev operator login works independently of Google and is the recommended local path.

## Data and sync

- All reads fetch complete datasets by walking pagination until `isDone`; if a walk hits
  its page cap without finishing, the page shows an error instead of partial totals.
  Multi-page product walks deduplicate by `_id` and retry unless a clean follow-up walk
  returns the same ID set, so concurrent renames or category edits that shift page
  boundaries are detected and retried.
- Active page data refreshes every 5 seconds while signed in (dashboard, inventory when no
  modal is open, POS when no confirmation is open, sales when no revert is open, forms
  when no builder/removal is open).
- Checkout and preorder mutations are always validated on Convex. The native cart keeps
  prices in integer cents, re-prices against fresh product documents before checkout, and
  sends the confirmed expected total; Convex rejects a mismatch atomically before writing.
- Shared Onigiri pricing: an empty regular price is rejected (never silently defaulted),
  and saving an Onigiri product is blocked if shared pricing could not be loaded.
  Shared price changes show the product and active preorder-form impact, refresh it
  before saving, and require explicit confirmation when an active preorder form exists
  or the impact count is truncated or unavailable, because saving reprices live forms.
- CSV exports are written with UTF-8 BOM to the user’s Downloads folder (falling back to
  home): `stock-YYYY-MM-DD.csv`, `sales-YYYY-MM-DD.csv`,
  `preorder-<form>-YYYY-MM-DD-totals.csv`, `preorder-<form>-YYYY-MM-DD-orders.csv`.
  Existing files are not overwritten; a numeric suffix (`-2`, `-3`, …) is inserted
  before `.csv` when the filename is already taken. A toast shows the saved path.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Fast inner-loop Clippy check (app binary only; use --all-targets before finishing):
cargo clippy-fast

# Live read-only core smoke test against the configured deployment:
cargo run --example smoke
```

## Packaging and installers

Packaging scripts live in `scripts/` and write artifacts to `desktop/dist/` (gitignored).
`.github/workflows/desktop-installers.yml` runs `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings`, and `cargo test --locked` in a Linux
checks job on pull requests touching the desktop app (including `tests/`, `examples/`,
`docs/`, `AGENTS.md`/`CLAUDE.md`, and shared `design/tokens.json`/`design/generate.ts`
or the shared `convex/` backend) and pushes to `main`. Packaging only runs on manual
dispatch and `desktop-v*` tags; it waits for the checks job, uploads the AppImage and MSI
as workflow artifacts, and tag pushes create or update a draft GitHub release with both
artifacts.

Installers never bundle `.env` or credentials. Installed builds use the built-in
production deployment by default, so no env file is required. To override it, release
builds load env files from the per-user config directory, then the executable directory
and up to two parent directories; debug builds also check the working directory and its
parents first. Within a directory the accepted names are `.env`, `.env.local`, and
`otaku-dashboard.env`; later values only fill variables that are still unset, and real
environment variables win over file values. To override, copy the shipped
`otaku-dashboard.env.example` (in the AppImage docs directory or
`Program Files\Otaku Dashboard\` for the MSI) to:

- Linux: `~/.config/otaku-dashboard/otaku-dashboard.env` (`chmod 600`)
- Windows: `%APPDATA%\otaku-dashboard\otaku-dashboard.env`

Fill in `CONVEX_URL` and `CONVEX_SITE_URL` (dev-only login variables only where intended;
never set `ENABLE_DEV_TOOLS` on a production machine or deployment). The macOS app is out
of scope; there is no Ubuntu/deb packaging.

### Linux: AppImage (Arch Linux x86_64)

Build on Arch Linux (or the Arch CI container) with Rust 1.100+ (rustup) and the build
dependencies used by CI:

```sh
sudo pacman -S --needed base-devel clang mold pkgconf curl \
  fontconfig freetype2 wayland wayland-protocols libxkbcommon libxkbcommon-x11 \
  libx11 libxcb xcb-util-cursor xcb-util-wm xcb-util-renderutil \
  libxcursor libxi libxrandr libglvnd mesa vulkan-icd-loader vulkan-headers
```

From `desktop/`:

```sh
./scripts/package-linux-appimage.sh
# -> dist/otaku-dashboard-0.2.0-x86_64.AppImage
```

The script runs `cargo build --release --locked`, stages the release binary with embedded
fonts/logo, the icon and desktop entry, README, env example, the AGPL license text, and
font licenses, then runs a pinned, checksum-verified `appimagetool` and AppImage type2
runtime (cached under `~/.cache/otaku-dashboard/tools/`). `SOURCE_DATE_EPOCH` defaults to
the current git commit timestamp (or must be set explicitly when git metadata is
unavailable); rebuilding with
the same Arch package snapshot and toolchain produces identical bytes (the script prints
the SHA-256). CI uses a dated Arch container image but runs `pacman -Syu`, so CI rebuilds
over time can pick up newer Arch packages rather than preserving one package snapshot.
`SKIP_BUILD=1` reuses `target/release/otaku-dashboard`, `OTAKU_BINARY=/path` overrides the
binary, `APPIMAGETOOL=/path` overrides the packager, and `APPIMAGE_RUNTIME_FILE=/path`
overrides the pinned runtime.

Install/run:

```sh
chmod +x otaku-dashboard-0.2.0-x86_64.AppImage
./otaku-dashboard-0.2.0-x86_64.AppImage
```

Move it to `~/Applications` or integrate it with AppImageLauncher if you want a menu entry;
without FUSE run it with `--appimage-extract-and-run`. It uses the host Arch system
libraries (X11/Wayland, graphics driver), connects to the production backend by default,
and reads overrides from `~/.config/otaku-dashboard/otaku-dashboard.env` when present.

### Windows: MSI (x86_64)

Build on Windows x64 (WiX v5 does not build MSI on Linux; use a Windows machine or the CI
runner) with Rust 1.100+ (MSVC toolchain, Visual Studio C++ Build Tools and Windows SDK),
.NET 8, and WiX Toolset v5:

```powershell
dotnet tool install --global wix --version 5.0.2
wix extension add --global WixToolset.UI.wixext/5.0.2
cd desktop
.\scripts\package-windows.ps1
# -> dist\otaku-dashboard-0.2.0-x86_64.msi
```

The script runs `cargo build --release --locked`, embeds the app icon and version resource
via `build.rs` (`assets/icon.ico`), and builds a per-machine MSI with a Start Menu shortcut,
Add/Remove Programs entry, `Program Files\Otaku Dashboard` install folder,
`otaku-dashboard.env.example` and README, and `licenses` (`LICENSE.rtf` and
`AGPL-3.0-or-later.txt` for the AGPL, plus the bundled font OFL texts). The MSVC target
statically links the C runtime so
no VC++ redistributable is required. Build inputs are pinned (Rust 1.100.1, locked Cargo
deps, WiX 5.0.2); MSI/CAB metadata includes build timestamps, so Windows artifacts are not
claimed bit-for-bit reproducible. `-SkipBuild` reuses `target\release\otaku-dashboard.exe`;
`OTAKU_BINARY` overrides the binary.

Install by double-clicking the MSI (accept the UAC prompt), then launch **Otaku Dashboard**
from the Start Menu. It connects to the production backend by default; create
`%APPDATA%\otaku-dashboard\otaku-dashboard.env` only to override the deployment as
described above. Uninstall through Settings → Apps.

### Auto-update, code signing, and release follow-ups

Neither auto-update nor code signing is wired in yet; both are deliberately follow-ups
until signing keys/hosting are available:

- **Auto-update:** the app has no updater, update feed, or self-replacement code. The
  `desktop-v*` workflow builds versioned artifacts and a draft GitHub release that a future
  updater can consume, but adding an updater needs a signed manifest/feed, a verification
  key, and careful platform-specific replacement (AppImage file swap / MSI major upgrade).
- **Code signing:** the Windows exe and MSI are unsigned, so SmartScreen will show an
  unknown publisher until a certificate or Azure Trusted Signing hook signs both after
  the build; the AppImage is unsigned as well (a later release job can add a minisign/GPG
  signature). MSI properties and the stable UpgradeCode are ready for signed upgrades.

## Faster builds

- On Linux x86_64, `.cargo/config.toml` links with `clang` + `mold` and the
  `dev` profile keeps line tables only for the app and no debug info for
  dependencies.
- Run `./scripts/shared-target.sh` from `desktop/` after creating a worktree to
  symlink the gitignored `target/` to the per-user shared cache at
  `~/.cache/otaku-dashboard/desktop-target` (or under `$XDG_CACHE_HOME`). Cargo
  serializes builds that share the cache. Note that `cargo clean` removes only
  the symlink; delete the shared cache contents manually for a full clean, then
  rerun the script.
- `cargo clippy` is faster than full test/app builds for quick edit loops,
  and it already type-checks, so a separate `cargo check` pass is redundant.
  Use `cargo clippy-fast` while iterating to skip the duplicate test-harness and
  example checks; run `cargo clippy --all-targets -- -D warnings` before
  finishing.

## Known limits / follow-ups

- **Passkey sign-in** is not available natively (see above).
- **Production Google** needs the loopback callback origin (`http://localhost:3000` by
  default) to be trusted by the production auth deployment; the deployment's allowed
  hosts currently exclude loopback origins when the site is production, and that backend
  config change is intentionally out of scope. The built-in production backend defaults
  therefore only make the backend URLs work out of the box; Google sign-in may still be
  rejected until the deployment trusts the callback origin, and dev operator login stays
  disabled on production as intended.
- **Theming / Kit adoption:** the app aligns GPUI Kit’s theme with the ledger palette and
  uses Kit for init, assets/theme, `open_window` (`Root` wrapper), text inputs, buttons,
  filter toggles, tags/badges, checkboxes, and notifications. Ledger cards/tickets,
  stat cards, empty states, banners, and modal overlays remain custom-drawn; Kit
  dialogs/selects/date pickers/tables are still follow-ups.
- **Checkout retry recovery is per process:** idempotency tokens are kept in memory per cart
  signature across unconfirmed and rejected attempts, and removed only when that cart is
  confirmed. They survive sign-out and session expiry so an unconfirmed checkout cannot be
  duplicated after signing back in; unconfirmed carts stay listed with a **Restore cart**
  action so they can be resolved safely even after another sale. Losing the process (or
  restarting) discards the tokens; check Sales records before rebuilding an unconfirmed cart
  in a new process. Sign-out is blocked while checkout or any other mutation is in flight.
- **Inventory edit race:** the `updatedAt` guard and stock changes are enforced atomically
  in `products:update` (expected `updatedAt` and `expectedAmount` preconditions), so a
  concurrent sale or edit is rejected instead of silently overwritten.
- **Preorder forms:** the native app manages forms and copies public links; it does not
  serve the public customer page itself. Preorder quick-create-product convenience from
  the web builder is not duplicated—create menu products in Inventory first.
- **Auto-update and code signing** are not set up yet. Linux AppImage (Arch x86_64) and
  Windows MSI installers are scripted and built in CI; see
  [Packaging and installers](#packaging-and-installers). macOS packaging and Ubuntu/deb
  packaging are not provided.
- **Legal pages** are not included in the native app; any legal pages remain on the
  web surface (none are currently published).

## License

Copyright (C) 2026 Oliver Sader.

Otaku Dashboard is free software licensed under the GNU Affero General Public License,
version 3 or (at your option) any later version (`AGPL-3.0-or-later`). The full license text
is in `LICENSE` at the repository root; both installers bundle it as
`licenses/AGPL-3.0-or-later.txt`.

The Anitoria Trier e.V. name and logo, including the logo and logo-derived icon images
under `desktop/assets/` (`logo-192.png`, `icon.ico`) and `public/` at the repository root,
are excluded from the AGPL license and remain the property of Anitoria Trier e.V. The AGPL
grants no rights to reuse them. Bundled fonts remain under the SIL Open Font License; their
license texts are in `desktop/assets/fonts/` in this repository and `licenses/OFL-*.txt`
in the installers.

## Project layout

```text
src/main.rs                 GPUI Kit bootstrap, fonts, theme install, window via open_window/Root
src/app.rs                  AppRoot: auth state, navigation, polling loop, login/shell UI
src/core/config.rs          env config, dev-login gate, session path
src/core/convex.rs          Better Auth native flows + Convex HTTP client + fetchers
src/core/cart.rs            cart merge/price/overflow-safe integer-cent math
src/core/export.rs          UTF-8 BOM CSV writer to Downloads
src/core/format.rs          de-DE money, Europe/Berlin dates, CSV escaping, helpers
src/core/models.rs          Convex document/response models
src/core/session_store.rs   0600 session cookie persistence (0700 new config dir)
src/pages/dashboard.rs      overview + quick cards + recent sales + inventory stats
src/pages/inventory.rs      inventory table, filters, modals, pricing, CSV
src/pages/pos.rs            cart, helper pricing, quote/confirm overlay, checkout
src/pages/sales.rs          day navigation, receipts, revert overlay, CSV
src/pages/forms.rs          form cards, builder, review/prep totals, orders, exports
src/ui/input.rs             GPUI Kit InputState helpers/wrapper
src/ui/theme.rs             ledger palette/fonts + GPUI Kit theme mapping
src/ui/widgets.rs           shared Kit-backed buttons/toggles/tags + ledger cards/banners
assets/                     bundled logo/icon + Bricolage Grotesque/DM Mono TTFs
build.rs                    embeds Windows icon/version resource (Windows targets)
packaging/linux/            AppRun + desktop entry for the AppImage
packaging/windows/          WiX MSI source + license RTF
scripts/sync-env.sh         build .env from the repo root .env.local
scripts/package-linux-appimage.sh  build Arch x86_64 AppImage into dist/
scripts/package-windows.ps1        build Windows x86_64 MSI into dist/
docs/PLAN.md                native implementation plan and decisions
```

The Nuxt app and Convex backend live at the repository root; the desktop app is in
`desktop/`.
