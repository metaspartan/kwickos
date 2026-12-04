# Installing KwickOS

## Downloads

Every file is on the [latest release](https://github.com/metaspartan/kwickos/releases/latest). Replace `amd64` with `arm64` or
`riscv64` where published. CI builds, boot-tests and publishes them for every release.

| file | what |
|---|---|
| `kwickos-amd64-desktop.iso` | KDE Plasma 6 desktop live ISO, boots in **UEFI and BIOS** (also `arm64`, UEFI) |
| `kwickos-amd64-server.iso` | Headless Server edition: OpenSSH enabled at boot, curated server tools (`sudo`, `curl`, `bash`, `iproute2`, `nftables`, `ethtool`, `bind9-dnsutils`, `iputils-ping`, `tmux`, `nano`, `less`, `htop`, `rsync`, `jq`, `pciutils`, `usbutils`, `util-linux`, `e2fsprogs`, `dosfstools`, `fdisk`, `wireguard-tools`, `chrony`, archivers) and full NIC/Wi-Fi/Bluetooth hardware firmware (`make server-iso` builds the BIOS-capable variant; also `arm64`, `riscv64`) |
| `kwickos-amd64.iso` | Headless Minimal live ISO (UEFI, generic kernel), kept ultra-small for containers and minimal VMs, runs from RAM; microcode, wired Ethernet and storage firmware only |
| `kwickos-amd64-headless-drivers.iso` | optional minimal headless ISO with extra Wi-Fi and Bluetooth firmware only (`make headless-drivers-iso` builds the BIOS-capable variant) |
| `kwickos-amd64-headless.iso` | Headless Minimal live and installer ISO, boots in **UEFI and BIOS** (`make headless-iso`) |
| `kwickos-amd64.qcow2` / `.img.zst` | VM/cloud disk: ESP (kernel) + ext4 root, 1 GiB; grow the disk (`qemu-img resize`, a bigger cloud volume) and `kwick-growroot.service` grows the GPT partition and ext4 to fill it at boot |
| `kwickos-amd64.efi` | the kernel itself (virt flavor), a UEFI app and `-kernel` image for QEMU/Firecracker |
| `kwickos-amd64-initramfs.cpio.zst` | the whole OS as an initramfs (microVMs, CI sandboxes) |
| `kwickos-rootfs-amd64.tar.gz` | rootfs tarball (containers, chroots, WSL) |
| `kwickos-arm64-rpi.img.zst` | Raspberry Pi 4, 400, 5 and 500 (and CM4/CM5) SD card or USB image: FAT boot partition with the Pi firmware + ext4 root that grows on first boot |
| `ghcr.io/metaspartan/kwickos` | multi-arch container image |
| `SHA256SUMS` | checksums for the release files |

## The desktop, two ways

1. Boot `kwickos-amd64-desktop.iso` (UEFI or BIOS) and you land in Plasma.
2. Upgrade any headless install in place:

```sh
apt update && apt install kwick-desktop      # resolves to about 1,330 packages
reboot
```

The reboot into the upgraded desktop, the BIOS and UEFI ISO boots and a clean install are covered in
[VERIFICATION.md](VERIFICATION.md).

| Desktop ISO, UEFI | Desktop ISO, BIOS (SeaBIOS) | After `apt install kwick-desktop` on a headless image |
|---|---|---|
| <img src="img/iso-uefi-desktop.png" width="280" alt="UEFI boot"> | <img src="img/iso-bios-desktop.png" width="280" alt="BIOS boot"> | <img src="img/vm-clean-install-desktop.png" width="280" alt="after apt install kwick-desktop"> |

## The apt repository

The KwickOS repository (kernels, the desktop edition and the `kwick-*` packages) is preconfigured on every image. It is signed and
served from the project site. To add it by hand:

```sh
wget -qO /usr/share/keyrings/kwickos-archive-keyring.asc https://metaspartan.github.io/kwickos/kwickos-archive-keyring.asc
printf 'Types: deb\nURIs: https://metaspartan.github.io/kwickos\nSuites: stable\nComponents: main\nSigned-By: /usr/share/keyrings/kwickos-archive-keyring.asc\n' > /etc/apt/sources.list.d/kwickos.sources
```

Kernel updates arrive with `apt update && apt upgrade`. `kwick-kernel` lists, installs, switches, trials and rolls back
kernels ([KERNELS](KERNELS.md)); `kwick-kernel-install --list | --rollback` still works.

## Graphical installer

The live desktop opens **Install KwickOS** once at login and keeps it on the desktop and in the dock or panel. It walks through one
decision per screen:

1. language
2. keyboard (with a test field)
3. time zone
4. look (Cupertino, Redmond or Helsinki layout)
5. disk: each disk shows what is on it (Windows 11, another Linux), then the installation type: **Install alongside**, **Erase
   disk** or **Use existing partitions**, with file system, encryption, swap and the boot loaders this machine supports under
   Advanced Options
6. account
7. a summary that ends in an **Install** or **Erase and Install** confirmation; erasing a disk that holds an operating system or
   files lists what will be lost and needs a tick before the button works

## Next to Windows or another Linux

When a disk holds Windows (NTFS with `Windows/System32`, a UEFI `EFI/Microsoft/Boot/bootmgfw.efi` or a BIOS `bootmgr`) or another
Linux (`os-release` on ext4, btrfs or XFS), **Install alongside** is offered first. Partitions are only ever mounted read-only to
look at them. The bar under the choice splits the space: KwickOS needs at least 20 GB (4 GB headless), and Windows keeps what it
uses plus 10 GB. Unallocated space of at least that size is used as is, without resizing anything.

Before anything is written the installer refuses, with the fix spelled out, when:

* the drive uses BitLocker or Device Encryption (it cannot be resized, and Windows would ask for its recovery key from a new boot
  menu): turn it off in Windows and wait for decryption to finish;
* Windows is hibernated or was shut down with Fast Startup (`hiberfil.sys` starts with `hibr`): turn off Fast Startup and shut down
  fully;
* the NTFS volume is marked dirty or fails `ntfsresize --check`: run `chkdsk C: /f` in Windows;
* Windows was installed for the other firmware mode (UEFI versus legacy BIOS) than the installer was started in.

Then `ntfsresize` (or `e2fsck` and `resize2fs` for ext4) shrinks the file system after a test run, `sfdisk` moves the end of the
partition and adds the KwickOS partitions in the freed space, and the old partition table is saved to
`/var/log/kwick-install-table-before.sfdisk` in the new system. The Windows EFI system partition is reused and Windows' files in it
are never changed; GRUB goes to `EFI/kwick/grubx64.efi`, gets a firmware boot entry, and only becomes the fallback
`EFI/BOOT/BOOTX64.EFI` when there is none. When the ESP has too little room for three kernels, the kernel and GRUB's files go to a
1 GB ext4 `/boot` instead. The menu shows for 5 seconds with KwickOS first, then Windows (chainloading `bootmgfw.efi`, or `bootmgr`
on BIOS), other Linux loaders found on the ESP, and UEFI Firmware Settings. Windows checks its drive once the next time it starts.

It follows the system's light or dark appearance and works entirely from the keyboard (Return continues, Alt+Left goes back).
`kwick-installer-gui --dry-run` runs every step without writing to disk. The work is done by `kwick-install`, which can also be
scripted directly.

| Welcome | Select a disk | Installing |
|---|---|---|
| <img src="img/installer-welcome.png" width="280" alt="installer welcome"> | <img src="img/installer-disk.png" width="280" alt="installer disk"> | <img src="img/installer-progress.png" width="280" alt="installer progress"> |

## Text installer

`kwick-installer` opens the graphical installer in a desktop session and the terminal installer (`kwick-installer-tui`, plain ANSI,
no extra packages) everywhere else. The headless live ISO prints `Run kwick-installer to install KwickOS` at login, and a
`kwick.install` kernel argument starts it on the console.

| Welcome | Disk | Summary | Installing |
|---|---|---|---|
| <img src="img/installer-tui-welcome.png" width="210" alt="text installer welcome"> | <img src="img/installer-tui-disk.png" width="210" alt="text installer disk"> | <img src="img/installer-tui-summary.png" width="210" alt="text installer summary"> | <img src="img/installer-tui-progress.png" width="210" alt="text installer progress"> |

## Scripted installs with kwick-install

Both front ends call `kwick-install`, which also scripts the whole thing. Secrets are only ever read from files:

```sh
kwick-install disks --json                     # path, size, model, transport, media, is_live_medium, partitions, systems, alongside
kwick-install bootloaders --json --fs btrfs    # what this machine can boot, and the default
kwick-install plan --disk /dev/vda --user alice --password-file /root/pw
kwick-install run --yes --disk /dev/vda --fs btrfs --encrypt --passphrase-file /root/luks --bootloader grub \
  --user alice --fullname "Alice" --password-file /root/pw --hostname box --timezone Europe/Berlin --swap zram
```

* `run` prints only `PROGRESS <0-100> <text>`, `STEP <id> <title>`, `LOG <text>`, `ERROR <text>` (then exits non-zero) and `DONE`.
* `--mode manual --root-part P --efi-part P [--home-part P]` uses existing partitions.
* `--mode alongside --disk D [--kwick-size 40G]` installs next to the system found on `D` (default size: 40% of its free space).
* `--dry-run` walks the steps without touching the disk.
* The disk holding the live medium is always refused.
* Installer tools (`fdisk`, `e2fsprogs`, `dosfstools`, `grub`, ...) that the live system lacks are fetched with `apt` first, so the
  headless ISO needs a network for that step.

## Boot loaders

| boot loader | firmware | notes |
|---|---|---|
| EFI stub | UEFI | default on UEFI with an unencrypted ext4 root, the kernel is the boot entry |
| GRUB | UEFI, 32-bit UEFI (amd64), BIOS (amd64) | any filesystem, LUKS2, kernel and menu on the ESP (UEFI) or `/boot` (BIOS); the only choice on [32-bit UEFI](#32-bit-uefi-devices) |
| systemd-boot | UEFI | kernel and initramfs on the ESP |

* Limine is not packaged in Debian 13 and is not offered.
* btrfs, xfs and LUKS roots get a small generated initramfs. ext4 does not need one.
* btrfs is the default file system when the running kernel can mount it: a flat subvolume layout (`@`, `@home`, `@var_log`, ...) with snapshots before and after every update, an hourly timeline and rollback from the boot menu or the live ISO ([SNAPSHOTS](SNAPSHOTS.md)). ext4 and XFS stay available and have no snapshots. On BIOS a btrfs install gets an ext4 `/boot`.
* GRUB and systemd-boot installs pin `root=UUID=`.
* `make headless-iso ARCH=amd64` builds `kwickos-amd64-headless.iso` (UEFI and BIOS), and `make server-iso ARCH=amd64` (or `make headless-server-iso ARCH=amd64`) builds `kwickos-amd64-server.iso` with UEFI and BIOS boot. `make headless-iso-grub` adds a GRUB menu
  with live, safe graphics (`nomodeset`) and install entries. The default boot path stays the EFI stub.
* Every live boot path (EFI image, isolinux, GRUB) passes `kwick.live`, which makes kinit mount the live medium before any installed
  KwickOS. Without it kinit prefers the `kwick-root` partition, so a live USB left plugged in never hijacks an installed machine.

## 32-bit UEFI devices

Many Intel Atom tablets and 2-in-1s (Bay Trail and Cherry Trail, early GPD, Chuwi and 10-inch convertibles) have a 64-bit CPU but
32-bit UEFI firmware, which can only start `EFI/BOOT/BOOTIA32.EFI`. KwickOS stays a 64-bit (amd64) system on them; only the first
step of the boot is 32-bit.

* The amd64 kernels are built with `CONFIG_EFI_MIXED` and `CONFIG_EFI_HANDOVER_PROTOCOL` (`scripts/build-kernel.sh` refuses to build
  without them), so a 32-bit loader can start the 64-bit kernel and the kernel keeps the firmware's runtime services (boot entries,
  clock, reboot).
* The desktop ISO, `kwickos-amd64-headless.iso`, `kwickos-amd64.iso` and the amd64 disk image carry `EFI/BOOT/BOOTIA32.EFI` next to
  `BOOTX64.EFI`: a standalone GRUB for `i386-efi` (from `grub-efi-ia32-bin`). On the ISOs it shows the live, safe graphics
  (`nomodeset`) and install entries and starts the same `/kwick/vmlinuz`; on the disk image it starts the kernel in
  `EFI/BOOT/BOOTX64.EFI`. The ISOs stay hybrid, so a USB stick written with `dd`, Rufus (DD mode) or balenaEtcher starts on these
  devices. 64-bit firmware keeps using `BOOTX64.EFI` as before.
* The installer reads `/sys/firmware/efi/fw_platform_size`. When it says `32`, Advanced Options shows **32-bit UEFI firmware** and
  only offers GRUB, with a note on why: the EFI stub, systemd-boot and Limine cannot reliably start a 64-bit kernel from 32-bit
  firmware. GRUB is installed with `grub-install --target=i386-efi` as `EFI/kwick/grubia32.efi`, also becomes the fallback
  `EFI/BOOT/BOOTIA32.EFI` (an existing one, for example Windows', is kept) and gets a firmware boot entry. This is the same for
  **Erase disk** and **Install alongside** (a 32-bit Windows on the tablet stays in the menu). `install.conf` records
  `FIRMWARE_BITS=32`.
* The desktop ISO includes `grub-efi-ia32-bin` and `grub-efi-amd64-bin`, so the install works offline.
* Kernel updates, `kwick-kernel` trials and rollbacks work the same as on any GRUB install: they only rewrite `grub.cfg` and
  `grubenv`.
* To try the 32-bit path in QEMU: `qemu-system-x86_64 -M q35 -m 2048 -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF32_CODE_4M.secboot.fd -drive if=pflash,format=raw,file=OVMF32_VARS_4M.fd -cdrom kwickos-amd64-desktop.iso`
  (package `ovmf-ia32`). `tests/boot-test.sh amd64 iso32` and `efi32` do this with the serial console, and
  `tests/install-alongside.sh` installs onto loop disks with `KWICK_INSTALL_FIRMWARE=uefi32`.

## ZFS root

`kwick-install --fs zfs` installs onto a ZFS root (pool `kwickpool`, optionally inside LUKS with `--encrypt`). The kernel and
initramfs live on the ESP (UEFI) or an ext4 `/boot` (BIOS), so GRUB and systemd-boot never need to read ZFS. The EFI stub is not
offered for ZFS. The installer fetches OpenZFS when it is missing, so it needs the network. Details:
[STORAGE.md](STORAGE.md#zfs-root).

## Headless examples

```sh
qemu-system-x86_64 -M q35,accel=kvm -cpu host -m 512 -bios /usr/share/OVMF/OVMF_CODE.fd \
  -drive file=kwickos-amd64.qcow2,if=virtio -nic user,model=virtio-net-pci -nographic

qemu-system-x86_64 -M microvm,accel=kvm -cpu host -m 256 -nodefaults -nographic -serial stdio \
  -kernel kwickos-amd64.efi -initrd kwickos-amd64-initramfs.cpio.zst -append "console=ttyS0"

  ... -append "console=ttyS0 kwick.run=apt+update;apt+install+-y+jq"
```

On the **Headless Server ISO** (`kwickos-<arch>-server.iso`), `ssh.service` starts automatically at boot (generating host keys on first boot with post-quantum ML-KEM key exchange enabled) under hostname `kwick-server`. Set a password with `passwd` or add `~/.ssh/authorized_keys` to connect remotely, or run `kwick-installer` to install to disk.

## Virtual machines

VirtualBox: choose the type Linux / Debian (64-bit), the VMSVGA graphics controller and USB Tablet as the pointing device (System >
Motherboard). On Windows hosts with Hyper-V enabled, give the VM 4 virtual CPUs or fewer; more make VirtualBox 7.0 boot very slowly.
Kernels newer than 7.3.5 include `vboxguest`, which also gives the PS/2 mouse absolute integration, so the pointer is never captured. The
VirtualBox Guest Additions ISO is not needed and does not install on KwickOS.

VMware, Hyper-V, QEMU/KVM and Proxmox work with their defaults (virtio, vmmouse and Hyper-V input are built in).

## Apple Silicon

Use the arm64 qcow2 or ISO with UTM, Lima, Parallels or any Virtualization.framework VM. Bare-metal Asahi support is built but not
yet booted on a Mac; see [HARDWARE.md](HARDWARE.md#apple-silicon).

## Raspberry Pi

Write `kwickos-arm64-rpi.img.zst` to a microSD card or USB drive (decompress it with `unzstd` and use Raspberry Pi Imager's "Use custom" or balenaEtcher with the `.img`,
or run `zstd -dc kwickos-arm64-rpi.img.zst | sudo dd of=/dev/sdX bs=4M conv=fsync`). On first boot the root partition
and filesystem grow to fill the card (`kwick-growroot.service`). Login, autologin on the console and DHCP on `eth0` are the
same as on every other KwickOS image. The boot partition is mounted at `/boot/firmware`; `config.txt` and `cmdline.txt`
there are yours to edit and are never overwritten. Kernel updates arrive with `apt upgrade` (`linux-image-kwick-rpi`), and
`kwick-kernel` and `kwick-rpi-boot` manage them. For the desktop run `apt install kwick-desktop`. Details and what has and
has not been verified are in [HARDWARE.md](HARDWARE.md#raspberry-pi-4-and-5).

## Secure Boot

KwickOS's kernel and boot loaders are not signed for Secure Boot yet, so a PC with Secure Boot on refuses to start the live
media (usually with a "Secure Boot violation" or "invalid signature" message) and an installed system. Turn it off once in the
firmware settings: restart, press the setup key while the maker's logo shows (F2 on most laptops, Del on most desktop boards,
F10 on HP after Esc, F1 or the Novo button on Lenovo), open the Security, Boot or Authentication tab, set Secure Boot to
Disabled, then save and exit (often F10). Some PCs only allow the change after a supervisor password is set. Leave it off
afterwards. `kwick-hwcheck secure-boot` and Settings, About show the current state, and the installer warns when it is on.
[SECURE-BOOT](SECURE-BOOT.md) has the shim and Machine Owner Key plan that will make this step unnecessary.

## Early microcode

On amd64, GRUB and systemd-boot entries load `ucode.img` (Intel and AMD processor microcode as an uncompressed early cpio)
before any other initramfs, so microcode updates apply before the kernel starts its CPUs. `kwick-install` and `kwick-kernel`
write it from `intel-microcode` and `amd64-microcode` for the processor in the machine, and kwick-core rewrites the boot entries
when either package is updated. The desktop live media carry every processor's microcode in the EFI image's `.ucode` section (and as a GRUB `initrd` when built with `LIVE_BOOT=grub`); the headless live media leave it out to stay small. The direct EFI stub boot path has no initramfs to carry it and Debian's kernel
configuration has no late loading, so it runs with the microcode from the firmware; `kwick-hwcheck` says so when a newer
update is installed but not loaded.

## Limitations

* The headless live ISO (`kwickos-amd64.iso`) and the disk images boot through UEFI only. The desktop ISO and the
  `kwickos-amd64-headless.iso` also boot in BIOS mode on amd64. Direct `-kernel` boot works everywhere.
