#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
import struct
import sys

BOOT_MAGIC = b"ANDROID!"
V0_HDR_FMT = "<8s10I16s512s32s1024s"
V1_EXT_FMT = "<IQI"
V2_EXT_FMT = "<IQ"
V3_HDR_FMT = "<8s4I16sI1536s"
V4_EXT_FMT = "<I"

V0_HDR_SIZE = struct.calcsize(V0_HDR_FMT)
V1_HDR_SIZE = V0_HDR_SIZE + struct.calcsize(V1_EXT_FMT)
V2_HDR_SIZE = V1_HDR_SIZE + struct.calcsize(V2_EXT_FMT)
V3_HDR_SIZE = struct.calcsize(V3_HDR_FMT)
V4_HDR_SIZE = V3_HDR_SIZE + struct.calcsize(V4_EXT_FMT)
V3_PAGE_SIZE = 4096


def parse_int(value):
    return int(str(value), 0)


def align_up(size, page_size):
    if size == 0:
        return 0
    return ((size + page_size - 1) // page_size) * page_size


def pad_to_page(data, page_size):
    if not data:
        return b""
    rem = len(data) % page_size
    if rem == 0:
        return data
    return data + (b"\x00" * (page_size - rem))


def encode_os_version(version_str, patch_str):
    ver_bits = 0
    patch_bits = 0
    if version_str:
        if "." in version_str:
            parts = [int(p) for p in version_str.split(".")]
            while len(parts) < 3:
                parts.append(0)
            a, b, c = parts[0], parts[1], parts[2]
            if not (0 <= a < 128 and 0 <= b < 128 and 0 <= c < 128):
                raise ValueError("os_version components must be 0..127")
            ver_bits = (a << 14) | (b << 7) | c
        else:
            raw = parse_int(version_str)
            if not patch_str:
                return raw
            ver_bits = raw
    if patch_str:
        parts = patch_str.split("-")
        if len(parts) < 2:
            raise ValueError("os_patch_level must use YYYY-MM format")
        year = int(parts[0])
        month = int(parts[1])
        if not (2000 <= year <= 2127 and 1 <= month <= 12):
            raise ValueError("os_patch_level out of range")
        patch_bits = ((year - 2000) << 4) | month
    return (ver_bits << 11) | patch_bits


def decode_os_version(raw):
    if raw == 0:
        return {"raw": 0, "version": "0.0.0", "patch_level": "0000-00"}
    ver = (raw >> 11) & 0x1FFFFF
    patch = raw & 0x7FF
    a = (ver >> 14) & 0x7F
    b = (ver >> 7) & 0x7F
    c = ver & 0x7F
    year = ((patch >> 4) & 0x7F) + 2000
    month = patch & 0xF
    return {
        "raw": raw,
        "version": "%d.%d.%d" % (a, b, c),
        "patch_level": "%04d-%02d" % (year, month),
    }


def compute_sha1_id(header_version, kernel, ramdisk, second, recovery_dtbo, dtb):
    h = hashlib.sha1()
    h.update(kernel)
    h.update(struct.pack("<I", len(kernel)))
    h.update(ramdisk)
    h.update(struct.pack("<I", len(ramdisk)))
    h.update(second)
    h.update(struct.pack("<I", len(second)))
    if header_version > 0:
        h.update(recovery_dtbo)
        h.update(struct.pack("<I", len(recovery_dtbo)))
    if header_version > 1:
        h.update(dtb)
        h.update(struct.pack("<I", len(dtb)))
    return h.digest() + (b"\x00" * 12)


def read_optional_file(path):
    if not path:
        return b""
    with open(path, "rb") as f:
        return f.read()


def pack_bootimg(
    kernel_bytes,
    ramdisk_bytes=b"",
    second_bytes=b"",
    recovery_dtbo_bytes=b"",
    dtb_bytes=b"",
    signature_bytes=b"",
    header_version=2,
    pagesize=4096,
    base=0x00000000,
    kernel_offset=0x00008000,
    ramdisk_offset=0x01000000,
    second_offset=0x00F00000,
    tags_offset=0x00000100,
    dtb_offset=0x01F00000,
    os_version_raw=0,
    board="",
    cmdline="",
    append_dtb=False,
):
    if header_version not in (0, 1, 2, 3, 4):
        raise ValueError("unsupported header version: %s" % header_version)
    if not kernel_bytes:
        raise ValueError("kernel payload is empty")

    if append_dtb:
        if not dtb_bytes:
            raise ValueError("--append-dtb requires --dtb")
        kernel_payload = kernel_bytes + dtb_bytes
        dtb_section = b""
    else:
        kernel_payload = kernel_bytes
        dtb_section = dtb_bytes

    if header_version in (3, 4):
        if pagesize != V3_PAGE_SIZE:
            raise ValueError("header v3/v4 requires pagesize 4096")
        cmd_raw = cmdline.encode("utf-8")
        if len(cmd_raw) > 1535:
            raise ValueError("cmdline exceeds 1535 bytes for v3/v4 header")
        header_size = V3_HDR_SIZE if header_version == 3 else V4_HDR_SIZE
        hdr = struct.pack(
            V3_HDR_FMT,
            BOOT_MAGIC,
            len(kernel_payload),
            len(ramdisk_bytes),
            os_version_raw,
            header_size,
            b"\x00" * 16,
            header_version,
            cmd_raw.ljust(1536, b"\x00"),
        )
        if header_version == 4:
            hdr += struct.pack(V4_EXT_FMT, len(signature_bytes))
        parts = [
            pad_to_page(hdr, V3_PAGE_SIZE),
            pad_to_page(kernel_payload, V3_PAGE_SIZE),
            pad_to_page(ramdisk_bytes, V3_PAGE_SIZE),
        ]
        if header_version == 4 and signature_bytes:
            parts.append(pad_to_page(signature_bytes, V3_PAGE_SIZE))
        return b"".join(parts)

    if pagesize < 2048 or (pagesize & (pagesize - 1)) != 0:
        raise ValueError("pagesize must be a power of 2 >= 2048")

    board_raw = board.encode("utf-8")
    if len(board_raw) > 15:
        raise ValueError("board name exceeds 15 bytes")

    cmd_raw = cmdline.encode("utf-8")
    if len(cmd_raw) > 1534:
        raise ValueError("cmdline exceeds 1534 bytes for v0-v2 header")
    cmd_main = cmd_raw[:511].ljust(512, b"\x00")
    cmd_extra = cmd_raw[511:].ljust(1024, b"\x00")

    rec_section = recovery_dtbo_bytes if header_version >= 1 else b""
    dtb_part = dtb_section if header_version >= 2 else b""

    digest = compute_sha1_id(
        header_version,
        kernel_payload,
        ramdisk_bytes,
        second_bytes,
        rec_section,
        dtb_part,
    )

    hdr = struct.pack(
        V0_HDR_FMT,
        BOOT_MAGIC,
        len(kernel_payload),
        (base + kernel_offset) & 0xFFFFFFFF,
        len(ramdisk_bytes),
        (base + ramdisk_offset) & 0xFFFFFFFF,
        len(second_bytes),
        (base + second_offset) & 0xFFFFFFFF,
        (base + tags_offset) & 0xFFFFFFFF,
        pagesize,
        header_version,
        os_version_raw,
        board_raw.ljust(16, b"\x00"),
        cmd_main,
        digest,
        cmd_extra,
    )

    if header_version >= 1:
        rec_offset = 0
        if rec_section:
            rec_offset = (
                pagesize
                + align_up(len(kernel_payload), pagesize)
                + align_up(len(ramdisk_bytes), pagesize)
                + align_up(len(second_bytes), pagesize)
            )
        header_size = V1_HDR_SIZE if header_version == 1 else V2_HDR_SIZE
        hdr += struct.pack(V1_EXT_FMT, len(rec_section), rec_offset, header_size)

    if header_version >= 2:
        dtb_addr = (base + dtb_offset) & 0xFFFFFFFFFFFFFFFF
        hdr += struct.pack(V2_EXT_FMT, len(dtb_part), dtb_addr)

    parts = [
        pad_to_page(hdr, pagesize),
        pad_to_page(kernel_payload, pagesize),
        pad_to_page(ramdisk_bytes, pagesize),
        pad_to_page(second_bytes, pagesize),
    ]
    if header_version >= 1 and rec_section:
        parts.append(pad_to_page(rec_section, pagesize))
    if header_version >= 2 and dtb_part:
        parts.append(pad_to_page(dtb_part, pagesize))
    return b"".join(parts)


def inspect_bootimg(path):
    with open(path, "rb") as f:
        data = f.read()
    total_size = len(data)
    if total_size < 44:
        raise ValueError("file too small to be an Android boot.img (%d bytes)" % total_size)
    magic = data[:8]
    if magic != BOOT_MAGIC:
        raise ValueError("invalid magic %r (expected %r)" % (magic, BOOT_MAGIC))

    header_version = struct.unpack_from("<I", data, 40)[0]

    if header_version in (3, 4):
        min_hdr = V3_HDR_SIZE if header_version == 3 else V4_HDR_SIZE
        if total_size < min_hdr:
            raise ValueError("truncated v%d header" % header_version)
        (
            _,
            kernel_size,
            ramdisk_size,
            os_version_raw,
            header_size,
            _,
            hv,
            cmdline_raw,
        ) = struct.unpack_from(V3_HDR_FMT, data, 0)
        sig_size = 0
        if header_version == 4:
            (sig_size,) = struct.unpack_from(V4_EXT_FMT, data, V3_HDR_SIZE)
        expected_size = (
            V3_PAGE_SIZE
            + align_up(kernel_size, V3_PAGE_SIZE)
            + align_up(ramdisk_size, V3_PAGE_SIZE)
            + (align_up(sig_size, V3_PAGE_SIZE) if header_version == 4 else 0)
        )
        return {
            "path": path,
            "magic": magic.decode("ascii"),
            "header_version": hv,
            "header_size": header_size,
            "pagesize": V3_PAGE_SIZE,
            "kernel_size": kernel_size,
            "ramdisk_size": ramdisk_size,
            "second_size": 0,
            "recovery_dtbo_size": 0,
            "dtb_size": 0,
            "signature_size": sig_size,
            "os_version": decode_os_version(os_version_raw),
            "cmdline": cmdline_raw.split(b"\x00", 1)[0].decode("utf-8", errors="replace"),
            "sha1_id": None,
            "sha1_valid": None,
            "total_size": total_size,
            "expected_size": expected_size,
            "page_aligned": (total_size % V3_PAGE_SIZE == 0) and (total_size >= expected_size),
        }

    if header_version not in (0, 1, 2):
        raise ValueError("unsupported header_version %d" % header_version)

    min_hdr = V0_HDR_SIZE if header_version == 0 else (V1_HDR_SIZE if header_version == 1 else V2_HDR_SIZE)
    if total_size < min_hdr:
        raise ValueError("truncated v%d header" % header_version)

    (
        _,
        kernel_size,
        kernel_addr,
        ramdisk_size,
        ramdisk_addr,
        second_size,
        second_addr,
        tags_addr,
        pagesize,
        hv,
        os_version_raw,
        board_raw,
        cmd_main_raw,
        id_raw,
        cmd_extra_raw,
    ) = struct.unpack_from(V0_HDR_FMT, data, 0)

    if pagesize < 2048 or (pagesize & (pagesize - 1)) != 0:
        raise ValueError("invalid pagesize in header: %d" % pagesize)

    rec_size = 0
    rec_offset = 0
    header_size = V0_HDR_SIZE
    dtb_size = 0
    dtb_addr = 0

    if header_version >= 1:
        rec_size, rec_offset, header_size = struct.unpack_from(V1_EXT_FMT, data, V0_HDR_SIZE)
    if header_version >= 2:
        dtb_size, dtb_addr = struct.unpack_from(V2_EXT_FMT, data, V1_HDR_SIZE)

    offset = pagesize
    kernel = data[offset : offset + kernel_size]
    offset += align_up(kernel_size, pagesize)
    ramdisk = data[offset : offset + ramdisk_size]
    offset += align_up(ramdisk_size, pagesize)
    second = data[offset : offset + second_size]
    offset += align_up(second_size, pagesize)
    rec_dtbo = b""
    if header_version >= 1:
        rec_dtbo = data[offset : offset + rec_size]
        offset += align_up(rec_size, pagesize)
    dtb = b""
    if header_version >= 2:
        dtb = data[offset : offset + dtb_size]
        offset += align_up(dtb_size, pagesize)

    expected_size = offset
    truncated = total_size < expected_size
    computed_id = compute_sha1_id(header_version, kernel, ramdisk, second, rec_dtbo, dtb)
    sha1_valid = (not truncated) and (computed_id[:20] == id_raw[:20])

    cmdline = (
        cmd_main_raw.split(b"\x00", 1)[0].decode("utf-8", errors="replace")
        + cmd_extra_raw.split(b"\x00", 1)[0].decode("utf-8", errors="replace")
    )

    return {
        "path": path,
        "magic": magic.decode("ascii"),
        "header_version": hv,
        "header_size": header_size,
        "pagesize": pagesize,
        "kernel_size": kernel_size,
        "kernel_addr": "0x%08x" % kernel_addr,
        "ramdisk_size": ramdisk_size,
        "ramdisk_addr": "0x%08x" % ramdisk_addr,
        "second_size": second_size,
        "second_addr": "0x%08x" % second_addr,
        "tags_addr": "0x%08x" % tags_addr,
        "recovery_dtbo_size": rec_size,
        "recovery_dtbo_offset": rec_offset,
        "dtb_size": dtb_size,
        "dtb_addr": "0x%08x" % dtb_addr,
        "signature_size": 0,
        "os_version": decode_os_version(os_version_raw),
        "board": board_raw.split(b"\x00", 1)[0].decode("utf-8", errors="replace"),
        "cmdline": cmdline,
        "sha1_id": id_raw[:20].hex(),
        "sha1_computed": computed_id[:20].hex(),
        "sha1_valid": sha1_valid,
        "total_size": total_size,
        "expected_size": expected_size,
        "page_aligned": (total_size % pagesize == 0) and (not truncated),
    }


def format_inspect(info):
    lines = [
        "File: %s" % info["path"],
        "Magic: %s" % info["magic"],
        "Header version: %d (header size: %d bytes)" % (info["header_version"], info["header_size"]),
        "Page size: %d bytes" % info["pagesize"],
        "Kernel size: %d bytes" % info["kernel_size"],
        "Ramdisk size: %d bytes" % info["ramdisk_size"],
    ]
    if info["header_version"] <= 2:
        lines.append("Kernel addr: %s" % info["kernel_addr"])
        lines.append("Ramdisk addr: %s" % info["ramdisk_addr"])
        lines.append("Second size: %d bytes (addr: %s)" % (info["second_size"], info["second_addr"]))
        lines.append("Tags addr: %s" % info["tags_addr"])
        if info["header_version"] >= 1:
            lines.append("Recovery DTBO size: %d bytes (offset: %d)" % (info["recovery_dtbo_size"], info["recovery_dtbo_offset"]))
        if info["header_version"] >= 2:
            lines.append("DTB size: %d bytes (addr: %s)" % (info["dtb_size"], info["dtb_addr"]))
        if info.get("board"):
            lines.append("Board: %s" % info["board"])
        status = "valid" if info["sha1_valid"] else "MISMATCH (computed %s)" % info["sha1_computed"]
        lines.append("SHA-1 ID: %s (%s)" % (info["sha1_id"], status))
    else:
        if info["header_version"] == 4:
            lines.append("Signature size: %d bytes" % info["signature_size"])
        lines.append("SHA-1 ID: n/a (header v%d)" % info["header_version"])
    osv = info["os_version"]
    lines.append("OS version: %s (patch level %s)" % (osv["version"], osv["patch_level"]))
    lines.append("Cmdline: %s" % info["cmdline"])
    lines.append("Total size: %d bytes (page aligned: %s)" % (info["total_size"], "yes" if info["page_aligned"] else "no"))
    return "\n".join(lines)


def build_arg_parser():
    p = argparse.ArgumentParser(prog="build-bootimg.py", description="Pack and inspect Android boot.img files (v0-v4).")
    p.add_argument("--inspect", metavar="BOOT_IMG", help="Inspect an existing Android boot.img file")
    p.add_argument("--kernel", help="Path to kernel image (Image or Image.gz)")
    p.add_argument("--ramdisk", "--initrd", dest="ramdisk", help="Path to ramdisk / initramfs archive")
    p.add_argument("--second", help="Path to second-stage bootloader image")
    p.add_argument("--recovery-dtbo", help="Path to recovery DTBO image (v1/v2)")
    p.add_argument("--dtb", help="Path to device tree blob (.dtb)")
    p.add_argument("--append-dtb", action="store_true", help="Concatenate DTB directly onto kernel payload (Image.gz-dtb)")
    p.add_argument("--signature", help="Path to boot signature blob (v4)")
    p.add_argument("--header-version", type=int, default=2, choices=[0, 1, 2, 3, 4], help="Boot image header version (default: 2)")
    p.add_argument("--pagesize", type=parse_int, default=4096, help="Page size in bytes (2048 or 4096)")
    p.add_argument("--base", type=parse_int, default=0x00000000, help="Base load address")
    p.add_argument("--kernel-offset", type=parse_int, default=0x00008000, help="Kernel offset from base")
    p.add_argument("--ramdisk-offset", type=parse_int, default=0x01000000, help="Ramdisk offset from base")
    p.add_argument("--second-offset", type=parse_int, default=0x00F00000, help="Second-stage offset from base")
    p.add_argument("--tags-offset", type=parse_int, default=0x00000100, help="Tags/ATAGS offset from base")
    p.add_argument("--dtb-offset", type=parse_int, default=0x01F00000, help="DTB offset from base (v2)")
    p.add_argument("--os-version", default="", help="OS version string (e.g. 14.0.0)")
    p.add_argument("--os-patch-level", default="", help="Security patch level (YYYY-MM)")
    p.add_argument("--board", default="", help="Optional board name (max 15 chars)")
    p.add_argument("--cmdline", default="", help="Kernel command line")
    p.add_argument("-o", "--output", help="Output boot.img path")
    p.add_argument("--json", action="store_true", help="Emit JSON output")
    return p


def main(argv=None):
    parser = build_arg_parser()
    args = parser.parse_args(argv)

    if args.inspect:
        try:
            info = inspect_bootimg(args.inspect)
        except (OSError, ValueError) as e:
            print("error: %s" % e, file=sys.stderr)
            return 1
        if args.json:
            print(json.dumps(info, indent=2))
        else:
            print(format_inspect(info))
        if info["header_version"] <= 2 and not info["sha1_valid"]:
            return 1
        if not info["page_aligned"]:
            return 1
        return 0

    if not args.kernel:
        print("error: --kernel is required when packing a boot.img", file=sys.stderr)
        return 2
    if not args.output:
        print("error: -o/--output is required when packing a boot.img", file=sys.stderr)
        return 2

    try:
        kernel_bytes = read_optional_file(args.kernel)
        ramdisk_bytes = read_optional_file(args.ramdisk)
        second_bytes = read_optional_file(args.second)
        rec_bytes = read_optional_file(args.recovery_dtbo)
        dtb_bytes = read_optional_file(args.dtb)
        sig_bytes = read_optional_file(args.signature)
        os_ver_raw = encode_os_version(args.os_version, args.os_patch_level)
        blob = pack_bootimg(
            kernel_bytes=kernel_bytes,
            ramdisk_bytes=ramdisk_bytes,
            second_bytes=second_bytes,
            recovery_dtbo_bytes=rec_bytes,
            dtb_bytes=dtb_bytes,
            signature_bytes=sig_bytes,
            header_version=args.header_version,
            pagesize=args.pagesize,
            base=args.base,
            kernel_offset=args.kernel_offset,
            ramdisk_offset=args.ramdisk_offset,
            second_offset=args.second_offset,
            tags_offset=args.tags_offset,
            dtb_offset=args.dtb_offset,
            os_version_raw=os_ver_raw,
            board=args.board,
            cmdline=args.cmdline,
            append_dtb=args.append_dtb,
        )
        parent = os.path.dirname(os.path.abspath(args.output))
        if parent:
            os.makedirs(parent, exist_ok=True)
        with open(args.output, "wb") as f:
            f.write(blob)
    except (OSError, ValueError) as e:
        print("error: %s" % e, file=sys.stderr)
        return 1

    info = inspect_bootimg(args.output)
    if args.json:
        print(json.dumps(info, indent=2))
    else:
        print(
            "wrote %s (v%d, %d bytes, page=%d, kernel=%d, ramdisk=%d, dtb=%d)"
            % (
                args.output,
                info["header_version"],
                info["total_size"],
                info["pagesize"],
                info["kernel_size"],
                info["ramdisk_size"],
                info["dtb_size"],
            )
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
