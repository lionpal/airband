#!/bin/sh
# Puts airband on this computer and starts it:
#   curl -fsSL https://airband.dev/install.sh | sh
#   curl -fsSL https://airband.dev/install.sh | sh -s -- --no-relay
#   curl -fsSL https://airband.dev/install.sh | sh -s -- --no-start-at-login
# It downloads the current release from airband.dev, checks it against its published checksum, and runs
# `airband start`, which copies it to ~/.airband/bin, asks whether it starts each time you log in (return: yes),
# and shows a code for your phone. Nothing runs as root.
set -eu

main() {
  relay=yes
  at_login=
  for arg in "$@"; do
    case "$arg" in
      --no-relay) relay=no ;;
      --no-start-at-login) at_login=--no-start-at-login ;;
      *) echo "install.sh takes --no-relay and --no-start-at-login, not \"$arg\"" >&2; exit 2 ;;
    esac
  done
  for needed in curl tar uname mktemp; do
    command -v "$needed" >/dev/null || { echo "airband needs $needed, which is not on this computer." >&2; exit 1; }
  done
  # a copy Homebrew keeps is the one to start: a second one beside it would go out of date on its own
  if command -v brew >/dev/null && brew list --versions airband >/dev/null 2>&1; then
    run "$(brew --prefix airband)/bin/airband"
    return
  fi
  case "$(uname -s)" in
    Darwin) system=apple-darwin ;;
    Linux) system=unknown-linux-gnu ;;
    *) echo "airband runs on macOS and Linux." >&2; exit 1 ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) chip=aarch64 ;;
    x86_64 | amd64) chip=x86_64 ;;
    *) echo "There is no airband for a $(uname -m) computer yet." >&2; exit 1 ;;
  esac
  # a shell run through Rosetta says x86_64 on an Apple chip
  if [ "$system" = apple-darwin ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then chip=aarch64; fi
  version=$(curl -fsSL https://airband.dev/releases/latest.json | sed -n 's/.*"version": *"\([0-9.]*\)".*/\1/p')
  [ -n "$version" ] || { echo "airband.dev did not say which version is current. Try again later." >&2; exit 1; }
  name="airband-$version-$chip-$system.tar.gz"
  at="https://airband.dev/releases/$version/$name"
  here=$(mktemp -d)
  trap 'rm -rf "$here"' EXIT
  echo "Downloading airband $version"
  curl -fsSL "$at" -o "$here/$name"
  wanted=$(curl -fsSL "$at.sha256")
  if command -v sha256sum >/dev/null; then got=$(sha256sum "$here/$name"); else got=$(shasum -a 256 "$here/$name"); fi
  [ "${got%% *}" = "$wanted" ] || { echo "The download does not match its checksum, so it was not used." >&2; exit 1; }
  tar -xzf "$here/$name" -C "$here" airband
  mkdir -p "$HOME/.airband/bin"
  mv "$here/airband" "$HOME/.airband/bin/airband.new"
  mv "$HOME/.airband/bin/airband.new" "$HOME/.airband/bin/airband"
  # so `airband` works by name in a new terminal
  mkdir -p "$HOME/.local/bin"
  if [ ! -e "$HOME/.local/bin/airband" ] || [ -L "$HOME/.local/bin/airband" ]; then
    ln -sf "$HOME/.airband/bin/airband" "$HOME/.local/bin/airband"
  fi
  case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "To run airband by name, add this to your shell's startup file:  export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
  esac
  run "$HOME/.airband/bin/airband"
}

run() {
  if [ "$relay" = no ]; then "$1" relay off; fi
  # piped into sh, this script is airband's input: its question is answered from the terminal, when there is one
  # shellcheck disable=SC2086
  if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then "$1" start $at_login </dev/tty; else "$1" start $at_login; fi
}

# read whole before any of it runs: a download cut short does nothing
main "$@"
