#!/bin/sh
# A first run on a computer airband has never been on, start to finish, with the `airband` given:
#   tools/e2e-first-run.sh <path to airband>
# It sets airband up for the account that runs it and takes it out again, so it is for a throwaway computer (the
# First run workflow): it stops where airband has been before. No relay is used. The pairing link is a secret and
# is never printed.
#
# What airband says is read as data: whether the tower answers and whether a phone has reached it, from
# `airband status --json`; the link `start` shows, as the line that is one; and each command's exit code.
set -eu
airband=$1
[ ! -e "$HOME/.airband" ] || { echo "airband has been on this computer: nothing was done" >&2; exit 2; }
out=$(mktemp -d)
fail() { echo "FAILED: $1"; [ ! -e "$out/status" ] || { echo "the last airband status --json:"; cat "$out/status" "$out/status.err" 2>/dev/null; }; sed 's#airband://[^ ]*#<link>#g' "$out/last" 2>/dev/null | tail -20; tail -20 "$HOME/.airband/airband.log" 2>/dev/null | sed 's#airband://[^ ]*#<link>#g'; exit 1; }
run() { "$airband" "$@" > "$out/last" 2>&1 || fail "airband $* ended with $?"; }
ok() { echo "ok: $1"; }
# How the tower stands, as `airband status --json` has it: "down" (it does not answer), "unpaired" (it answers and
# has no pairing), "unreached" (no phone has reached it with its pairing yet), "reached" (one has), or "unreadable".
standing() {
  "$airband" status --json > "$out/status" 2> "$out/status.err" || { echo unreadable; return; }
  python3 -c '
import json, sys
s = json.load(open(sys.argv[1]))
paired = s["status"]["paired"] if s["answers"] else None
print("down" if paired is None else "unpaired" if not paired else "reached" if any(p["reached"] for p in paired) else "unreached")' "$out/status" 2>> "$out/status.err" || echo unreadable
}
# Wait, up to $2 seconds, for the tower to stand as $1 says.
until_standing() {
  i=0
  while [ "$(standing)" != "$1" ]; do
    i=$((i + 1))
    [ "$i" -le "$2" ] || return 1
    sleep 1
  done
}
link_shown() { grep '^airband://' "$out/last" || true; }

run relay off
run start
# the pairing `start` makes is written to the settings file, which the tower looks at every second
until_standing unreached 10 || fail 'start did not set it running, with no phone yet'
link=$(link_shown)
[ -n "$link" ] || fail 'start showed no code'
ok 'start sets airband running and shows a code, and a code nobody used is not a phone'
run start
[ "$(link_shown)" = "$link" ] || fail 'start did not show the same code again'
ok 'start shows the same code again until a phone connects'
# a radio of its own, in a home of its own, as a phone would; its typing stays open until it is closed here
mkdir "$out/phone"
mkfifo "$out/typing"
HOME="$out/phone" "$airband" radio --link "$link" < "$out/typing" > "$out/radio" 2>&1 &
radio=$!
exec 3> "$out/typing"
until_standing reached 60 || { kill "$radio" 2> /dev/null || true; cp "$out/radio" "$out/last"; fail 'a radio connected and is not known'; }
exec 3>&-
kill "$radio" 2> /dev/null || true
ok 'a phone that connects is known'
run start
[ -z "$(link_shown)" ] || fail 'start showed the code to someone already paired'
[ "$(standing)" = reached ] || fail 'the phone is forgotten after a restart, or it is not running'
ok 'and still known after a restart'
run uninstall
until_standing down 30 || fail 'it runs after uninstall'
ok 'uninstall stops it'
rm -rf "$out"
