#!/bin/sh
# Puts airband on this computer and starts it:
#   curl -fsSL https://airband.dev/install.sh | sh
#   curl -fsSL https://airband.dev/install.sh | sh -s -- --no-relay
#   curl -fsSL https://airband.dev/install.sh | sh -s -- --no-start-at-login
# It downloads the current release from airband.dev, checks it against the list of the release's files airband
# signed (release.json, below), and runs `airband start`, which copies it to ~/.airband/bin, asks whether it starts
# each time you log in (return: yes), and shows a code for your phone. Nothing runs as root.
set -eu

# The public half of airband's release key (docs/release-signing.md), written here by scripts/release-key.sh: each
# release's list of files, with the SHA-256 of each, is signed with it, and a download is taken only when that list's
# signature holds and the list names it. Never a checksum airband.dev serves on its own: whoever took the server
# could change that with the file. Before there was a key this says unset, and the published checksum is all that
# is checked.
release_key=8HeTpnIQnw2iEOwgSyqGGXffsReRsGz2EnNu0IPF4s8=
site=https://airband.dev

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
  version=$(curl -fsSL "$site/releases/latest.json" | sed -n 's/.*"version": *"\([0-9.]*\)".*/\1/p')
  [ -n "$version" ] || { echo "airband.dev did not say which version is current. Try again later." >&2; exit 1; }
  name="airband-$version-$chip-$system.tar.gz"
  here=$(mktemp -d)
  trap 'rm -rf "$here"' EXIT
  echo "Downloading airband $version"
  fetch_checked "$here" "$site/releases/$version" "$name" airband "$version"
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

# Download <name> from <at> into <dir> and take airband out of it, as <dir>/airband, only once it is the file airband
# signed as part of <product> <version>; otherwise say why and stop, with nothing installed.
#
# The signature is Ed25519, which a shell cannot check by itself. Where openssl can (OpenSSL 1.1.1 or newer: most
# Linux, and a Mac with Homebrew's openssl first on its PATH) it checks the list, then the download against it,
# before anything is unpacked. macOS's own openssl is LibreSSL, which (to macOS 15 at least) cannot, and the
# probe finds that out either way; there the binary is unpacked and taken only when Apple's code signing says it is
# airband's (Developer ID, team 6LYK439Z4F), and then that binary, which holds the same key built in, checks the
# list and the download.
fetch_checked() {
  dir=$1 at=$2 name=$3 product=$4 version=$5
  curl -fsSL "$at/$name" -o "$dir/$name"
  if [ "$release_key" = unset ]; then
    wanted=$(curl -fsSL "$at/$name.sha256")
    [ "$(sum_of "$dir/$name")" = "$wanted" ] || refuse "The download does not match its checksum, so it was not used."
    unpack "$dir" "$name"
    return
  fi
  curl -fsSL "$at/release.json" -o "$dir/release.json" && curl -fsSL "$at/release.json.sig" -o "$dir/release.json.sig" \
    || refuse "airband.dev serves no signed list of the files of $product $version, so nothing was installed."
  if ed25519_works "$dir"; then
    ed25519_holds "$dir" "$release_key" "$dir/release.json" "$dir/release.json.sig" \
      || refuse "The list of files airband.dev serves for $product $version is not signed by airband, so nothing was installed."
    # signed: its lines are airband's own, one to a field and one to a file
    [ "$(field "$dir/release.json" schema)" = airband.release/1 ] && [ "$(field "$dir/release.json" product)" = "$product" ] && [ "$(field "$dir/release.json" version)" = "$version" ] \
      || refuse "The signed list airband.dev serves is not the one of $product $version, so nothing was installed."
    wanted=$(field "$dir/release.json" "$name")
    [ -n "$wanted" ] && [ "$(sum_of "$dir/$name")" = "$wanted" ] || refuse "The download is not the file airband signed, so it was not used."
    unpack "$dir" "$name"
    return
  fi
  [ "$(uname -s)" = Darwin ] || refuse "This computer's openssl cannot check the signature of airband's release (it takes OpenSSL 1.1.1 or newer: on Debian or Ubuntu, sudo apt install openssl), so nothing was installed."
  unpack "$dir" "$name"
  codesign --verify --strict -R='anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] and certificate leaf[subject.OU] = "6LYK439Z4F" and identifier "dev.airband.tower"' "$dir/airband" 2>/dev/null \
    || refuse "The download is not signed by airband's Apple developer certificate, so it was not used."
  "$dir/airband" release check "$dir/release.json" "$dir/release.json.sig" --product "$product" --version "$version" "$dir/$name" >/dev/null \
    || refuse "The download is not the file airband signed, so it was not used."
}

unpack() {
  tar -xzf "$1/$2" -C "$1" airband
}

sum_of() {
  if command -v sha256sum >/dev/null; then set -- "$(sha256sum "$1")"; else set -- "$(shasum -a 256 "$1")"; fi
  echo "${1%% *}"
}

# A field of the signed list, or the SHA-256 it gives a file: the line `  "<key>": "<value>",`, read whole.
field() {
  awk -F'"' -v key="$2" 'NF == 5 && $2 == key && $3 == ": " { print $4; exit }' "$1"
}

# Can this computer's openssl check an Ed25519 signature? Tried on RFC 8032's second example, so an openssl that
# cannot is never taken for a signature that does not hold.
ed25519_works() {
  command -v openssl >/dev/null || return 1
  printf r > "$1/probe"
  printf %s 'kqAJqfDUyrhyDoILX2QlQKKye1QWUD+Ps3YiI+vbadoIWsHkPhWZbkWPNhPQ8R2MOHsurrQwKu6wDSkWErsMAA==' > "$1/probe.sig"
  ed25519_holds "$1" 'PUAXw+hDiVqStwqnTRt+vJyYLM8uxJaMwM1V8Sr0Zgw=' "$1/probe" "$1/probe.sig"
}

# Is <document> signed by <key> (its 32 bytes in base64), as <signature> (its 64 bytes in base64) says?
ed25519_holds() {
  printf -- '-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA%s\n-----END PUBLIC KEY-----\n' "$2" > "$1/key.pem"
  tr -d ' \r\n' < "$4" | openssl base64 -d -A > "$1/signature" 2>/dev/null || return 1
  openssl pkeyutl -verify -pubin -inkey "$1/key.pem" -rawin -in "$3" -sigfile "$1/signature" >/dev/null 2>&1
}

refuse() {
  echo "$1" >&2
  exit 1
}

run() {
  if [ "$relay" = no ]; then "$1" relay off; fi
  # piped into sh, this script is airband's input: its question is answered from the terminal, when there is one
  # shellcheck disable=SC2086
  if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then "$1" start $at_login </dev/tty; else "$1" start $at_login; fi
}

# read whole before any of it runs: a download cut short does nothing
main "$@"
