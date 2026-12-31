#!/usr/bin/env bash
# Build the Arch Linux x86_64 AppImage for the native desktop app.
#
# Usage (from desktop/):
#   ./scripts/package-linux-appimage.sh
#   SKIP_BUILD=1 ./scripts/package-linux-appimage.sh   # reuse target/release/otaku-dashboard
#
# Output: desktop/dist/otaku-dashboard-<version>-x86_64.AppImage
set -euo pipefail

DESKTOP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$DESKTOP_DIR"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This script builds the Linux x86_64 AppImage; run it on Arch Linux x86_64." >&2
  exit 1
fi

unset VERSION
APP_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
if [[ -z "$APP_VERSION" ]]; then
  echo "Could not read version from Cargo.toml" >&2
  exit 1
fi

TARGET_DIR="${CARGO_TARGET_DIR:-target}"
BIN="${OTAKU_BINARY:-$TARGET_DIR/release/otaku-dashboard}"

if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
  echo "Building release binary (locked dependencies)..."
  cargo build --release --locked
fi

if [[ ! -x "$BIN" ]]; then
  echo "Release binary not found or not executable: $BIN" >&2
  echo "Run without SKIP_BUILD or set OTAKU_BINARY." >&2
  exit 1
fi

OUTPUT_DIR="$DESKTOP_DIR/dist"
OUTPUT="$OUTPUT_DIR/otaku-dashboard-${APP_VERSION}-x86_64.AppImage"
mkdir -p "$OUTPUT_DIR"

WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/otaku-dashboard-appimage.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT
APPDIR="$WORK_DIR/AppDir"

install -Dm755 "$BIN" "$APPDIR/usr/bin/otaku-dashboard"
install -Dm755 packaging/linux/AppRun "$APPDIR/AppRun"
install -Dm644 packaging/linux/otaku-dashboard.desktop \
  "$APPDIR/usr/share/applications/otaku-dashboard.desktop"
install -Dm644 packaging/linux/otaku-dashboard.desktop \
  "$APPDIR/otaku-dashboard.desktop"
install -Dm644 assets/logo-192.png \
  "$APPDIR/usr/share/icons/hicolor/192x192/apps/otaku-dashboard.png"
install -Dm644 assets/logo-192.png "$APPDIR/otaku-dashboard.png"
ln -s otaku-dashboard.png "$APPDIR/.DirIcon"
install -Dm644 .env.example \
  "$APPDIR/usr/share/doc/otaku-dashboard/otaku-dashboard.env.example"
install -Dm644 README.md "$APPDIR/usr/share/doc/otaku-dashboard/README.md"
install -Dm644 "$DESKTOP_DIR/../LICENSE" \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/AGPL-3.0-or-later.txt"
install -Dm644 assets/fonts/OFL-BricolageGrotesque.txt \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/OFL-BricolageGrotesque.txt"
install -Dm644 assets/fonts/OFL-DMMono.txt \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/OFL-DMMono.txt"
install -Dm644 assets/fonts/OFL-Anton.txt \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/OFL-Anton.txt"
install -Dm644 assets/fonts/OFL-Barlow.txt \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/OFL-Barlow.txt"
install -Dm644 assets/fonts/OFL-BarlowCondensed.txt \
  "$APPDIR/usr/share/doc/otaku-dashboard/licenses/OFL-BarlowCondensed.txt"

# Never ship real credentials in the AppDir.
if find "$APPDIR" -type f \( -name '.env' -o -name '.env.local' -o -name 'otaku-dashboard.env' \) \
  -print -quit | grep -q .; then
  echo "Refusing to package: a real env file was staged in AppDir." >&2
  exit 1
fi

APPIMAGETOOL_URL="${APPIMAGETOOL_URL:-https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage}"
APPIMAGETOOL_SHA256="${APPIMAGETOOL_SHA256:-e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03}"
APPIMAGE_RUNTIME_URL="${APPIMAGE_RUNTIME_URL:-https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64}"
APPIMAGE_RUNTIME_SHA256="${APPIMAGE_RUNTIME_SHA256:-617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46}"

TOOLS_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/otaku-dashboard/tools"

download_pinned() {
  local url="$1" sha256="$2" dest="$3" label="$4"
  if [[ -f "$dest" ]] && printf '%s  %s\n' "$sha256" "$dest" | sha256sum -c - >/dev/null 2>&1; then
    return 0
  fi
  mkdir -p "$(dirname "$dest")"
  echo "Downloading $label..."
  local tmp="$dest.tmp"
  if ! curl -fsSL --retry 3 -o "$tmp" "$url"; then
    rm -f "$tmp"
    echo "Failed to download $label from $url" >&2
    exit 1
  fi
  if ! printf '%s  %s\n' "$sha256" "$tmp" | sha256sum -c - >/dev/null 2>&1; then
    rm -f "$tmp"
    echo "$label checksum mismatch; refusing to use it." >&2
    exit 1
  fi
  mv "$tmp" "$dest"
}

if [[ -z "${APPIMAGETOOL:-}" ]]; then
  APPIMAGETOOL="$TOOLS_DIR/appimagetool-x86_64.AppImage"
  download_pinned "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$APPIMAGETOOL" "appimagetool"
  chmod +x "$APPIMAGETOOL"
fi
if [[ ! -x "$APPIMAGETOOL" ]]; then
  echo "APPIMAGETOOL is not executable: $APPIMAGETOOL" >&2
  exit 1
fi

if [[ -z "${APPIMAGE_RUNTIME_FILE:-}" ]]; then
  APPIMAGE_RUNTIME_FILE="$TOOLS_DIR/type2-runtime-x86_64"
  download_pinned "$APPIMAGE_RUNTIME_URL" "$APPIMAGE_RUNTIME_SHA256" "$APPIMAGE_RUNTIME_FILE" "AppImage type2 runtime"
fi
if [[ ! -f "$APPIMAGE_RUNTIME_FILE" ]]; then
  echo "APPIMAGE_RUNTIME_FILE not found: $APPIMAGE_RUNTIME_FILE" >&2
  exit 1
fi

if [[ -z "${SOURCE_DATE_EPOCH:-}" ]]; then
  REPO_DIR="$(cd "$DESKTOP_DIR/.." && pwd)"
  SOURCE_DATE_EPOCH="$(
    git -c safe.directory="$REPO_DIR" -C "$DESKTOP_DIR" log -1 --format=%ct 2>/dev/null || true
  )"
  if [[ ! "$SOURCE_DATE_EPOCH" =~ ^[0-9]+$ ]]; then
    echo "Could not determine SOURCE_DATE_EPOCH from git; set SOURCE_DATE_EPOCH explicitly." >&2
    exit 1
  fi
fi
if [[ ! "$SOURCE_DATE_EPOCH" =~ ^[0-9]+$ ]]; then
  echo "SOURCE_DATE_EPOCH must be a non-negative integer (got '$SOURCE_DATE_EPOCH')." >&2
  exit 1
fi
export SOURCE_DATE_EPOCH
export ARCH=x86_64
export LC_ALL=C
export TZ=UTC
# Avoid requiring FUSE just to run the packager itself.
APPIMAGE_EXTRACT_AND_RUN="${APPIMAGE_EXTRACT_AND_RUN:-1}" \
  "$APPIMAGETOOL" --no-appstream --runtime-file "$APPIMAGE_RUNTIME_FILE" "$APPDIR" "$OUTPUT"

chmod +x "$OUTPUT"
echo "Built $OUTPUT"
echo "Version: $APP_VERSION"
echo "SOURCE_DATE_EPOCH: $SOURCE_DATE_EPOCH"
sha256sum "$OUTPUT"
