# Security updates

Debian's own packages reach KwickOS systems through the Debian archive and `kwick-update` (see [UPDATES](UPDATES.md): security
updates install automatically by default on every image, other updates are announced). This page is about everything KwickOS
pins itself: the lean musl builds in `config/musl-lean/sources`, BusyBox, the Nix installer tarballs in `config/nix.env`
([NIX](NIX.md)), the Go modules, the GitHub Actions and the agent catalog.

## What runs

| workflow | when | what it does |
|---|---|---|
| `security-watch.yml` | daily 04:23 UTC and on demand | checks every pin, opens pull requests and issues |
| `pins.yml` | every pull request | re-verifies every pinned signed source against its upstream signature, and builds the lean set when `config/musl-lean` changed |
| `security.yml` | push, pull request, daily | fuzzing and the CVE gate (kernel, govulncheck, osv-scanner, Alpine security database, grype) |
| `secwatch-heal.yml` | hourly | for each security pull request with auto-merge on: cancels check runs stuck in the queue for over 45 minutes, starts build, pins and security again on the head commit when their latest result is missing, failed or cancelled, rebases the branch onto main when every check passed but GitHub still blocks the merge on stale results, and turns auto-merge back on, so a fix merges and releases with nobody touching it |
| `kernel-watch.yml` | every 6 hours | commits kernel.org stable bumps to `main` and releases |
| Dependabot | daily | GitHub Actions (kept pinned by SHA) and Go modules |

## The pipeline

`security-watch.yml` has three jobs, split by privilege:

1. `upstream` (read-only token) runs `scripts/secwatch.sh scan`: for every row of `config/secwatch/components.tsv` it lists
   upstream releases, reads Alpine's security database for the pinned version, picks a target, downloads it and verifies it.
   It also checks the agent catalog against OSV (GIT ecosystem), the agent lockfiles with osv-scanner, the age of the CA
   bundle and the expiry of the pinned signing keys. It writes `plan.tsv` (what to change) and `findings.tsv` (what is
   wrong), and nothing else.
2. `gomod` (read-only token) runs `govulncheck`, `go get -u=patch`, the fixed versions govulncheck asks for, `go mod tidy`,
   `go build`, `go vet` and `go test`. The code of updated dependencies runs here, so this job has no write token. A bump is
   only offered when all of that passes.
3. `propose` (the only job with write permissions) validates both artifacts against strict patterns, applies them to a fresh
   checkout of `main`, bumps the patch number in `VERSION`, and opens or updates pull requests and issues. It never executes
   anything that came from upstream.

Nothing is committed to `main` by the watcher. The pull requests are the gate: `main` is only changed by merging a pull
request, and the required checks are the build, the CVE gate and `pins-gate`.

### Which updates merge themselves

| class | branch | automatic |
|---|---|---|
| signed pin, same series (`nginx 1.30.6 -> 1.30.8`, `nix 2.36.0 -> 2.36.1`), or a compatible series when an advisory is fixed there (`curl 8.x`) | `secwatch/pins-auto` | auto-merge once checks pass |
| Go modules (patch bumps, govulncheck fixes) | `secwatch/gomod` | auto-merge once checks pass |
| upstream without signatures (SQLite, mbedTLS, libffi, brotli, the CA bundle) | `secwatch/pins-review` | never; a person reviews |
| a new minor or major series (`nginx 1.32`, `openssl 3.6`, `git 2.57`) | none | listed in the run summary only |

Merging bumps `VERSION`, and `autorelease.yml` then ships it.

### Signature verification

Verification is mandatory and never trust-on-first-use. For each signed component `config/secwatch/signers.tsv` pins the
allowed signers and `config/secwatch/keys/<fingerprint>.asc` holds the public key; the script checks that every key file is
exactly one key with exactly that fingerprint, imports only those into an empty keyring, and accepts a download only when
`gpg --status-fd` reports `GOODSIG` and one `VALIDSIG` whose primary fingerprint is a pinned signer, with no expired,
revoked or unknown key. The daily recheck of sources already pinned (`verify-pins`) also accepts a key that expired after it signed, since the file must still match the sha256 recorded while the key was valid; a new version always needs a current key. No keyserver is ever contacted. The sha256 recorded in `sources` is computed from the file that
passed. Python 3.14 and later are signed with Sigstore only (PEP 761), so Python is verified with `cosign verify-blob`
against the release manager's pinned identity and OIDC issuer for that series. Git's `.sign` covers the decompressed tar and
is checked that way. Nix publishes no detached signature for its binary tarballs, but every tarball is also a store path in
cache.nixos.org: `scripts/nix-tarball-verify.py` reads the store path from the release's own install script, checks the narinfo's
ed25519 signature against the cache key pinned in `signers.tsv` (kind `nixcache`), hashes the NAR against the signed NarHash and
requires the tarball inside it to be identical to the download. The three Nix rows (`nixamd64`, `nixarm64`, `nixriscv64`) share
one version in `config/nix.env` and only move together: a release that verifies on some architectures only is held back with a
finding. A bad or unverifiable signature never produces a pull request: it produces a high severity issue.

`config/secwatch/mirrors.tsv` lists fallback download sources for a component (BusyBox: Buildroot and Alpine distfiles, which
publish the tarball but no signature). A mirror only changes where bytes come from: the detached signature is still checked
against the pinned key and the result against the pinned sha256, so a tampered mirror fails. A `sig repo` row lets the check use
the detached signature stored in `config/secwatch/sigs/` when the upstream host is unreachable; a bump downloads and stores the
new signature and removes the old one. `config/secwatch/osv-accepted.tsv` records advisories that have no fixed upstream release
(lock, package, advisory, expiry date, reason); an entry silences its finding only until the expiry date and is listed in the run
summary while active.

`pins.yml` runs the same verification over the pins as they stand in a pull request, so a hand edit or a compromised bot
cannot merge a hash that upstream did not sign.

Components without upstream signatures are never merged automatically. SQLite's published SHA3-256, mbedTLS's
`sha256sum.txt` and curl's `.sha256` for the CA bundle are checked as a cross-check against corruption, not against an
attacker on the same server, which is why a person reviews them.

### OpenSSL patches

`config/musl-lean/sources` carries Alpine's OpenSSL CVE patches. When OpenSSL is bumped, each patch is tried against the new
source: if it applies it stays, if it applies in reverse the fix is already part of the new release and the patch is
removed from `sources` and `config/musl-lean/patches`, and if neither works no pull request is opened and an issue says why.

### Issues

When something cannot be fixed automatically (an advisory without a verifiable release in policy, a bad signature, a failing
Go bump, remaining reachable Go vulnerabilities, an expired signing key, an OSV advisory in an agent pin or lockfile) the
watcher opens an issue labelled `security` and `secwatch`. Each issue carries a key in a hidden comment, so the same finding
updates one issue instead of opening another, and the watcher closes the issue when the finding is gone. Titles and details
are escaped, so upstream text cannot mention users or break the formatting.

The vendor apt repositories ([VENDOR.md](VENDOR.md)) are checked on every run as well: a key in `config/vendor/keys` that
no longer matches the sha256 pinned in `config/vendor/repos.tsv` is a high finding, an expired vendor signing key opens an
issue, and one that expires within 45 days is listed in the summary.

### Adding or changing a component

Add a row to `config/secwatch/components.tsv` (columns are documented by the existing rows), add its signers to
`signers.tsv` and the key to `keys/`, and run `bash scripts/secwatch.sh verify-pins` to prove that the current pin verifies.
A new signing key must be checked against a source the upstream itself publishes before it is committed: the fingerprint is
the trust anchor.

## Repository settings the pipeline needs

* Settings > Actions > General > allow GitHub Actions to create and approve pull requests.
* Settings > General > allow auto-merge.
* A ruleset or branch protection on `main` that requires the status checks `amd64`, `arm64`, `riscv64`, `kpkg-fuzz`, `cve` and `pins-gate`. Auto-merge only
  waits for checks that are required.
* No personal access token. Pushes and pull requests made with the workflow's own token do not start other workflows, so the
  watchers start `build`, `pins` and `security` on their branch themselves, and `autorelease` also runs hourly to release
  merges that a push event never announced.

## Running it by hand

```
bash scripts/secwatch.sh verify-pins     # every signed pin against its upstream signature
bash scripts/secwatch.sh scan            # plan.tsv and findings.tsv in $SECWATCH_OUT
```

The workflow can be started from the Actions tab with `dry_run` to see what it would open without opening it.
