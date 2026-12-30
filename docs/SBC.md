# Single-Board Computers (ARM64 and RISC-V)

KwickOS supports ARM64 and RISC-V single-board computers across two boot paths:

* **Raspberry Pi** (Pi 3, Zero 2 W, Pi 4, Pi 400, CM4, Pi 5, Pi 500, CM5): built with `scripts/mkrpiimage.sh` (`kwickos-arm64-rpi.img.zst`) and managed by `kwick-rpi-boot`.
* **Radxa, Rockchip, Amlogic, Allwinner, CIX, Orange Pi, StarFive and SpacemiT SBCs**: built with `scripts/mksbcimage.sh` (`kwickos-<arch>-sbc-<board>.img.zst` or generic `kwickos-<arch>-sbc.img.zst`), cataloged in `sbc/boards.json` and managed by `kwick-sbc-boot`.

Both paths also work with `kwick-install` for installing onto NVMe, eMMC, USB or SD storage.

## Supported boards

Board metadata lives in `sbc/boards.json`.

| Board | SoC | Device tree | Console | GPU driver | Boot method |
| --- | --- | --- | --- | --- | --- |
| Radxa ROCK 5B | RK3588 | `rockchip/rk3588-rock-5b.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Radxa ROCK 5B+ | RK3588 | `rockchip/rk3588-rock-5b-plus.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Radxa ROCK 5A | RK3588S | `rockchip/rk3588s-rock-5a.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Radxa ROCK 5C | RK3588S2 | `rockchip/rk3588s-rock-5c.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Radxa ROCK 5 ITX | RK3588 | `rockchip/rk3588-rock-5-itx.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Radxa ROCK 4A / 4B | RK3399 | `rockchip/rk3399-rock-pi-4a.dtb` / `4b.dtb` | `ttyS2,1500000` | `panfrost` | `extlinux-uboot` |
| Radxa ROCK 4C+ / 4SE | RK3399-T | `rockchip/rk3399-rock-4c-plus.dtb` / `4se.dtb` | `ttyS2,1500000` | `panfrost` | `extlinux-uboot` |
| Radxa ROCK 3A | RK3568 | `rockchip/rk3568-rock-3a.dtb` | `ttyS2,1500000` | `panfrost` | `extlinux-uboot` |
| Radxa ROCK 3C / ZERO 3W | RK3566 | `rockchip/rk3566-rock-3c.dtb` / `rk3566-radxa-zero-3w.dtb` | `ttyS2,1500000` | `panfrost` | `extlinux-uboot` |
| Radxa ZERO / ZERO 2 PRO | S905Y2 / A311D | `amlogic/meson-g12a-radxa-zero.dtb` / `g12b-radxa-zero2.dtb` | `ttyAML0,115200` | `panfrost` | `extlinux-uboot` |
| Radxa Cubie A5E | Allwinner A527 | `allwinner/sun55i-a527-cubie-a5e.dtb` | `ttyS0,115200` | `panfrost` | `extlinux-uboot` |
| Radxa Orion O6 | CIX CD8180 | `cix/sky1-orion-o6.dtb` | `ttyAMA2,115200` | `panthor` | `uefi-edk2` |
| Orange Pi 5 / 5 Plus | RK3588S / RK3588 | `rockchip/rk3588s-orangepi-5.dtb` / `rk3588-orangepi-5-plus.dtb` | `ttyS2,1500000` | `panthor` | `extlinux-uboot` / `uefi-edk2` |
| Orange Pi RV | StarFive JH7110 | `starfive/jh7110-orangepi-rv.dtb` | `ttyS0,115200` | `powervr` | `extlinux-uboot` / `uefi` |
| Orange Pi RV2 | SpacemiT K1 | `spacemit/k1-orangepi-rv2.dtb` | `ttyS0,115200` | `powervr` | `extlinux-uboot` / `uefi` |
| StarFive VisionFive 2 | StarFive JH7110 | `starfive/jh7110-starfive-visionfive-2-v1.3b.dtb` | `ttyS0,115200` | `powervr` | `extlinux-uboot` / `uefi` |
| Banana Pi BPI-F3 | SpacemiT K1 | `spacemit/k1-bananapi-f3.dtb` | `ttyS0,115200` | `powervr` | `extlinux-uboot` / `uefi` |
| Raspberry Pi 3 / Zero 2 W | BCM2837 / BCM2710A1 | `broadcom/bcm2837-rpi-3-b.dtb` / `zero-2-w.dtb` | `serial0,115200` | `vc4` | `rpi-firmware` |
| Raspberry Pi 4 / 400 / CM4 | BCM2711 | `broadcom/bcm2711-rpi-4-b.dtb` / `cm4.dtb` | `serial0,115200` | `v3d` | `rpi-firmware` / `uefi-edk2` |
| Raspberry Pi 5 / 500 / CM5 | BCM2712 | `broadcom/bcm2712-rpi-5-b.dtb` / `cm5-cm5io.dtb` | `serial0,115200` | `v3d` | `rpi-firmware` / `uefi-edk2` |

## Disk layout for Radxa and ARM64 SBC images

`scripts/mksbcimage.sh` produces a hybrid GPT image that boots on both U-Boot (`extlinux`) and EDK2 UEFI firmware without re-imaging:

| Region | Offset / Size | Contents |
| --- | --- | --- |
| Reserved U-Boot gap | `0` to `16 MiB` (sectors `34..32767`) | Holds SoC bootloader binaries (`idbloader.img` at `32 KiB` / sector `64`, `u-boot.itb` at `8192 KiB` / sector `16384`, or monolithic `u-boot-rockchip.bin` / `u-boot-sunxi-with-spl.bin`) without colliding with partition 1 |
| Partition 1 (`EFI System`, FAT32, label `KWICKSBC`) | `16 MiB`, default `256 MiB` | `extlinux/extlinux.conf`, `vmlinuz-<release>`, `dtbs/<release>/...`, and `EFI/BOOT/BOOTAA64.EFI`; mounted at `/boot` |
| Partition 2 (`kwick-root`, ext4, label `kwick-root`) | `272 MiB` to end | Root filesystem; `kwick-growroot.service` expands partition 2 to fill the SD card, eMMC or NVMe drive on first boot |

### Building an SBC image

Generic ARM64 SBC image (boots via SPI U-Boot, EDK2 UEFI or user-supplied SPL):

```sh
scripts/mksbcimage.sh
```

Board-specific image with Rockchip U-Boot SPL injected:

```sh
scripts/mksbcimage.sh \
  --board radxa-rock-5b \
  --uboot-idbloader /path/to/idbloader.img \
  --uboot-itb /path/to/u-boot.itb
```

Monolithic U-Boot binary (for example `u-boot-rockchip.bin` at `32 KiB` or Allwinner SPL at `8 KiB`):

```sh
scripts/mksbcimage.sh \
  --board radxa-rock-3a \
  --uboot-bin /path/to/u-boot-rockchip.bin
```

RISC-V SBC image for the Orange Pi RV (StarFive JH7110, boots from factory SPI U-Boot via `extlinux.conf` with explicit `starfive/jh7110-orangepi-rv.dtb` override):

```sh
scripts/mksbcimage.sh --arch riscv64 --board orangepi-rv
```

## Flashing to SD, eMMC or NVMe

Write the decompressed image to the target block device:

```sh
zstdcat kwickos-arm64-sbc-radxa-rock-5b.img.zst | sudo dd of=/dev/sdX bs=4M status=progress conv=fsync
```

For Raspberry Pi:

```sh
zstdcat kwickos-arm64-rpi.img.zst | sudo dd of=/dev/sdX bs=4M status=progress conv=fsync
```

## Managing SBC boot entries (`kwick-sbc-boot`)

`kwick-sbc-boot` inspects `/proc/device-tree/compatible` (or `--board <id>`), syncs DTBs from `/usr/lib/kwick/kernels/<release>/dtbs`, `/usr/lib/linux-image-*` or `/lib/modules/<release>/dtb*` into `/boot/dtbs/`, and atomically writes `/boot/extlinux/extlinux.conf` with both `FDT` and `FDTDIR`, serial plus HDMI console arguments, `root=UUID=...` (or `PARTUUID=` / `LABEL=`), and a `kwickos-previous` fallback entry across kernel upgrades.

```sh
kwick-sbc-boot detect
kwick-sbc-boot status
kwick-sbc-boot list-boards
sudo kwick-sbc-boot sync
sudo kwick-sbc-boot install 7.3.5-kwick --board radxa-rock-5b
```

## Raspberry Pi boot configuration (`kwick-rpi-boot`)

`rpi/boot/config.txt` enables 64-bit boot (`arm_64bit=1`), `kernel=kernel8.img`, automatic initramfs loading (`auto_initramfs=1`), full KMS (`dtoverlay=vc4-kms-v3d`), CM4 USB host mode (`[cm4]` `otg_mode=1`), CM5 USB host plus PCIe (`[cm5]`), and Pi 5 PCIe NVMe HAT support (`[pi5]` `dtparam=pciex1`).

```sh
kwick-rpi-boot status
sudo kwick-rpi-boot sync
sudo kwick-rpi-boot install <release>
sudo kwick-rpi-boot rollback
```

## Installing onto NVMe, eMMC or SD with `kwick-install`

When `kwick-install` runs on an ARM64 Raspberry Pi or Radxa/Rockchip/Amlogic/Allwinner/CIX board, it detects the hardware from `/proc/device-tree/compatible`:

* Leaves a `16 MiB` reserved U-Boot gap before partition 1 on non-Pi SBC disks.
* Formats the FAT32 boot/ESP partition and writes `EFI/BOOT/BOOTAA64.EFI` so UEFI firmware continues to work out of the box.
* Copies kernel device trees into `/boot/dtbs/` (and onto the ESP).
* Runs `kwick-rpi-boot` on Raspberry Pi boards or `kwick-sbc-boot` on Radxa/Rockchip/Amlogic/Allwinner/CIX boards to generate native firmware or `extlinux/extlinux.conf` boot entries for NVMe, eMMC or SD root drives.
