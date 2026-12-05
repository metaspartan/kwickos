#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
SRC="${SRC:-$(cd "$SCRIPT_DIR/.." && pwd)}"
OUT="${OUT:-$SRC/out}"
BUILD="${BUILD:-$SRC/build}"

DEVICE=""
KERNEL=""
INITRD=""
DTB=""
CMDLINE_EXTRA=""
ROOTFS_SRC=""
OUT_DIR=""
SPARSE=0
KEEP_RAW=0
ROOTMB_OPT=""

usage() {
    cat <<'EOF'
Usage: mkmobileimage.sh [options]
  --device <id>      Target device ID from mobile/devices.json (builds boot.img)
  --kernel <path>    Kernel image (Image or Image.gz) for boot.img
  --initrd <path>    Initramfs / ramdisk image for boot.img
  --dtb <path>       Device tree blob (.dtb) for boot.img
  --cmdline <str>    Extra kernel cmdline arguments appended to device default
  --rootfs <path>    ARM64 rootfs directory or tarball (.tar, .tar.gz, .tar.zst, .tar.xz)
  --out <dir>        Output directory (default: $OUT/arm64)
  --sparse           Also emit Android sparse image (kwickos-arm64-mobile.simg) via img2simg
  --size <MiB>       Override ext4 rootfs image size in MiB
  --keep-raw         Keep uncompressed kwickos-arm64-mobile.img alongside .img.zst
  -h, --help         Show this help text
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --device) DEVICE="$2"; shift 2 ;;
        --kernel) KERNEL="$2"; shift 2 ;;
        --initrd|--ramdisk) INITRD="$2"; shift 2 ;;
        --dtb) DTB="$2"; shift 2 ;;
        --cmdline) CMDLINE_EXTRA="$2"; shift 2 ;;
        --rootfs) ROOTFS_SRC="$2"; shift 2 ;;
        --out) OUT_DIR="$2"; shift 2 ;;
        --sparse) SPARSE=1; shift ;;
        --size) ROOTMB_OPT="$2"; shift 2 ;;
        --keep-raw) KEEP_RAW=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "error: unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
done

ROOTFS_SRC="${ROOTFS_SRC:-$BUILD/rootfs-arm64}"
OUT_DIR="${OUT_DIR:-$OUT/arm64}"
MOBILE_DIR="$SRC/mobile"
OVERLAY_DIR="$MOBILE_DIR/rootfs"
DEVICES_JSON="$MOBILE_DIR/devices.json"
BOOTIMG_TOOL="$MOBILE_DIR/build-bootimg.py"

require_tool() {
    command -v "$1" >/dev/null 2>&1 || {
        echo "error: required tool not found: $1" >&2
        exit 1
    }
}

require_tool mke2fs
require_tool zstd
require_tool python3
if [ "$SPARSE" -eq 1 ]; then
    require_tool img2simg
fi

[ -d "$OVERLAY_DIR" ] || { echo "error: mobile overlay directory missing: $OVERLAY_DIR" >&2; exit 1; }
[ -f "$DEVICES_JSON" ] || { echo "error: device catalog missing: $DEVICES_JSON" >&2; exit 1; }
[ -f "$BOOTIMG_TOOL" ] || { echo "error: bootimg tool missing: $BOOTIMG_TOOL" >&2; exit 1; }
[ -e "$ROOTFS_SRC" ] || { echo "error: rootfs source not found: $ROOTFS_SRC" >&2; exit 1; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/kwick-mobile.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

R="$WORK/rootfs"
mkdir -p "$R" "$OUT_DIR"

if [ -d "$ROOTFS_SRC" ]; then
    cp -a "$ROOTFS_SRC/." "$R/"
elif [ -f "$ROOTFS_SRC" ]; then
    case "$ROOTFS_SRC" in
        *.tar.zst|*.tzst) zstd -dc "$ROOTFS_SRC" | tar -xpf - -C "$R" ;;
        *.tar.gz|*.tgz) tar -xzpf "$ROOTFS_SRC" -C "$R" ;;
        *.tar.xz|*.txz) tar -xJpf "$ROOTFS_SRC" -C "$R" ;;
        *.tar) tar -xpf "$ROOTFS_SRC" -C "$R" ;;
        *) echo "error: unsupported rootfs archive format: $ROOTFS_SRC" >&2; exit 1 ;;
    esac
else
    echo "error: rootfs must be a directory or tarball: $ROOTFS_SRC" >&2
    exit 1
fi

cp -a "$OVERLAY_DIR/." "$R/"

mkdir -p "$R/usr/share/kwick/mobile"
cp -f "$DEVICES_JSON" "$R/usr/share/kwick/mobile/devices.json"
cp -f "$BOOTIMG_TOOL" "$R/usr/share/kwick/mobile/build-bootimg.py"
chmod 0755 "$R/usr/share/kwick/mobile/build-bootimg.py" \
    "$R/usr/lib/kwick/mobile-growroot" \
    "$R/usr/lib/kwick/mobile-usb-gadget"

mkdir -p "$R/etc/systemd/system/multi-user.target.wants" "$R/var/lib/kwick"
ln -sf /usr/lib/systemd/system/kwick-mobile-growroot.service \
    "$R/etc/systemd/system/multi-user.target.wants/kwick-mobile-growroot.service"
ln -sf /usr/lib/systemd/system/kwick-mobile-usb-gadget.service \
    "$R/etc/systemd/system/multi-user.target.wants/kwick-mobile-usb-gadget.service"

if [ -d "$R/home" ]; then
    for userdir in "$R"/home/*; do
        [ -d "$userdir" ] || continue
        mkdir -p "$userdir/.config/kwick"
        cp -f "$R/etc/skel/.config/kwick/touch" "$userdir/.config/kwick/touch"
        cp -f "$R/etc/skel/.config/kwinrc" "$userdir/.config/kwinrc"
        if [ "$(id -u)" -eq 0 ]; then
            ug=$(stat -c '%u:%g' "$userdir" 2>/dev/null || true)
            if [ -n "$ug" ]; then
                chown -R "$ug" "$userdir/.config" 2>/dev/null || true
            fi
        fi
    done
fi

USEDMB=$(du -sm "$R" | cut -f1)
if [ -n "$ROOTMB_OPT" ]; then
    ROOTMB="$ROOTMB_OPT"
else
    ROOTMB=$(( USEDMB * 13 / 10 + 256 ))
    [ "$ROOTMB" -ge 512 ] || ROOTMB=512
fi

IMG="$OUT_DIR/kwickos-arm64-mobile.img"
rm -f "$IMG" "$IMG.zst"
mke2fs -q -t ext4 -L kwick-root -E root_owner=0:0 -d "$R" "$IMG" "${ROOTMB}M"

if [ "$SPARSE" -eq 1 ]; then
    SIMG="$OUT_DIR/kwickos-arm64-mobile.simg"
    rm -f "$SIMG"
    img2simg "$IMG" "$SIMG"
    echo ">> wrote Android sparse image: $SIMG"
fi

zstd -T0 -19 -q "$IMG" -o "$IMG.zst"
if [ "$KEEP_RAW" -eq 0 ]; then
    rm -f "$IMG"
fi
echo ">> wrote mobile rootfs image: $IMG.zst (${ROOTMB} MiB ext4)"

if [ -n "$DEVICE" ]; then
    if [ -z "$KERNEL" ]; then
        for cand in "$R"/boot/Image.gz "$R"/boot/Image "$R"/boot/vmlinuz-*; do
            if [ -f "$cand" ]; then
                KERNEL="$cand"
                break
            fi
        done
    fi
    [ -n "$KERNEL" ] && [ -f "$KERNEL" ] || {
        echo "error: --kernel is required when --device is set (none found in rootfs)" >&2
        exit 1
    }
    if [ -z "$INITRD" ]; then
        for cand in "$R"/boot/initrd.img* "$R"/boot/initramfs*; do
            if [ -f "$cand" ]; then
                INITRD="$cand"
                break
            fi
        done
    fi

    BOOT_OUT="$OUT_DIR/kwickos-${DEVICE}-boot.img"
    python3 - "$DEVICES_JSON" "$BOOTIMG_TOOL" "$DEVICE" "$KERNEL" "$INITRD" "$DTB" "$CMDLINE_EXTRA" "$BOOT_OUT" "$R" <<'PYEOF'
import json
import os
import subprocess
import sys

devices_path, bootimg_tool, device_id, kernel, initrd, dtb, extra_cmd, out_path, rootfs_dir = sys.argv[1:]
with open(devices_path, "r", encoding="utf-8") as f:
    catalog = json.load(f)

profile = None
for item in catalog.get("devices", []):
    if item.get("id") == device_id:
        profile = item
        break

if profile is None:
    print("error: unknown device id: %s" % device_id, file=sys.stderr)
    sys.exit(1)

if profile.get("flash_method") != "fastboot":
    print("note: device %s uses flash_method=%s; skipping Android boot.img creation" % (device_id, profile.get("flash_method")))
    sys.exit(0)

if not dtb and profile.get("dtb"):
    for base in (
        os.path.join(rootfs_dir, "usr", "lib", "linux-image"),
        os.path.join(rootfs_dir, "boot", "dtbs"),
        os.path.join(rootfs_dir, "lib", "firmware", "dtbs"),
    ):
        cand = os.path.join(base, profile["dtb"])
        if os.path.isfile(cand):
            dtb = cand
            break

cmdline = profile.get("cmdline", "").strip()
if extra_cmd.strip():
    cmdline = (cmdline + " " + extra_cmd.strip()).strip()

cmd = [
    sys.executable,
    bootimg_tool,
    "--kernel", kernel,
    "--header-version", str(profile["header_version"]),
    "--pagesize", str(profile["pagesize"]),
    "--base", str(profile["base"]),
    "--kernel-offset", str(profile["kernel_offset"]),
    "--ramdisk-offset", str(profile["ramdisk_offset"]),
    "--second-offset", str(profile["second_offset"]),
    "--tags-offset", str(profile["tags_offset"]),
    "--dtb-offset", str(profile["dtb_offset"]),
    "--cmdline", cmdline,
    "-o", out_path,
]
if initrd:
    cmd.extend(["--initrd", initrd])
if dtb:
    cmd.extend(["--dtb", dtb])
if profile.get("append_dtb") and dtb:
    cmd.append("--append-dtb")

res = subprocess.run(cmd)
sys.exit(res.returncode)
PYEOF
    if [ -f "$BOOT_OUT" ]; then
        echo ">> wrote device boot image: $BOOT_OUT"
    fi
fi
