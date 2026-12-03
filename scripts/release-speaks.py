#!/usr/bin/env python3
# What a release of the `airband` command speaks, checked against every build of the app that is out
# (apps/apple/live-builds.json), and written as latest.json says it:
#   scripts/release-speaks.py <airband version --json> apps/apple/live-builds.json > latest.json
# Fails, writing nothing, when the release reads no version of the radio protocol that one of those builds
# speaks: a tower updated to it could not talk to that phone. latest.json is what the Homebrew tap updates from,
# so such a release is never named the latest. The same rule is a test in airband-core
# (radio::tests::this_build_reads_a_version_every_live_app_build_speaks), which fails first.
import json
import sys


def main(build_path, live_path):
    build = json.load(open(build_path))
    live = json.load(open(live_path))
    radio = build["speaks"]["radio"]
    cannot = [
        b["app"]
        for b in live["builds"]
        if max(radio["oldest"], b["radio"]["oldest"]) > min(radio["newest"], b["radio"]["newest"])
    ]
    if cannot:
        sys.exit(
            "airband %s reads airband.radio/%d to %d, which no version of these app builds speaks: %s"
            % (build["version"], radio["oldest"], radio["newest"], ", ".join(cannot))
        )
    json.dump({"version": build["version"], "speaks": build["speaks"]}, sys.stdout)
    print()


if __name__ == "__main__":
    main(*sys.argv[1:3])
