#!/usr/bin/env sh
# Point desktop/target at a shared per-user cache so worktrees reuse compiled artifacts.
# Default shared dir: ${XDG_CACHE_HOME:-$HOME/.cache}/otaku-dashboard/desktop-target
set -eu

desktop_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
target="$desktop_dir/target"
shared=${1:-${XDG_CACHE_HOME:-$HOME/.cache}/otaku-dashboard/desktop-target}

mkdir -p "$shared"
shared=$(CDPATH= cd -- "$shared" && pwd -P)

if [ -L "$target" ]; then
  if [ "$(readlink "$target")" = "$shared" ]; then
    echo "desktop/target already points to $shared"
    exit 0
  fi
  rm "$target"
elif [ -e "$target" ]; then
  if [ -d "$target" ] && [ -z "$(ls -A "$target")" ]; then
    rmdir "$target"
  else
    echo "desktop/target is a non-empty directory; clean it with 'cargo clean' (or remove it) and rerun" >&2
    exit 1
  fi
fi

ln -s "$shared" "$target"
echo "desktop/target -> $shared"
