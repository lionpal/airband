#!/bin/sh
# Pin the public half of airband's release key everywhere a release is checked against it, from its base64 (what
# `airband release key <key file>` prints; docs/release-signing.md says how the key is made and kept):
#   scripts/release-key.sh <public key, base64>
# It writes crates/airband-core/src/release.key (built into the tower and the Windows client), and the line that
# holds it in site/install.sh, site/install.ps1 and site/install-client.ps1. A test holds the four to one key, and
# scripts/check-signed.sh checks a published release with it. Changing the key later is the same, and means every
# copy built before it refuses what the new key signs: it is a new key for everyone, done with a new release.
set -eu
cd "$(dirname "$0")/.."
key="${1:-}"
# 32 bytes in base64: 43 characters and one =
printf '%s' "$key" | grep -Eqx '[A-Za-z0-9+/]{43}=' || { echo "usage: scripts/release-key.sh <the public key: 32 bytes in base64, as airband release key prints it>" >&2; exit 1; }
printf '%s\n' "$key" > crates/airband-core/src/release.key
for f in site/install.sh site/install.ps1 site/install-client.ps1; do
  # the line that holds it, whole: a key in base64 holds / and +, which a sed expression would read
  awk -v key="$key" '/^release_key=/ { print "release_key=" key; next }
    /^    \$releaseKey = '\''/ { print "    $releaseKey = '\''" key "'\''"; next }
    { print }' "$f" > "$f.new"
  mv "$f.new" "$f"
done
grep -n "release_key=\|\$releaseKey = '" site/install.sh site/install.ps1 site/install-client.ps1
echo "Pinned. Run the tests (cargo test -p airband-core release), commit, and release a new version signed with it (docs/release-signing.md)."
