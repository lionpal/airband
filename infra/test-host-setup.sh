#!/bin/bash
# host/setup.sh against a folder standing in for the server, with stand-ins for the programs it runs: a deploy that
# answers leaves the new files in place, and one whose relay does not answer, or whose Caddyfile Caddy refuses,
# leaves every file as it was before it. Run by the relay's tests (crates/airband-relay/src/main.rs); prints what
# failed and exits 1, or exits 0.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0
check() { # <what> <command...>
  local what="$1"; shift
  if "$@"; then :; else echo "✗ $what"; failed=1; fi
}
fails() { ! "$@"; }

# the stand-ins: each says what it was asked in calls.log
stubs="$work/stubs"; mkdir -p "$stubs"
stub() { printf '#!/bin/bash\n%s\n' "$2" > "$stubs/$1"; chmod +x "$stubs/$1"; }
stub systemctl 'echo "systemctl $*" >> "$CALLS"; exit 0'
stub journalctl 'exit 0'
stub swapon 'echo /swapfile'
stub useradd 'exit 0'
stub id 'exit 0'
stub sleep 'exit 0'
# a folder made for a user needs root; the rest of install is the real one
stub install 'args=(); skip=0; for a in "$@"; do if [ "$skip" = 1 ]; then skip=0; continue; fi; case "$a" in -o|-g) skip=1;; *) args+=("$a");; esac; done; exec /usr/bin/install "${args[@]}"'
# the metadata service, and the relay's health: a relay answers when its file says it does
stub curl 'case "$*" in *api/token*) echo token;; *placement/region*) echo us-west-2;; *healthz*) grep -q answers "$ROOT/opt/airband/airband-relay";; *) exit 1;; esac'
stub aws 'case "$*" in "ssm get-parameter"*relay-env*) cat "$SETTINGS";; "s3 cp"*) cp "$CADDY_SHIPPED" "${@: -1}";; *) exit 1;; esac'

# a server that ran a deploy before: every file there, Caddy too
server() {
  ROOT="$work/root"; rm -rf "$ROOT"; mkdir -p "$ROOT/opt/airband" "$ROOT/etc/airband" "$ROOT/etc/caddy" "$ROOT/etc/systemd/system" "$ROOT/usr/local/bin"
  : > "$ROOT/etc/fstab"
  mkdir -p "$ROOT/etc/systemd/journald.conf.d"; printf '[Journal]\nSystemMaxUse=200M\n' > "$ROOT/etc/systemd/journald.conf.d/airband.conf"
  printf 'AIRBAND_RELAY_DYNAMO=airband-relay\nPORT=7474\nRELAY_NAMES=before\n' > "$ROOT/etc/airband/relay.env"
  printf 'dns route53 {\n\thosted_zone_id {$ZONE_ID}\n}\n' > "$ROOT/etc/caddy/dns.caddy"
  : > "$ROOT/etc/airband/caddy-dns.env"
  echo 'Caddyfile before' > "$ROOT/etc/caddy/Caddyfile"
  echo 'caddy.service before' > "$ROOT/etc/systemd/system/caddy.service"
  echo 'airband-relay.service before' > "$ROOT/etc/systemd/system/airband-relay.service"
  echo 'start before' > "$ROOT/opt/airband/start"
  echo 'relay before: answers' > "$ROOT/opt/airband/airband-relay"
  printf '#!/bin/bash\ncase "$1" in list-modules) echo dns.providers.route53;; validate) ! grep -q REFUSED "${@: -3:1}";; esac\n' > "$ROOT/usr/local/bin/caddy"
  chmod +x "$ROOT/usr/local/bin/caddy" "$ROOT/opt/airband/start" "$ROOT/opt/airband/airband-relay"
  (cd "$ROOT" && find . -type f -exec shasum {} + | sort -k2) > "$work/before.sums"
}
# what is shipped: a new relay (`answers` or not), a Caddyfile (`REFUSED` or not), new settings
shipment() { # <relay> <Caddyfile>
  ship="$work/ship"; rm -rf "$ship"; mkdir -p "$ship"
  cp "$here/host/setup.sh" "$here/deployment.json" "$ship/"
  echo "$1" > "$ship/airband-relay"
  echo "$2" > "$ship/Caddyfile"
  echo 'caddy.service after' > "$ship/caddy.service"
  echo 'airband-relay.service after' > "$ship/airband-relay.service"
  echo 'start after' > "$ship/start"
  printf 'AIRBAND_RELAY_DYNAMO=airband-relay\nPORT=7474\nRELAY_NAMES=after\n' > "$work/settings"
}
deploy() {
  CALLS="$work/calls.log"; : > "$CALLS"
  PATH="$stubs:$PATH" ROOT="$ROOT" CALLS="$CALLS" SETTINGS="$work/settings" CADDY_SHIPPED=/dev/null bash "$ship/setup.sh" > "$work/out.log" 2>&1
}
as_before() { diff -q <(cd "$ROOT" && find . -type f -exec shasum {} + | sort -k2) "$work/before.sums" > /dev/null; }
no_leftovers() { [ -z "$(cd "$ROOT" && find . -name '*.before' -o -name '*.new')" ]; }

# a relay that answers: the new files stay, and nothing is left beside them
server; shipment 'relay after: answers' 'Caddyfile after'
check "a deploy that answers succeeds" deploy
check "its relay is in place" grep -q 'relay after' "$ROOT/opt/airband/airband-relay"
check "its settings are in place" grep -q 'RELAY_NAMES=after' "$ROOT/etc/airband/relay.env"
check "its Caddyfile is in place" grep -q 'Caddyfile after' "$ROOT/etc/caddy/Caddyfile"
check "nothing is left beside them" no_leftovers

# a relay that does not answer: every file is as it was, and the relay is started again on the old ones
server; shipment 'relay after: silent' 'Caddyfile after'
check "a deploy whose relay does not answer fails" fails deploy
check "every file is as it was before, not only the relay" as_before
check "nothing is left beside them" no_leftovers
check "the relay from before was started again" [ "$(grep -c 'systemctl restart airband-relay' "$work/calls.log")" = 2 ]
check "the units from before were read again" grep -q 'systemctl daemon-reload' "$work/calls.log"

# a Caddyfile Caddy refuses: every file is as it was, the relay's too, though it would have answered
server; shipment 'relay after: answers' 'Caddyfile after REFUSED'
check "a deploy Caddy refuses fails" fails deploy
check "every file is as it was before" as_before
check "nothing is left beside them" no_leftovers

# a file that was not there before is not there after a deploy that failed
server; rm "$ROOT/etc/caddy/dns.caddy"; (cd "$ROOT" && find . -type f -exec shasum {} + | sort -k2) > "$work/before.sums"
shipment 'relay after: silent' 'Caddyfile after'
check "a deploy whose relay does not answer fails" fails deploy
check "a file it made is gone again" as_before

[ "$failed" = 0 ] || { echo "setup.sh's last output:"; cat "$work/out.log"; }
exit "$failed"
