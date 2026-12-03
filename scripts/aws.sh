# What the scripts that reach the relay's and the site's AWS account share. Sourced, never run:
#
#   AIRBAND_ROOT="$(cd "$(dirname "$0")/.." && pwd)"; . "$AIRBAND_ROOT/scripts/aws.sh"
#
# The names come from infra/deployment.json, which infra/cdk.mjs makes them by. Plain sh, for the scripts that are.
# Needs python3 and the aws CLI signed in to that account.

AIRBAND_DEPLOYMENT="${AIRBAND_ROOT:?set AIRBAND_ROOT to the repository before sourcing scripts/aws.sh}/infra/deployment.json"

# deployment <path>: one name from infra/deployment.json, by its path (relay.region, site.stack, ...)
deployment() {
  python3 -I -c 'import json, sys
value = json.load(open(sys.argv[1]))
for key in sys.argv[2].split("."):
    value = value[key]
print(value)' "$AIRBAND_DEPLOYMENT" "$1"
}

# site_bucket: the bucket the site's stack serves airband.dev from
site_bucket() {
  aws cloudformation describe-stack-resources --stack-name "$(deployment site.stack)" --region "$(deployment site.region)" \
    --query "StackResources[?ResourceType=='AWS::S3::Bucket'].PhysicalResourceId" --output text
}

# put_secret <name> <description> <file>: the secret's text from that file, in the relay's region: the secret is
# made if it is not there, and given a new version if it is. Says which, and the version; never the value.
put_secret() {
  local name="$1" description="$2" file="$3" region there version
  region="$(deployment relay.region)"
  there="$(aws secretsmanager list-secrets --region "$region" --filters Key=name,Values="$name" --query "length(SecretList[?Name=='$name'])" --output text)"
  if [ "$there" = "0" ]; then
    version="$(aws secretsmanager create-secret --region "$region" --name "$name" --description "$description" --secret-string "file://$file" --query VersionId --output text)"
    echo "✓ made the secret $name in $region (version $version)"
  else
    version="$(aws secretsmanager put-secret-value --region "$region" --secret-id "$name" --secret-string "file://$file" --query VersionId --output text)"
    echo "✓ gave the secret $name in $region a new value (version $version)"
  fi
}
