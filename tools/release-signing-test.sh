#!/bin/sh
# site/install.sh's check of a release, run here against a release made up in a temporary folder and signed with a
# throwaway key (made by openssl for this run, and gone with the folder): never the release key, never airband.dev.
#   tools/release-signing-test.sh [--for-powershell <folder>]
# With --for-powershell it also leaves the same made-up release in <folder>, for tools/release-signing-test.ps1 to
# check the PowerShell installers' code against (Windows PowerShell can check Ed25519 there but not sign).
# Needs openssl 1.1.1 or newer, and an airband built from this checkout (AIRBAND, else target/release/airband).
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)
airband="${AIRBAND:-${CARGO_TARGET_DIR:-target}/release/airband}"
out=""
[ "${1:-}" = --for-powershell ] && out="${2:?--for-powershell takes a folder}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/served/1.2.3" "$work/build"
# as curl reads a path on this system
url() { if command -v cygpath >/dev/null; then echo "file:///$(cygpath -m "$1")"; else echo "file://$1"; fi; }

# a made-up release: one archive holding a stand-in airband, its checksum, and its signed list
printf '#!/bin/sh\necho stand-in\n' > "$work/build/airband"
name=airband-1.2.3-x86_64-unknown-linux-gnu.tar.gz
tar -czf "$work/served/1.2.3/$name" -C "$work/build" airband
sha=$(openssl dgst -sha256 -r "$work/served/1.2.3/$name" | cut -d' ' -f1)
printf '%s\n' "$sha" > "$work/served/1.2.3/$name.sha256"
"$airband" release list airband 1.2.3 "$work/served/1.2.3/$name" > "$work/served/1.2.3/release.json"
openssl genpkey -algorithm ed25519 -out "$work/signer.pem" 2>/dev/null
openssl genpkey -algorithm ed25519 -out "$work/someone-else.pem" 2>/dev/null
public() { openssl pkey -in "$1" -pubout -outform DER | tail -c 32 | openssl base64 -A; }
sign() { openssl pkeyutl -sign -inkey "$1" -rawin -in "$2" | openssl base64 -A; }
signer=$(public "$work/signer.pem")
someone_else=$(public "$work/someone-else.pem")
sign "$work/signer.pem" "$work/served/1.2.3/release.json" > "$work/served/1.2.3/release.json.sig"

# install.sh's functions, without running it
sed '/^main "\$@"$/d' site/install.sh > "$work/install.sh"
# shellcheck disable=SC1091
. "$work/install.sh"
set +e
failed=0
# expect <what> <0: taken | 1: refused> <key>: install.sh's check of the made-up release
expect() {
  rm -rf "$work/to"; mkdir "$work/to"
  (release_key=$3; fetch_checked "$work/to" "$(url "$work/served/1.2.3")" "$name" airband 1.2.3) >"$work/said" 2>&1
  got=$?
  if [ "$got" = 0 ] && [ ! -f "$work/to/airband" ]; then got=unpacked-nothing; fi
  if [ "$got" = "$2" ]; then echo "ok    $1  $(grep -v '^Downloading' "$work/said" | tail -n 1)"; else echo "FAIL  $1: wanted $2, got $got: $(cat "$work/said")"; failed=1; fi
}
expect "signed, and the file it names" 0 "$signer"
expect "no key yet: the published checksum" 0 unset
expect "signed with another key" 1 "$someone_else"
cp "$work/served/1.2.3/release.json" "$work/release.json"
sed 's/"version": "1.2.3"/"version": "1.2.4"/' "$work/release.json" > "$work/served/1.2.3/release.json"
expect "the list changed after it was signed" 1 "$signer"
sed 's/"version": "1.2.3"/"version": "1.2.4"/' "$work/release.json" > "$work/served/1.2.3/release.json"
sign "$work/signer.pem" "$work/served/1.2.3/release.json" > "$work/served/1.2.3/release.json.sig"
expect "another version's list, signed" 1 "$signer"
cp "$work/release.json" "$work/served/1.2.3/release.json"
sign "$work/signer.pem" "$work/served/1.2.3/release.json" > "$work/served/1.2.3/release.json.sig"
expect "signed again as it was" 0 "$signer"
cp "$work/served/1.2.3/$name" "$work/archive"
cp "$work/served/1.2.3/$name.sha256" "$work/archive.sha256"
printf 'x' >> "$work/served/1.2.3/$name"
expect "the file changed, the list as signed" 1 "$signer"
# the file changed with its checksum: what taking the server allows, and the reason for the signature
openssl dgst -sha256 -r "$work/served/1.2.3/$name" | cut -d' ' -f1 > "$work/served/1.2.3/$name.sha256"
expect "the file and its checksum changed, the list as signed" 1 "$signer"
cp "$work/archive" "$work/served/1.2.3/$name"
cp "$work/archive.sha256" "$work/served/1.2.3/$name.sha256"
rm "$work/served/1.2.3/release.json.sig"
expect "no signature served" 1 "$signer"

# the same, by the airband built here, with its own key: a throwaway one is not airband's
sign "$work/signer.pem" "$work/served/1.2.3/release.json" > "$work/served/1.2.3/release.json.sig"
if "$airband" release check "$work/served/1.2.3/release.json" "$work/served/1.2.3/release.json.sig" --product airband --version 1.2.3 "$work/served/1.2.3/$name" >/dev/null 2>&1; then
  echo "FAIL  airband took a list signed with a throwaway key"; failed=1
else
  echo "ok    airband refuses a list a throwaway key signed"
fi

if [ -n "$out" ]; then
  mkdir -p "$out"
  cp "$work/served/1.2.3/"* "$out/"
  printf '%s\n' "$signer" > "$out/signer.key"
  printf '%s\n' "$someone_else" > "$out/someone-else.key"
  echo "The made-up release, for tools/release-signing-test.ps1: $out"
fi
exit $failed
