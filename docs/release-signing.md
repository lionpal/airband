# Signed releases

Everything that installs or updates airband downloads it from airband.dev. Until releases were signed, each
download was checked against a SHA-256 that airband.dev served beside it, so anyone who took the server or its
bucket could replace a file and its checksum together. Now each release has a list of its files, signed with a key
airband.dev never holds, and a download is taken only when that list's signature holds and the list names the
file. The catalogue already worked this way (`crates/airband-core/src/catalog/check.rs`); releases use the same
signature (Ed25519, in base64 beside the document) with a key of their own.

## What is signed

Beside each version's files, airband.dev serves:

    releases/<version>/release.json                  the tower (airband itself)
    releases/<version>/release.json.sig
    releases/client/windows/<version>/release.json   the Windows client
    releases/client/windows/<version>/release.json.sig

`release.json` names what it is a release of, which version, and every file of it with its SHA-256, one line
to a file (install.sh reads it with no JSON reader, once its signature holds):

    {
      "schema": "airband.release/1",
      "product": "airband",
      "version": "1.4.0",
      "files": {
        "airband-1.4.0-aarch64-apple-darwin.tar.gz": "…",
        …
      }
    }

`release.json.sig` is the Ed25519 signature of those exact bytes, in base64. The product and version are inside
what is signed, so the list of one release cannot vouch for a file said to be of another, and a tower's list is
never taken for the client's. `airband_core::release` reads and checks it; `airband release list | sign | key |
check` makes and checks it from the command line.

The `.sha256` files and `latest.json` are still published: the Homebrew tap reads them, and so do install
scripts and clients from before signing. Neither is trusted by anything that holds the key.

## The keys, and where each lives

| Key | Private half | Public half (pinned) | Signs |
|---|---|---|---|
| Release key (Ed25519) | `~/code/keys/airband-release.key` on the Mac (signs the tower) and on the Windows PC (signs the client), and a copy in the password manager. Never in the repository, never a GitHub secret, never on airband.dev. | `crates/airband-core/src/release.key` (built into the tower and the Windows client) and the `release_key=` / `$releaseKey =` line of `site/install.sh`, `site/install.ps1` and `site/install-client.ps1`. `scripts/release-key.sh` writes all four; a test holds them to one key. | `release.json` of every tower and client release |
| Catalogue key | `~/code/keys/airband-catalog.key` | `crates/airband-core/src/catalog.key.in` | the catalogue (`scripts/publish-catalog.sh`) |
| Apple Developer ID | the Mac's keychain | Apple's | the Mac binaries (`scripts/sign-mac.sh`) |

The release key is not the catalogue key: what one signs is never checked against the other, so a catalogue cannot
pass for a release or the other way round, and either can be replaced without touching the other.

It is held offline rather than as a GitHub secret on purpose: with it on GitHub, anyone who took the workflow or the
account could sign a release. The price is that a person signs each release on a computer that holds it. The Mac
already has to publish its own files by hand (GitHub has no Developer ID certificate), and the Windows client is
built and published from the PC, so each signs where its files already are.

## Making the key (once)

On the Mac, in this repository:

    mkdir -p ~/code/keys && chmod 700 ~/code/keys
    (umask 077 && od -An -N32 -tx1 /dev/urandom | tr -d ' \n' > ~/code/keys/airband-release.key)
    wc -c ~/code/keys/airband-release.key        # 64: its 32 bytes, in hex

That file is the key: anyone who has it can sign a release every copy of airband will install. Then:

1. Keep a copy offline: put its 64 characters in the password manager as a secure note ("airband release key").
2. Put the same file on the Windows PC that publishes the client, at `%USERPROFILE%\code\keys\airband-release.key`
   (`~/code/keys/airband-release.key` in Git Bash), from the password manager, not by mail or chat.
3. Print its public half and pin it everywhere:

       cargo run -q --release -p airband-cli -- release key ~/code/keys/airband-release.key
       scripts/release-key.sh <what that printed>
       cargo test -p airband-core release

4. Commit the four files `release-key.sh` changed and push to main.

Nothing else needs a secret: no GitHub secret is added for signing.

## The first signed release

The install scripts on airband.dev change only when the site deploys, and the site's deploy now refuses to put out
scripts holding a key until the releases they install are signed with it (`scripts/check-signed.sh … latest
--list-only` in `deploy-site.yml`). So after pinning the key, the deploy of that commit fails on purpose and the
scripts live stay the old ones, until:

1. Raise the version in `Cargo.toml`, push, and run the Release workflow. It publishes the Linux and Windows files,
   each attested, and stops before `latest.json`, as before, because the Mac's files are not there yet.
2. On the Mac: `scripts/package.sh aarch64-apple-darwin x86_64-apple-darwin`, then
   `scripts/publish-mac.sh`. Once every file is served it runs `scripts/sign-release.sh tower`, which signs the
   Mac's files as they are in its `dist/` and every other file only once `gh attestation verify` says the Release
   workflow built it from main, has each Mac binary check the list (a Mac's install.sh relies on that), and uploads
   `release.json.sig`, then `release.json`.
3. Run the Release workflow again. It checks the signed list against every file served, with openssl as install.sh
   does and with the new binary, and only then writes `latest.json`.
4. On the PC: `scripts\package-windows-client.ps1`, then `scripts/publish-windows-client.sh <version>`. It signs the
   client's list from the zips in `dist/` before `latest.json` names the version.
5. Run the "Deploy airband.dev" workflow again (Actions, Run workflow). It finds both latest releases signed with
   the pinned key and puts out the install scripts that hold it.

Each release after that is steps 1 to 4. `scripts/sign-release.sh … --dry-run` makes, signs and checks a list
without uploading it. A published list is never replaced, as a published file is not.

## Who checks what

| What | Checks the signed list with | Then |
|---|---|---|
| `install.sh`, Linux | openssl (`pkeyutl -verify -rawin`, OpenSSL 1.1.1 or newer) and the key the script pins, before anything is unpacked | refuses, with how to get openssl, where openssl cannot check Ed25519 |
| `install.sh`, Mac | macOS's openssl is LibreSSL, which (as far as we know, to macOS 15) cannot check Ed25519; a probe on RFC 8032's example finds out either way. Then the binary is unpacked and taken only when `codesign` says it carries airband's Developer ID (team 6LYK439Z4F, identifier `dev.airband.tower`, Apple's anchor), and that binary checks the list and the archive with the key built into it (`airband release check`) | a Mac with Homebrew's OpenSSL first on its PATH takes the openssl way |
| `install.ps1`, `install-client.ps1` | Ed25519 worked out in PowerShell itself (`Test-AirbandSignature`: .NET's BigInteger and SHA-512), because Windows PowerShell 5.1 runs on .NET Framework, which has no Ed25519. About a third of a second. The same code in both scripts, word for word (a test holds them) | |
| Windows client's Update (`Update.cs`) | the core (`client_release`, `client_download_refused` in `crates/airband-radio/src/desk/client_release.rs`) with the key built into it; the zip is checked before it is unpacked | installs with the `install-client.ps1` that came inside its own zip, never one fetched from airband.dev |
| Release workflow | `scripts/check-signed.sh tower`: openssl with install.sh's own code, and the new binary | writes `latest.json` only when both hold |
| Site deploy | `scripts/check-signed.sh tower latest --list-only` and `client latest --list-only` | deploys only when they hold |
| The tower updating itself (`crates/airband-cli/src/update.rs`) | the core (`release::open_with`) with the key built into the running tower; the file's SHA-256 against the list, before it is unpacked | never with the key `unset`; tried once before it is put in place, and watched after (docs/compatibility.md) |

The install line and Homebrew update it too; the install scripts check as above.

Tests: `cargo test -p airband-core release` and `cargo test -p airband-radio client_release` (signed and taken, a
file changed, the list changed, another key, another version or product, a build with no key);
`tools/release-signing-test.sh` runs install.sh's own check against a made-up release signed with a throwaway key in
a temporary folder, and `tools/release-signing-test.ps1` does the same for the PowerShell installers' code in Windows
PowerShell 5.1 (see the top of each).

## What a copy from before signing does

- An installed tower from before this has nothing that reads `release.json`, and nothing changes for it: it is
  updated by the install line or Homebrew as before, and the install line now checks the signature.
- A Windows client from before this runs the `install-client.ps1` airband.dev serves when he clicks Update. Once
  the site serves the script holding the key, that script checks the signature, so the update it installs is
  checked, and from that version on the client checks every update itself with the key built into it and runs its
  own installer. Until he updates, a client from before this trusts whatever script airband.dev serves: that
  cannot be changed in a copy already installed.
- A client built after this but before the key was pinned (`client_release_key_held` is false) updates as the old
  ones do.
- Before the key is pinned (`release.key` says `unset`), the scripts check the published checksum as before, say
  nothing is signed when publishing, and the workflow's and deploy's checks pass.

## Where the build came from: attestations

The Release workflow attests each archive and binary it builds (`actions/attest-build-provenance`), so anyone can tie
a download to the commit and the run that built it:

    gh attestation verify airband-1.4.0-x86_64-unknown-linux-gnu.tar.gz \
      --repo lionpal/airband --signer-workflow lionpal/airband/.github/workflows/release.yml

The Mac's files are built on the Mac, not by the workflow, so they carry no attestation; they carry Apple's Developer
ID signature and notarisation instead (`codesign -dv --verbose=2 airband` names the team), and the signed list.

## What this does not cover

- **`curl … | sh` runs whatever script airband.dev serves.** The key pinned in install.sh protects against a file
  or checksum swapped in the bucket, not against the script itself being replaced, since it comes from the same
  server. What helps: read the script before running it, or check it against GitHub, a second server that whoever
  took airband.dev does not also hold:

      curl -fsSL https://airband.dev/install.sh -o install.sh
      curl -fsSL https://raw.githubusercontent.com/lionpal/airband/main/site/install.sh | cmp - install.sh && sh install.sh

  (in the minutes after a push to main the two can differ until the site deploys). Installing with Homebrew, and
  later winget, takes the script out of it; see the tap below.
- **The Homebrew tap** (`lionpal/homebrew-airband`) updates its formula from `latest.json` and the `.sha256` files
  by itself, so whoever took airband.dev could still point it at their files. Its update job should check
  `release.json` the way `scripts/check-signed.sh` does before it changes the formula. That job lives in the tap's
  repository and is not changed here.
- **Rollback.** `latest.json` is not signed, so airband.dev could name an older version, whose signed list is still
  signed. The installers then install that older, genuine release; the Windows client never updates to a version
  older than its own. A list that runs out (as the catalogue's does) would close this, at the price of re-signing
  every release on a clock.
- **Freeze.** Whoever holds airband.dev can stop serving updates altogether; nothing here can tell.
- **Linux without openssl** (some containers) cannot install with install.sh: it refuses rather than install
  unchecked, and says how to get openssl.
- **A Mac with neither** Homebrew's openssl **nor** a binary signed with the Developer ID (a release built without
  the certificate, as 0.9.6 was) cannot install: such a release is refused.
- **The key itself.** Anyone with the private half can sign a release every installer and client takes. If it is
  ever exposed: make a new one, pin it, and release; every client built before then still trusts the old key, and
  takes what it signs, until it is updated. There is no revocation.
- **The Windows binaries carry no Authenticode signature** (no code-signing certificate yet), so Windows itself does
  not vouch for them; the signed list and the attestation do.
