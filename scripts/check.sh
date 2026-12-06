#!/bin/sh
# The checks, run on this computer before a push: the linter and the unit tests that CI runs too, and with --full
# the end-to-end suites. CI does more (every system, the phone build); this catches most of what it would.
#
#   scripts/check.sh           the linter (for this Mac, Linux and Windows), then the unit tests of every crate
#                              (under a minute once built)
#   scripts/check.sh --full    those, then the end-to-end suites this computer can run, side by side, from the one
#                              list CI runs too (tools/suites.py): the ones that need no model always, and those that
#                              need Claude Code, a simulator or a Gemini key when this computer has them
#
# `git push` runs the first form by itself (.githooks/pre-push, turned on once with
# `git config core.hooksPath .githooks`). CI on GitHub runs on every push too: every system the tower is meant
# for, the phone build, and the end-to-end suites that need no model.
set -e
# Run by `git push` in a linked worktree, git hands its hook the repository by name (GIT_DIR and its kin), and
# every git a test starts would then act on this repository and not on the test's own: one `git init --bare` in
# a test made the real one bare. The tests get none of it.
unset $(git rev-parse --local-env-vars 2>/dev/null) 2>/dev/null || true
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
# the linter first: a warning from it fails the check
cargo clippy -q --workspace --all-targets -- -D warnings
# The same linter as it reads the code for Linux and for Windows, which CI builds the tower on: code built on
# one system only and reached from code built on every one is caught here, before a push. Read, never linked,
# so the C the crates compile (sqlite, ring) is stood in for by a compiler and an archiver that make empty
# files; the build cache is left out of that, as it would try to compile the C itself.
none=$(mktemp -d "${TMPDIR:-/tmp}/airband-cross.XXXXXX")
trap 'rm -rf "$none"' EXIT
printf '#!/bin/sh\nfor a; do case $a in -out:*) : >"${a#-out:}" ;; *.a|*.lib) : >"$a" ;; esac; done\n' >"$none/ar"
chmod +x "$none/ar"
installed=$(rustup target list --installed)
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  if ! printf '%s\n' "$installed" | grep -qx "$target"; then
    echo "The Rust target $target is not installed:  rustup target add $target"
    exit 1
  fi
  t=$(printf '%s' "$target" | tr - _)
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
      # On Windows, under Git Bash: its own target is read with its own compiler, and the stand-ins for Linux are
      # batch files, as a build script there cannot start a shell script
      if [ "$target" = x86_64-pc-windows-msvc ]; then
        cargo clippy -q --workspace --all-targets --target "$target" -- -D warnings
        continue
      fi
      printf '@exit /b 0
' >"$none/cc.cmd"
      printf '@if not "%%~2"=="" type nul >"%%~2"
' >"$none/ar.cmd"
      env -u RUSTC_WRAPPER "CC_$t=$(cygpath -w "$none/cc.cmd")" "AR_$t=$(cygpath -w "$none/ar.cmd")" cargo clippy -q --workspace --all-targets --target "$target" -- -D warnings
      ;;
    *) env -u RUSTC_WRAPPER "CC_$t=/usr/bin/true" "AR_$t=$none/ar" cargo clippy -q --workspace --all-targets --target "$target" -- -D warnings ;;
  esac
done
cargo test -q --release -p airband-core -p airband-io -p airband-relay -p airband-radio -p airband-cli
[ "$1" = "--full" ] || exit 0
# The suites run a build with the stand-ins in it (test accounts and addresses read from the environment). It is
# built into a folder of its own, never where the README installs from, so it can never become his copy.
# made whole from the start: the suites start programs in other folders, which find it by this path
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/stand-ins"
case "$CARGO_TARGET_DIR" in /*) ;; *) CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR" ;; esac
export CARGO_TARGET_DIR
cargo build -q --release -p airband-cli -p airband-relay --features airband-cli/stand-ins
# What this computer has, beyond the build: Claude Code signed in (the model suite and e2e-commands), Xcode's
# simulators (e2e-phone), and agy with a Gemini key (e2e-antigravity). tools/suites.py says which suites that runs.
have=""
command -v claude >/dev/null && have="$have claude model"
xcrun simctl help >/dev/null 2>&1 && have="$have simulator"
command -v agy >/dev/null && [ -n "$GEMINI_API_KEY" ] && have="$have gemini_key"
# shellcheck disable=SC2086
exec python3 tools/suites.py run --have $have
