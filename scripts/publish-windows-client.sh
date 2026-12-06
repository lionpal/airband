#!/bin/sh
# Publish the airband client for Windows (the app), from dist/, where scripts\package-windows-client.ps1 left it, to
# s3://$BUCKET/releases/client/windows/<version>/, which airband.dev serves and site/install-client.ps1 installs from:
#   BUCKET=<the site's bucket> scripts/publish-windows-client.sh <version>
# (without BUCKET, the site's bucket is found as scripts/aws.sh finds it). As publish-release.sh does for the tower:
# nothing goes until every zip of the version is in dist/ with a checksum that matches it, each checksum goes before
# its file, and a file already published is never replaced. Then each file is checked as airband.dev serves it, the
# version's list of files is signed with airband's release key and published beside them (scripts/sign-release.sh:
# install-client.ps1 and the client's own Update take a zip only when that signed list names it), and only then does
# releases/client/windows/latest.json name the version, which install-client.ps1 installs and the client's own
# update check compares itself with. It never names an older version than the one it names already. Before a
# release key was pinned (crates/airband-core/src/release.key says unset) nothing is signed, and it says so.
#
# The files live under releases/, which the site's deploy leaves alone (`exclude` in infra/cdk.mjs): the site
# deploying from main never deletes a version that copies were installed from.
set -eu
cd "$(dirname "$0")/.."
[ $# -eq 1 ] || { echo "usage: BUCKET=<bucket> scripts/publish-windows-client.sh <version>" >&2; exit 1; }
version="$1"
if [ -z "${BUCKET:-}" ]; then
  AIRBAND_ROOT="$(pwd)"; . scripts/aws.sh
  BUCKET="$(site_bucket)"
  [ -n "$BUCKET" ] || { echo "the site's bucket was not found: is the aws CLI signed in to its account?" >&2; exit 1; }
fi
names=$(cd dist && ls "airband-client-$version-windows-"*.zip 2>/dev/null || true)
[ -n "$names" ] || { echo "dist/ has no airband-client-$version-windows-*.zip: run scripts\\package-windows-client.ps1 first. Nothing was published." >&2; exit 1; }
for name in $names; do
  f="dist/$name"
  [ -f "$f.sha256" ] || { echo "$f has no checksum beside it. Nothing was published." >&2; exit 1; }
  [ "$(shasum -a 256 "$f" | cut -d' ' -f1)" = "$(tr -d '\r\n' < "$f.sha256")" ] || { echo "$f does not match its checksum. Nothing was published." >&2; exit 1; }
done
base="releases/client/windows"
for name in $names; do
  f="dist/$name"
  at="https://airband.dev/$base/$version/$name"
  code=$(curl -s -o /dev/null -w '%{http_code}' "$at")
  if [ "$code" = 200 ]; then
    if [ "$(curl -fsS "$at.sha256" | tr -d '\r\n')" = "$(tr -d '\r\n' < "$f.sha256")" ]; then
      echo "$name is already published"
    else
      echo "$name is already published as another build; it was left as it is, and dist/ has a different one"
    fi
    continue
  fi
  aws s3 cp "$f.sha256" "s3://$BUCKET/$base/$version/$name.sha256" --content-type text/plain --cache-control 'public, max-age=300' --only-show-errors
  aws s3 cp "$f" "s3://$BUCKET/$base/$version/$name" --content-type application/zip --cache-control 'public, max-age=31536000, immutable' --only-show-errors
  echo "published $name  $(cat "$f.sha256")"
done

# each as airband.dev serves it, whole, against the checksum served beside it
here=$(mktemp -d)
trap 'rm -rf "$here"' EXIT
for name in $names; do
  at="https://airband.dev/$base/$version/$name"
  curl -fsS -o "$here/sum" "$at.sha256" || { echo "$name: its checksum is not served; latest.json was left as it is" >&2; exit 1; }
  curl -fsS -o "$here/file" "$at" || { echo "$name: it is not served; latest.json was left as it is" >&2; exit 1; }
  got=$(shasum -a 256 "$here/file" | cut -d' ' -f1)
  [ "$got" = "$(tr -d '\r\n' < "$here/sum")" ] || { echo "$name: what is served does not match its checksum; latest.json was left as it is" >&2; exit 1; }
  echo "served: $at  $got"
done

# the signed list, from these zips as they are here and served: the key stays on this computer
if grep -qx unset crates/airband-core/src/release.key; then
  echo "No release key is pinned yet: $version is published unsigned, checked by its checksums alone."
else
  BUCKET="$BUCKET" scripts/sign-release.sh client "$version" || { echo "the list of $version's files was not signed; latest.json was left as it is" >&2; exit 1; }
fi

named=$(curl -fsS "https://airband.dev/$base/latest.json" 2>/dev/null | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["version"])' 2>/dev/null || true)
if [ -n "$named" ] && [ "$(printf '%s\n%s\n' "$named" "$version" | sort -V | tail -n1)" != "$version" ]; then
  echo "latest.json names $named, newer than $version: left as it is"
  exit 0
fi
printf '{"version": "%s"}\n' "$version" > "$here/latest.json"
aws s3 cp "$here/latest.json" "s3://$BUCKET/$base/latest.json" --content-type application/json --cache-control 'public, max-age=60' --only-show-errors
echo "latest.json names $version"
