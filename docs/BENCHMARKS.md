# Benchmarks

![comparison](img/comparison.png)

Every figure on this page, in the README and on the website comes from one file,
[`bench/results/summary.json`](../bench/results/summary.json). Each figure there names the raw output file in
[`bench/results/`](../bench/results) it was read from, and those files are the unedited output of the scripts in `bench/`.

## Summary

KwickOS main after 0.7.1 (VERSION 0.7.1, kernel 7.3.6; images built from the tree with the 0.7.1 release's kernels, lean builds
built from the tree) against Alpine 3.24.4, measured on 2026-11-30. The better result of each row is in bold. Rows from
2026-11-23 that were not re-measured name their 2026-11-23 raw file.

<!-- bench:summary -->
| | Alpine 3.24.4 | KwickOS 0.7.1 (main) | conditions | raw output |
|---|---:|---:|---|---|
| container image, uncompressed / gzip | 8.43 / 3.72 MB | **6.67 / 3.18 MB** | `docker image inspect` and `docker save \| gzip`, amd64. Both images verify HTTPS certificates out of the box: Alpine's with OpenSSL and its CA bundle, KwickOS's with the Mozilla CA bundle and `kwick-tls`, a 0.32 MB mbedTLS client that BusyBox `wget` uses (0.55 MB and 0.31 MB gzip of the KwickOS figure; the 0.7.1 image without them is 6.12 / 2.87 MB). KwickOS: the rootfs built from main with `docker import` | [2026-11-30-container.txt](../bench/results/2026-11-30-container.txt) |
| live ISO boot to shell prompt | 5.3 s (4.7-6.9) | **2.3 s (2.1-4.6)** | median (range) of 10 runs, wall time from QEMU start; QEMU/KVM q35, 2 vCPU, 512 MiB; each ISO with its own kernel (KwickOS `generic`, Alpine `virt`). KwickOS: the amd64 ISO built from main (2026-11-30-artifacts.txt). The host was busier than on 2026-11-23, when the same comparison measured 1.4 s and 3.1 s | [2026-11-30-vm.txt](../bench/results/2026-11-30-vm.txt) |
| guest boot time at the shell prompt | 4.5 s (4.1-6.1) | **1.6 s (1.4-3.0)** | `/proc/uptime` at the prompt, same runs | [2026-11-30-vm.txt](../bench/results/2026-11-30-vm.txt) |
| microVM boot (`virt` kernel, whole OS in RAM) | no microVM image | 0.32 s guest, 0.72 s wall | QEMU `microvm`, `kwickos-amd64.efi` and initramfs built from main, median of 10 (guest 0.27-0.38 s, wall 0.58-0.81 s) | [2026-11-30-vm.txt](../bench/results/2026-11-30-vm.txt) |
| memory in use after boot (live ISO) | 63-77 MiB | **46-51 MiB** | `MemTotal - MemAvailable` at the prompt, range of 10 runs (medians 66.9 and 49.0). Alpine keeps its root file system in RAM: 11 MiB of its 15 MiB shmem (the other 4 MiB is the QEMU display's framebuffer, which KwickOS has too). Without the RAM root Alpine is about 56 MiB, so KwickOS still uses about 7 MiB less like for like | [2026-11-30-vm.txt](../bench/results/2026-11-30-vm.txt) |
| packages available (amd64) | 28,665 (musl) | **68,946 (Debian 13, glibc)** | unique package names in Alpine main + community and in Debian trixie, trixie-updates and trixie-security main, the sources KwickOS's apt uses | [2026-11-30-container.txt](../bench/results/2026-11-30-container.txt) |
| installed size with curl | 13.7 MB | **9.8 MB (Debian's: 59.9 MB; Debian slim: 97 MB)** | `du -skx /` / 1024 after installing, package indexes and caches removed, fresh container each. KwickOS: the amd64 rootfs built from main (VERSION 0.7.1; the base includes kwick-tls and the CA bundle) with `lean-builds = true`, so `apt install PKG` installs the KwickOS lean musl build (`kwick-PKG`, built from upstream source by scripts/build-musl-lean.sh from main) from a local copy of the repository. In parentheses: Debian's packages on KwickOS (`apt install --no-lean`) and Debian slim (2026-11-23-container-2.txt). curl 8.23.0 with LibreSSL 4.4.1 (TLS 1.3 with X25519MLKEM768), nghttp2, IDN, PSL, brotli, zstd and zlib, static, like Alpine's curl 8.23.0 (neither has NTLM; Alpine's also has SMB). Alpine's figure includes OpenSSL and the CA bundle from its base image, KwickOS's the CA bundle and kwick-tls from its base | [2026-11-30-lean-builds.txt](../bench/results/2026-11-30-lean-builds.txt), [2026-11-23-container-2.txt](../bench/results/2026-11-23-container-2.txt) |
| installed size with python3 | 52.3 MB | **31.0 MB (Debian's: 86.6 MB; Debian slim: 120 MB)** | `du -skx /` / 1024 after installing, package indexes and caches removed, fresh container each. KwickOS: the amd64 rootfs built from main (VERSION 0.7.1; the base includes kwick-tls and the CA bundle) with `lean-builds = true`, so `apt install PKG` installs the KwickOS lean musl build (`kwick-PKG`, built from upstream source by scripts/build-musl-lean.sh from main) from a local copy of the repository. In parentheses: Debian's packages on KwickOS (`apt install --no-lean`) and Debian slim (2026-11-23-container-2.txt). CPython 3.14.10 like Alpine's, standard library as a deflated zip with source and bytecode (Alpine installs source plus python3-pyc), ssl and hashlib built in with OpenSSL 3.5.9, sqlite3, ctypes, curses, readline; pip, venv and musllinux wheels work. Left out: gdbm modules and tkinter (Alpine splits tkinter out too) | [2026-11-30-lean-builds.txt](../bench/results/2026-11-30-lean-builds.txt), [2026-11-23-container-2.txt](../bench/results/2026-11-23-container-2.txt) |
| installed size with nginx / openssh-server / git | 10.7 / 10.8 / 21.3 MB | **9.7 / 9.4 / 13.5 MB (Debian's: 44.3 / 72.5 / 148.6 MB; Debian slim: 93 / 113 / 184 MB)** | `du -skx /` / 1024 after installing, package indexes and caches removed, fresh container each. KwickOS: the amd64 rootfs built from main (VERSION 0.7.1; the base includes kwick-tls and the CA bundle) with `lean-builds = true`, so `apt install PKG` installs the KwickOS lean musl build (`kwick-PKG`, built from upstream source by scripts/build-musl-lean.sh from main) from a local copy of the repository. In parentheses: Debian's packages on KwickOS (`apt install --no-lean`) and Debian slim (2026-11-23-container-2.txt). nginx 1.30.8 static with LibreSSL 4.4.1 (HTTP/2, HTTP/3, TLS 1.3 with X25519MLKEM768), the modules of Alpine's nginx built in, no dynamic modules (Alpine ships those as separate packages); OpenSSH 10.6p2 sshd, sshd-session, sshd-auth, sftp-server and ssh-keygen as one static binary with LibreSSL's libcrypto (Alpine: 10.3p1 with OpenSSL), no PAM or moduli file, as in Alpine; git 2.56.1 as one static binary with HTTPS through libcurl and LibreSSL (Alpine: 2.54.1), without Perl, Tcl/Tk, git-daemon or scalar, as in Alpine | [2026-11-30-lean-builds.txt](../bench/results/2026-11-30-lean-builds.txt), [2026-11-23-container-2.txt](../bench/results/2026-11-23-container-2.txt) |
| live ISO download, amd64 / arm64 / riscv64 | 70.3 / 93.5 / 58.3 MB | **54.5 / 56.0 / 40.7 MB** | file sizes. Alpine `virt` ISOs; riscv64 has only the `standard` ISO. KwickOS: built from main with the 0.7.1 release's `generic` 7.3.6 kernels (the 0.7.1 release files are 54.2 / 68.2 / 50.1 MB). They carry the `generic` kernel and all its modules; on arm64 and riscv64 the live root keeps only the compressed EFI kernel, not a second, raw copy | [2026-11-30-artifacts.txt](../bench/results/2026-11-30-artifacts.txt) |
| memory of a `sh` in a container | 80-92 KiB | **56-60 KiB** | anon + page tables from the container's `memory.stat`, 5 runs. A real but trivial difference | [2026-11-30-container.txt](../bench/results/2026-11-30-container.txt) |
<!-- /bench:summary -->

## Reading it honestly

Where KwickOS is ahead:

* **The smallest base image, with HTTPS.** 21% smaller than Alpine uncompressed and 15% smaller as a pull. Both verify HTTPS
  out of the box: Alpine with OpenSSL, `ssl_client` and its CA bundle; KwickOS with the Mozilla CA bundle (`kwick-ca-bundle`)
  and `kwick-tls`, a 0.32 MB mbedTLS client that BusyBox `wget` runs for `https://` URLs and kpkg uses when curl is not
  installed. Adding them cost 0.55 MB (0.31 MB gzip). kpkg itself is 4.4 MB of the 6.7 MB.
* **Smaller live ISOs on all three architectures.** 22% (amd64), 40% (arm64) and 30% (riscv64) smaller than Alpine's, while
  carrying the `generic` kernel and all its modules for real hardware. The live root is LZMA-compressed EROFS, and on arm64 and
  riscv64 it keeps only the compressed EFI kernel instead of a second, raw copy (`live_slim_kernels` in
  `scripts/live-boot.sh`; the installer already copies the EFI kernel).
* **Faster boot.** The live ISO reaches a shell about 2.3 times sooner than Alpine's `virt` ISO in the same VM. As a microVM
  (QEMU `microvm`, module-free `virt` kernel, whole OS in RAM) the guest is at a shell in about 0.3 s. Alpine has no microVM
  image, so that row has no Alpine number.
* **Less memory after boot, mostly for one reason.** 15 MiB of Alpine's figure is its root file system, which Alpine's live
  ISO keeps in RAM. Leave the RAM root out and KwickOS still uses about 7 MiB less.
* **Smaller after installing software.** With KwickOS's lean musl builds (`kwick-curl`, `kwick-python3`, `kwick-nginx`,
  `kwick-openssh-server`, `kwick-git`, built from upstream source by `scripts/build-musl-lean.sh`), which `apt install` picks
  on headless systems, a system with curl is 29% smaller than Alpine's, with python3 41%, nginx 9%, openssh-server 13% and git
  36%. The builds have no unwind tables and packed relocations, OpenSSH's five programs and git's programs are one binary each,
  and nginx no longer exports symbols for modules it cannot load. curl and git use LibreSSL with the X25519MLKEM768
  post-quantum key exchange, and curl has IDN, PSL, brotli and zstd like Alpine's. Left out compared with Alpine: SMB in curl,
  PKCS#11 in `ssh-keygen`, gdbm and tkinter in Python, and dynamic modules in nginx (Alpine ships those as separate
  packages) ([BASE.md](BASE.md#lean-builds)). Per-lever numbers: [2026-11-30-lean-builds.txt](../bench/results/2026-11-30-lean-builds.txt).
* **The whole Debian archive with glibc.** About 2.4 times as many packages as Alpine main + community, and they are Debian's
  own binaries: vendor software built for glibc, CUDA, Steam and Electron apps run, and the systemd units Debian packages ship
  are started by kinit. Alpine's `apk` also works on KwickOS, but its packages are not counted here.

Where Alpine is still ahead, outside the table:

* **Debian's own packages.** With `apt install --no-lean` (Debian's builds and their glibc dependencies) Alpine is 1.7 times
  (python3) to 7 times (git) smaller, and the rest of Debian's archive has no lean build. Running Alpine's own `apk add` on
  KwickOS loses by about 10.5 MB per tool (it downloads apk-tools-static, musl and OpenSSL first;
  [2026-11-23-lean-builds.txt](../bench/results/2026-11-23-lean-builds.txt)).
* **Security maintenance of the base.** Alpine's base has a dedicated security team. KwickOS's Debian packages get Debian's
  security updates, but the base (kernel, BusyBox, kinit, kpkg) is maintained by this project. A release is published only after
  its security check passes: the kernel must be the newest release of its stable branch, `govulncheck` must find nothing
  reachable in the Go modules, and `grype` must find no fixable High or Critical CVE in the container image. BusyBox's open CVEs
  are reported, not blocked.
* **Real hardware.** KwickOS is VM- and container-first. Physical hardware tested so far is one Banana Pi BPI-F3 (riscv64);
  see [HARDWARE.md](HARDWARE.md).

Not measured: Debian and Ubuntu were compared as containers only, never booted. `docker run` start latency is dominated by
Docker on this machine and is not claimed. Boot times on real hardware are not claimed.

## Setup

One machine: Windows 11 host, Docker Desktop 29.9 on WSL2 (kernel 6.6), 32 threads, QEMU 10.0.13 with KVM inside the
`kwick-builder` container. Containers were limited to 6 CPUs, the QEMU processes ran under `nice -n 19`, and only one VM ran at a
time. Other work was running on the host at the same time, which shows in the spread of the boot times (one Alpine run took
6.4 s); the medians and ranges below include every run.

Reproduce, then update the published numbers:

```sh
make bench                                         # writes bench/results/DATE-{artifacts,container,vm}.txt
$EDITOR bench/results/summary.json                 # copy the new figures, point "source" at the new files
uv run --with matplotlib bench/publish.py          # rewrites the tables in README.md, site/index.html, this page and the chart
```

## 1. Virtual machines

[`bench/vm.sh`](../bench/vm.sh) boots each system under QEMU/KVM with the same settings (2 vCPU, 512 MiB, virtio-net, serial
console) and logs in as a user would. The 2026-11-30 runs boot the amd64 files built from main (`make rootfs images` with the
0.7.1 release's kernels; checksums in the raw file); `bench/run.sh` boots release files unchanged:

* **KwickOS live ISO**: `kwickos-amd64.iso` on virtio-scsi, q35, with the `generic` kernel taken from the ISO (`/kwick/vmlinuz`)
  and loaded by QEMU. That kernel has modules and is the one the ISO boots on real hardware.
* **Alpine live ISO**: `alpine-virt-3.24.4-x86_64.iso` the same way, with its `virt` kernel and initramfs. The 1.5 s the script
  waits after typing `root` is subtracted from its uptime.
* **KwickOS microVM**: QEMU `microvm` (no firmware, no PCI) with `kwickos-amd64.efi` (the `virt` kernel) and
  `kwickos-amd64-initramfs.cpio.zst`, so the whole OS runs from RAM.

Measured at the prompt: wall time from QEMU start, `/proc/uptime`, `MemTotal - MemAvailable`, `Shmem`, and the number of user
processes. 10 runs, interleaved: [vm](../bench/results/2026-11-30-vm.txt). The host was busier than on 2026-11-23
([vm-3](../bench/results/2026-11-23-vm-3.txt): 1.4 s and 3.1 s), so every system took longer; the ratio is the same.

| system (10 runs) | QEMU start to shell prompt | guest uptime at prompt | memory in use | of which shmem | user processes |
|---|---:|---:|---:|---:|---:|
| Alpine 3.24.4 live ISO (`virt` 6.18.60) | 5.26 s (4.73-6.89) | 4.50 s (4.12-6.11) | 66.9 MiB (62.7-77.2) | 15.3 MiB | 13 |
| **KwickOS live ISO** (`generic` 7.3.6) | **2.32 s** (2.06-4.56) | **1.63 s** (1.43-2.98) | **49.0 MiB** (46.0-50.8) | 4.2 MiB | 10 |
| **KwickOS microVM** (`virt` 7.3.6, in RAM) | **0.72 s** (0.58-0.81) | **0.32 s** (0.27-0.38) | 42.6 MiB (38.1-46.7) | 7.1 MiB | 8 |

Values are medians with the range in brackets. The q35 machines spend part of their wall time in SeaBIOS and option ROMs;
`microvm` has neither, which is why it is the recommended target for agent sandboxes.

## 2. Containers

[`bench/container.sh`](../bench/container.sh), raw output in [container](../bench/results/2026-11-30-container.txt) (the KwickOS
image is the rootfs built from main, imported with `docker import`). Image size is `docker image inspect`, pull size is
`docker save | gzip`, and `sh` memory is anon + page tables from the container's `memory.stat` (5 runs).

| image | uncompressed | gzip (pull size) | files | `sh` memory |
|---|---:|---:|---:|---:|
| **KwickOS main (0.7.1)** | **6.67 MB** | **3.18 MB** | 615 | **56-60 KiB** |
| Alpine 3.24.4 | 8.43 MB | 3.72 MB | 518 | 80-92 KiB |
| Debian 13 slim | 78.82 MB | 30.02 MB | 3272 | 320-332 KiB |
| Ubuntu 26.04 | 101.54 MB | 39.54 MB | 6662 | 308-324 KiB |

What is in the 6.67 MB: kpkg 4.41 MB, BusyBox 1.10 MB, the TLS client `kwick-tls` 0.32 MB, the Mozilla CA bundle 0.20 MB,
kinit 149 KB, kfetch 9.9 KB, plus configuration. No shared libraries. The installs below are from 2026-11-23 (KwickOS 0.7.0 with
Debian's packages); the lean-build installs are in the summary table and
[2026-11-30-lean-builds.txt](../bench/results/2026-11-30-lean-builds.txt).

### Installing software

A fresh container per row, one run each. Times include `update` and downloads from the public mirrors, so they mostly measure
the network.

| image | task | wall time | rootfs after | after removing package indexes and caches |
|---|---|---:|---:|---:|
| KwickOS 0.7.0 (Debian packages) | install curl | 9.7 s | 77 MB | 67 MB |
| **Alpine 3.24.4** | install curl | 3.5 s | 14 MB | **14 MB** |
| Debian 13 slim | install curl | 10.3 s | 117 MB | 97 MB |
| Ubuntu 26.04 | install curl | 15.1 s | 168 MB | 125 MB |
| KwickOS 0.7.0 (Debian packages) | install python3 | 11.1 s | 104 MB | 93 MB |
| **Alpine 3.24.4** | install python3 | 5.0 s | 52 MB | **52 MB** |
| Debian 13 slim | install python3 | 14.3 s | 141 MB | 120 MB |
| Ubuntu 26.04 | install python3 | 16.7 s | 198 MB | 156 MB |

### Packages available

Unique package names for amd64, counted in the containers above: Alpine 3.24 main + community (`apk search`) **28,665**;
Debian 13 trixie, trixie-updates and trixie-security `main` (`apt-cache dumpavail`), the same sources KwickOS's apt uses,
**68,946**.

## 3. Release files

From [artifacts](../bench/results/2026-11-30-artifacts.txt): the files `make rootfs images` builds from main (with the 0.7.1
release's kernels) and Alpine's `latest-releases.yaml`. The 0.7.1 release files ([`bench/artifacts.sh`](../bench/artifacts.sh))
were 54.2, 68.2 and 50.1 MB for the ISOs; 0.7.0's were 69.0, 125.9 and 85.6 MB.

| file | amd64 | arm64 | riscv64 |
|---|---:|---:|---:|
| **KwickOS live ISO** (`generic` kernel and modules) | **54.5 MB** | **56.0 MB** | **40.7 MB** |
| Alpine live ISO (`virt`; riscv64: `standard`) | 70.3 MB | 93.5 MB | 58.3 MB |
| **KwickOS rootfs tarball** (gzip, with the TLS client and CA bundle) | **3.2 MB** | **3.0 MB** | **3.1 MB** |
| Alpine minirootfs (gzip) | 3.7 MB | 4.0 MB | 3.5 MB |
| KwickOS VM disk (qcow2) | 17.6 MB | 20.1 MB | 18.9 MB |
| KwickOS kernel as a UEFI app (`virt`, kinit embedded) | 6.8 MB | 5.1 MB | 4.7 MB |
| KwickOS whole OS as initramfs (zstd) | 2.7 MB | 2.6 MB | 2.7 MB |

## 4. Boot, login and sleep (0.7.7)

Before and after the 0.7.7 boot work, measured on 2026-12-02 on the machine above while other jobs kept the host busy, so
single runs vary a lot. Every comparison interleaves the two systems run by run (before, after, before, after, ...) and gives
medians with the range, plus the median of the per-pair differences, which cancels most of the host noise. Raw output:
[2026-12-02-boot.txt](../bench/results/2026-12-02-boot.txt). The headless rows come from
[`bench/boot-ab.py`](../bench/boot-ab.py) (QEMU/KVM, 2 vCPU, 512 MiB; "before" is main at 6ca81a2, "after" the same tree with
the 0.7.7 kinit), and `kwick.debug` on the kernel command line now prints the per-stage and per-service timeline behind them.

| headless, 12 interleaved pairs | before | after | paired difference |
|---|---:|---:|---:|
| live ISO: kinit ready (since kernel start) | 995 ms (912-1305) | **936 ms** (857-1026) | **-116 ms** |
| live ISO: shell prompt (guest uptime) | 1.16 s (1.04-1.53) | **1.12 s** (1.05-1.38) | -50 ms |
| live ISO: network up (default route) | 1.18 s (1.07-1.57) | 1.19 s (1.08-1.46) | none |
| microVM: kinit ready | 165 ms (144-498) | 161 ms (136-320) | none (nothing changed applies: no modules) |
| live ISO with the new generic kernel config: kinit ready | 899 ms (834-1493) | **784 ms** (698-991) | **-140 ms** |
| live ISO with the new generic kernel config: shell prompt / network up | 1.12 / 1.13 s | **0.99 / 1.03 s** | **-150 / -150 ms** |

Where the time went and what changed:

* **kinit**: mounting `/sys/fs/bpf` made the kernel run `modprobe bpf_preload` and wait for it. KwickOS kernels have no
  `bpf_preload` module, so the lookup always failed, but on the live ISO it first read about 1 MB of module indexes from the
  compressed root: 86-306 ms of PID 1's start-up, more when the host is busy (a first, noisier run measured -412 ms for
  kinit ready). kinit now blanks the module helper for that one mount when the module is not installed and restores it right
  after. The walk over `/sys/devices` that loads drivers (20-40 ms) moved into a child process, and `mount -a` is skipped when
  `/etc/fstab` lists nothing (one process start). From kinit starting on the real root to "ready" is now 54-64 ms on the
  ISO (`tests/boot-speed.sh`, which `make boot-test` runs when KVM is available).
* **Kernel (generic)**: `CONFIG_DEBUG_WX` walked every kernel page table to warn about writable and executable mappings, 105-150 ms
  between "Freeing unused kernel image" and starting `/sbin/init` in six boots; without it that step is 1.3 ms. SCSI and CD
  scanning (`CONFIG_SCSI_SCAN_ASYNC`) now runs alongside the rest of start-up: `scsi_mod.scan=async` on the old kernel was
  75 ms sooner to kinit ready over 10 pairs. The kernel row above is a 7.3.5 build of this tree against the 7.3.6 release
  kernel, so the patch release differs too; the W+X figure is the direct measurement.
* What is left on the ISO: about 0.6-0.8 s of kernel start-up in QEMU (PCI and ACPI probing on q35 alone take about 0.25 s),
  then 150-200 ms from kinit ready to the prompt and to a DHCP lease, which is the autologin shell and the services starting
  together on two vCPUs.

Desktop: an installed KwickOS 0.7.1 desktop VM (Plasma 6, GPU through virtio-gpu with GL, 4 GiB, 2 vCPU), with the current
`desktop/rootfs`, `rootfs` scripts and kinit copied in, main's in one copy and 0.7.7's in the other, each settled with one
login first. The harness types the password at the greeter and watches the screen at 10 frames a second; "visible" is the
first frame of the greeter or desktop that then stays unchanged for 2 s (greeter) or 5 s (desktop). 6 interleaved pairs:

| desktop | before | after | paired difference |
|---|---:|---:|---:|
| kinit ready | 2.82 s (2.15-3.25) | 2.49 s (1.98-5.96) | none |
| boot to login screen visible (guest uptime) | 24.4 s (13.0-40.6) | 23.4 s (14.9-28.7) | -1.05 s |
| password entered to Plasma shell started | 9.7 s (6.7-23.8) | 9.0 s (5.4-12.7) | -1.1 s |
| password entered to desktop visible | 32.3 s (15.1-46.9) | 21.6 s (12.9-55.7) | not claimed |

The desktop ranges overlap, so these numbers do not prove an improvement; the busy host makes a 2-vCPU Plasma VM vary by 2-3x
run to run. The login-to-desktop difference is noise: nothing in the session changed. What the timeline shows (process start
times and the session log with timestamps): the greeter waits for logind to mark seat0 graphical, which happens when udev has
processed the GPU, and udev processed it in whatever order the full device trigger produced; it now handles `drm`,
`graphics`, `input` and `net` first. After that, in this VM, the greeter's KWin takes 3-8 s before it starts the greeter and the
greeter another 5-7 s to appear. After the password, the session runs strictly in sequence (KWin, `kcminit_startup`, kded6, ksmserver, then plasmashell at
5-9 s), and the screen stays black until plasmashell has loaded the desktop and both panels, another 8-15 s in this VM. None
of that is KwickOS script time: the KwickOS session scripts take 15-60 ms (`session-init`) and run in parallel otherwise.

Suspend and resume (the same desktop VM, QEMU q35 with S3; `/sys/power/mem_sleep` is `s2idle [deep]`, the kernel's default,
which KwickOS leaves alone): from `loginctl suspend` to the kernel's "PM: suspend entry (deep)" 1.15 s (elogind's sleep hooks
and inhibitors), kernel device suspend 0.78 s and device resume 0.77 s, mostly virtio-gpu and the emulated SATA port. The
`kwick-power` sleep hook now returns at once on machines without a battery instead of starting its battery bookkeeping before
each sleep; its cost was a few ms and is not visible at this resolution. Network after resume was not measured reliably (the
VM's clocks drift across S3), and Plasma did not lock the screen before sleep in this configuration, so lock-screen timing
was not measured.

## Withdrawn figures

Earlier versions of this page, the README and the site quoted numbers that no longer hold or have no raw output:

* VM boot 1.04 s vs 3.23 s, guest 0.66 s vs 2.81 s, and memory 37.8 vs 66.1 MiB: measured with the module-free `virt` kernel
  booting the ISO, not the `generic` kernel the ISO ships, and the raw output was not kept. Replaced by the runs above.
* Live ISO 53 MB (and 23.6 MB, 24 MB in the chart) vs 70 MB: the 0.7.0 ISOs are 69.0, 125.9 and 85.6 MB.
* qcow2 10.0 MB: the 0.7.0 amd64 qcow2 is 17.4 MB.
* Alpine "~20k packages": Alpine 3.24 main + community has 28,661 for x86_64. "~69k plus apk" counted Alpine's packages on the
  KwickOS side as well.
* "45-50% smaller than Debian slim" once software is installed: now 31% (curl) and 23% (python3).
* The 0.1.0 tables (5.53 MB image, 1169 ms boot) and the Ubuntu 24.04 comparison: replaced by 0.7.0 and Ubuntu 26.04.
