#!/bin/sh
SRC=${1:?usage: install-alongside.sh REPO_DIR [SHOTS_DIR]  (run as root in a privileged throwaway container with ntfs-3g, dosfstools, fdisk, grub-efi-amd64-bin, grub-efi-ia32-bin, busybox, jq; qemu-system-x86 and ovmf for SHOTS_DIR)}
SHOTS=${2:-}
[ "$(id -u)" = 0 ] || { echo "run as root in a privileged throwaway container"; exit 2; }
for t in sfdisk losetup mkntfs ntfsresize ntfs-3g mkfs.fat mkfs.ext4 grub-install grub-mkstandalone busybox jq sha256sum truncate; do
	command -v $t >/dev/null || { echo "need $t"; exit 2; }
done
KI=$SRC/rootfs/usr/sbin/kwick-install
W=$(mktemp -d /tmp/kwick-alongside.XXXXXX)
REL=6.12.0-kwicktest
KD=/usr/lib/kwick/kernels/$REL
LOOP=""
WATCH=""
fail=0
ok() { printf 'ok    %s\n' "$1"; }
bad() { printf 'FAIL  %s\n' "$1"; fail=1; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }

cleanup() {
	[ -n "$WATCH" ] && kill "$WATCH" 2>/dev/null
	for m in "$W"/m/*; do umount "$m" 2>/dev/null; done
	[ -n "$LOOP" ] && losetup -d "$LOOP" 2>/dev/null
	rm -rf "$W" "$KD"
}
trap cleanup EXIT

nodes() {
	n=${LOOP#/dev/}
	for p in /sys/class/block/${n}p*; do
		[ -e "$p/dev" ] || continue
		d=/dev/${p##*/}
		want=$(cat "$p/dev")
		[ -b "$d" ] && [ "$(stat -c '%t:%T' "$d")" = "$(printf '%x:%x' "${want%%:*}" "${want#*:}")" ] && continue
		mknod "$d.new" b $(echo "$want" | tr ':' ' ') && mv -f "$d.new" "$d"
	done
}

attach() {
	LOOP=$(losetup -f --show -P "$1") || return 1
	nodes
	( while :; do nodes 2>/dev/null; sleep 0.3; done ) &
	WATCH=$!
}

detach() {
	[ -n "$WATCH" ] && kill "$WATCH" 2>/dev/null
	WATCH=""
	sync
	losetup -d "$LOOP"
	LOOP=""
}

mnt() {
	mkdir -p "$W/m/$2"
	case $3 in
	ntfs) ntfs-3g -o ro "$1" "$W/m/$2" ;;
	*) mount -o ro "$1" "$W/m/$2" ;;
	esac
}

umnt() { umount "$W/m/$1"; }

tiny_rootfs() {
	r=$W/rootfs
	mkdir -p "$r/bin" "$r/sbin" "$r/usr/bin" "$r/usr/sbin" "$r/etc/skel" "$r/root" "$r/home" "$r/var/log" "$r/usr/lib/kwick"
	cp /bin/busybox "$r/bin/busybox"
	for f in $(ldd /bin/busybox | awk '{ for (i = 1; i <= NF; i++) if ($i ~ /^\//) print $i }'); do
		mkdir -p "$r$(dirname "$f")"
		cp -L "$f" "$r$f"
	done
	for a in sh sed cat ls mkdir rm grep awk; do ln -sf busybox "$r/bin/$a"; done
	ln -sf ../bin/busybox "$r/sbin/init"
	printf '#!/bin/sh\nwhile IFS=: read -r u p; do sed -i "s|^$u:[^:]*:|$u:\\$6\\$kwicktest\\$stub:|" /etc/shadow; done\n' >"$r/usr/sbin/chpasswd"
	chmod 755 "$r/usr/sbin/chpasswd"
	printf 'root:x:0:0:root:/root:/bin/sh\n' >"$r/etc/passwd"
	printf 'root:x:0:\nsudo:x:27:\nusers:x:100:\nshadow:x:42:\n' >"$r/etc/group"
	printf 'root:*:19000:0:99999:7:::\n' >"$r/etc/shadow"
	printf 'PRETTY_NAME="KwickOS test payload"\n' >"$r/etc/os-release"
	echo headless >"$r/etc/kwick-edition"
}

fake_windows_loader() {
	printf 'set timeout=-1\nmenuentry "Windows Boot Manager (test stand-in)" {\n\techo "Windows would start here"\n}\n' >"$W/win.cfg"
	grub-mkstandalone -O x86_64-efi --install-modules="normal echo configfile" --locales= --fonts= --themes= -o "$W/bootmgfw.efi" "boot/grub/grub.cfg=$W/win.cfg" >/dev/null 2>&1
}

make_windows_disk() {
	img=$1 size=$2 ntfs=$3 esp=$4 fallback=$5
	rm -f "$img"
	truncate -s "$size" "$img"
	{
		printf 'label: gpt\nfirst-lba: 2048\n'
		printf 'start=1MiB, size=%sMiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, name="EFI system partition"\n' "$esp"
		printf 'size=16MiB, type=E3C9E316-0B5C-4DB8-817D-F92DF00215AE, name="Microsoft reserved partition"\n'
		printf 'size=%s, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, name="Basic data partition"\n' "$ntfs"
		printf 'size=600MiB, type=DE94BBA4-06D1-4D40-A16A-BFD50179D6AC, name="Recovery"\n'
	} | sfdisk -q "$img"
	attach "$img"
	mkfs.fat -F 32 "${LOOP}p1" >/dev/null
	mkntfs -Q -L Windows "${LOOP}p3" >/dev/null 2>&1
	mkntfs -Q -L Recovery "${LOOP}p4" >/dev/null 2>&1
	mkdir -p "$W/m/esp"
	mount "${LOOP}p1" "$W/m/esp"
	mkdir -p "$W/m/esp/EFI/Microsoft/Boot" "$W/m/esp/EFI/Microsoft/Recovery"
	cp "$W/bootmgfw.efi" "$W/m/esp/EFI/Microsoft/Boot/bootmgfw.efi"
	head -c 32768 /dev/urandom >"$W/m/esp/EFI/Microsoft/Boot/BCD"
	head -c 4096 /dev/urandom >"$W/m/esp/EFI/Microsoft/Recovery/BCD"
	if [ "$fallback" = 1 ]; then
		mkdir -p "$W/m/esp/EFI/Boot"
		cp "$W/bootmgfw.efi" "$W/m/esp/EFI/Boot/bootx64.efi"
	fi
	[ "$esp" -lt 100 ] || [ -z "${6:-}" ] || head -c "$6" /dev/urandom >"$W/m/esp/EFI/Microsoft/Boot/filler.bin"
	umount "$W/m/esp"
	mkdir -p "$W/m/win"
	ntfs-3g "${LOOP}p3" "$W/m/win"
	mkdir -p "$W/m/win/Windows/System32" "$W/m/win/Windows/servicing/Version/10.0.22631.2861" "$W/m/win/Users/Test/Documents" "$W/m/win/Program Files/App"
	head -c 20000000 /dev/urandom >"$W/m/win/Windows/System32/ntoskrnl.exe"
	i=0
	while [ $i -lt 12 ]; do
		head -c $((4000000 + i * 1000000)) /dev/urandom >"$W/m/win/Users/Test/Documents/file$i.bin"
		i=$((i + 1))
	done
	echo "hello from windows" >"$W/m/win/Users/Test/Documents/notes.txt"
	head -c 7000000 /dev/urandom >"$W/m/win/Program Files/App/app.dll"
	(cd "$W/m/win" && find . -type f ! -name hiberfil.sys -exec sha256sum {} + | sort -k2) >"$W/win.sums"
	umount "$W/m/win"
	mount -o ro "${LOOP}p1" "$W/m/esp"
	(cd "$W/m/esp" && find EFI -type f -exec sha256sum {} + | sort -k2) >"$W/esp.sums"
	umount "$W/m/esp"
}

table_line() { sfdisk -d "$LOOP" | grep "^${LOOP}p$1 "; }
tfield() { table_line "$1" | sed -n "s/.*$2= *\([^,]*\).*/\1/p"; }

disks_json() { KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=${1:-uefi} sh "$KI" disks --json | jq -c ".[] | select(.path == \"$LOOP\")"; }

install_run() {
	printf 'secret-pass\n' >"$W/pw"
	KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=${FWV:-uefi} KWICK_INSTALL_SOURCE=$W/rootfs \
		sh "$KI" run --disk "$LOOP" --mode "${IMODE:-alongside}" --fs ext4 --edition headless --user tester --fullname "Test User" \
		--password-file "$W/pw" --hostname kwicktest --swap none "$@" --yes >"$W/run.out" 2>&1
	echo $? >"$W/run.rc"
}

mkdir -p "$KD"
head -c 16000000 /dev/urandom >"$KD/vmlinuz"
tiny_rootfs
fake_windows_loader
[ -s "$W/bootmgfw.efi" ] || { echo "grub-mkstandalone failed"; exit 1; }

echo "== Windows 11 on a 24 GiB GPT disk, shrink"
make_windows_disk "$W/a.img" 24G 22GiB 100 1
j=$(disks_json)
check "the disk lists Windows 11" '[ "$(echo "$j" | jq -r ".systems[0].name")" = "Windows 11" ]'
check "the Windows partition is ${LOOP}p3" '[ "$(echo "$j" | jq -r ".systems[0].partition")" = "${LOOP}p3" ]'
check "partitions carry file systems and usage" '[ "$(echo "$j" | jq -r "[.partitions[] | select(.fs == \"ntfs\")] | length")" = 2 ] && [ "$(echo "$j" | jq -r ".partitions[2].used_bytes")" -gt 100000000 ]'
check "the ESP is marked and holds the Windows loader" '[ "$(echo "$j" | jq -r ".partitions[0].esp")" = true ] && echo "$j" | jq -e ".partitions[0].flags | index(\"winefi\")" >/dev/null'
check "alongside is possible by shrinking p3" '[ "$(echo "$j" | jq -r ".alongside.possible")" = true ] && [ "$(echo "$j" | jq -r ".alongside.method")" = shrink ] && [ "$(echo "$j" | jq -r ".alongside.partition")" = "${LOOP}p3" ]'
check "Windows keeps used space plus 10 GiB" '[ "$(echo "$j" | jq -r ".alongside.keep_min_bytes")" -ge $((10 * 1073741824)) ]'
mx=$(echo "$j" | jq -r ".alongside.max_bytes")
check "the slider range fits the partition (max $((mx / 1048576)) MiB)" '[ "$mx" -gt $((4 * 1073741824)) ] && [ "$mx" -lt $((12 * 1073741824)) ]'
jb=$(disks_json bios)
check "a legacy BIOS start refuses with a UEFI explanation" '[ "$(echo "$jb" | jq -r ".alongside.possible")" = false ] && echo "$jb" | jq -r ".alongside.reason" | grep -q "UEFI mode"'

mkdir -p "$W/m/win"
ntfs-3g "${LOOP}p3" "$W/m/win"
{ printf 'HIBR'; head -c 65536 /dev/zero; } >"$W/m/win/hiberfil.sys"
umount "$W/m/win"
jh=$(disks_json)
check "a hibernated Windows (Fast Startup) blocks resizing" '[ "$(echo "$jh" | jq -r ".alongside.possible")" = false ] && echo "$jh" | jq -r ".alongside.reason" | grep -q "Fast Startup"'
printf 'x\n' >"$W/pw"
KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=uefi sh "$KI" plan --disk "$LOOP" --mode alongside --edition headless --fs ext4 >"$W/plan.out" 2>&1
check "plan refuses while hibernated" 'grep -q "\"ok\":false" "$W/plan.out" && grep -q "Fast Startup" "$W/plan.out"'
ntfs-3g -o remove_hiberfile "${LOOP}p3" "$W/m/win"
head -c 65540 /dev/zero >"$W/m/win/hiberfil.sys"
umount "$W/m/win"
jh=$(disks_json)
check "a fully shut down Windows is accepted again" '[ "$(echo "$jh" | jq -r ".alongside.possible")" = true ]'

KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=uefi sh "$KI" plan --disk "$LOOP" --mode alongside --edition headless --fs ext4 --kwick-size 6G >"$W/plan.out" 2>&1
check "plan accepts 6 GiB for KwickOS" 'jq -e ".ok == true and .bootloader == \"grub\" and (.erases | length) == 0" "$W/plan.out" >/dev/null'
check "plan shrinks p3 and reuses the ESP" 'jq -e "[.partitions[] | select(.role == \"shrink\" and .device == \"${LOOP}p3\")] | length == 1" "$W/plan.out" >/dev/null && jq -e "[.partitions[] | select(.role == \"esp\" and .format == false)] | length == 1" "$W/plan.out" >/dev/null'
KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=uefi sh "$KI" plan --disk "$LOOP" --mode alongside --edition headless --fs ext4 --kwick-size 30G >"$W/plan2.out" 2>&1
check "plan refuses more than Windows can give" 'grep -q "at most" "$W/plan2.out"'
KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=uefi sh "$KI" plan --disk "$LOOP" --mode alongside --bootloader efistub --edition headless --fs ext4 >"$W/plan3.out" 2>&1
check "plan insists on GRUB next to Windows" 'grep -q "needs GRUB" "$W/plan3.out"'

p1=$(table_line 1); p2=$(table_line 2); p4=$(table_line 4)
s3=$(tfield 3 start); z3=$(tfield 3 size)
install_run --kwick-size 6G
sed 's/^/      /' "$W/run.out" | grep -E '^      (STEP|ERROR|DONE|LOG (KwickOS partitions|boot menu|kept|GRUB|.*can shrink|.*is now))'
check "the alongside install finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out" && ! grep -q "^ERROR" "$W/run.out"'
nz3=$(tfield 3 size)
check "p3 keeps its start and shrank by about 6 GiB ($((z3 / 2048)) -> $((nz3 / 2048)) MiB)" '[ "$(tfield 3 start)" = "$s3" ] && [ $(((z3 - nz3) / 2048)) -ge 6143 ] && [ $(((z3 - nz3) / 2048)) -le 6145 ]'
check "ESP, MSR and Recovery entries are unchanged" '[ "$(table_line 1)" = "$p1" ] && [ "$(table_line 2)" = "$p2" ] && [ "$(table_line 4)" = "$p4" ]'
rl=$(sfdisk -d "$LOOP" | grep 'name="kwick-root"')
rs=$(echo "$rl" | sed -n 's/.*start= *\([0-9]*\).*/\1/p')
check "kwick-root sits in the freed space right after p3" '[ -n "$rl" ] && [ "$rs" = $((s3 + nz3)) ] && echo "$rl" | grep -q 4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709'
check "no partitions overlap" 'sfdisk --verify "$LOOP" >/dev/null 2>&1'
vs=$(ntfsresize --info --force --no-progress-bar "${LOOP}p3" 2>/dev/null | sed -n "s/^Current volume size: *\([0-9]*\).*/\1/p")
check "the NTFS volume fits its partition" '[ -n "$vs" ] && [ "$vs" -le $((nz3 * 512)) ]'
check "ntfsfix --no-action finds nothing to repair" 'ntfsfix --no-action "${LOOP}p3" >"$W/ntfsfix.out" 2>&1 || grep -q "NTFS partition .* was processed successfully" "$W/ntfsfix.out"'
mnt "${LOOP}p3" win ntfs
(cd "$W/m/win" && find . -type f ! -name hiberfil.sys -exec sha256sum {} + | sort -k2) >"$W/win.after"
umnt win
check "every Windows file is intact ($(wc -l <"$W/win.sums") files)" 'cmp -s "$W/win.sums" "$W/win.after"'
mnt "${LOOP}p1" esp vfat
(cd "$W/m/esp" && find EFI -type f -exec sha256sum {} + | sort -k2) >"$W/esp.after"
check "Windows boot files and the fallback loader are untouched" '( while read -r s f; do grep -qxF "$s  $f" "$W/esp.after" || exit 1; done <"$W/esp.sums" )'
check "GRUB is installed as EFI/kwick/grubx64.efi" '[ -s "$W/m/esp/EFI/kwick/grubx64.efi" ]'
g=$W/m/esp/EFI/kwick/grub
check "grub.cfg has the KwickOS entry with the kernel on the ESP" 'grep -q "^menuentry \"KwickOS\"" "$g/grub.cfg" && grep -q "linux /EFI/kwick/vmlinuz" "$g/grub.cfg" && [ -s "$W/m/esp/EFI/kwick/vmlinuz" ]'
check "grub.cfg sources the other-systems menu" 'grep -q "kwick-other.cfg" "$g/grub.cfg"'
eu=$(blkid -s UUID -o value "${LOOP}p1")
check "the Windows 11 entry chainloads bootmgfw.efi from the ESP" 'grep -q "^menuentry \"Windows 11\"" "$g/kwick-other.cfg" && grep -q "chainloader /EFI/Microsoft/Boot/bootmgfw.efi" "$g/kwick-other.cfg" && grep -q "search --no-floppy --fs-uuid --set=root $eu" "$g/kwick-other.cfg"'
check "the menu shows for 5 seconds with KwickOS first" 'grep -q "set timeout=5" "$g/kwick-other.cfg" && grep -q "timeout_style=menu" "$g/kwick-other.cfg" && grep -q "^set default=0" "$g/grub.cfg"'
umnt esp
mnt "$(sfdisk -d "$LOOP" | grep 'name="kwick-root"' | cut -d' ' -f1)" root ext4
check "install.conf records the dual boot" 'grep -qx MODE=alongside "$W/m/root/etc/kwick/install.conf" && grep -qx BOOTLOADER=grub "$W/m/root/etc/kwick/install.conf"'
check "fstab mounts the shared ESP at /boot/efi" 'grep -q "^UUID=$eu /boot/efi vfat" "$W/m/root/etc/fstab"'
check "the old partition table is kept in the new system" '[ -s "$W/m/root/var/log/kwick-install-table-before.sfdisk" ]'
umnt root
detach

echo "== Windows with unallocated space and a nearly full ESP"
make_windows_disk "$W/b.img" 40G 16GiB 100 0 45000000
z3=$(tfield 3 size)
j=$(disks_json)
check "free space is used without shrinking" '[ "$(echo "$j" | jq -r ".alongside.method")" = free ] && [ "$(echo "$j" | jq -r ".alongside.boot_partition")" = true ]'
install_run
sed 's/^/      /' "$W/run.out" | grep -E '^      (STEP|ERROR|DONE|LOG (KwickOS partitions|boot menu|kept|GRUB))'
check "the free-space install finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out"'
check "p3 is untouched" '[ "$(tfield 3 size)" = "$z3" ]'
check "a 1 GiB /boot partition and the root partition were added" 'sfdisk -d "$LOOP" | grep -q "size= *2097152, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, .*name=\"kwick-boot\"" && sfdisk -d "$LOOP" | grep -q "name=\"kwick-root\""'
mnt "${LOOP}p1" esp vfat
check "GRUB became the fallback loader because none existed" 'cmp -s "$W/m/esp/EFI/kwick/grubx64.efi" "$W/m/esp/EFI/BOOT/BOOTX64.EFI"'
check "no kernel was put on the small ESP" '[ ! -e "$W/m/esp/EFI/kwick/vmlinuz" ]'
umnt esp
mnt "$(sfdisk -d "$LOOP" | grep 'name="kwick-boot"' | cut -d' ' -f1)" boot ext4
check "the kernel and grub.cfg live on /boot" '[ -s "$W/m/boot/vmlinuz" ] && grep -q "linux /vmlinuz" "$W/m/boot/grub/grub.cfg" && grep -q "^menuentry \"Windows 11\"" "$W/m/boot/grub/kwick-other.cfg"'
umnt boot
mnt "$(sfdisk -d "$LOOP" | grep 'name="kwick-root"' | cut -d' ' -f1)" root ext4
check "install.conf says the kernel is on /boot" 'grep -qx KERNEL_ON=boot "$W/m/root/etc/kwick/install.conf"'
umnt root
detach

echo "== Debian on ext4 next to an EFI GRUB, shrink ext4"
rm -f "$W/d.img"
truncate -s 24G "$W/d.img"
printf 'label: gpt\nfirst-lba: 2048\nstart=1MiB, size=300MiB, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\nsize=20GiB, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4\n' | sfdisk -q "$W/d.img"
attach "$W/d.img"
mkfs.fat -F 32 "${LOOP}p1" >/dev/null
mkfs.ext4 -q -F "${LOOP}p2"
mkdir -p "$W/m/x"
mount "${LOOP}p1" "$W/m/x"
mkdir -p "$W/m/x/EFI/debian"
cp "$W/bootmgfw.efi" "$W/m/x/EFI/debian/grubx64.efi"
umount "$W/m/x"
mount "${LOOP}p2" "$W/m/x"
mkdir -p "$W/m/x/etc" "$W/m/x/home/me"
printf 'PRETTY_NAME="Debian GNU/Linux 13 (trixie)"\nNAME="Debian GNU/Linux"\n' >"$W/m/x/etc/os-release"
head -c 30000000 /dev/urandom >"$W/m/x/home/me/data.bin"
sum0=$(sha256sum "$W/m/x/home/me/data.bin" | cut -d' ' -f1)
umount "$W/m/x"
z2=$(tfield 2 size)
j=$(disks_json)
check "Debian is found through os-release" '[ "$(echo "$j" | jq -r ".systems[0].name")" = "Debian GNU/Linux 13 (trixie)" ] && [ "$(echo "$j" | jq -r ".alongside.method")" = shrink ]'
install_run --kwick-size 5G
sed 's/^/      /' "$W/run.out" | grep -E '^      (ERROR|DONE|LOG (KwickOS partitions|boot menu|.*is now))'
check "the ext4 alongside install finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out"'
check "the Debian partition shrank by 5 GiB" '[ $(((z2 - $(tfield 2 size)) / 2048)) -eq 5120 ]'
check "Debian's file system is clean after the resize" 'e2fsck -f -n "${LOOP}p2" >/dev/null 2>&1'
mnt "${LOOP}p2" deb ext4
check "Debian's files are intact" '[ "$(sha256sum "$W/m/deb/home/me/data.bin" | cut -d" " -f1)" = "$sum0" ]'
umnt deb
mnt "${LOOP}p1" esp vfat
check "the Debian loader gets exactly one menu entry" '[ "$(grep -c "^menuentry " "$W/m/esp/EFI/kwick/grub/kwick-other.cfg")" = 2 ] && grep -q "^menuentry \"Debian\"" "$W/m/esp/EFI/kwick/grub/kwick-other.cfg" && grep -q "chainloader /EFI/debian/grubx64.efi" "$W/m/esp/EFI/kwick/grub/kwick-other.cfg"'
umnt esp
detach

echo "== Windows 10 on an MBR disk started in legacy BIOS mode"
rm -f "$W/e.img"
truncate -s 24G "$W/e.img"
printf 'label: dos\nunit: sectors\nstart=2048, size=1024000, type=7, bootable\nstart=1026048, size=33554432, type=7\n' | sfdisk -q "$W/e.img"
attach "$W/e.img"
mkntfs -Q -L "System Reserved" "${LOOP}p1" >/dev/null 2>&1
mkntfs -Q "${LOOP}p2" >/dev/null 2>&1
mkdir -p "$W/m/sr"
ntfs-3g "${LOOP}p1" "$W/m/sr"
mkdir -p "$W/m/sr/Boot"
head -c 400000 /dev/urandom >"$W/m/sr/bootmgr"
umount "$W/m/sr"
ntfs-3g "${LOOP}p2" "$W/m/sr"
mkdir -p "$W/m/sr/Windows/System32" "$W/m/sr/Windows/servicing/Version/10.0.19045.3803"
head -c 5000000 /dev/urandom >"$W/m/sr/Windows/System32/ntoskrnl.exe"
umount "$W/m/sr"
mbr0=$(head -c 446 "$LOOP" | sha256sum)
j=$(disks_json bios)
check "Windows 10 is found and alongside is possible in BIOS mode" '[ "$(echo "$j" | jq -r ".systems[0].name")" = "Windows 10" ] && [ "$(echo "$j" | jq -r ".alongside.possible")" = true ]'
ju=$(disks_json uefi)
check "a UEFI start refuses with a legacy BIOS explanation" '[ "$(echo "$ju" | jq -r ".alongside.possible")" = false ] && echo "$ju" | jq -r ".alongside.reason" | grep -q "legacy BIOS mode"'
printf 'secret-pass\n' >"$W/pw"
KWICK_INSTALL_TEST_DISKS=${LOOP#/dev/} KWICK_INSTALL_FIRMWARE=bios KWICK_INSTALL_SOURCE=$W/rootfs \
	sh "$KI" run --disk "$LOOP" --mode alongside --fs ext4 --edition headless --user tester --password-file "$W/pw" --hostname kwicktest --swap none --yes >"$W/run.out" 2>&1
echo $? >"$W/run.rc"
sed 's/^/      /' "$W/run.out" | grep -E '^      (ERROR|DONE|LOG (KwickOS partitions|boot menu))'
check "the BIOS alongside install finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out"'
check "a primary Linux partition was added to the MBR table" 'sfdisk -d "$LOOP" | grep -q "^${LOOP}p3 : .*type=83"'
check "GRUB now owns the MBR boot code" '[ "$(head -c 446 "$LOOP" | sha256sum)" != "$mbr0" ] && head -c 512 "$LOOP" | grep -aq GRUB'
su=$(blkid -s UUID -o value "${LOOP}p1")
mnt "${LOOP}p3" root ext4
check "the Windows entry chainloads System Reserved" 'grep -q "^menuentry \"Windows 10\"" "$W/m/root/boot/grub/kwick-other.cfg" && grep -q "search --no-floppy --fs-uuid --set=root $su" "$W/m/root/boot/grub/kwick-other.cfg" && grep -q "chainloader +1" "$W/m/root/boot/grub/kwick-other.cfg"'
check "no firmware settings entry on BIOS" '! grep -q fwsetup "$W/m/root/boot/grub/kwick-other.cfg"'
umnt root
detach

if [ -d /usr/lib/grub/i386-efi ]; then
	echo "== 32-bit UEFI firmware on a 64-bit PC"
	jb=$(KWICK_INSTALL_FIRMWARE=uefi32 sh "$KI" bootloaders --json --fs ext4)
	check "bootloaders reports 32-bit firmware and offers only GRUB" 'echo "$jb" | jq -e ".firmware == \"uefi\" and .firmware_bits == 32 and .default == \"grub\" and ([.bootloaders[].id] == [\"grub\"])" >/dev/null'
	check "GRUB needs grub-efi-ia32-bin" 'echo "$jb" | jq -e ".bootloaders[0].packages | index(\"grub-efi-ia32-bin\")" >/dev/null'
	check "the EFI stub and systemd-boot say why they are unavailable" 'echo "$jb" | jq -r ".unavailable[] | select(.id == \"efistub\") | .reason" | grep -q "32-bit UEFI" && echo "$jb" | jq -r ".unavailable[] | select(.id == \"systemd-boot\") | .reason" | grep -q "32-bit UEFI"'
	check "the Advanced Options note explains the choice" 'echo "$jb" | jq -r ".firmware_note" | grep -q "stays 64-bit"'
	j64=$(KWICK_INSTALL_FIRMWARE=uefi sh "$KI" bootloaders --json --fs ext4)
	check "64-bit firmware still defaults to the EFI stub" 'echo "$j64" | jq -e ".firmware_bits == 64 and .default == \"efistub\" and .firmware_note == \"\"" >/dev/null'

	rm -f "$W/f.img"
	truncate -s 12G "$W/f.img"
	attach "$W/f.img"
	FWV=uefi32 IMODE=erase install_run
	sed 's/^/      /' "$W/run.out" | grep -E '^      (ERROR|DONE|LOG (32-bit|GRUB|kept|no EFI))'
	check "an erase install on 32-bit UEFI finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out" && ! grep -q "^ERROR" "$W/run.out"'
	ep=$(sfdisk -d "$LOOP" | grep -i "type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B" | cut -d' ' -f1)
	mnt "$ep" esp vfat
	check "GRUB i386-efi is installed as EFI/kwick/grubia32.efi" '[ -s "$W/m/esp/EFI/kwick/grubia32.efi" ] && [ ! -e "$W/m/esp/EFI/kwick/grubx64.efi" ]'
	check "GRUB is also the 32-bit fallback loader EFI/BOOT/BOOTIA32.EFI" 'cmp -s "$W/m/esp/EFI/kwick/grubia32.efi" "$W/m/esp/EFI/BOOT/BOOTIA32.EFI"'
	check "no 64-bit loader was written" '[ ! -e "$W/m/esp/EFI/BOOT/BOOTX64.EFI" ]'
	check "the i386-efi modules sit next to grub.cfg" '[ -s "$W/m/esp/EFI/kwick/grub/i386-efi/linux.mod" ] && [ -s "$W/m/esp/EFI/kwick/grub/i386-efi/normal.mod" ]'
	check "grub.cfg starts the 64-bit kernel from the ESP" 'grep -q "linux /EFI/kwick/vmlinuz" "$W/m/esp/EFI/kwick/grub/grub.cfg" && [ -s "$W/m/esp/EFI/kwick/vmlinuz" ]'
	check "the 32-bit GRUB image carries the i386-efi platform" 'od -An -tx1 -j "$(od -An -tu4 -j60 -N4 "$W/m/esp/EFI/BOOT/BOOTIA32.EFI" | tr -d " ")" -N6 "$W/m/esp/EFI/BOOT/BOOTIA32.EFI" | tr -d " \n" | grep -qx 504500004c01'
	umnt esp
	mnt "$(sfdisk -d "$LOOP" | grep -i "type=4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709" | cut -d' ' -f1)" root ext4
	check "install.conf records GRUB on 32-bit UEFI" 'grep -qx BOOTLOADER=grub "$W/m/root/etc/kwick/install.conf" && grep -qx FIRMWARE=uefi "$W/m/root/etc/kwick/install.conf" && grep -qx FIRMWARE_BITS=32 "$W/m/root/etc/kwick/install.conf"'
	umnt root
	detach

	echo "== 32-bit Windows tablet, alongside on 32-bit UEFI"
	make_windows_disk "$W/g.img" 24G 22GiB 100 1
	FWV=uefi32 install_run --kwick-size 6G
	sed 's/^/      /' "$W/run.out" | grep -E '^      (ERROR|DONE|LOG (32-bit|boot menu|kept|GRUB))'
	check "the 32-bit alongside install finishes" '[ "$(cat "$W/run.rc")" = 0 ] && grep -qx DONE "$W/run.out" && ! grep -q "^ERROR" "$W/run.out"'
	mnt "${LOOP}p1" esp vfat
	(cd "$W/m/esp" && find EFI -type f -exec sha256sum {} + | sort -k2) >"$W/esp.after"
	check "Windows boot files and its fallback loader are untouched" '( while read -r s f; do grep -qxF "$s  $f" "$W/esp.after" || exit 1; done <"$W/esp.sums" )'
	check "GRUB i386-efi is EFI/kwick/grubia32.efi and the BOOTIA32.EFI fallback" '[ -s "$W/m/esp/EFI/kwick/grubia32.efi" ] && bf=$(find "$W/m/esp/EFI" -maxdepth 2 -iname bootia32.efi | head -n 1) && cmp -s "$W/m/esp/EFI/kwick/grubia32.efi" "$bf"'
	check "the Windows entry is in the 32-bit GRUB menu" 'grep -q "chainloader /EFI/Microsoft/Boot/bootmgfw.efi" "$W/m/esp/EFI/kwick/grub/kwick-other.cfg"'
	umnt esp
	detach
else
	echo "skip  32-bit UEFI cases: grub-efi-ia32-bin is not installed"
fi

echo "== refusals"
make_windows_disk "$W/c.img" 8G 6GiB 100 1
j=$(disks_json)
check "a full disk explains the missing space" '[ "$(echo "$j" | jq -r ".alongside.possible")" = false ] && echo "$j" | jq -r ".alongside.reason" | grep -q "isn’t enough free space"'
printf -- '-FVE-FS-' | dd of="${LOOP}p3" bs=1 seek=3 conv=notrunc 2>/dev/null
j=$(disks_json)
check "BitLocker is refused with a way out" '[ "$(echo "$j" | jq -r ".alongside.possible")" = false ] && echo "$j" | jq -r ".alongside.reason" | grep -q "BitLocker"'
detach

if [ -n "$SHOTS" ] && command -v qemu-system-x86_64 >/dev/null; then
	echo "== booting the free-space image once in QEMU (OVMF, 2 CPUs)"
	mkdir -p "$SHOTS"
	cp /usr/share/OVMF/OVMF_VARS_4M.fd "$W/vars.fd"
	mkfifo "$W/mon"
	nice -n 19 qemu-system-x86_64 -machine q35 -smp 2 -m 1024 -display none \
		-drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
		-drive if=pflash,format=raw,file="$W/vars.fd" \
		-drive file="$W/b.img",format=raw,if=virtio \
		-monitor stdio -serial none <"$W/mon" >"$W/qemu.out" 2>&1 &
	QP=$!
	exec 3>"$W/mon"
	mon() { printf '%s\n' "$1" >&3; }
	sleep 15
	mon "screendump $SHOTS/grub-menu.png -f png"
	mon "sendkey down"
	mon "sendkey down"
	sleep 1
	mon "screendump $SHOTS/grub-menu-windows.png -f png"
	mon "sendkey ret"
	sleep 4
	mon "screendump $SHOTS/windows-chainload.png -f png"
	mon quit
	sleep 1
	exec 3>&-
	kill $QP 2>/dev/null
	check "QEMU produced screenshots" '[ -s "$SHOTS/grub-menu.png" ]'
fi

[ $fail = 0 ] && echo "all alongside checks passed" || echo "some alongside checks failed"
exit $fail
