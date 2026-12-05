# Mobile ARM64 & Android Phone Bootloader Guide

KwickOS runs on unlocked Android phones, Android tablets, and native Linux phones using mainline ARM64 Linux kernels, standard Android `boot.img` packing (`v0` through `v4`), EDK2 UEFI firmware, or direct SD/eMMC images.

Every mobile image starts in **mobile mode from the first boot frame**: the swipeable Home Screen, full-screen apps, on-screen keyboard, 44 px+ touch targets, auto-rotation, and gesture navigation are pre-seeded in `/etc/skel/.config/kwick/touch`, `/etc/skel/.config/kwinrc`, `/etc/kwick/mobile-mode`, and any pre-populated `/home/*` accounts.

## Supported Devices

All built-in hardware profiles live in `mobile/devices.json` and can be inspected at any time with `kwick-phone-flash list` or `kwick-phone-flash info <device>`.

### Mainline Qualcomm Snapdragon Android Phones & Tablets

| Device ID | Device | SoC | Flash Method | Header / Page | Slots | Modem / Connectivity |
| --- | --- | --- | --- | --- | --- | --- |
| `oneplus-enchilada` | OnePlus 6 | SDM845 | `fastboot` | v2 / 4096 | `a/b` | 4G LTE (QRTR/RPMSG) |
| `oneplus-fajita` | OnePlus 6T | SDM845 | `fastboot` | v2 / 4096 | `a/b` | 4G LTE (QRTR/RPMSG) |
| `xiaomi-beryllium` | POCO F1 | SDM845 | `fastboot` | v2 / 4096 | `single` | 4G LTE (QRTR/RPMSG) |
| `google-sargo` | Google Pixel 3a | SDM670 | `fastboot` | v2 / 4096 | `a/b` | 4G LTE (QRTR/RPMSG) |
| `shift-axolotl` | SHIFT6mq | SDM845 | `fastboot` | v2 / 4096 | `a/b` | 4G LTE (QRTR/RPMSG) |
| `fairphone-fp4` | Fairphone 4 | SM7225 5G | `fastboot` | v2 / 4096 | `a/b` | 5G / 4G LTE (QRTR/RPMSG) |
| `xiaomi-nabu` | Xiaomi Pad 5 | SM8150 | `fastboot` | v2 / 4096 | `a/b` | Wi-Fi tablet |
| `oneplus-hotdogb` | OnePlus 7T | SM8150 | `fastboot` | v2 / 4096 | `a/b` | 4G LTE (QRTR/RPMSG) |
| `motorola-ali` | Motorola Moto G6 | SDM450 / MSM8953 | `fastboot` | v0 / 2048 (appended DTB) | `single` | 4G LTE (QMI/QRTR) |
| `samsung-a5` | Samsung Galaxy A5 (2015) | MSM8916 (`lk2nd`) | `fastboot` | v0 / 2048 (appended DTB) | `single` | 4G LTE (QMI/RPMSG) |
| `generic-msm8953` | Generic MSM8916 / MSM8953 | MSM8916 / MSM8953 | `fastboot` | v0 / 2048 (appended DTB) | `single` | 4G LTE (QMI) |

### Native Linux Phones

| Device ID | Device | SoC | Flash Method | DTB | Modem |
| --- | --- | --- | --- | --- | --- |
| `pine64-pinephone` | PINE64 PinePhone | Allwinner A64 | `sd-emmc` | `allwinner/sun50i-a64-pinephone-1.2.dtb` | Quectel EG25-G LTE |
| `pine64-pinephonepro` | PINE64 PinePhone Pro | Rockchip RK3399S | `sd-emmc` | `rockchip/rk3399-pinephone-pro.dtb` | Quectel EG25-G LTE |
| `purism-librem5` | Purism Librem 5 | NXP i.MX8MQ | `uuu/sd-emmc` | `freescale/imx8mq-librem5-r4.dtb` | BroadMobi BM818 LTE |

### Universal Targets

| Device ID | Target | Flash Method | Notes |
| --- | --- | --- | --- |
| `generic-qcom-uefi` | Any Qualcomm SDM845–SM8450 with Renegade Project / Mu-Qcom EDK2 UEFI | `uefi` | Boots standard ARM64 UEFI / GRUB images |
| `generic-android-fastboot` | Any unlocked ARM64 Android phone or tablet | `fastboot` | Pass custom `--dtb`, `--pagesize`, `--header-version`, and `--append-dtb` |

## Unlocking an Android Bootloader

Unlocking the bootloader erases user data on the phone. Back up your files before unlocking.

1. On the phone, open **Settings > About phone** and tap **Build number** seven times to enable Developer options.
2. Open **Settings > System > Developer options** and enable **OEM unlocking** and **USB debugging**.
3. Reboot into fastboot mode (`adb reboot bootloader` or hold the device's hardware bootloader key combo).
4. Verify connectivity and unlock:

```sh
fastboot devices
fastboot flashing unlock
```

Older bootloaders use `fastboot oem unlock`, and some vendors (Xiaomi, Motorola, Fairphone) require a vendor unlock code portal. Confirm the prompt on the phone screen using the volume and power keys, then verify `fastboot getvar unlocked` reports `unlocked: yes`.

## Building a Mobile Image & Device `boot.img`

Build the compressed ext4 mobile rootfs image (`kwickos-arm64-mobile.img.zst`), optional Android sparse image (`kwickos-arm64-mobile.simg` for direct `fastboot flash userdata`), and a device-specific `boot.img`:

```sh
scripts/mkmobileimage.sh \
  --rootfs build/rootfs-arm64 \
  --device oneplus-enchilada \
  --kernel out/arm64/Image.gz \
  --initrd out/arm64/initramfs.cpio.gz \
  --dtb out/arm64/dtbs/qcom/sdm845-oneplus-enchilada.dtb \
  --sparse \
  --out out/arm64
```

You can also pack or inspect a standalone Android `boot.img` directly with `kwick-phone-flash` (which wraps `mobile/build-bootimg.py`):

```sh
kwick-phone-flash build-boot \
  --device oneplus-enchilada \
  --kernel Image.gz \
  --initrd initramfs.cpio.gz \
  --dtb qcom/sdm845-oneplus-enchilada.dtb \
  -o kwickos-oneplus-enchilada-boot.img

kwick-phone-flash inspect kwickos-oneplus-enchilada-boot.img
```

For older Qualcomm bootloaders (`header_version` 0) that expect `Image.gz-dtb` concatenated, pass `--append-dtb`. For GKI devices using header v3 or v4, pass `--device generic-android-fastboot --header-version 4 --pagesize 4096`.

## Safe Non-Destructive Boot Test (`fastboot boot`)

Before modifying flash partitions, test your kernel, initramfs, and DTB safely in RAM with `fastboot boot`. A reboot returns the phone untouched to its existing OS.

```sh
kwick-phone-flash boot \
  --device oneplus-enchilada \
  --boot-img kwickos-oneplus-enchilada-boot.img \
  --dry-run

kwick-phone-flash boot \
  --device oneplus-enchilada \
  --boot-img kwickos-oneplus-enchilada-boot.img
```

`kwick-phone-flash boot` checks `fastboot devices` and `fastboot getvar product` against the device profile before booting and refuses to proceed if a mismatched device is connected.

## Persistent Installation (`fastboot flash`)

Once `fastboot boot` works cleanly, flash `boot.img` and the Android sparse rootfs (`kwickos-arm64-mobile.simg`) to `userdata`:

```sh
kwick-phone-flash flash \
  --device oneplus-enchilada \
  --boot-img kwickos-oneplus-enchilada-boot.img \
  --rootfs-img out/arm64/kwickos-arm64-mobile.simg \
  --slot a \
  --dry-run

kwick-phone-flash flash \
  --device oneplus-enchilada \
  --boot-img kwickos-oneplus-enchilada-boot.img \
  --rootfs-img out/arm64/kwickos-arm64-mobile.simg \
  --slot a \
  --yes
```

Safety checks enforced automatically by `kwick-phone-flash flash`:

- Refuses to flash unless `--yes` is explicitly passed (use `--dry-run` to preview commands).
- Checks `fastboot getvar product` to block flashing an image built for a different phone.
- Checks `fastboot getvar unlocked` and aborts if the bootloader is locked.
- Supports `--slot a` (`boot_a`) and `--slot b` (`boot_b`) on A/B devices, and prevents accidental slot flags on single-slot devices.
- On the first boot into KwickOS, `kwick-mobile-growroot.service` (`/usr/lib/kwick/mobile-growroot`) expands the `ext4` root filesystem (`resize2fs`) to fill the entire `userdata` partition and records `/var/lib/kwick/mobile-growroot.done` so later boots skip it immediately.

## Renegade Project / Mu-Qcom EDK2 UEFI Install

Devices running **Renegade Project** or **Project Mu (`mu_qcom`)** EDK2 UEFI firmware (SDM845, SM8150, SM8250, SM8350, SM8450 phones and tablets) can use the `generic-qcom-uefi` target:

1. Boot or flash the Renegade / Mu-Qcom UEFI `boot.img` for your phone so the device exposes standard ARM64 UEFI boot services.
2. Create a FAT32 EFI System Partition (ESP) and an `ext4` partition labeled `kwick-root` on internal UFS storage (or a USB-C drive).
3. Write `kwickos-arm64-mobile.img.zst` to the `kwick-root` partition and install the ARM64 UEFI bootloader (`EFI/BOOT/BOOTAA64.EFI`) plus kernel/DTB entries on the ESP.
4. Reboot and select KwickOS from the EDK2 boot manager; `mobile-growroot` expands `kwick-root` automatically on first boot.

## Native Linux Phones (PinePhone, PinePhone Pro & Librem 5)

### PINE64 PinePhone & PinePhone Pro (SD / eMMC)

Write the compressed mobile image directly to a microSD card (or internal eMMC exposed via Jumpdrive or Tow-Boot USB mass storage mode):

```sh
zstdcat out/arm64/kwickos-arm64-mobile.img.zst | sudo dd of=/dev/sdX bs=4M status=progress conv=fsync
```

Replace `/dev/sdX` with your microSD card or exposed eMMC block device. On first boot, `mobile-growroot` grows both the partition (via `growpart` when present) and the `ext4` filesystem to fill the storage medium.

### Purism Librem 5 (`uuu` / SD-eMMC)

Put the Librem 5 into serial download mode (hold Volume Up while connecting USB-C with the battery removed and re-inserted), then flash the raw image to internal eMMC with NXP `uuu` or write to a microSD card with `dd` as shown above:

```sh
zstd -d out/arm64/kwickos-arm64-mobile.img.zst -o kwickos-arm64-mobile.img
sudo uuu -b emmc_all u-boot-librem5.imx kwickos-arm64-mobile.img
```

## USB Gadget SSH Debugging (`172.16.42.1`)

When KwickOS boots on a phone with a USB device controller (`/sys/class/udc/*`), `kwick-mobile-usb-gadget.service` runs `/usr/lib/kwick/mobile-usb-gadget` to configure a ConfigFS USB gadget (`g1`) with CDC NCM (falling back to RNDIS) and assigns `172.16.42.1/24` to `usb0`.

`/etc/NetworkManager/conf.d/60-kwick-mobile-usb.conf` leaves `usb0` and `rndis0` unmanaged by NetworkManager so the debug address stays stable while Wi-Fi and 4G/5G cellular remain fully managed.

Connect the phone to a Linux host over USB-C and assign a peer address on the host interface (for example `usb0` or `enp0s20f0u1`):

```sh
sudo ip addr add 172.16.42.2/24 dev usb0
sudo ip link set usb0 up
ssh kwick@172.16.42.1
```

This provides immediate shell access and journal inspection even before display drivers, Wi-Fi, or cellular data are configured.

## 4G LTE & 5G Cellular Modem Setup

KwickOS enables `ModemManager` and `NetworkManager` WWAN policy out of the box, with Qualcomm QRTR/RPMSG/MHI and USB QMI/MBIM drivers built as kernel modules.

Check modem registration, unlock a SIM PIN, configure carrier APN, or place calls and send SMS with `kwick-cellular`:

```sh
kwick-cellular status
kwick-cellular pin unlock 1234
kwick-cellular apn internet
kwick-cellular data on
```

See [CELLULAR.md](CELLULAR.md) for complete modem driver, carrier APN, SMS, voice call, and Settings UI documentation, and [TOUCH.md](TOUCH.md) for mobile gestures, Home Screen, and touch target configuration.
