# Post-quantum cryptography

A future quantum computer breaks the elliptic-curve and RSA math behind today's key exchanges and signatures. Traffic recorded
now can be decrypted later ("harvest now, decrypt later"), so key exchange has to move first; signatures matter once such a
machine exists, and for anything that has to stay trustworthy for years, such as a package archive key. KwickOS turns on what
is standardised and shipping today, in the hybrid form the standards ask for: a post-quantum algorithm and a classical one
together, so the result is at least as strong as the classical one alone.

| Area | What KwickOS does | Algorithm |
|---|---|---|
| SSH (server and client) | hybrid post-quantum key exchange only, classical key exchange behind an explicit compatibility switch | `mlkem768x25519-sha256`, then `sntrup761x25519-sha512` |
| TLS through OpenSSL (curl, Python, Qt/KDE, nginx and anything linked to OpenSSL 3.5) | hybrid group preferred and sent as a key share | `X25519MLKEM768` (RFC 10024) |
| TLS in kwick-agents (Go) | hybrid group pinned explicitly in every HTTP client | `X25519MLKEM768` |
| KwickOS apt repository | OpenPGP signature kept for apt, plus an ML-DSA signature over `InRelease` that kpkg enforces | ML-DSA-65 (FIPS 204) |
| Disk encryption | unchanged: LUKS2 with AES-256 is already quantum resistant | AES-256-XTS, Argon2id |
| WireGuard | import warns when a profile has no PresharedKey | PSK |

## SSH

`/etc/ssh/sshd_config.d/40-kwick-pq.conf` and `/etc/ssh/ssh_config.d/40-kwick-pq.conf` set

```
KexAlgorithms mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com
```

for the server and the client. `mlkem768x25519-sha256` is ML-KEM-768 combined with X25519 (the OpenSSH default since 10.0);
`sntrup761x25519-sha512` is Streamlined NTRU Prime combined with X25519 (OpenSSH 8.5 and later, so older servers and clients
such as Ubuntu 22.04's still connect post-quantum). Everything else, `curve25519-sha256`, ECDH and finite-field
Diffie-Hellman, is classical only and is refused: an old peer gets `no matching key exchange method found`.

Both Debian 13's OpenSSH (10.0p2) and the lean `kwick-openssh-server` (10.6p2 with LibreSSL) read the same drop-in directory,
and the files are not owned by either package, so switching between them keeps the setting. OpenSSH uses the first value it
finds, and the drop-ins come before the rest of `sshd_config` and `ssh_config`, so they win over those files; a drop-in that
sorts earlier (a lower number) wins over them.

Compatibility switch for peers that cannot do post-quantum key exchange (network gear, old distributions):

```sh
sudo ln -s /usr/share/kwick/ssh/kex-compat.conf /etc/ssh/sshd_config.d/39-kwick-kex-compat.conf
sudo systemctl reload ssh
sudo ln -s /usr/share/kwick/ssh/kex-compat.conf /etc/ssh/ssh_config.d/39-kwick-kex-compat.conf
```

It keeps the hybrid methods first and adds the classical ones after them, so modern peers still negotiate
`mlkem768x25519-sha256`. Remove the link to go back. For one host only, put `KexAlgorithms +curve25519-sha256` under a `Host`
block in `~/.ssh/config`, or use `ssh -o KexAlgorithms=+curve25519-sha256 host` once.

Host keys and user keys stay Ed25519, ECDSA or RSA: OpenSSH has no post-quantum signature key type yet (10.6p2 included).
Signatures cannot be recorded and broken later, so this matters only once a quantum computer exists, and it will be a key
rotation, not a protocol change.

## TLS

OpenSSL 3.5, which Debian 13 ships and which the lean Python is built with, already prefers `X25519MLKEM768` and sends a key
share for it and for X25519 in its first message, so a hybrid handshake costs no extra round trip. KwickOS makes that
explicit and system-wide: `/etc/ssl/openssl.cnf.d/kwick-pq.cnf` holds the group list

```
?*X25519MLKEM768:?SecP256r1MLKEM768 / ?*X25519:?secp256r1 / ?X448:?secp384r1:?secp521r1 / ?ffdhe2048:?ffdhe3072
```

(`*` sends a key share, `?` skips a group a library does not know, `/` separates preference tiers), and
`/usr/lib/kwick/openssl-pq` adds one line, `.include /etc/ssl/openssl.cnf.d/kwick-pq.cnf`, to the end of
`/etc/ssl/openssl.cnf`. It runs after every apt run (`/etc/apt/apt.conf.d/80kwick-openssl-pq`) and when `kwick-update` is
installed, so it also catches `openssl` being installed later. It changes nothing when:

* there is no `/etc/ssl/openssl.cnf` (OpenSSL then uses its built-in defaults, which are the same list);
* the file does not use `openssl_conf = openssl_init`, or already sets `ssl_conf` (your own TLS settings win);
* `/etc/ssl/openssl.cnf.d/kwick-pq.cnf` was deleted: then it removes the line again, leaving Debian's file byte for byte.
  Deleting the file is the opt-out, and apt keeps it deleted.

OpenSSL ignores an `.include` whose target is missing, so the line can never break OpenSSL. Because the include changes
`openssl.cnf`, a later Debian update of that file lands next to it as `openssl.cnf.dpkg-dist`, as with any locally changed
configuration file. Applications that set their own groups (nginx `ssl_ecdh_curve`, `curl --curves`) keep their setting.

Other TLS stacks on the system:

| Stack | Who uses it | Status |
|---|---|---|
| OpenSSL 3.5 | curl, Python, Qt and KDE, git (Debian), nginx and Apache from Debian | `X25519MLKEM768` first |
| LibreSSL 4.4.1 | lean `kwick-nginx` | `X25519MLKEM768` first by default (client and server) |
| Go 1.27 | kwick-agents, Go programs in general | `X25519MLKEM768` first by default; kwick-agents pins it |
| NSS, BoringSSL | Firefox, Chromium | their own defaults include `X25519MLKEM768` |
| mbedTLS 4.1.2 | lean `kwick-curl` and the lean git's HTTPS | classical only (X25519): mbedTLS has no ML-KEM yet |
| GnuTLS 3.8.9 | Debian's `wget`, GLib networking | classical only: Debian builds it without ML-KEM |

kpkg itself has no TLS stack: it fetches `https://` sources through `curl` (preferred) or `wget`, and its trust comes from the
repository signatures, not from TLS. With Debian's curl those fetches are post-quantum; with the lean curl they are not, which
is one reason the repository signature below matters.

The local inference server (`llama-server` started by kwick-agents) listens on localhost over plain HTTP with an API key, so it
has no TLS to configure.

## Repository signatures (ML-DSA-65)

The KwickOS repository keeps its OpenPGP signature (`InRelease`, `Release.gpg`), which every apt and every older kpkg checks,
and adds `dists/stable/InRelease.mldsa`, an ML-DSA-65 signature over the exact bytes of `InRelease`. Because the OpenPGP
signature is inside `InRelease`, the ML-DSA signature covers it too, and an attacker has to break both algorithms.

```
Format: kwickos-pq-signature-v1
Algorithm: ML-DSA-65
Key-Id: 0123456789abcdef
Signature: <base64, 3309 bytes>
```

ML-DSA's context string is `kwickos.dev/apt/InRelease/v1`, so a signature made for anything else never verifies here. The key
id is the first 8 bytes of SHA-256 of the public key. A file may carry several stanzas (one per key), which is how a key is
rotated: sign with old and new key for a release or two, ship the new public key, then drop the old one.

The public key is `/usr/share/keyrings/kwickos-archive-pq.pub` (shipped in the image and by `kwick-update`):

```
Format: kwickos-pq-public-key-v1
Algorithm: ML-DSA-65
Key-Id: 0123456789abcdef
Public-Key: <base64, 1952 bytes>
```

What kpkg does on `apt update`, after the OpenPGP check passed:

| Situation | Result |
|---|---|
| The KwickOS source (`Signed-By: /usr/share/keyrings/kwickos-archive-keyring.*`), the KwickOS PQ key is installed and the OpenPGP-signed Release carries `Kwick-PQ-Signature:` | `InRelease.mldsa` must exist and verify, or the update fails; removing it means breaking the OpenPGP signature too |
| The KwickOS source and key, Release from before the first ML-DSA signature | a present signature must verify and pins the source; a missing one is accepted |
| Any source that has served a valid ML-DSA signature before (pinned in `/var/lib/apt/pq-pins/`) | it must keep doing so; a missing or bad signature fails the update (no downgrade by stripping it) |
| Other sources, when keys are installed in `/etc/apt/trusted.pq.d/*.pub` | a present signature must verify; the first valid one pins the source |
| Signature by a key that is not installed, source not pinned | warning, OpenPGP only |
| No PQ key installed at all | `InRelease.mldsa` is not even fetched (no extra request to Debian's mirrors) |
| `trusted=yes` sources | not checked |

Failures are reported like an OpenPGP failure (`is not signed with its post-quantum (ML-DSA-65) key: ...`) and stop the update.
To accept a repository that deliberately stopped signing, or after replacing its key: `rm /var/lib/apt/pq-pins/<source>`.
Verification uses Go's standard library (`crypto/mldsa`, Go 1.27), so kpkg needs Go 1.27 to build (`go 1.27.0` in
`src/kpkg/go.mod`).

### Signing in the release pipeline

`tools/kwick-pqsign` (Go standard library only) generates keys and signs; `scripts/mkrepo.sh` calls it after the OpenPGP step:

* `KWICK_PQ_SIGNING_KEY` set (base64 of the 32-byte ML-DSA seed): builds the tool, writes `kwickos-archive-pq.pub` to the
  repository root, checks it equals `keys/kwickos-archive-pq.pub` when that file exists, signs `InRelease` into
  `InRelease.mldsa` and verifies the result.
* `--dev-key` outside CI: signs with a throwaway ML-DSA key, like the throwaway OpenPGP key.
* No key, but `keys/kwickos-archive-pq.pub` is committed: fails, because clients with that key would refuse an unsigned repository.

`scripts/mkrootfs.sh` and `scripts/mkupdatepkg.sh` install `keys/kwickos-archive-pq.pub` as
`/usr/share/keyrings/kwickos-archive-pq.pub` when it exists, and `scripts/mksite.sh --mirror` copies `InRelease.mldsa` and the
public key (and fails if the live repository has a key but no signature), so a Pages rebuild cannot strip the signature.

Rollout, in this order:

1. `cd tools/kwick-pqsign && GOTOOLCHAIN=auto go run . keygen <offline dir>` creates `kwickos-archive-pq.seed` (secret, mode 0600) and
   `kwickos-archive-pq.pub`.
2. Store the seed's single line as the GitHub Actions secret `KWICK_PQ_SIGNING_KEY` and pass it into the `mkrepo.sh` container.
3. Publish one release signed with it (clients ignore the extra file, nothing changes for them yet).
4. Commit `kwickos-archive-pq.pub` as `keys/kwickos-archive-pq.pub`. From the next release, images and `kwick-update` ship it,
   and kpkg enforces the signature.

## Kernel

Linux 7.3 can sign modules with ML-DSA (`CONFIG_MODULE_SIG_KEY_TYPE_MLDSA_44/65/87`, selecting `CONFIG_CRYPTO_MLDSA`; needs
OpenSSL 3.5 or later on the build host, and with 3.5 the signature uses CMS signed attributes). KwickOS kernels are built with
`CONFIG_MODULE_SIG=n`, so there is nothing to switch over: turning on module signing means managing a signing key across the
kernel, OpenZFS, NVIDIA and other out-of-tree module builds, and about 3.3 KB more per module. IMA appraisal is not enabled
either. Both are left for a separate decision; the post-quantum part is a one-line Kconfig choice once module signing exists.

## Disk encryption and VPN

* LUKS2 volumes created by `kwick-install` use `aes-xts-plain64` with a 512-bit key (AES-256) and Argon2id. Grover's algorithm
  at most halves the effective key length, so AES-256 stays at 128-bit security; nothing changes. The passphrase is the weak
  point, as before.
* WireGuard's handshake is X25519 only. A PresharedKey mixes a symmetric secret into it and makes recorded traffic safe against
  a future quantum computer, as long as the PSK was exchanged safely. `kwick-vpn import` says so when a profile has none.
  Rosenpass, which rotates such PSKs with a post-quantum handshake, is not in Debian 13; providers such as Mullvad negotiate
  a post-quantum PSK in their own apps.

## Tests

* `src/kpkg/pqsig_test.go`: good, tampered, bit-flipped, wrong-context, wrong-key and forged-key-id signatures; key parsing;
  the policy table above, including stripping the signature after a repository has published one, removing the key from a
  pinned source, and an end-to-end `updateSuite` against a test server with a real OpenPGP Ed25519 clearsignature plus ML-DSA.
* `tools/kwick-pqsign/main_test.go`: keygen, sign, verify, tamper.
* `src/kwick-agents/tlspq_test.go`: every kwick-agents HTTP client completes a handshake with a server that only accepts
  `X25519MLKEM768`, and a classical-only client does not.
* `tests/pq-crypto.sh` (Debian 13 container, `LEAN_DEBS=<dir>` adds the lean packages): `sshd -T` and `ssh -G` show only the
  hybrid methods, a real login negotiates `mlkem768x25519-sha256` against Debian's sshd and the lean 10.6p2 sshd, a classical
  client is refused, the compatibility switch admits it while keeping the hybrid method first; the OpenSSL hook wires,
  is idempotent, really applies (a probe order is honoured), survives a missing include and unwires to Debian's exact file;
  curl, Python (Debian and lean) and `openssl s_client` reach a server that only offers `X25519MLKEM768`; lean nginx negotiates it.
* `tests/pq-repo.sh` (golang container): `mkrepo.sh --dev-key` signs, the real kpkg binary updates with and without the key,
  and refuses a stripped or corrupted signature and a pinned source whose key was removed.
