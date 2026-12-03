# KwickOS architecture

KwickOS is built from three small programs plus the upstream Linux kernel:

| component | language | size (amd64, static) | role |
|---|---|---|---|
| **BusyBox 1.38** (+ KwickOS patches) | C / musl | ~1.1 MB | 340+ POSIX/Linux commands, shell (`sh`, `bash`→ash), networking (`ip`, `udhcpc`, `ifup`), syslog, cron, ntpd |
| **kinit** | C / musl | ~130 KB | initramfs root finder, PID 1, service manager, `systemctl`/`service`/`journalctl`, Debian helpers, `systemd-sysusers`/`systemd-tmpfiles` |
| **kpkg** | Go | ~4.9 MB | `apt`, `apt-get`, `apt-cache`, `apt-config`, `apt-mark`, `dpkg`, `dpkg-query`, `dpkg-deb`, `update-alternatives`, ... on real Debian repositories |
| **Linux 7.3.x** | C | 6.8 MB (virt, EFI, kinit embedded) | `virt` (monolithic, module-free) and `generic` (defconfig + modules) flavors |

Nothing in the base image is dynamically linked, so the base contains no libc
`.so` at all. glibc arrives only when you install a Debian package that needs it.

```mermaid
flowchart LR
  FW[UEFI firmware / hypervisor] -->|loads| K["Linux kernel = EFI app\n(EFI stub + built-in cmdline)"]
  K -->|embedded initramfs| S0["kinit stage 0\n(/init, ~130 KB)"]
  S0 -->|root=, PARTLABEL=kwick-root,\nor live ISO LABEL=KWICKOS| R[(root fs:\next4 / erofs+overlay / RAM)]
  R --> S1["kinit stage 1 = PID 1"]
  S1 --> U["systemd-style units\n(/usr/lib/systemd/system, *.wants)"]
  S1 --> G[getty / autologin on every console]
  U --> N[networking: ifup + udhcpc]
  U --> L[syslogd ring buffer]
  U --> D[Debian daemons: nginx, sshd, postgres...]
  A["apt / dpkg (kpkg)"] -->|signed InRelease + SHA256| DEB[(deb.debian.org trixie)]
  A -->|maintainer scripts| H["deb-systemd-helper / invoke-rc.d\n(kinit multi-call)"]
```

## 1. No bootloader: the kernel is the boot loader

Every KwickOS kernel is built with `CONFIG_EFI_STUB`, which makes the kernel image a
valid UEFI application, and with an **embedded initramfs** that contains only
`kinit` (about 130 KB). The resulting single file boots on:

* UEFI firmware, from the ESP removable path `EFI/BOOT/BOOTX64.EFI`
  (`BOOTAA64.EFI`, `BOOTRISCV64.EFI` on the other architectures);
* QEMU/Firecracker/cloud-hypervisor `-kernel` direct boot (PVH on x86);
* the live ISO, as an El Torito EFI image.

kinit stage 0 finds the root without any kernel command line:

1. `root=` if given (`/dev/x`, `PARTLABEL=`, `LABEL=`, `UUID=`, `virtiofs:tag`, 9p);
2. otherwise the GPT partition named `kwick-root`;
3. otherwise a volume labelled `KWICKOS` (the live ISO or USB stick). Its
   `kwick/root.erofs` image is mounted read-only (LZ4HC) under a tmpfs overlay. A
   partition named `kwick-persist` makes the overlay persistent, and `kwick.toram`
   copies the image to RAM first.
4. If the whole OS was loaded as an initramfs (`/etc/kwick-release` exists), it
   simply continues. This is the fastest mode, used for microVMs and agent sandboxes.

Labels are read straight from the superblocks, so no blkid is needed. There is
no GRUB, no initramfs generator, and nothing to regenerate on kernel updates.

## 2. kinit: PID 1, service manager, systemd compatibility

* Mounts the API filesystems, cgroup2 (`nsdelegate`), applies `sysctl.d`, runs
  `systemd-tmpfiles --create`, coldplugs modules (generic flavor) and hotplugs
  them from kernel uevents (netlink, no udev daemon).
* Service definitions use **the systemd unit format**. Units shipped by Debian
  packages (`/usr/lib/systemd/system/*.service`) work unmodified. Supported:
  `Type=simple|exec|notify|forking|oneshot`, `ExecStart/Pre/Post/Stop/Reload`,
  `Restart=` (with backoff), `User/Group/DynamicUser`, `Environment(File)`,
  `WorkingDirectory`, `PIDFile`, `RemainAfterExit`, `Runtime/State/Logs/CacheDirectory`,
  drop-ins (`*.service.d/*.conf`), template units (`foo@bar.service`) and
  `%i %n %p %t ...` specifiers.
* Services start **in parallel** as soon as PID 1 is up. Boot "ordering" is
  whatever finishes first: daemons that need the network retry, as on systemd.
* `systemctl start|stop|restart|reload|status|enable|disable|mask|is-active|is-enabled|cat|daemon-reload|list-units|list-timers`,
  `service`, `journalctl -u UNIT [-f]` (per-unit log files in `/var/log/kinit/`),
  `poweroff|reboot|halt`.
* **Timers.** Enabled `.timer` units (`timers.target.wants`) start their service the way `systemctl start` does, so
  Debian's logrotate, fstrim, e2scrub, man-db and certbot timers run. This matters because their `cron.daily` scripts
  exit when `/run/systemd/system` exists. Supported: `OnCalendar=` (`minutely`, `hourly`, `daily`, `weekly`, `monthly`,
  `quarterly`, `yearly`, and `[Weekday] *-MM-DD HH:MM[:SS]` patterns with lists, `a..b` ranges and `/step`, in local
  time), `OnBootSec=`, `OnStartupSec=`, `OnActiveSec=`, `OnUnitActiveSec=` (`OnUnitInactiveSec=` is treated the same),
  `Persistent=` (stamps in `/var/lib/kinit/timers`, so a missed run happens at the next boot), `RandomizedDelaySec=`
  (a fixed offset hashed from the machine id and timer name) and `Unit=`. An `OnCalendar=` expression kinit can't
  parse (time zones, years, `~`) is logged and skipped.
* The control socket `/run/kinit.sock` never blocks PID 1. Clients are polled with the rest of the main loop,
  `start`, `stop` and `restart` answer when the job finishes (oneshot exit, or SIGKILL 5 s after SIGTERM) without
  holding up reaping or restarts. At most 32 clients are served at once, 8 of them reserved for root, and a client
  that doesn't send its request within 5 s is dropped.
* **Containers:** `systemctl start nginx` inside a container transparently starts
  `kinit --supervisor`, a non-PID-1 service manager. Agents can therefore use the
  same commands everywhere.
* Debian integration: `deb-systemd-helper`, `deb-systemd-invoke`, `invoke-rc.d`
  (honours `policy-rc.d`) and `update-rc.d`. kinit also creates `/run/systemd/system`,
  so maintainer scripts take the systemd code path and enable and start services
  exactly as on Debian.
* `systemd-sysusers` and `systemd-tmpfiles` are implemented natively, so packages
  that declare `systemd | systemd-sysusers` don't pull in systemd.
* Shutdown signals all services in parallel, waits until no process is left
  (`ECHILD`), unmounts, and remounts `/` read-only.

## 3. kpkg: apt/dpkg on real Debian repositories

The KwickOS base **virtually provides Debian's Essential set** (coreutils, bash,
dpkg, util-linux, ...), as versioned `Provides:` of the single `kwick-base`
status entry. So `apt install nginx` resolves against the unmodified Debian 13
archive and pulls in only what nginx really needs (libc6, libssl, pcre2, ...).

* **Security model** is Debian's. `InRelease` is verified with the Debian
  archive keys (RSA-4096 and Ed25519, using kpkg's own minimal OpenPGP
  implementation), or only the `Signed-By` keys of a source (vendor repositories, [VENDOR.md](VENDOR.md));
  duplicate entries for one repository are merged with the stricter options; index files and every `.deb` are checked by SHA256;
  `Valid-Until` is enforced; `by-hash` downloads avoid mirror races. Because
  integrity doesn't depend on TLS, kpkg ships a 300-line HTTP/1.1 client
  instead of `net/http`+`crypto/tls`, which saves about 3.5 MB. `https://` sources
  go through curl or wget, which verify certificates (except BusyBox wget without openssl).
  * The Release file's `Suite` or `Codename` must match the suite in
    `sources.list` (with apt's rules for `suite/updates`), so a validly signed
    Release of another suite can't be replayed to downgrade a system.
  * A package without a `SHA256` in the index is refused unless
    `--allow-unauthenticated` (or `APT::Get::AllowUnauthenticated=true`) is given.
  * Downloads are capped while they stream: a `.deb` at its index `Size`, an
    index at the size in the Release file (512 MB when the Release file has none).
    An index is written to a temporary file and its SHA256 is checked against
    the signed Release hash before anything decompresses it; the decompressed
    output is then capped at the uncompressed size the Release file lists (or 32
    times the download, at most 1 GB), so a compression bomb can't exhaust memory.
  * apt, apt-mark and dpkg take `/var/lib/dpkg/lock-frontend` before they read
    the status database. Unpacked files are written as `.dpkg-new`, flushed to disk
    (fsync, or one `syncfs` per filesystem for packages with many files, so
    writeback errors are reported), and only then renamed into place, after
    which the parent directories are fsynced. Control files, file lists and the index cache are written with
    error checks.
* **Compact indexes:** `Packages.gz` is stream-parsed into a field-filtered index
  (~9 MB zstd for all of Debian main; older gzip caches are still read).
  `Packages.gz` downloads 3.6 MB more than `Packages.xz` but decodes about 4× faster,
  which cut `apt update` from 2.3 s to 1.6 s on one core. `index-compression = xz`
  in `/etc/kpkg.conf` switches back for slow links.
* **Lean index loading:** loading keeps one fixed struct per package with the
  fields the solver uses (Package, Version, Architecture, Multi-Arch, Provides,
  Essential, Protected and the Depends family). Every other field is parsed from
  the package's raw paragraph the first time it's asked for. GC is paused while
  the indexes load. For the 68,825-package Debian amd64 index this takes about
  170 ms and 87 MB of live heap, instead of 485 ms and 173 MB (945 ms on
  machines with less than 1 GB of RAM).
* **Alpine side by side:** before a `.deb` is unpacked, its files are checked
  against apk's database (`/lib/apk/db/installed` and `/usr/lib/apk/db/installed`,
  following `/bin -> usr/bin`-style links). If apk owns one of them, kpkg stops
  and names the apk package. `--force-overwrite` (apt, dpkg, or
  `-o Dpkg::Options::=--force-overwrite`) overwrites the file with a warning.
  kwick-base's own virtual apk entry is ignored, as are files a dpkg package
  already owns (so an upgrade after one `--force-overwrite` doesn't fail again),
  and symlinks the `.deb` itself ships are followed when resolving its paths. The reverse direction (`apk add`
  over Debian files) is guarded by `apk add` itself.
* **Path filters:** `path-exclude` and `path-include` from
  `/etc/dpkg/dpkg.cfg.d/*` (files named only with letters, digits, `_` and `-`,
  in sorted order), then `/etc/dpkg/dpkg.cfg`, then `--path-exclude` and `--path-include`
  options, work as in dpkg. Globs follow fnmatch without flags, so `*` also matches `/`.
  The last matching rule wins. A directory or symlink that an include pattern's
  fixed prefix covers is still created. Filtered files are not written to disk but
  stay in the package's `.list` file, as with dpkg, so `dpkg -L`, `dpkg -S` and
  removal see the same file set. The `apk` conflict check ignores filtered files.
  A package's debconf `templates` lose their `Description-<lang>` and `Choices-<lang>` fields
  for every language whose `/usr/share/locale/<lang>/` the filters exclude (`-C` fields always
  stay), the same way locale files are dropped. Without filters the file is unchanged.
* **dpkg-compatible database:** `/var/lib/dpkg/status`, `info/*.list`,
  maintainer scripts, conffiles (locally modified ones are kept and the new
  version is saved as `.dpkg-dist` only when the package's version changed; deleted
  ones stay deleted, as with dpkg), triggers (explicit and file triggers, e.g.
  `ldconfig`), `update-alternatives`, `/var/lib/apt/extended_states` (autoremove),
  holds (`apt-mark hold`, `dpkg --set-selections`; `--allow-change-held-packages`).
* **Solver:** alternatives, versioned and virtual Provides,
  Conflicts/Breaks/Replaces with removals, Pre-Depends, and Tarjan SCC ordering.
  Cycles are unpacked fully, then configured Essential-first.
* **Essential on demand:** perl (debconf), libc-bin (ldconfig/getent) and a real
  bash are installed only when a transaction needs them.
* **Self-healing compatibility.** If a maintainer script fails because a BusyBox
  applet lacks a GNU option (`pgrep -u`, `find -uid`, `ln -r` ...), or a script
  needs an interpreter that isn't present, kpkg installs the real Debian package
  (procps, findutils, coreutils, perl-base ...) and retries the script. The base
  stays tiny, and GNU tools appear only on systems whose software needs them.
* Recommends are **off by default** (`/etc/kpkg.conf`), as in Debian container
  images. Use `--install-recommends` per call.
* Candidates follow apt's policy: `/etc/apt/preferences` and `preferences.d`
  pins (release, origin, version, glob and regex package patterns), `-t` /
  `APT::Default-Release` (990), NotAutomatic archives such as backports (100,
  or 1 without ButAutomaticUpgrades), installed versions (100). The highest
  priority wins, then the highest version; above 1000 may downgrade and a
  negative priority blocks a version. Dependencies use the same ranking, so
  `apt install samba` stays on trixie while `-t trixie-backports` moves it and
  its dependencies to backports.

## 4. Kernel flavors and updates

| flavor | base | modules | used for |
|---|---|---|---|
| `virt` | `tinyconfig` + fragments | none | disk images, microVMs, cloud (virtio, NVMe, ENA, gVNIC, e1000) |
| `generic` | arch `defconfig` + fragments | zstd-compressed, coldplugged by kinit | live ISO, bare metal, Hyper-V |

`config/kernel/*.config` are fragments merged by `merge_config.sh`. The build
**fails if any required option was dropped** by kconfig, and lists every
non-applied option.

The `generic` kernels take Debian's driver coverage as their baseline:
`config/kernel/debian-{x86_64,arm64,riscv64}.config` hold every driver, sound,
filesystem, network protocol and crypto option Debian trixie's
`linux-image-{amd64,arm64,riscv64}` enables. They are merged before our fragments
and only raise options (never turn a built-in `defconfig` option into a module),
so our fragments win wherever we differ, for example the storage, pinctrl, I2C and
PMIC drivers that must be built in to find the disk on Atom tablets.
`scripts/kernel-debian-config.sh ARCH` regenerates a list from the current Debian
package. After every generic config merge `scripts/kernel-debian.py check` lists
Debian drivers our `.config` still lacks; `config/kernel/debian-*.known` holds the
accepted gaps, and CI (`DEBIAN_CHECK_STRICT=1`) fails on any new one.

Kernel updates are packages (`linux-image-kwick-virt`, `linux-image-kwick-generic`)
in the KwickOS apt repository published by CI to GitHub Pages. Their postinst runs
`kwick-kernel-install`, which copies the new EFI image to the ESP and keeps the
previous one for `kwick-kernel-install --rollback`. The `kernel-watch` workflow polls
kernel.org every 6 hours and opens a PR for each new stable release, which the full
build and boot matrix then tests.

## 5. Layout and security defaults

* Merged `/usr` (`/bin`, `/sbin`, `/lib` → `/usr/...`), as Debian 13 expects.
* Root account locked (`*`). The console autologins as root on VM and live
  images (`/etc/kinit/autologin`); remove that file to get a login prompt.
* The build fails if anything in the rootfs is world-writable (except sticky
  tmp dirs).
* Kernel: stack protector, `STRICT_KERNEL_RWX`, KASLR, hardened usercopy,
  `INIT_STACK_ALL_ZERO`, list hardening, Landlock, Yama, lockdown, BPF LSM, seccomp,
  `dmesg_restrict`, `kptr_restrict`, protected links/fifos.
* Networking defaults: BBR + fq, TCP Fast Open, nftables (with an iptables-legacy
  fallback), WireGuard, VXLAN, bridges, veth, cgroup v2 and all namespaces, so
  Docker/containerd/podman installed via `apt` work.

## 6. Compared with Alpine and Debian

| | Alpine | Debian/Ubuntu | **KwickOS** |
|---|---|---|---|
| base userland | BusyBox + musl `.so` | GNU coreutils + glibc | BusyBox + **static** kinit/kpkg (no libc `.so` at all) |
| package manager | apk (Alpine packages, musl) | apt/dpkg | **kpkg**: `apt`/`dpkg`-compatible, uses Debian's own repos |
| software compatibility | musl rebuilds | everything | everything in Debian (glibc arrives on demand) |
| init | OpenRC | systemd | **kinit**: 130 KB PID 1 that runs systemd unit files |
| boot chain | bootloader + initramfs | GRUB + initramfs-tools | **none**: the kernel is a UEFI app with a 130 KB embedded root finder |
| kernel updates | apk | apt + update-grub + initramfs rebuild | `apt upgrade` copies one EFI file (and keeps the previous one for rollback) |

* **Essential set provided virtually.** The base declares the Debian Essential packages (`coreutils`, `bash`, `dpkg`, ...) as
  satisfied by BusyBox, so real Debian packages install unmodified on a 6.6 MB base.
* **Self-healing compatibility.** If a maintainer script trips over a BusyBox difference, kpkg installs the GNU tool from Debian
  and retries. GNU tools exist only where software needs them.
* **systemd compatibility without systemd.** `.service` units, `deb-systemd-helper`, `systemd-sysusers` and `systemd-tmpfiles`
  are handled by kinit, so `apt install nginx` gets you a running, enabled, supervised service.
* **One file boots everything.** The EFI-stub kernel embeds kinit, which finds a `kwick-root` partition, a `KWICKOS` live medium
  (erofs + overlay), `root=`, virtiofs/9p, or a whole-OS initramfs. No GRUB, no dracut, nothing to regenerate.
* **Multiarch.** kpkg handles foreign architectures (`dpkg --add-architecture i386`), which is what native Steam uses.
* **Alpine packages too.** `apk add` works next to `apt`, with a signature-verified bootstrap.

## 7. Limitations

* The headless live ISO and the disk images boot through UEFI only. The desktop ISO and `kwickos-amd64-headless.iso` also boot in
  BIOS mode on amd64. Direct `-kernel` boot works everywhere.
* kpkg implements the commonly used apt/dpkg surface, multiarch and apt's pin priorities (`/etc/apt/preferences(.d)`, `-t`,
  `APT::Default-Release`, `apt-cache policy`). Source packages are not implemented.
* kinit implements the commonly used subset of systemd units: no socket activation or D-Bus, timers only with the settings
  listed above, and units start in parallel with only the ordering described above.
* No SELinux/AppArmor policy. Lockdown, Landlock, Yama and seccomp are enabled.
* riscv64 is tested under QEMU emulation only.
* Desktop effects need a GPU compositor. GPU, Apple Silicon and GB10 specifics are in [HARDWARE.md](HARDWARE.md).
