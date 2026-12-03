# Secure Boot

Most PCs sold since 2012 ship with UEFI Secure Boot turned on. The firmware then only starts EFI programs signed by a key in its `db` database, which on almost every PC holds just the Microsoft UEFI certificate authorities. KwickOS's kernel, its EFI stub images and the GRUB it installs are not signed by any of them, so with Secure Boot on the firmware refuses to start the live media or an installed system.

KwickOS cannot get a Microsoft signature today. This page records what works now, the route that needs no Microsoft signature of our own (a Microsoft-signed shim plus a KwickOS Machine Owner Key), why each piece is or is not possible, and the exact remaining steps.

## What ships now

| Piece | Behavior |
| --- | --- |
| `kwick-hwcheck secure-boot` | Prints `on`, `off`, `setup-mode`, `legacy-bios`, `unsupported` or `unknown`, then the instructions for turning Secure Boot off. It reads the `SecureBoot` and `SetupMode` EFI variables from efivarfs directly (no mokutil), notices shim's `MokListRT`, `MokSBStateRT` and `SbatLevelRT` variables, and reports the kernel lockdown mode. |
| `kwick-hwcheck --json` | The same in `secure_boot` (`state`, `enabled`, `setup_mode`, `shim`, `shim_validation`, `lockdown`, `guidance`). |
| Settings, About, Hardware | Shows the Secure Boot state next to firmware, drivers, graphics and microcode. |
| Installer plan (`kwick-install plan`) | Has `"secure_boot":"on|off|..."`. When it is `on` the plan carries a warning, which the graphical installer shows on the summary page and the text installer shows as a red Secure Boot row. |
| Installer, final page | Runs `kwick-hwcheck --json`. With Secure Boot on (only possible when something bypassed it, such as a USB multi-boot tool with its own enrolled key) it shows how to turn it off before restarting; with Secure Boot off it says to leave it off. |
| Kernel packages | `scripts/mkkernelpkg.sh` signs `vmlinuz` and `vmlinuz.efi` with `sbsign` when `KWICK_SB_KEY` and `KWICK_SB_CERT` (file paths) are set, and verifies the signature with `sbverify`. Nothing sets them yet, so release kernels are unsigned. |

The live media cannot show anything when Secure Boot is on: the firmware rejects its EFI image before any KwickOS code runs. The firmware usually reports a "Secure Boot violation" or "invalid signature" and returns to its boot menu. The release notes, the website download page and `docs/INSTALL.md` must therefore carry the same instructions as `kwick-hwcheck secure-boot`.

### Turning Secure Boot off

The text shown by the tools, for every PC:

1. Restart and press the firmware setup key while the maker's logo shows. Common keys: F2 (most laptops, Dell, ASUS, Acer), Del (most desktop boards, MSI, Gigabyte, ASRock), F10 (HP, after Esc), F1 or the Novo pinhole button (Lenovo), Esc or F12 on others. Tablets and 2-in-1s usually open it with Volume Up held while pressing power.
2. Open the Security, Boot or Authentication tab.
3. Set Secure Boot to Disabled. On some PCs (many Acer and some ASUS models) the option is greyed out until a supervisor password is set on the Security tab; set one, change the option, then clear the password again if you like.
4. Save and exit, usually F10.

Turning Secure Boot off does not touch the disk. If the PC also runs a system with drive encryption bound to the TPM (for example BitLocker), that system may ask for its recovery key once after the change, so have the key ready before installing alongside it.

## The route without our own Microsoft signature: shim and a Machine Owner Key

shim is a small first-stage loader. Distributions submit it to Microsoft, which signs it with the "Microsoft Corporation UEFI CA 2011" (third-party) key that nearly every PC trusts. shim then trusts three sets of keys for what it loads next: the firmware `db`, a vendor certificate compiled into it, and the Machine Owner Key list (`MokList`), which the computer's owner manages with `mokutil` and the MokManager screen that shim starts at boot.

Debian's `shim-signed` package (trixie: `1.51~1+deb13u1+16.1-2~deb13u1`, shim 16.1) carries a Microsoft-signed `shimx64.efi.signed`, the MokManager `mmx64.efi.signed` and the fallback `fbx64.efi.signed`. Its vendor certificate is the Debian Secure Boot CA. This was checked by unpacking the trixie packages: the shim is signed by "Microsoft Windows UEFI Driver Publisher" under "Microsoft Corporation UEFI CA 2011", and `grubx64.efi.signed` from `grub-efi-amd64-signed` (`1+2.12+9+deb13u4`) is signed by "Debian Secure Boot Signer 2022 - grub2".

### Is a third-party GRUB or kernel allowed by Debian's shim?

Yes, after the owner enrolls a key. Nothing in shim restricts MokList to the vendor's own binaries:

* Images that shim loads directly (the second stage, `grubx64.efi` next to shim) are accepted when signed by a key in `db`, the vendor certificate or MokList, and they must carry an `.sbat` section whose generations are not revoked by shim's `SbatLevel`.
* Images verified through shim's protocol (the kernel that GRUB loads; Debian's GRUB 2.12 uses the `peimage` shim loader for this) are accepted against the same keys. SBAT is optional for them.
* When the second stage fails verification, shim starts MokManager by itself, where the owner can "Enroll key from disk" and pick a certificate file from the ESP, then retries. This is the path for live media.
* `mokutil --import cert.der` queues a key from a running system; shim asks for confirmation and a one-time password at the next boot. This is the path for the installer.

This is the same mechanism Debian and Ubuntu users rely on for DKMS module keys and third-party kernels. The vendor restriction that matters is elsewhere: Debian's signed GRUB is built with the prefix `/EFI/debian` (checked in the trixie image), so it only reads `/EFI/debian/grub.cfg` on the ESP. KwickOS must not write there, because a Debian installation on the same disk owns that file. That rules out reusing Debian's signed GRUB for installs, and leaves a KwickOS GRUB signed with the KwickOS key in `/EFI/kwick` (route B below).

Two compatibility facts to track:

* Microsoft's 2011 third-party CA stops signing new binaries in 2026 and is being replaced by the "Microsoft UEFI CA 2023". Firmware that trusts only the 2023 CA will refuse shims signed solely with the 2011 key. KwickOS follows whatever `shim-signed` Debian ships; nothing changes on our side as long as Debian's shim is signed for both.
* shim revokes vulnerable bootloaders through SBAT. Our GRUB must declare SBAT generations at least as high as Debian's current GRUB (the trixie image declares `grub,7`, `grub.debian,5`, `grub.debian13,1`, `grub.peimage,2`), plus a `grub.kwickos,1` line, and must be rebuilt from a patched Debian GRUB whenever Debian raises them.

### Route A: Debian's signed GRUB (rejected)

shim (Microsoft) → Debian-signed GRUB → KwickOS kernel signed with the KwickOS MOK. No KwickOS bootloader signing, but the GRUB configuration has to live in `/EFI/debian`, which collides with a real Debian on the same ESP, and shim never starts MokManager for a kernel that fails, so the user would need a separate menu entry for enrollment. Usable only as a stopgap for live media.

### Route B: KwickOS GRUB and kernel signed with a KwickOS MOK (chosen)

```
firmware db (Microsoft UEFI CA)
  -> EFI/kwick/shimx64.efi        Debian shim-signed, Microsoft-signed, unchanged
       -> EFI/kwick/grubx64.efi   KwickOS GRUB image, prefix /EFI/kwick, SBAT, signed with the KwickOS key (in MokList)
            -> /EFI/kwick/k/<release>/vmlinuz   KwickOS kernel, signed with the same key, verified through shim
       -> EFI/kwick/mmx64.efi     Debian MokManager, Microsoft-signed
```

On live media the same files live in `EFI/BOOT/` (`BOOTX64.EFI` is shim) and the certificate sits at `EFI/kwick/kwickos-secureboot.der` on the ESP image. On a PC that has never seen KwickOS, shim fails to verify GRUB and opens MokManager: Enroll key from disk, pick the file, confirm, reboot. That is one screen, once per PC.

arm64 works the same way with `shimaa64.efi`, `mmaa64.efi` and `grubaa64.efi` (Debian ships a Microsoft-signed arm64 shim). There is no Microsoft-signed riscv64 shim, so riscv64 stays without Secure Boot.

## Remaining steps

### 1. Create the key (maintainer, offline, once)

Never on a CI runner, never committed. A 2048-bit RSA key is the most compatible with shim and MokManager.

```sh
openssl req -new -x509 -newkey rsa:2048 -sha256 -nodes -days 3650 \
  -subj "/CN=KwickOS Secure Boot 2027/" \
  -addext "extendedKeyUsage=codeSigning,1.3.6.1.4.1.2312.16.1.2" \
  -keyout kwickos-secureboot.key -out kwickos-secureboot.crt
openssl x509 -in kwickos-secureboot.crt -outform DER -out kwickos-secureboot.der
```

Store `kwickos-secureboot.key` and `.crt` as the GitHub Actions secrets `KWICK_SB_KEY` and `KWICK_SB_CERT` (PEM text), plus an offline backup. Commit only the public `kwickos-secureboot.der` as `keys/kwickos-secureboot.der`. Rotating the key later means every user enrolls the new certificate, so pick a long validity; shim does not check certificate expiry at boot.

### 2. Sign in CI

* Add `sbsigntool` to `docker/Dockerfile.builder`.
* In the kernel jobs, write the secrets to files on a tmpfs, pass `-e KWICK_SB_KEY=/run/sb/key -e KWICK_SB_CERT=/run/sb/crt` and a read-only mount of `/run/sb` to the builder, and run `scripts/mkkernelpkg.sh` as today: it already signs and verifies `vmlinuz` and `vmlinuz.efi`. Only release builds from the main repository get the secrets; pull requests build unsigned kernels.
* Build the GRUB image in a new `scripts/mkgrubsignedpkg.sh`: `grub-mkimage -O x86_64-efi -p /EFI/kwick --sbat sbat.csv` with the modules the installer's `grub.cfg` uses (`part_gpt part_msdos fat ext2 btrfs xfs zfs gzio linux chain search search_fs_uuid search_fs_file normal configfile echo test loadenv cryptodisk luks luks2 gcry_rijndael gcry_sha256 all_video font gfxterm`), because a Secure Boot GRUB cannot `insmod` unsigned modules. Sign it with `sbsign`, ship it as `kwick-grub-signed` (`/usr/lib/kwick/secureboot/grubx64.efi.signed`).
* Sign out-of-tree modules: NVIDIA open modules (`scripts/mknvidiapkg.sh`) and OpenZFS (`scripts/mkzfspkg.sh`) with the kernel's `scripts/sign-file sha256 key crt module.ko`, using the same key.

### 3. Kernel configuration

Keep `CONFIG_EFI_STUB=y`. Add, in `config/kernel/generic.config`:

* `CONFIG_MODULE_SIG=y`, `CONFIG_MODULE_SIG_ALL=y`, `CONFIG_MODULE_SIG_SHA256=y`, with the kernel's own throwaway build key for in-tree modules, and without `CONFIG_MODULE_SIG_FORCE` so unsigned DKMS modules still load when Secure Boot is off.
* `CONFIG_SECURITY_LOCKDOWN_LSM=y`, `CONFIG_LOAD_UEFI_KEYS=y`, `CONFIG_INTEGRITY_PLATFORM_KEYRING=y`, `CONFIG_INTEGRITY_MACHINE_KEYRING=y`, so the kernel trusts MokList keys for module signatures.
* The installer passes `lockdown=integrity` on the kernel command line when it installs the shim chain. Debian's kernel turns lockdown on by itself under Secure Boot through a distribution patch; mainline does not, so KwickOS does it on the command line.

These touch the kernel EFI options another change is editing; land them after it.

### 4. Package

A `kwick-secureboot` package (amd64, arm64) that depends on `shim-signed`, `shim-helpers-<arch>-signed`, `mokutil` and `kwick-grub-signed`, and ships `/usr/share/kwick/secureboot/kwickos-secureboot.der`.

### 5. Installer

In `kwick-install`, GRUB on UEFI only:

1. Install `shimx64.efi.signed` as `/EFI/kwick/shimx64.efi`, `mmx64.efi.signed` as `/EFI/kwick/mmx64.efi`, the signed KwickOS GRUB as `/EFI/kwick/grubx64.efi`, and `fbx64.efi` with a `BOOTX64.CSV` for the fallback path. Point the NVRAM entry at `shimx64.efi` instead of `grubx64.efi`. Write the config to `/EFI/kwick/grub.cfg` (the image's prefix).
2. When Secure Boot is on, or the user ticks "Prepare for Secure Boot": generate an eight-digit one-time password, run `mokutil --generate-hash=<password> > hash` and `mokutil --import /usr/share/kwick/secureboot/kwickos-secureboot.der --hash-file hash`, and add `lockdown=integrity` to the command line.
3. The final page shows the password in large type with: "At the next start a blue Key Management screen appears. Choose Enroll MOK, Continue, Yes, type this password, then Reboot." The text installer shows the same.
4. `systemd-boot` and the direct EFI stub stay Secure Boot off only (shim can chain `systemd-boot`, which then needs signing too; later).

### 6. Kernel updates

Release kernels arrive signed, so `kwick-kernel` copies them unchanged. For kernels the owner builds, add `kwick-kernel sign <release>`, which creates a local key (`/var/lib/kwick/secureboot/mok.key`, mode 0600, never leaves the machine), queues it with `mokutil --import` once, and signs the image with `sbsign` before installing it. DKMS already signs with `/var/lib/dkms/mok.key` and the same enrollment.

### 7. Live media

`scripts/live-boot.sh` puts shim as `BOOTX64.EFI`, the signed GRUB as `grubx64.efi`, MokManager as `mmx64.efi` and the `.der` in the ESP image, and boots the signed kernel with a separate early-microcode `initrd` instead of the unified kernel image (a UKI would need signing as a whole, including the command line).

### 8. Test

QEMU with Debian's `ovmf` firmware has everything needed: `OVMF_CODE_4M.secboot.fd` with `OVMF_VARS_4M.ms.fd` (Microsoft keys enrolled, Secure Boot on). Check that the live ISO stops in MokManager, that enrolling the `.der` from disk boots it, that an install with the queued key boots after the password prompt, that `kwick-hwcheck secure-boot` reports `on` and shim, that `/sys/kernel/security/lockdown` shows `[integrity]`, that an unsigned module is refused, and that a kernel update still boots. Then the same on one Intel and one AMD laptop with factory keys.
