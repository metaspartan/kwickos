# Nix on KwickOS

KwickOS can run the [Nix](https://nixos.org) package manager the way NixOS users know it: a multi-user `nix-daemon`, flakes and
the `nix` command, the official binary cache, a profile per user, and the nixpkgs collection (over 100,000 packages) in the Store
next to Debian and Flathub. Nix is optional and nothing of it is on disk until you turn it on.

## Turning it on

* **Store**: the Home page has a **Nix packages** card. Turn On asks for an administrator password once and shows progress.
* **Terminal**: `sudo kwick-nix enable`.

`kwick-nix enable` does what the official multi-user installer does, without systemd and without running a downloaded script:

1. Downloads the Nix binary tarball that KwickOS pins in `/usr/lib/kwick/nix/nix.env` (from `config/nix.env`) and refuses it
   unless its sha256 matches the pin.
2. Creates the `nixbld` group and 32 build users (`nixbld1`...`nixbld32`, uid 30001 and up, no login).
3. Copies the store paths into `/nix/store`, registers them, and installs Nix and its CA bundle into the default profile
   (`/nix/var/nix/profiles/default`).
4. Writes `/etc/nix/kwick.conf` (owned by kwick-nix) and, the first time, `/etc/nix/nix.conf`, which includes it and then
   `/etc/nix/nix.local.conf` for your own settings:
   ```
   build-users-group = nixbld
   experimental-features = nix-command flakes
   substituters = https://cache.nixos.org
   trusted-public-keys = cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=
   auto-optimise-store = true
   max-jobs = auto
   sandbox = true
   nix-path = nixpkgs=flake:nixpkgs
   ```
5. Writes `/etc/nix/registry.json`, so `nixpkgs` means `github:NixOS/nixpkgs/nixos-26.05`, the stable branch KwickOS pins
   (`NIXPKGS_BRANCH`). `nix run nixpkgs#hello`, `nix shell nixpkgs#ripgrep`, `nix-shell -p hello` and the Store all use it.
6. Enables and starts `nix-daemon.service` under kinit, and the `kwick-nix-gc` and `kwick-nix-index` timers.
7. Downloads the nixpkgs package index for the Store (see below).

Open a new terminal, or sign out and back in once, so your shell and the app menu pick Nix up.

`--single-user` installs Nix owned by the user who ran `sudo` and starts no daemon. Use it only where no service can run (a
container, a chroot); the daemon is the normal mode and works with kinit.

Running `kwick-nix enable` again is safe. When a KwickOS update brings a new pin, `kwick-update` moves Nix to it (see Updates).

## Using it

Everything Nix does works as usual: `nix profile`, `nix run`, `nix shell`, `nix develop`, `nix build`, flakes, `nix-shell`,
`nix-env`. `kwick-nix` adds short commands that the Store and agents use:

```
kwick-nix status [--json]          enabled, version and pin, daemon, branch, index, your package count
kwick-nix search QUERY [--json]    search the nixpkgs index (no evaluation, instant)
kwick-nix info ATTR                one package from the index
kwick-nix install ATTR... [--unfree]
kwick-nix remove ATTR...
kwick-nix upgrade [ATTR...]        your profile; all packages when no ATTR is given
kwick-nix list [--json]            your profile, with the versions the index offers
kwick-nix gc [--older-than 30d]
sudo kwick-nix upgrade --all-users every user's profile, and Nix itself to the KwickOS pin
sudo kwick-nix index [--force]     refresh the package index now
sudo kwick-nix disable [--yes]     remove Nix
```

`install` is `nix profile add nixpkgs#ATTR`. Names are nixpkgs attribute paths such as `ripgrep`, `gimp` or `kdePackages.kate`;
anything else (a flake reference, a path, shell text) is refused. Unfree packages need `--unfree` (the Store passes it when you
press Get on a page that says the licence is unfree), which sets `NIXPKGS_ALLOW_UNFREE=1` for that one evaluation.

Each user has their own profile (`~/.nix-profile`, which points into `~/.local/state/nix/profiles`). Installing needs no
administrator: the daemon builds or downloads into the shared store, and a package one user installed is reused for the next.

## Menus, Spotlight and icons

`/etc/profile.d/40-kwick-nix.sh` puts `~/.nix-profile/bin` first on `PATH` (packages you chose win over the system's), the default
profile's `bin` last, adds `~/.nix-profile/share` and the default profile's `share` to `XDG_DATA_DIRS`, and sets `NIX_PROFILES` and
`NIX_SSL_CERT_FILE`. Plasma sources `/etc/xdg/plasma-workspace/env/30-kwick-nix.sh`, which adds the same folders even before Nix
is turned on, so apps installed later in the same session appear in the launcher, Spotlight and the dock with their icons:
`kwick-nix install` refreshes the KDE menu cache (`kbuildsycoca6`) after every change. The Store's Open button looks in the Nix
profile first for Nix apps.

## The Store

With Nix on, the Store gains a **Nix** source:

* **Apps with app store metadata.** When a Debian app (with its AppStream data: name, icon, screenshots, description) has the same
  name in nixpkgs (`gimp`, `inkscape`, `kdePackages.kate` for `kate`...), the Nix build joins the same app page, exactly as Flathub
  and Debian builds of one app are grouped. The version strip shows all sources; the source chips switch between them, and search
  results filtered to Nix install the Nix build.
* **Every other package.** Search also lists nixpkgs packages that have no app page yet, as plain rows ("Nix package"), like Debian
  packages without AppStream data.
* **App pages** show the nixpkgs version and the one in your profile, licence and homepage, and a security line: insecure versions
  (nixpkgs marks them and Nix refuses them), unfree licences, or the note that there is no binary cache (riscv64).
* **Installed** lists your profile. **Updates** has a Nix section with every package whose nixpkgs version is newer than yours;
  Update All includes it. Installing, removing and updating run as you, with no password, and show progress.
* **Turn Off…** on the Nix card removes Nix after a confirmation (below).

### The package index

The Store does not evaluate nixpkgs. It reads `packages.json.br`, which the NixOS channel publishes with every revision
(`https://channels.nixos.org/nixos-26.05/packages.json.br`, about 10 MB), and turns it into a 17 MB tab-separated index:
attribute, name, version, description, homepage, licence, unfree/insecure flags and main program, for this machine's
platform only (broken packages and packages that do not build for this architecture are left out).

* `/var/cache/kwick/nix/index-BRANCH-SYSTEM.tsv` and `.meta` (revision, time, count), built by root: at `kwick-nix enable`, by
  `kwick-nix-index.timer` (15 minutes after boot, then every 12 hours; nothing is downloaded when the channel revision did not
  change) and by `kwick-update check`.
* When that is missing or older than three days, the Store builds a copy for you in `~/.cache/kwick/nix/`.
* Brotli decompression is built into `kwick-nix-index`; downloads go through `curl` (or `wget` when curl is missing).

## Updates

* `kwick-update check` refreshes the index and lists every user's Nix packages that have a newer version (kind `nix` in
  `kwick-update status --json`, with the user in the summary). The Updates app shows them as **Nix Packages**.
* `kwick-update upgrade nix` runs `kwick-nix upgrade --all-users`: each user's profile is upgraded as that user
  (`nix profile upgrade --all`), and Nix itself is moved to the KwickOS pin if it differs.
* `kwick-update upgrade apps` (and `all`) include the Nix profiles, so automatic app updates (Updates > Automatic Updates > apps)
  cover Nix too.
* `nix profile upgrade` follows the registry: profiles installed from `nixpkgs` move to the newest revision of the pinned
  branch.

## Garbage collection

`kwick-nix-gc.timer` runs `kwick-nix gc` weekly (randomized by up to an hour, caught up after downtime): generations older than
`GC_OLDER_THAN` (30 days) of every user's profile and of the default profile are deleted, then `nix-store --gc` frees what nothing
uses. As a user, `kwick-nix gc` deletes your own old generations. Change the age in `/etc/kwick/nix.conf`:

```
GC_OLDER_THAN=14d
NIXPKGS_BRANCH=nixos-26.05
```

## Removing it

`sudo kwick-nix disable` (or Turn Off… in the Store) asks for confirmation (`--yes` skips it; without a terminal it refuses with
exit code 3), then stops and disables the daemon and timers, deletes `/nix` (only its contents when `/nix` is a mount point),
`/etc/nix`, the index and kwick-nix's state, the `nixbld` users and group, and every user's `~/.nix-profile`, `~/.nix-defexpr`,
`~/.nix-channels`, `~/.local/state/nix` and `~/.cache/nix`. Nothing else is touched; turning Nix on again starts fresh.

## riscv64

Nix publishes a riscv64 build of itself, so `kwick-nix enable` works on RISC-V boards, but cache.nixos.org has no riscv64
packages: every package is built from source on the machine, which takes hours for anything large. The Store says so on the Nix
card and on every Nix app page, and still lets you install (sources come from the cache, so only compiling happens locally).

## Security

* The pin. `config/nix.env` holds the Nix version, the sha256 of the amd64, arm64 and riscv64 tarballs, the nixpkgs branch and the
  cache key. kwick-nix ships it inside the signed KwickOS package and refuses any tarball that does not match.
* The security watcher tracks it (rows `nixamd64`, `nixarm64`, `nixriscv64` in `config/secwatch/components.tsv`). For each new Nix
  release it verifies the tarball with `scripts/nix-tarball-verify.py`: the per-version install script names the store path of
  the tarball, the store path's narinfo must carry a valid ed25519 signature from the pinned cache key
  (`config/secwatch/signers.tsv`, the same key Nix itself trusts), the NAR must hash to the signed NarHash, and the tarball inside
  it must be byte-identical to the download. The release's `.sha256` file is checked as well. A bump only happens when all three
  architectures verify; it is merged automatically within a minor series like the other signed pins
  ([SECURITY-UPDATES](SECURITY-UPDATES.md)). `bash scripts/secwatch.sh verify-pins` re-verifies the current pin.
* Packages come from cache.nixos.org and are checked by Nix against the same pinned key. Builds run in the Nix sandbox as the
  `nixbld` users.
* Nix packages are not sandboxed at run time: they run with your permissions, like Debian packages.
* The nixpkgs branch is a stable NixOS release. NixOS supports each release for seven months; KwickOS moves `NIXPKGS_BRANCH` to the
  next release when it comes out (26.11 replaces 26.05, which ends on 2026-12-31).

## Agents

kwick-mcp's `packages_search`, `packages_installed` and `packages_install` take `"source": "nix"`, and `system_upgrade` takes the
scope `nix`. Nix installs go into the user's profile after the user approves; no administrator password is asked. Agents cannot
turn Nix on. See [AGENTS.md](AGENTS.md).

## Files

| Path | What |
|---|---|
| `/usr/bin/kwick-nix` | the command |
| `/usr/lib/kwick/nix/kwick-nix-index` | index builder, search and profile reader (Rust, built from `src/rust/kwick-nix-index`, used by kwick-nix and the Store) |
| `/usr/lib/kwick/nix/nix.env` | the pin |
| `/usr/lib/systemd/system/nix-daemon.service` | the daemon unit for kinit (only starts when Nix is installed) |
| `/usr/lib/systemd/system/kwick-nix-gc.{service,timer}`, `kwick-nix-index.{service,timer}` | weekly garbage collection, index refresh |
| `/etc/profile.d/40-kwick-nix.sh`, `/etc/xdg/plasma-workspace/env/30-kwick-nix.sh` | shell and Plasma environment |
| `/etc/nix/nix.conf`, `kwick.conf`, `nix.local.conf`, `registry.json` | Nix configuration |
| `/etc/kwick/nix.conf` | `GC_OLDER_THAN`, `NIXPKGS_BRANCH` |
| `/var/lib/kwick/nix/state` | mode, version, when it was enabled |
| `/var/cache/kwick/nix/` | the package index |
