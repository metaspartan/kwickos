#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}
SRC=${SRC:-/src}; OUT=${OUT:-/out}; BUILD=${BUILD:-/build}
VERSION=$(sed 's/\r$//' "$SRC/VERSION" 2>/dev/null || echo 0.1.0)
U="$OUT/$ARCH/userland"
R="$BUILD/rootfs-$ARCH"
for b in busybox kinit kpkg busybox.links; do [ -e "$U/$b" ] || { echo "missing $U/$b"; exit 1; }; done
rm -rf "$R"; mkdir -p "$R"; cd "$R"

mkdir -p usr/bin usr/sbin usr/lib usr/share/kwick usr/share/keyrings usr/local/bin usr/local/sbin usr/local/lib usr/local/share \
  etc/apt/apt.conf.d etc/apt/preferences.d etc/apt/trusted.gpg.d etc/apt/sources.list.d etc/ld.so.conf.d \
  etc/profile.d etc/kinit etc/systemd/system/multi-user.target.wants etc/network/if-up.d etc/network/if-down.d \
  etc/network/if-pre-up.d etc/network/if-post-down.d etc/sysctl.d etc/sysusers.d etc/tmpfiles.d etc/default etc/opt \
  var/lib/dpkg/info var/lib/dpkg/updates var/lib/dpkg/alternatives var/lib/dpkg/triggers var/lib/apt/lists/partial \
  var/cache/apt/archives/partial var/log var/tmp var/spool/cron/crontabs var/mail var/lib/misc var/local var/opt var/backups \
  root home tmp run proc sys dev mnt media opt srv boot
ln -s usr/bin bin; ln -s usr/sbin sbin; ln -s usr/lib lib
if [ "$ARCH" = amd64 ]; then mkdir -p usr/lib64; ln -s usr/lib64 lib64; fi
ln -s /run var/run; ln -s /run/lock var/lock
chmod 1777 tmp var/tmp; chmod 700 root

install -m 0755 "$U/busybox" usr/bin/busybox
: > usr/share/kwick/busybox.links
while IFS= read -r p; do
  p=${p#/}; [ -n "$p" ] || continue
  case "$p" in bin/*|sbin/*) p="usr/$p";; esac
  [ "$p" = usr/bin/busybox ] && continue
  [ -e "$SRC/rootfs/$p" ] && continue
  [ -e "$p" ] || [ -L "$p" ] || ln -s /usr/bin/busybox "$p"
  echo "/$p" >> usr/share/kwick/busybox.links
done < <(sed 's/\r$//' "$U/busybox.links")

install -m 0755 "$U/kinit" usr/sbin/kinit
ln -s kinit usr/sbin/init
for l in poweroff reboot halt service invoke-rc.d update-rc.d kwick-growroot; do ln -sf kinit usr/sbin/$l; done
for l in systemctl journalctl deb-systemd-helper deb-systemd-invoke systemd-sysusers systemd-tmpfiles; do ln -sf ../sbin/kinit usr/bin/$l; done

install -m 0755 "$U/kpkg" usr/bin/kpkg
for l in apt apt-get apt-cache apt-config apt-mark dpkg dpkg-query dpkg-deb dpkg-trigger dpkg-divert dpkg-maintscript-helper \
         dpkg-statoverride dpkg-architecture update-alternatives apk; do ln -sf kpkg usr/bin/$l; done

cp -r --no-preserve=mode,ownership,timestamps "$SRC/rootfs/." "$R/"
find "$R/etc" "$R/usr/lib/systemd" "$R/usr/share/udhcpc" "$R/usr/lib/kwick" "$R/usr/sbin/kwick-install" "$R/usr/sbin/kwick-installer-tui" "$R/usr/bin/kwick-installer" "$R/usr/sbin/kwick-kernel" "$R/usr/sbin/kwick-update" "$R/usr/sbin/kwick-snapshot" "$R/usr/bin/kwick-vpn" "$R/usr/bin/kwick-nix" "$R/usr/bin/kwick-shell" "$R/usr/sbin/add-shell" "$R/usr/sbin/remove-shell" "$R/usr/share/kwick/zsh" "$R/usr/share/kwick/shell" "$R/usr/share/fish" "$R/usr/share/nushell" "$R/usr/share/elvish" -type f -exec sed -i 's/\r$//' {} +
chmod 0755 usr/bin/kwick-shell usr/sbin/add-shell usr/sbin/remove-shell usr/share/udhcpc/default.script usr/lib/kwick/autologin usr/sbin/kwick-kernel-install usr/sbin/kwick-kernel usr/sbin/kwick-gpu usr/lib/kwick/bash-on-demand usr/bin/kwick-brew usr/bin/kfetch usr/sbin/kwick-install usr/sbin/kwick-installer-tui usr/bin/kwick-installer usr/lib/kwick/zram-setup usr/sbin/kwick-bootctl usr/bin/setpriv usr/lib/kwick/boot-ok usr/lib/kwick/init-crumb usr/lib/kwick/debsec usr/sbin/kwick-update usr/sbin/kwick-snapshot usr/bin/kwick-vpn usr/lib/kwick/shell-helper usr/lib/kwick/shell-env usr/lib/kwick/openssl-pq usr/lib/kwick/ntp-event usr/lib/kwick/ucode-img usr/bin/kwick-nix
RS="${RUST_OUT:-$OUT/rust-$ARCH}"
[ -f "$RS/usr/lib/kwick/nix/kwick-nix-index" ] || { echo "no Rust binaries for $ARCH in $RS: make rust ARCH=$ARCH" >&2; exit 1; }
install -D -m 0755 "$RS/usr/lib/kwick/nix/kwick-nix-index" usr/lib/kwick/nix/kwick-nix-index
[ -f "$RS/usr/bin/kwick-hwcheck" ] || { echo "no kwick-hwcheck for $ARCH in $RS: make rust ARCH=$ARCH" >&2; exit 1; }
install -D -m 0755 "$RS/usr/bin/kwick-hwcheck" usr/bin/kwick-hwcheck
mkdir -p usr/lib/kwick/nix && sed 's/\r$//' "$SRC/config/nix.env" > usr/lib/kwick/nix/nix.env && chmod 0644 usr/lib/kwick/nix/nix.env
mkdir -p usr/lib/kwick/vendor/keys && for t in repos.tsv apps.tsv; do sed 's/\r$//' "$SRC/config/vendor/$t" > "usr/lib/kwick/vendor/$t"; done && cp "$SRC"/config/vendor/keys/* usr/lib/kwick/vendor/keys/ && chmod 0644 usr/lib/kwick/vendor/*.tsv usr/lib/kwick/vendor/keys/* && sed -i 's/\r$//' usr/bin/kwick-vendor && chmod 0755 usr/bin/kwick-vendor
rm -f usr/bin/bash && cp usr/lib/kwick/bash-on-demand usr/bin/bash && chmod 0755 usr/bin/bash

sed 's/\r$//' /usr/share/base-passwd/passwd.master > etc/passwd
sed 's/\r$//' /usr/share/base-passwd/group.master > etc/group
sed -i 's|^root:\(.*\):/bin/bash$|root:\1:/bin/sh|' etc/passwd
DAYS=$(( $(date +%s) / 86400 ))
awk -F: -v d="$DAYS" '{print $1":*:"d":0:99999:7:::"}' etc/passwd > etc/shadow
awk -F: '{print $1":*::"}' etc/group > etc/gshadow
chmod 0640 etc/shadow etc/gshadow; chgrp 42 etc/shadow etc/gshadow 2>/dev/null || true
grep -q '^shadow:' etc/group || echo 'shadow:x:42:' >> etc/group

echo kwick > etc/hostname
cat > etc/hosts <<'EOF'
127.0.0.1	localhost
127.0.1.1	kwick
::1		localhost ip6-localhost ip6-loopback
ff02::1		ip6-allnodes
ff02::2		ip6-allrouters
EOF
mkdir -p usr/lib
cat > usr/lib/os-release <<EOF
PRETTY_NAME="KwickOS $VERSION"
NAME="KwickOS"
VERSION_ID="$VERSION"
VERSION="$VERSION (trixie-compatible)"
VERSION_CODENAME=trixie
ID=kwickos
ID_LIKE=debian
HOME_URL="https://github.com/metaspartan/kwickos"
SUPPORT_URL="https://github.com/metaspartan/kwickos/issues"
BUG_REPORT_URL="https://github.com/metaspartan/kwickos/issues"
EOF
ln -sf ../usr/lib/os-release etc/os-release
echo "KwickOS $VERSION" > etc/kwick-release
echo "13.0" > etc/debian_version
printf 'KwickOS %s \\n \\l\n\n' "$VERSION" > etc/issue
printf '/bin/sh\n/usr/bin/sh\n/bin/ash\n/bin/bash\n/usr/bin/bash\n' > etc/shells
printf '# <file system> <mount point> <type> <options> <dump> <pass>\n' > etc/fstab
printf 'include /etc/ld.so.conf.d/*.conf\n\n' > etc/ld.so.conf
: > etc/resolv.conf
ln -sf /proc/self/mounts etc/mtab
echo root > etc/kinit/autologin
cp /etc/apt/trusted.gpg.d/debian-archive-trixie-*.asc etc/apt/trusted.gpg.d/
KWICK_REPO_URL=${KWICK_REPO_URL:-http://metaspartan.github.io/kwickos}
KWICK_REPO_KEY=${KWICK_REPO_KEY:-$SRC/keys/kwickos-archive-keyring.asc}
if [ -n "$KWICK_REPO_URL" ] && [ -f "$KWICK_REPO_KEY" ]; then
  mkdir -p usr/share/keyrings
  cp "$KWICK_REPO_KEY" usr/share/keyrings/kwickos-archive-keyring.asc
  printf 'Types: deb\nURIs: %s\nSuites: stable\nComponents: main\nSigned-By: /usr/share/keyrings/kwickos-archive-keyring.asc\n' "$KWICK_REPO_URL" > etc/apt/sources.list.d/kwickos.sources
  KWICK_REPO_PQ_KEY=${KWICK_REPO_PQ_KEY:-$SRC/keys/kwickos-archive-pq.pub}
  if [ -f "$KWICK_REPO_PQ_KEY" ]; then
    grep -q '^Format: kwickos-pq-public-key-v1$' "$KWICK_REPO_PQ_KEY" || { echo "mkrootfs: $KWICK_REPO_PQ_KEY is not a KwickOS ML-DSA public key" >&2; exit 1; }
    install -m 0644 "$KWICK_REPO_PQ_KEY" usr/share/keyrings/kwickos-archive-pq.pub
  fi
fi
NCB=ncurses-base_6.5+20250216-2_all.deb
NCB_SHA256=190e775260a38973c415a36ae99f33ad1b37ea6ca99929d7c5d53843fc23e914
NCB_CACHE=${CACHE:-/cache}/$NCB
if [ ! -f "$NCB_CACHE" ]; then
  mkdir -p "$(dirname "$NCB_CACHE")"
  curl -fsSL -o "$NCB_CACHE.part" "http://deb.debian.org/debian/pool/main/n/ncurses/$NCB"
  mv "$NCB_CACHE.part" "$NCB_CACHE"
fi
echo "$NCB_SHA256  $NCB_CACHE" | sha256sum -c --quiet
NCX=$(mktemp -d)
dpkg-deb -x "$NCB_CACHE" "$NCX"
for t in d/dumb l/linux v/vt100 v/vt220 x/xterm x/xterm-color x/xterm-256color s/screen s/screen-256color t/tmux t/tmux-256color; do
  mkdir -p "usr/share/terminfo/${t%/*}"
  cp "$NCX/usr/share/terminfo/$t" "usr/share/terminfo/$t"
done
rm -rf "$NCX"
ALPINE_BRANCH=${ALPINE_BRANCH:-v3.24}
case $ARCH in amd64) AARCH=x86_64;; arm64) AARCH=aarch64;; riscv64) AARCH=riscv64;; esac
mkdir -p etc/apk/keys usr/lib/apk/db var/cache/apk
cp "$U"/apk-keys/*.pub etc/apk/keys/ 2>/dev/null || echo "note: no Alpine keys for $ARCH"
echo "$AARCH" > etc/apk/arch
printf 'http://dl-cdn.alpinelinux.org/alpine/%s/main\nhttp://dl-cdn.alpinelinux.org/alpine/%s/community\n' "$ALPINE_BRANCH" "$ALPINE_BRANCH" > etc/apk/repositories
echo kwick-base > etc/apk/world
cat > usr/lib/apk/db/installed <<EOF
C:Q1AAAAAAAAAAAAAAAAAAAAAAAAAAA=
P:kwick-base
V:$VERSION-r0
A:$AARCH
S:0
I:0
T:KwickOS base system (virtual)
U:https://github.com/metaspartan/kwickos
L:MIT
o:kwick-base
t:1700000000
p:busybox=1.38.0-r0 busybox-binsh=1.38.0-r0 /bin/sh cmd:sh alpine-baselayout=3.7.2-r1 alpine-baselayout-data=3.7.2-r1 alpine-release=3.24.4-r0 alpine-keys=2.6-r0 apk-tools=3.0.9-r0 ssl_client=1.38.0-r0

EOF
for u in networking syslog crond ntpd kwick-boot-ok kwick-kernel-confirm kwick-hwcheck; do ln -sf /usr/lib/systemd/system/$u.service etc/systemd/system/multi-user.target.wants/$u.service; done
printf '17 * * * * KWICK_JOB=update /usr/sbin/kwick-update scheduled >/dev/null 2>&1\n' > var/spool/cron/crontabs/root
chmod 600 var/spool/cron/crontabs/root
echo root > var/spool/cron/crontabs/cron.update

PROVIDES="base-files (= 13.8), base-passwd (= 3.6.7), bash (= 5.2.37-2), bsdutils (= 1:2.41-5), coreutils (= 9.7-3), \
dash (= 0.5.12-12), debianutils (= 5.23.2), diffutils (= 1:3.10-4), dpkg (= $(grep -o 'dpkgCompatVersion = "[^"]*' $SRC/src/kpkg/main.go | cut -d'"' -f2)), \
findutils (= 4.10.0-3), grep (= 3.11-4), gzip (= 1.13-1), hostname (= 3.25), init-system-helpers (= 1.69~deb13u1), \
login (= 1:4.16.0-2+really2.41-5), mawk (= 1.3.4.20250131-1), awk, ncurses-bin (= 6.5+20250216-2), sed (= 4.9-2), \
sysvinit-utils (= 3.14-4), lsb-base (= 11.6), tar (= 1.35+dfsg-3.1), util-linux (= 2.41-5), mount (= 2.41-5), \
procps (= 2:4.0.4-9), usr-is-merged (= 39), usrmerge (= 39), apt (= 3.0.3), ifupdown (= 0.8.44), iproute2 (= 6.15.0-1), \
systemd-sysusers (= 257.9-1), systemd-tmpfiles (= 257.9-1), cron-daemon, logrotate-daemon-dummy, \
busybox (= 1:1.38.0-1), kinit, kpkg"
ISZ=$(du -sk --exclude=./var/lib/dpkg . | awk '{print $1}')
cat > var/lib/dpkg/status <<EOF
Package: kwick-base
Status: install ok installed
Priority: required
Section: admin
Installed-Size: $ISZ
Maintainer: KwickOS Developers <dev@kwickos.org>
Architecture: $ARCH
Version: $VERSION
Essential: yes
X-Kwick-Base: yes
Provides: $PROVIDES
Description: KwickOS base system
 BusyBox userland, the kinit init/service manager and the kpkg
 apt/dpkg-compatible package manager. Satisfies Debian's Essential
 package set so packages from the Debian archive install unmodified.

EOF
find . -mindepth 1 \( -path ./var/lib/dpkg -o -path ./proc -o -path ./sys -o -path ./dev -o -path ./run -o -path ./tmp \) -prune -o -print \
  | sed 's|^\.||' | sort > var/lib/dpkg/info/kwick-base.list
touch var/lib/dpkg/available var/lib/apt/extended_states

. "$SRC/scripts/deb.sh"
for p in "kwick-ca-bundle_*_all" "kwick-tls_*_$ARCH"; do
  d=$(ls "$U"/$p.deb 2>/dev/null | tail -n 1)
  [ -n "$d" ] || { echo "missing $U/$p.deb - build userland first"; exit 1; }
  deb_register "$R" "$d"
done
mkdir -p etc/ssl/certs
ln -sf /usr/share/kwick/ca-bundle.crt etc/ssl/certs/ca-certificates.crt
ln -sf certs/ca-certificates.crt etc/ssl/cert.pem

bad=$(find "$R" -xdev -perm -0002 ! -type l ! \( -type d -perm -1000 \) | sed "s|^$R||")
[ -z "$bad" ] || { echo "!! world-writable paths in rootfs:"; echo "$bad"; exit 1; }
bad=$(find "$R" -xdev \( -perm -4000 -o -perm -2000 \) -type f | sed "s|^$R||")
[ -z "$bad" ] || echo "note: setuid/setgid files: $bad"

mkdir -p "$OUT/$ARCH"
tar --numeric-owner --sort=name --mtime=@0 -C "$R" -cf - . | gzip -9n > "$OUT/$ARCH/kwickos-rootfs-$ARCH.tar.gz"
echo ">> rootfs $ARCH: $(du -sk "$R" | awk '{print $1}') KiB on disk, $(du -s --apparent-size -B1 "$R" | awk '{print $1}') bytes apparent, tar.gz $(stat -c %s "$OUT/$ARCH/kwickos-rootfs-$ARCH.tar.gz") bytes"
