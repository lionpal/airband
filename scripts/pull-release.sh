#!/bin/sh
# Take tower releases back: releases/pulled.json names them, signed with airband's release key (pulled.json.sig).
#   scripts/pull-release.sh <version>…     every version taken back, those pulled before too
#   ... --dry-run                          make, sign and show the list here, and upload nothing
# No tower installs a version it names, and a tower running one moves to the version latest.json names even when
# that is older: so set latest.json's `version` back to the newest good one too (docs/compatibility.md). A tower
# reads pulled.json only when its signature holds; `pulled` in latest.json, which is not signed, is passed over.
#
# A version once pulled stays pulled: a list that leaves out one airband.dev's list names is refused. The key is
# found as scripts/sign-release.sh finds it, never leaves this computer and is never printed. Needs the AWS CLI
# signed in to the account that holds the site (BUCKET may name its bucket).
set -eu
AIRBAND_ROOT="$(cd "$(dirname "$0")/.." && pwd)"; . "$AIRBAND_ROOT/scripts/aws.sh"
cd "$AIRBAND_ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
dry=no
versions=""
for arg in "$@"; do
  case "$arg" in
    --dry-run) dry=yes ;;
    -*) echo "pull-release.sh takes --dry-run, not $arg" >&2; exit 1 ;;
    *) versions="$versions $arg" ;;
  esac
done
[ -n "$versions" ] || { echo "usage: scripts/pull-release.sh <version>… [--dry-run]" >&2; exit 1; }
key="${AIRBAND_RELEASE_KEY:-$HOME/code/keys/airband-release.key}"
[ -f "$key" ] || { echo "no release key at $key (AIRBAND_RELEASE_KEY names another file)" >&2; exit 2; }
at="https://airband.dev/releases"

cargo build -q --release -p airband-cli
airband="${CARGO_TARGET_DIR:-target}/release/airband"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# shellcheck disable=SC2086
"$airband" release pulled $versions > "$work/pulled.json"
"$airband" release sign "$key" "$work/pulled.json" > "$work/pulled.json.sig"

# what was pulled before stays pulled
if curl -fsS -o "$work/before.json" "$at/pulled.json" 2>/dev/null; then
  python3 -I -c 'import json, sys
before = set(json.load(open(sys.argv[1]))["pulled"])
now = set(json.load(open(sys.argv[2]))["pulled"])
left = sorted(before - now)
if left:
    sys.exit("airband.dev names these as pulled, and this list leaves them out: " + " ".join(left) + ". Nothing was uploaded.")' "$work/before.json" "$work/pulled.json"
fi
echo "Pulled:"
cat "$work/pulled.json"
if [ "$dry" = yes ]; then
  echo "Made and signed. Nothing was uploaded."
  exit 0
fi
[ -n "${BUCKET:-}" ] || BUCKET="$(site_bucket)"
[ -n "$BUCKET" ] || { echo "the site's bucket was not found: is the aws CLI signed in to its account?" >&2; exit 1; }
# the signature first: a list served beside its old signature is refused by every tower, and so takes nothing back
aws s3 cp "$work/pulled.json.sig" "s3://$BUCKET/releases/pulled.json.sig" --content-type text/plain --cache-control 'public, max-age=60' --only-show-errors
aws s3 cp "$work/pulled.json" "s3://$BUCKET/releases/pulled.json" --content-type application/json --cache-control 'public, max-age=60' --only-show-errors
echo "Published. Now set latest.json's version back to the newest good release, if it still names one of these."
