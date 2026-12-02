# Apps from their makers: vendor apt repositories

Some apps are best installed straight from the company that makes them: Google Chrome, the latest Docker Engine,
Visual Studio Code, Microsoft Edge, Brave, Spotify, Tailscale, 1Password and Signal all publish their own Debian
repositories. KwickOS ships a small, pinned catalog of these repositories. The Software app lists them as a source
called **Vendor** and labels each app with its maker ("From Google", "From Docker"), and `kwick-vendor` does the same
from a terminal.

Nothing is added ahead of time. A vendor repository is configured only when you install one of its apps, and removing
the last app that needs it removes the repository too (unless you keep it).

## What is in the catalog

| App | `kwick-vendor` name | Repository | Packages | Architectures |
|---|---|---|---|---|
| Google Chrome | `chrome` | `dl.google.com/linux/chrome/deb stable main` | `google-chrome-stable` | amd64, arm64 |
| Docker Engine | `docker` | `download.docker.com/linux/debian trixie stable` | `docker-ce`, `docker-ce-cli`, `containerd.io`, `docker-buildx-plugin`, `docker-compose-plugin` | amd64, arm64 |
| Visual Studio Code | `vscode` | `packages.microsoft.com/repos/code stable main` | `code` | amd64, arm64 |
| Microsoft Edge | `edge` | `packages.microsoft.com/repos/edge stable main` | `microsoft-edge-stable` | amd64 |
| Brave | `brave` | `brave-browser-apt-release.s3.brave.com stable main` | `brave-browser` | amd64, arm64 |
| Spotify | `spotify` | `repository.spotify.com stable non-free` | `spotify-client` | amd64 |
| Tailscale | `tailscale` | `pkgs.tailscale.com/stable/debian trixie main` | `tailscale` | amd64, arm64, riscv64 |
| 1Password | `1password` | `downloads.1password.com/linux/debian/amd64 stable main` | `1password` | amd64 |
| Signal | `signal` | `updates.signal.org/desktop/apt xenial main` | `signal-desktop` | amd64 |

Architectures are what each vendor publishes (checked against the repositories' `Packages` indexes on 2026-12-02);
an app is hidden on a machine its vendor does not build for. On riscv64 only Tailscale has a vendor build.

### Discord, Parsec and Steam

* **Discord** has no apt repository. Its `.deb` is unsigned (HTTPS only) and the app refuses to start until you download
  the next `.deb` by hand. The Flathub build (`com.discordapp.Discord`) updates on its own with every other app, so the
  Store keeps Discord on Flathub and features it in Work Smarter and Play.
* **Parsec** publishes an unsigned `.deb` that then updates itself inside your home folder. KwickOS keeps the Flathub
  build (`com.parsecgaming.parsec`), which is featured on the Discover page.
* **Steam** already comes from Debian (`steam-installer` via `kwick-gaming install steam`, with the i386 libraries and
  udev rules) or Flathub. Valve's own apt repository only carries the same bootstrapper, so it is not in the catalog.

## How the pinning works

The catalog lives in the repository as [`config/vendor/repos.tsv`](../config/vendor/repos.tsv),
[`config/vendor/apps.tsv`](../config/vendor/apps.tsv) and the vendors' public keys in
[`config/vendor/keys/`](../config/vendor/keys), and is installed to `/usr/lib/kwick/vendor` in the base system (and
by the `kwick-update` package on older installs).

`repos.tsv` has one tab-separated line per repository: name, vendor, URI (`{arch}` is replaced by the machine's
architecture), suite, components, architectures, key files, the **sha256 of each key file**, the **primary key
fingerprints** the files must hold, and the source files the vendor's own package may write for the same repository
(lists are comma-separated, `-` means none). `apps.tsv` has one line per app: name, repository, packages (the first is
the main one), architectures, the Flathub ID it shares an app page with, desktop files, whether the Store shows it ahead
of the Flathub build (`yes`/`no`), display name, summary, categories, services to start, home page and a note for the
app page. Keys are the exact files the vendors publish:

| Repository | Key file (source) | Primary fingerprint(s) |
|---|---|---|
| chrome | `google.asc` (`dl.google.com/linux/linux_signing_key.pub`) | `EB4C 1BFD 4F04 2F6D DDCC EC91 7721 F63B D38B 4796` |
| docker | `docker.asc` (`download.docker.com/linux/debian/gpg`) | `9DC8 5822 9FC7 DD38 854A E2D8 8D81 803C 0EBF CD88` |
| vscode, edge | `microsoft.asc`, `microsoft-2025.asc` (`packages.microsoft.com/keys/`) | `BC52 8686 B50D 79E3 39D3 721C EB3E 94AD BE12 29CF`, `AA86 F75E 427A 19DD 3334 6403 EE4D 7792 F748 182B` |
| brave | `brave.gpg` (`brave-browser-apt-release.s3.brave.com/brave-browser-archive-keyring.gpg`) | `DBF1 A116 C220 B8C7 164F 9823 0686 B784 2003 8257`, `47D3 2A74 E9A9 E013 A4B4 926C 68D5 13D3 6A73 CD96`, `B2A3 DCA3 50E6 7256 740D F904 DE4E C67B E4B0 DCA0` |
| spotify | `spotify.gpg` (`download.spotify.com/debian/pubkey_5384CE82BA52C83A.gpg`) | `E109 6BCB FF6D 4187 96DE 7851 5384 CE82 BA52 C83A` |
| tailscale | `tailscale.gpg` (`pkgs.tailscale.com/stable/debian/trixie.noarmor.gpg`) | `2596 A99E AAB3 3821 893C 0A79 458C A832 957F 5868` |
| 1password | `1password.asc` (`downloads.1password.com/linux/keys/1password.asc`) | `3FEF 9748 469A DBE1 5DA7 CA80 AC2D 6274 2012 EA22` |
| signal | `signal.asc` (`updates.signal.org/desktop/apt/keys.asc`) | `DBA3 6B51 81D0 C816 F630 E889 D980 A174 57F6 FB06` |

Microsoft's repositories are signed today with the 2048-bit `EB3E94ADBE1229CF` key; the 2025 general signing key is
pinned next to it because Microsoft is moving its repositories to it.

When an app is installed, `kwick-vendor`:

1. checks that the app is published for this architecture;
2. checks every key file against its pinned sha256 and refuses to go on if one differs;
3. copies the keys to `/etc/apt/keyrings/kwick-vendor-REPO-KEYFILE` and writes
   `/etc/apt/sources.list.d/kwick-vendor-REPO.sources` (deb822, `Architectures:` set to this machine, `Signed-By:`
   pointing at those keys only, so a vendor key can never vouch for Debian or another vendor);
4. runs `apt-get update` and `apt-get install` for the app's packages;
5. starts the app's services under kinit (`containerd` and `docker`, `tailscaled`).

kpkg verifies the repository's `InRelease` against the `Signed-By` keys, every index against the `SHA256` lines of the
signed Release and every `.deb` against its index, the same way it treats Debian. `kpkg`'s tests verify the real
`InRelease` of all nine repositories with the pinned keys (`src/kpkg/vendor_test.go`), and the desktop tests check that
each key file has its pinned sha256 and exactly its pinned primary fingerprints (`desktop/tests/test_kwick_vendor.py`).

The security watcher (`scripts/secwatch.sh`, see [SECURITY-UPDATES.md](SECURITY-UPDATES.md)) checks the vendor keys
on every run: a key file that no longer matches its pin is a high finding, and a repository whose signing keys expire
within 45 days shows up in the summary (Spotify rotates its key about once a year; the pinned key expires in
February 2027). Updating a key is a reviewed change to `config/vendor/keys` and `repos.tsv`.

### What vendor packages do on their own

* Chrome and Edge normally add their own unpinned `.list` file and a daily job that re-adds it. `kwick-vendor` writes
  `/etc/default/google-chrome` and `/etc/default/microsoft-edge` with `repo_add_once="false"` first, and removes any
  list a vendor package adds for the same repository (the names are in the `foreign` column of `repos.tsv`). VS Code's
  "add the Microsoft repository" question is answered no.
* If the same repository is already configured somewhere else (for example `tailscale.list` from
  `kwick-vpn install tailscale`, which pins the same fingerprint), `kwick-vendor` uses it and adds nothing.
* kpkg merges duplicate entries for the same repository and keeps the stricter options (a `Signed-By` wins over none,
  `trusted=yes` only survives if every copy says so), so a leftover vendor list cannot widen trust.
* Chrome's, Edge's and Brave's maintainer scripts call `apt-config`, which kpkg now provides
  (`apt-config shell` and `apt-config dump`).

### Docker under kinit

Docker's `docker.service` starts `dockerd -H fd://`, which needs systemd socket activation. KwickOS ships
`/usr/lib/systemd/system/docker.service.d/10-kwick-kinit.conf`, which starts `dockerd -H unix:///run/docker.sock`
instead, so Docker Engine (and Debian's `docker.io`) run under kinit with the same socket path. dockerd creates the
socket owned by the `docker` group. To use `docker` without `sudo`, add your account to that group
(`sudo usermod -aG docker $USER`, then sign out and in); membership gives that account root-level access to the
machine, so the Store does not do it for you.

## Updates and removal

Vendor packages are ordinary apt packages, so `apt upgrade`, `kwick-update` (and its automatic schedule) and the
Store's Updates page upgrade them with the rest of the system. The Updates page shows them as apps with their maker.

Removing an app in the Store asks whether to remove its repository too (on by default). The repository stays while
another installed app still uses it.

## Command line

```sh
kwick-vendor list                 # apps for this machine; --all for every architecture; --json
kwick-vendor repos                # the pinned repositories and which are on
sudo kwick-vendor install docker  # add Docker's repository, install Docker Engine, start containerd and docker
sudo kwick-vendor update chrome   # upgrade one app now (apt upgrade does it too)
sudo kwick-vendor remove chrome   # remove Chrome and its repository; --keep-repo keeps the repository
sudo kwick-vendor add-repo vscode # only add a repository
sudo kwick-vendor remove-repo vscode [--force]
kwick-vendor verify               # check the installed keys against the pins
kwick-vendor status --json
```

AI agents use the same catalog: `packages_search`, `packages_installed` and `packages_install` take
`"source": "vendor"`, and an install goes through the agents' administrator helper (`kwick-agents-priv
vendor-install APP`), after the user approves it.

## Why there is no Snap

KwickOS does not ship snapd, and the Store has no Snap source. snapd needs systemd as PID 1: it mounts every snap
through generated systemd `.mount` units, runs each app in a transient scope from `systemd-run`, manages snap services
as systemd units, and confines apps with AppArmor profiles it loads at boot. kinit implements the systemd unit format
for services and timers, but not mount units, transient scopes or socket activation, and the KwickOS kernels do not
enable AppArmor (`CONFIG_LSM="landlock,lockdown,yama,bpf"`), so snapd could only run every snap unconfined. A Snap source would install but break whenever snapd's systemd assumptions are hit (refreshes,
services, confinement), so it was left out on purpose. The apps people usually get from the Snap Store are covered by
Flathub, the vendor repositories above, Nix and Debian.
