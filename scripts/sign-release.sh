#!/bin/sh
# Sign a release: the list of its files with the SHA-256 of each (release.json), signed with airband's release key
# (release.json.sig), published beside the files, then checked as airband.dev serves it (scripts/check-signed.sh).
# Whatever installs or updates airband takes a file only when that list's signature holds and the list names it:
#   scripts/sign-release.sh tower                the tower's release of this checkout's version (scripts/version.sh)
#   scripts/sign-release.sh client <version>     the Windows client's, from dist/ (scripts\package-windows-client.ps1)
#   ... --dry-run                                make, sign and check the list here, and upload nothing
# scripts/publish-mac.sh runs the first once every file of the release is served, and publish-windows-client.sh the
# second before it names the version in latest.json; each can be run again by hand. docs/release-signing.md says why.
#
# The key is the file AIRBAND_RELEASE_KEY names, else ~/code/keys/airband-release.key (its 32 secret bytes in hex,
# as the catalogue's key is kept). It never leaves this computer and is never printed: `airband release sign` reads
# it, and signs only when its public half is the one this checkout pins (crates/airband-core/src/release.key).
#
# What is signed is never taken from airband.dev on trust, as the point of signing is that airband.dev may not be:
# - a file built on this computer (in dist/) is signed as it is here, and must be served exactly so;
# - any other file of the tower's release (Linux's and Windows', which the Release workflow builds) is downloaded and
#   must carry GitHub's attestation that the Release workflow built it, from main of lionpal/airband
#   (`gh attestation verify`: the gh CLI, signed in).
# So a release published before the workflow made attestations cannot be signed: release a new version. (A Mac's
# install.sh has the downloaded binary check the list with the key built into it, so a tower release is only ever
# signed when its binaries were built holding the key.)
#
# A published list is never replaced: one already served is left, and said so, when it is the same, and refused
# when it is not. Needs the AWS CLI signed in to the account that holds the site (BUCKET may name its bucket).
set -eu
AIRBAND_ROOT="$(cd "$(dirname "$0")/.." && pwd)"; . "$AIRBAND_ROOT/scripts/aws.sh"
cd "$AIRBAND_ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
product="${1:-}"
shift || true
dry=no
version=""
for arg in "$@"; do
  case "$arg" in
    --dry-run) dry=yes ;;
    -*) echo "sign-release.sh takes --dry-run, not $arg" >&2; exit 1 ;;
    *) version="$arg" ;;
  esac
done
case "$product" in
  tower) name=airband; base=releases; [ -z "$version" ] || { echo "the tower's release is this checkout's version: scripts/sign-release.sh tower" >&2; exit 1; }; version=$(scripts/version.sh) ;;
  client) name=airband-client-windows; base=releases/client/windows; [ -n "$version" ] || { echo "usage: scripts/sign-release.sh client <version>" >&2; exit 1; } ;;
  *) echo "usage: scripts/sign-release.sh tower | client <version>  [--dry-run]" >&2; exit 1 ;;
esac
grep -qx unset crates/airband-core/src/release.key && { echo "No release key is pinned in this checkout (crates/airband-core/src/release.key): docs/release-signing.md says how to make one." >&2; exit 2; }
key="${AIRBAND_RELEASE_KEY:-$HOME/code/keys/airband-release.key}"
[ -f "$key" ] || { echo "no release key at $key (AIRBAND_RELEASE_KEY names another file)" >&2; exit 2; }
at="https://airband.dev/$base/$version"

cargo build -q --release -p airband-cli
airband="${CARGO_TARGET_DIR:-target}/release/airband"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/files"

# each file of the release, as it will be signed
if [ "$product" = tower ]; then
  names=$(scripts/release-files.sh --all | awk '{ print $3 }')
else
  names=$(cd dist && ls "airband-client-$version-windows-"*.zip 2>/dev/null || true)
  [ -n "$names" ] || { echo "dist/ has no airband-client-$version-windows-*.zip: the client is signed from the computer that built it" >&2; exit 1; }
fi
for file in $names; do
  curl -fsS -o "$work/served" "$at/$file" || { echo "$file is not served at $at: publish it first" >&2; exit 1; }
  if [ -f "dist/$file" ]; then
    cmp -s "dist/$file" "$work/served" || { echo "$file as airband.dev serves it is not the one in dist/: nothing was signed" >&2; exit 1; }
    echo "$file: built here, and served as it is here"
  else
    gh attestation verify "$work/served" --repo lionpal/airband --signer-workflow lionpal/airband/.github/workflows/release.yml --source-ref refs/heads/main --deny-self-hosted-runners >/dev/null \
      || { echo "$file as airband.dev serves it has no attestation that the Release workflow built it from main: nothing was signed" >&2; exit 1; }
    echo "$file: the Release workflow built it, from main (attested)"
  fi
  mv "$work/served" "$work/files/$file"
done

# shellcheck disable=SC2046
"$airband" release list "$name" "$version" $(for file in $names; do printf '%s ' "$work/files/$file"; done) > "$work/release.json"
"$airband" release sign "$key" "$work/release.json" > "$work/release.json.sig"
"$airband" release check "$work/release.json" "$work/release.json.sig" --product "$name" --version "$version" "$work/files/"* >/dev/null
# a Mac's install.sh has the binary it downloaded check the list: each Mac binary built here must take it
if [ "$product" = tower ] && [ "$(uname -s)" = Darwin ]; then
  for file in $names; do
    case "$file" in *-apple-darwin.tar.gz) ;; *) continue ;; esac
    mkdir -p "$work/mac" && tar -xzf "$work/files/$file" -C "$work/mac" airband
    if "$work/mac/airband" release check "$work/release.json" "$work/release.json.sig" --product "$name" --version "$version" "$work/files/$file" >/dev/null 2>&1; then
      echo "$file: its binary takes the list"
    elif [ "$(uname -m)" = arm64 ] && [ "${file#*-x86_64-}" != "$file" ] && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
      echo "$file: not run (no Rosetta here)"
    else
      echo "$file: its binary does not take the list (was it built before the key was pinned?): nothing was uploaded" >&2; exit 1
    fi
    rm -rf "$work/mac"
  done
fi
echo "The list of $name $version:"
cat "$work/release.json"
if [ "$dry" = yes ]; then
  echo "Made, signed and checked. Nothing was uploaded."
  exit 0
fi

if curl -fsS -o "$work/before.json" "$at/release.json" 2>/dev/null; then
  if cmp -s "$work/before.json" "$work/release.json"; then
    echo "airband.dev already serves this list."
  else
    echo "airband.dev already serves another list for $name $version: it was left as it is, and nothing was uploaded. A published release is never changed; release a new version." >&2
    exit 1
  fi
else
  [ -n "${BUCKET:-}" ] || BUCKET="$(site_bucket)"
  [ -n "$BUCKET" ] || { echo "the site's bucket was not found: is the aws CLI signed in to its account?" >&2; exit 1; }
  # the signature first, so the list is never served without it
  aws s3 cp "$work/release.json.sig" "s3://$BUCKET/$base/$version/release.json.sig" --content-type text/plain --cache-control 'public, max-age=300' --only-show-errors
  aws s3 cp "$work/release.json" "s3://$BUCKET/$base/$version/release.json" --content-type application/json --cache-control 'public, max-age=300' --only-show-errors
  echo "Published the signed list of $name $version."
fi
AIRBAND="$airband" scripts/check-signed.sh "$product" "$version"
