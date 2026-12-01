#!/bin/sh
# A first run on a computer airband has never been on, start to finish, with the `airband` given:
#   tools/e2e-first-run.sh <path to airband>
# It sets airband up for the account that runs it and takes it out again, so it is for a throwaway computer (the
# First run workflow): it stops where airband has been before. No relay is used. The pairing link is a secret and
# is never printed.
set -eu
airband=$1
[ ! -e "$HOME/.airband" ] || { echo "airband has been on this computer: nothing was done" >&2; exit 2; }
out=$(mktemp -d)
fail() { echo "FAILED: $1"; sed 's#airband://[^ ]*#<link>#g' "$out/last" 2>/dev/null | tail -20; tail -20 "$HOME/.airband/airband.log" 2>/dev/null | sed 's#airband://[^ ]*#<link>#g'; exit 1; }
run() { "$airband" "$@" > "$out/last" 2>&1 || fail "airband $* ended with $?"; }
says() { grep -q "$1" "$out/last" || fail "$2"; }
ok() { echo "ok: $1"; }

run relay off
run start
says 'airband is running, and starts again' 'start did not set it running'
says '^airband://' 'start showed no code'
link=$(grep '^airband://' "$out/last")
ok 'start sets airband running and shows a code'
run status
says 'airband is running' 'it is not running'
says 'has not connected yet' 'a code nobody used counts as a phone'
ok 'it is running, and a code nobody used is not a phone'
run start
[ "$(grep '^airband://' "$out/last")" = "$link" ] || fail 'start did not show the same code again'
ok 'start shows the same code again until a phone connects'
# a radio of its own, in a home of its own, as a phone would (its typing stays open: it ends with it)
mkdir "$out/phone"
sleep 90 | HOME="$out/phone" "$airband" radio --link "$link" > "$out/radio" 2>&1 &
radio=$!
for _ in $(seq 60); do run status; grep -q 'has not connected yet' "$out/last" || break; sleep 1; done
kill "$radio" 2> /dev/null || true
grep -q 'has not connected yet' "$out/last" && { cp "$out/radio" "$out/last"; fail 'a radio connected and is not known'; }
ok 'a phone that connects is known'
run start
says 'already paired' 'start showed the code to someone already paired'
run status
says 'airband is running' 'it is not running after a restart'
grep -q 'has not connected yet' "$out/last" && fail 'the phone is forgotten after a restart'
ok 'and still known after a restart'
run uninstall
sleep 3
run status
says 'not running' 'it runs after uninstall'
ok 'uninstall stops it'
rm -rf "$out"
