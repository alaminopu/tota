#!/bin/bash
# Builds Tota from source and puts it in Applications, in place of the version that is there.
#   scripts/install.sh          the latest main from GitHub. Your own files and branch are left alone.
#   scripts/install.sh here     this folder as it is, with changes you have not committed.
#   --force                     also when tasks are still running. They stop.
# Settings and tasks are in ~/.tota and stay as they are.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
apps=${TOTA_APPS:-/Applications}
target=${CARGO_TARGET_DIR:-$root/src-tauri/target}
home=${TOTA_HOME:-$HOME/.tota}
app="$apps/Tota.app"
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister

say() { printf '\033[1m%s\033[0m\n' "$*"; }
fail() { printf '%s\n' "$*" >&2; exit 1; }

here='' force=''
for arg in "$@"; do
  case $arg in
    here) here=yes ;;
    --force) force=yes ;;
    *) fail "Unknown option: $arg. Use: just install [here] [--force]" ;;
  esac
done

[ "$(uname)" = Darwin ] || fail 'This installs the Mac app. On Linux and Windows, run "bun run tauri build" and install the package it makes.'
for tool in git bun cargo; do
  command -v "$tool" >/dev/null || fail "Install $tool first."
done
[ -w "$apps" ] || fail "You can't change $apps. Ask an administrator of this Mac."

# The installed app and any development version, by the program that runs.
running() {
  ps -axww -o pid=,comm= | while read -r pid path; do
    case $path in
      "$app/Contents/MacOS/tota" | "$target"/*/tota | "$target"/*/Tota.app/Contents/MacOS/tota | */src-tauri/target/debug/tota | */src-tauri/target/release/tota | target/debug/tota | target/release/tota) echo "$pid" ;;
    esac
  done
}

# Tasks would be cut off. Without a running app, nothing works on them.
check_tasks() {
  [ -z "$force" ] && [ -n "$(running)" ] || return 0
  local busy
  busy=$( (grep -lE '"status": *"(queued|running|waiting)"' "$home"/runs/*.json 2>/dev/null || true) | wc -l | tr -d ' ')
  [ "$busy" = 0 ] || fail "Tota is still busy with $busy task(s), or they wait for you. Finish or stop them first, or add --force."
}

work=$(mktemp -d "${TMPDIR:-/tmp}/tota-install.XXXXXX")
new="$apps/.Tota-new-$$.app"
old="$apps/.Tota-old-$$.app"
# However this ends, there is an app: the new one, or the one from before.
clean_up() {
  if [ -e "$old" ] && [ ! -e "$app" ]; then
    mv "$old" "$app" && echo 'The version from before is back in place.' >&2
  fi
  rm -rf "$work" "$new" "$old"
}
trap clean_up EXIT
trap 'exit 130' INT TERM HUP

check_tasks
if [ -n "$here" ]; then
  src=$root
  say "Building this folder ($(git -C "$root" rev-parse --short HEAD)$([ -z "$(git -C "$root" status --porcelain)" ] || echo ' and your changes'))"
else
  git -C "$root" fetch --quiet origin main || fail 'The latest version could not be fetched. Check your connection, or use "just install here".'
  src="$work/src"
  mkdir "$src"
  git -C "$root" archive FETCH_HEAD | tar -x -C "$src"
  say "Building the latest version ($(git -C "$root" log -1 --format='%h, %cd' --date=format:'%-d %b %Y %H:%M' FETCH_HEAD))"
fi

cd "$src"
bun install --frozen-lockfile
built="$target/release/bundle/macos/Tota.app"
# An older build must never pass for this one.
rm -rf "$built"
CARGO_TARGET_DIR="$target" bun run tauri build --bundles app
[ -x "$built/Contents/MacOS/tota" ] || fail 'The build made no app.'
codesign --verify --deep --strict "$built" || fail 'The new app is damaged, so nothing was installed.'

# Next to the old one first, so that the swap itself takes no time and can't fail halfway.
ditto "$built" "$new"
check_tasks
pids=$(running)
if [ -n "$pids" ]; then
  say 'Closing Tota'
  # shellcheck disable=SC2086
  kill $pids 2>/dev/null || true
  for _ in $(seq 1 50); do
    [ -n "$(running)" ] || break
    sleep 0.2
  done
  [ -z "$(running)" ] || fail 'Tota did not close. Quit it and try again. Nothing was changed.'
fi
[ ! -e "$app" ] || mv "$app" "$old"
mv "$new" "$app" || fail 'The new version could not be put in place.'

# Only the installed app should show up in Spotlight, Launchpad and "Open with".
for kind in release debug; do
  copy="$target/$kind/bundle/macos/Tota.app"
  "$lsregister" -u "$copy" >/dev/null 2>&1 || true
  rm -rf "$copy"
done
"$lsregister" -f "$app" || true

version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")
say "Installed Tota $version in $apps"
# Spotlight can be a moment behind, so only what is really there counts.
others=$(mdfind "kMDItemCFBundleIdentifier == 'com.tota.app'" 2>/dev/null | while read -r path; do
  [ "$path" = "$app" ] || [ ! -d "$path" ] || echo "$path"
done)
[ -z "$others" ] || printf 'There are other copies of Tota on this Mac. Delete them if you do not need them:\n%s\n' "$others"
[ -n "${TOTA_NO_OPEN:-}" ] || open "$app"
