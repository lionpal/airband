#!/bin/sh
# Is a release airband.dev serves signed with airband's release key, and is each of its files the one its signed list
# names? Each file is downloaded whole.
#   scripts/check-signed.sh tower [<version> | latest]      default: this checkout's version (scripts/version.sh)
#   scripts/check-signed.sh client <version> | latest       the Windows client's
#   ... --list-only                                         the signed list alone, not the files
# `latest` is the version latest.json names. The list is checked the way site/install.sh checks it, by its own code
# and with the key it pins (openssl, 1.1.1 or newer), and, with AIRBAND=<an airband binary>, by that binary too, with
# the key built into it: what a Mac's install.sh and the Windows client do. When it is the tower's release of this
# checkout's version, the list must name exactly the files scripts/release-files.sh names.
#
# With no key pinned yet (site/install.sh says release_key=unset) there is nothing to check, and it says so.
# The Release workflow runs it before it writes latest.json, the site's deploy runs it (--list-only, for `latest`)
# before it puts an install script that holds a key in front of a release no key signed, and
# scripts/sign-release.sh runs it once it has published a list.
set -eu
cd "$(dirname "$0")/.."
product="${1:-}"
version="${2:-}"
list_only=no
for arg in "$@"; do if [ "$arg" = --list-only ]; then list_only=yes; fi; done
[ "$version" = --list-only ] && version=""
case "$product" in
  tower) name=airband; base=https://airband.dev/releases; [ -n "$version" ] || version=$(scripts/version.sh) ;;
  client) name=airband-client-windows; base=https://airband.dev/releases/client/windows; [ -n "$version" ] || { echo "usage: scripts/check-signed.sh client <version> | latest [--list-only]" >&2; exit 1; } ;;
  *) echo "usage: scripts/check-signed.sh tower [<version> | latest] | client <version> | latest  [--list-only]" >&2; exit 1 ;;
esac

# install.sh's own functions and key, without running it
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sed '/^main "\$@"$/d' site/install.sh > "$work/install.sh"
# shellcheck disable=SC1091
. "$work/install.sh"
if [ "$release_key" = unset ]; then
  echo "No release key is pinned yet (site/install.sh): nothing to check."
  exit 0
fi
ed25519_works "$work" || { echo "this computer's openssl cannot check Ed25519 (OpenSSL 1.1.1 or newer can)" >&2; exit 1; }

if [ "$version" = latest ]; then
  version=$(curl -fsS "$base/latest.json" | sed -n 's/.*"version": *"\([0-9.]*\)".*/\1/p')
  [ -n "$version" ] || { echo "$base/latest.json names no version" >&2; exit 1; }
fi
at="$base/$version"
curl -fsS -o "$work/release.json" "$at/release.json" && curl -fsS -o "$work/release.json.sig" "$at/release.json.sig" \
  || { echo "$name $version has no signed list served ($at/release.json and .sig): scripts/sign-release.sh makes it" >&2; exit 1; }
ed25519_holds "$work" "$release_key" "$work/release.json" "$work/release.json.sig" \
  || { echo "$at/release.json is not signed with the key site/install.sh pins" >&2; exit 1; }
[ "$(field "$work/release.json" schema)" = airband.release/1 ] && [ "$(field "$work/release.json" product)" = "$name" ] && [ "$(field "$work/release.json" version)" = "$version" ] \
  || { echo "$at/release.json is signed, but is not the list of $name $version" >&2; exit 1; }
names=$(awk -F'"' 'NF == 5 && $3 == ": " && $2 != "schema" && $2 != "product" && $2 != "version" { print $2 }' "$work/release.json")
if [ -n "${AIRBAND:-}" ]; then
  "$AIRBAND" release check "$work/release.json" "$work/release.json.sig" --product "$name" --version "$version" >/dev/null \
    || { echo "$AIRBAND does not take $at/release.json" >&2; exit 1; }
fi
echo "$name $version: its list is signed with the release key ($(printf '%s\n' "$names" | grep -c .) files)."
[ "$list_only" = yes ] && exit 0

if [ "$product" = tower ] && [ "$version" = "$(scripts/version.sh)" ]; then
  want=$(scripts/release-files.sh --all | awk '{ print $3 }' | sort)
  [ "$(printf '%s\n' "$names" | sort)" = "$want" ] || { printf 'the signed list of %s %s does not name exactly the files of the release:\n%s\n' "$name" "$version" "$names" >&2; exit 1; }
fi

wrong=""
for file in $names; do
  if ! curl -fsS -o "$work/$file" "$at/$file"; then
    wrong="$wrong
  $file: it is not served"
    continue
  fi
  if [ "$(sum_of "$work/$file")" != "$(field "$work/release.json" "$file")" ]; then
    wrong="$wrong
  $file: it is not the file the signed list names"
  elif [ -n "${AIRBAND:-}" ] && ! "$AIRBAND" release check "$work/release.json" "$work/release.json.sig" --product "$name" --version "$version" "$work/$file" >/dev/null; then
    wrong="$wrong
  $file: $AIRBAND does not take it"
  else
    echo "  $file  matches"
  fi
  rm -f "$work/$file"
done
[ -z "$wrong" ] || { echo "$name $version is not as signed:$wrong" >&2; exit 1; }
