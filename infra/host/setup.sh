#!/bin/bash
# Put the relay that was shipped into service on this server. Run as root, from the folder the shipment was
# unpacked into, by the `airband-relay-deploy` document (infra/cdk.mjs) at each deploy and on a new server's
# first boot. Safe to run again: it changes only what differs, and restarts only what changed. When the new relay
# does not answer, or Caddy refuses its new settings, every file this run put in place is put back as it was
# (or removed, if there was none) and what was restarted is restarted on them: the server is left as it was.
#
# In the folder: airband-relay (the binary), start, airband-relay.service, caddy.service, Caddyfile,
# deployment.json (infra/: the names of things, among them the parameter the settings are in), this file.
#
# ROOT, for the test only (infra/test-host-setup.sh): a folder standing in for /.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
R="${ROOT:-}"

session=$(curl -sf -X PUT http://169.254.169.254/latest/api/token -H 'X-aws-ec2-metadata-token-ttl-seconds: 60')
region=$(curl -sf -H "X-aws-ec2-metadata-token: $session" http://169.254.169.254/latest/meta-data/placement/region)

# half a gigabyte of memory is enough for the relay and Caddy, and not always for the system's own updates
if ! swapon --show=NAME --noheadings | grep -qx /swapfile; then
  [ -f "$R/swapfile" ] || dd if=/dev/zero of="$R/swapfile" bs=1M count=768 status=none
  chmod 600 "$R/swapfile"
  swapon "$R/swapfile" 2>/dev/null || { mkswap "$R/swapfile" >/dev/null && swapon "$R/swapfile"; }
  grep -q '^/swapfile ' "$R/etc/fstab" || echo '/swapfile none swap sw 0 0' >> "$R/etc/fstab"
fi

id -u airband >/dev/null 2>&1 || useradd --system --no-create-home --shell /sbin/nologin airband
id -u caddy >/dev/null 2>&1 || useradd --system --home-dir /var/lib/caddy --create-home --shell /sbin/nologin caddy
install -d -m 755 "$R/opt/airband" "$R/etc/airband" "$R/etc/caddy" "$R/etc/systemd/journald.conf.d" "$R/etc/systemd/system" "$R/usr/local/bin"
install -d -m 750 -o caddy -g caddy "$R/var/lib/caddy"
# the logs stay on this disk, and only so much of it
printf '[Journal]\nSystemMaxUse=200M\n' > "$R/etc/systemd/journald.conf.d/airband.conf"

# Every file this run put in place, in order, each beside what was there before it (<file>.before), so a failed
# deploy can put the server back as it was. Kept only until this run ends.
placed=()
# put a file in place if it differs from what is there; says so by succeeding
place() { # <from> <to> <mode>
  cmp -s "$1" "$2" && return 1
  if [ -e "$2" ]; then cp -pf "$2" "$2.before"; else rm -f "$2.before"; fi
  placed+=("$2")
  install -m "$3" "$1" "$2.new" && mv -f "$2.new" "$2"
}
relay=0; caddy=0; units=0; done=0
# what was there before, back in place, and what was restarted started again on it
roll_back() {
  [ "${#placed[@]}" = 0 ] && return 0
  echo "putting back the ${#placed[@]} file(s) this deploy changed"
  for f in "${placed[@]}"; do
    if [ -e "$f.before" ]; then mv -f "$f.before" "$f"; else rm -f "$f"; fi
  done
  [ "$units" = 1 ] && systemctl daemon-reload
  if [ "$relay" != 0 ] && [ -e "$R/opt/airband/airband-relay" ]; then systemctl restart airband-relay && answers && echo "the relay from before is running again"; fi
  if [ "$caddy" != 0 ] && [ -e "$R/usr/local/bin/caddy" ]; then systemctl restart caddy && echo "Caddy runs on its settings from before"; fi
  return 0
}
finish() {
  if [ "$done" = 1 ]; then
    for f in "${placed[@]}"; do rm -f "$f.before"; done
  else
    roll_back || true
  fi
}
trap finish EXIT
answers() { for _ in $(seq 1 40); do curl -sf -o /dev/null http://127.0.0.1:"$PORT"/healthz && return 0; sleep 0.5; done; return 1; }

# settings that are not secret, as the infrastructure has them now, from the parameter deployment.json names
settings=$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["relay"]["parameters"]["env"])' "$here/deployment.json")
aws ssm get-parameter --region "$region" --name "$settings" --query Parameter.Value --output text > "$here/relay.env"
grep -q '^AIRBAND_RELAY_DYNAMO=' "$here/relay.env"
place "$here/relay.env" "$R/etc/airband/relay.env" 644 && { relay=1; caddy=1; }
. "$R/etc/airband/relay.env"
# Caddy proves the names by records in the DNS zone: in Route 53, as this server (DNS unset), or at Cloudflare
# (DNS=cloudflare), with the token kept encrypted in the parameter CLOUDFLARE_TOKEN_PARAMETER names, which can write that zone's
# records and do nothing else. The token goes in a file only root reads; systemd hands it to Caddy.
provider=${DNS:-route53}
case "$provider" in
  route53)
    printf 'dns route53 {\n\thosted_zone_id {$ZONE_ID}\n}\n' > "$here/dns.caddy"
    : > "$here/caddy-dns.env" ;;
  cloudflare)
    printf 'dns cloudflare {env.CF_API_TOKEN}\n' > "$here/dns.caddy"
    (umask 077; printf 'CF_API_TOKEN=%s\n' "$(aws ssm get-parameter --region "$region" --name "$CLOUDFLARE_TOKEN_PARAMETER" --with-decryption --query Parameter.Value --output text)" > "$here/caddy-dns.env")
    grep -q '^CF_API_TOKEN=.' "$here/caddy-dns.env" ;;
  *) echo "DNS=$provider: not a zone this knows"; exit 1 ;;
esac
place "$here/dns.caddy" "$R/etc/caddy/dns.caddy" 644 && caddy=1
place "$here/caddy-dns.env" "$R/etc/airband/caddy-dns.env" 600 && caddy=2
rm -f "$here/caddy-dns.env" "$R/etc/airband/caddy-aws.config"

# a Caddy with the module for that zone (one is put in the bucket by hand: infra/cdk.mjs says how)
if [ ! -x "$R/usr/local/bin/caddy" ] || ! "$R/usr/local/bin/caddy" list-modules | grep -qx "dns.providers.$provider"; then
  aws s3 cp --only-show-errors "s3://$SHIP_BUCKET/caddy/caddy-linux-arm64" "$here/caddy"
  place "$here/caddy" "$R/usr/local/bin/caddy" 755 && caddy=2
fi
place "$here/Caddyfile" "$R/etc/caddy/Caddyfile" 644 && caddy=1
place "$here/caddy.service" "$R/etc/systemd/system/caddy.service" 644 && { caddy=2; units=1; }
place "$here/airband-relay.service" "$R/etc/systemd/system/airband-relay.service" 644 && { relay=1; units=1; }
place "$here/start" "$R/opt/airband/start" 755 && relay=1
place "$here/airband-relay" "$R/opt/airband/airband-relay" 755 && relay=1
if [ "$units" = 1 ]; then systemctl daemon-reload && systemctl restart systemd-journald; fi
systemctl enable --quiet airband-relay caddy

# a Caddyfile that Caddy would refuse stops the deploy here, before anything is restarted, and everything is put
# back as it was
if ! (set -a; . "$R/etc/airband/relay.env"; . "$R/etc/airband/caddy-dns.env"; set +a; "$R/usr/local/bin/caddy" validate --config "$R/etc/caddy/Caddyfile" --adapter caddyfile 2>&1 | tail -3; exit "${PIPESTATUS[0]}"); then
  echo "Caddy refuses its new settings"
  exit 1
fi

if [ "$relay" = 1 ] || ! systemctl is-active --quiet airband-relay; then
  systemctl restart airband-relay
  if ! answers; then
    echo "the new relay does not answer:"; journalctl -u airband-relay -n 30 --no-pager || true
    exit 1
  fi
  echo "the relay was restarted and answers"
else
  echo "the relay is unchanged and was left running"
fi

if ! systemctl is-active --quiet caddy || [ "$caddy" = 2 ]; then
  systemctl restart caddy
  echo "Caddy was started"
elif [ "$caddy" = 1 ]; then
  systemctl reload caddy
  echo "Caddy took its new settings"
fi
done=1
journalctl -u airband-relay -n 6 --no-pager -o cat || true
