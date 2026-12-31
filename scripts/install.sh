#!/bin/bash
# Builds Tota from source and puts it in Applications, in place of the version that is there.
#   scripts/install.sh          the latest main from GitHub. Your own files and branch are left alone.
#   scripts/install.sh here     this folder as it is, with changes you have not committed.
#   --force                     also when tasks are still running. They stop.
# Settings and tasks are in ~/.tota and stay as they are.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd -P)
apps=$(cd "${TOTA_APPS:-/Applications}" && pwd -P)
app="$apps/Tota.app"
target=${CARGO_TARGET_DIR:-target}
# Cargo runs in src-tauri, and that is what a relative folder is relative to.
case $target in /*) ;; *) target="$root/src-tauri/$target" ;; esac
built="$target/release/bundle/macos/Tota.app"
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

# Everything a program started, and what that started.
below() {
  local child
  for child in $(pgrep -P "$1" || true); do
    echo "$child"
    below "$child"
  done
}
started() {
  local pid
  for pid in $(running); do below "$pid"; done
}

# Where a running app keeps its tasks: ~/.tota, unless it was started with another folder.
home_of() {
  local all own cwd
  all=$(ps -Eww -o command= -p "$1" || true)
  case $all in *' TOTA_HOME='*) own=${all##* TOTA_HOME=} ;; *) echo "$HOME/.tota"; return ;; esac
  own=${own%%$'\n'*}
  # The other variables follow, with nothing but a space between them, and a folder can have spaces in its name.
  # Tota makes its folder when it starts, so it is the longest one that exists.
  # A relative one is relative to where the app was started.
  case $own in /*) ;; *) cwd=$(lsof -a -p "$1" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p'); own="$cwd/$own" ;; esac
  while [ ! -d "$own" ]; do
    case $own in *' '*) own=${own% *} ;; *) fail "Can't tell where the running Tota keeps its tasks. Close it first, or add --force." ;; esac
  done
  echo "$own"
}

# Tasks would be cut off. Without a running app, nothing works on them.
check_tasks() {
  [ -z "$force" ] && [ -n "$(running)" ] || return 0
  local busy quiet=0 homes
  homes=$(for pid in $(running); do home_of "$pid"; done | sort -u) || exit 1
  # What an app that is not open left unfinished holds up nothing.
  busy=$(echo "$homes" | while read -r home; do grep -lE '"status": *"(queued|running|waiting)"' "$home"/runs/*.json 2>/dev/null || true; done | wc -l | tr -d ' ')
  [ "$busy" = 0 ] || fail "Tota is still busy with $busy task(s), or they wait for you. Finish or stop them first, or add --force."
  # A finished task may still be opening its pull request. Between two steps of that it is quiet for a moment.
  for _ in $(seq 1 150); do
    if started | while read -r pid; do ps -o comm= -p "$pid"; done | grep -qE '(^|/)(git|gh|glab|git-remote-https|ssh)$'; then quiet=0; else quiet=$((quiet + 1)); fi
    [ "$quiet" -lt 10 ] || return 0
    sleep 0.2
  done
  fail 'Tota is still working with git or GitHub. Try again in a moment, or add --force.'
}

# Only the installed app should show up in Spotlight, Launchpad and "Open with".
no_copies() {
  local copy
  for copy in "$built" "$target/debug/bundle/macos/Tota.app"; do
    [ -e "$copy" ] || continue
    "$lsregister" -u "$copy" >/dev/null 2>&1 || true
    rm -rf "$copy"
  done
}

# Spotlight can be a moment behind, so only what is really there counts.
other_copies() {
  mdfind "kMDItemCFBundleIdentifier == 'com.tota.app'" 2>/dev/null | while read -r path; do
    # The one from before is removed in a moment.
    if [ -d "$path" ] && [ "$path" != "$app" ] && [ "$path" != "$old" ]; then echo "$path"; fi
  done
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
  [ -z "$building" ] || no_copies
}
building=''
trap clean_up EXIT
trap 'exit 130' INT TERM HUP

# Closing Tota closes its terminals too, and this with them.
inside() {
  local pid=$$ apps_open
  apps_open=$(running)
  while [ "${pid:-0}" -gt 1 ]; do
    if echo "$apps_open" | grep -qx "$pid"; then return 0; fi
    pid=$(ps -o ppid= -p "$pid" | tr -d ' ' || true)
  done
  return 1
}
if inside; then fail "This has to close Tota, so it can't run in Tota's own terminal. Run it in another one."; fi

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
building=yes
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
  left=$(started)
  # shellcheck disable=SC2086
  kill $pids 2>/dev/null || true
  for _ in $(seq 1 50); do
    [ -n "$(running)" ] || break
    sleep 0.2
  done
  [ -z "$(running)" ] || fail 'Tota did not close. Quit it and try again. Nothing was changed.'
  # Tasks run in groups of their own, which don't end with the app.
  # shellcheck disable=SC2086
  [ -z "$left" ] || kill $left 2>/dev/null || true
fi
[ ! -e "$app" ] || mv "$app" "$old"
mv "$new" "$app" || fail 'The new version could not be put in place.'

no_copies
"$lsregister" -f "$app" || true

version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")
say "Installed Tota $version in $apps"
others=$(other_copies)
[ -z "$others" ] || printf 'There are other copies of Tota on this Mac. Delete them if you do not need them:\n%s\n' "$others"
# What is set in this terminal, such as where Rust builds go, is not for the app and every task in it.
[ -n "${TOTA_NO_OPEN:-}" ] || env -i HOME="$HOME" USER="${USER:-}" PATH=/usr/bin:/bin open "$app"
