#!/bin/sh
# Put a model's files where phones fetch them: https://airband.dev/models/<name>/<version>/…
#
#   scripts/host-model.sh <folder of the files as the phone runs them> <name> <version>
#
# Prints each file's path, size and SHA-256 as the `files` of its row in catalog/models/. A
# version, once phones have it, is never changed: a different file is a new version. Needs the AWS CLI signed
# in to the account that holds the site.
set -e
AIRBAND_ROOT="$(cd "$(dirname "$0")/.." && pwd)"; . "$AIRBAND_ROOT/scripts/aws.sh"
from="$1"; name="$2"; version="$3"
[ -d "$from" ] && [ -n "$name" ] && [ -n "$version" ] || { echo "usage: $0 <folder> <name> <version>"; exit 2; }
bucket=$(site_bucket)
find "$from" -name '._*' -delete
aws s3 cp --recursive --only-show-errors --cache-control "public, max-age=31536000, immutable" "$from" "s3://$bucket/models/$name/$version/"
(cd "$from" && find . -type f | sed 's|^\./||' | sort | while read -r f; do
  # wc and whichever hasher is here, so it reads the same on a Mac and under Git Bash on Windows
  size=$(wc -c < "$f" | tr -d ' ')
  sha=$( (command -v sha256sum > /dev/null && sha256sum "$f" || shasum -a 256 "$f") | cut -d' ' -f1)
  printf '    ["%s", %s, "%s"],\n' "$f" "$size" "$sha"
done)
echo "base: \"https://airband.dev/models/$name/$version\""
