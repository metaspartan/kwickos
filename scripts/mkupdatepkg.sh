#!/bin/bash
set -euo pipefail
SRC=${SRC:-/src}; OUT=${OUT:-/out}
. "$(cd "$(dirname "$0")" && pwd)/deb.sh"
VER=$(kwick_version)
P=$(mktemp -d); mkdir -p "$P/DEBIAN" "$P/usr/sbin" "$P/usr/lib/systemd/system" "$P/usr/lib/kwick" "$P/etc/apt/apt.conf.d"
for f in kwick-update kwick-kernel kwick-kernel-install kwick-bootctl kwick-snapshot kwick-install; do
  sed 's/\r$//' "$SRC/rootfs/usr/sbin/$f" > "$P/usr/sbin/$f"; chmod 755 "$P/usr/sbin/$f"
done
for u in kwick-kernel-confirm crond ntpd kwick-boot-ok kwick-snapshot-boot kwick-hwcheck kwick-zram; do
  sed 's/\r$//' "$SRC/rootfs/usr/lib/systemd/system/$u.service" > "$P/usr/lib/systemd/system/$u.service"; chmod 644 "$P/usr/lib/systemd/system/$u.service"
done
for f in boot-ok debsec ntp-event ucode-img zram-setup; do
  sed 's/\r$//' "$SRC/rootfs/usr/lib/kwick/$f" > "$P/usr/lib/kwick/$f"; chmod 755 "$P/usr/lib/kwick/$f"
done
sed 's/\r$//' "$SRC/rootfs/etc/apt/apt.conf.d/80kwick-snapshot" > "$P/etc/apt/apt.conf.d/80kwick-snapshot"; chmod 644 "$P/etc/apt/apt.conf.d/80kwick-snapshot"
mkdir -p "$P/usr/share/kwick/base-etc"
while read -r f; do
  [ -n "$f" ] || continue
  mkdir -p "$P/usr/share/kwick/base-etc/$(dirname "$f")"; tr -d '\r' < "$SRC/rootfs/$f" > "$P/usr/share/kwick/base-etc/$f"; chmod 644 "$P/usr/share/kwick/base-etc/$f"
done < "$SRC/config/etc-managed"
tr -d '\r' < "$SRC/config/etc-history.md5" > "$P/usr/share/kwick/base-etc.md5"; chmod 644 "$P/usr/share/kwick/base-etc.md5"
for f in usr/bin/kwick-shell usr/bin/kwick-vpn usr/bin/kfetch usr/lib/kwick/shell-helper usr/lib/kwick/shell-env usr/bin/kwick-nix usr/bin/kwick-vendor; do
  mkdir -p "$P/$(dirname "$f")"; sed 's/\r$//' "$SRC/rootfs/$f" > "$P/$f"; chmod 755 "$P/$f"
done
mkdir -p "$P/usr/lib/kwick/base"
for f in add-shell remove-shell; do
  sed 's/\r$//' "$SRC/rootfs/usr/sbin/$f" > "$P/usr/lib/kwick/base/$f"; chmod 755 "$P/usr/lib/kwick/base/$f"
done
for f in usr/share/kwick/shell/prompt.sh usr/share/kwick/shell/starship.toml usr/share/kwick/shell/kwick.ps1 usr/share/kwick/zsh/kwick.zsh \
  usr/share/fish/vendor_conf.d/kwick.fish usr/share/elvish/lib/kwick.elv usr/share/nushell/vendor/autoload/kwick.nu \
  etc/xonsh/rc.d/kwick.xsh etc/ashrc etc/profile.d/30-kwick-shells.sh etc/skel/.zshrc etc/skel/.config/elvish/rc.elv \
  etc/profile.d/40-kwick-nix.sh usr/lib/systemd/system/nix-daemon.service usr/lib/systemd/system/kwick-nix-gc.service \
  usr/lib/systemd/system/kwick-nix-gc.timer usr/lib/systemd/system/kwick-nix-index.service usr/lib/systemd/system/kwick-nix-index.timer usr/lib/systemd/system/docker.service.d/10-kwick-kinit.conf; do
  mkdir -p "$P/$(dirname "$f")"; sed 's/\r$//' "$SRC/rootfs/$f" > "$P/$f"; chmod 644 "$P/$f"
done
PQCONF="etc/ssh/sshd_config.d/40-kwick-pq.conf etc/ssh/ssh_config.d/40-kwick-pq.conf etc/ssl/openssl.cnf.d/kwick-pq.cnf etc/apt/apt.conf.d/80kwick-openssl-pq"
for f in $PQCONF usr/share/kwick/ssh/kex-compat.conf; do
  mkdir -p "$P/$(dirname "$f")"; sed 's/\r$//' "$SRC/rootfs/$f" > "$P/$f"; chmod 644 "$P/$f"
done
sed 's/\r$//' "$SRC/rootfs/usr/lib/kwick/openssl-pq" > "$P/usr/lib/kwick/openssl-pq"; chmod 755 "$P/usr/lib/kwick/openssl-pq"
mkdir -p "$P/usr/lib/kwick/nix"; sed 's/\r$//' "$SRC/config/nix.env" > "$P/usr/lib/kwick/nix/nix.env"; chmod 644 "$P/usr/lib/kwick/nix/nix.env"
mkdir -p "$P/usr/lib/kwick/vendor/keys"; for t in repos.tsv apps.tsv; do sed 's/\r$//' "$SRC/config/vendor/$t" > "$P/usr/lib/kwick/vendor/$t"; done; cp "$SRC"/config/vendor/keys/* "$P/usr/lib/kwick/vendor/keys/"; chmod 644 "$P"/usr/lib/kwick/vendor/*.tsv "$P"/usr/lib/kwick/vendor/keys/*
if [ -f "$SRC/keys/kwickos-archive-pq.pub" ]; then
  grep -q '^Format: kwickos-pq-public-key-v1$' "$SRC/keys/kwickos-archive-pq.pub" || { echo "mkupdatepkg: keys/kwickos-archive-pq.pub is not a KwickOS ML-DSA public key" >&2; exit 1; }
  mkdir -p "$P/usr/share/keyrings"; sed 's/\r$//' "$SRC/keys/kwickos-archive-pq.pub" > "$P/usr/share/keyrings/kwickos-archive-pq.pub"; chmod 644 "$P/usr/share/keyrings/kwickos-archive-pq.pub"
fi
for f in $PQCONF; do echo "/$f"; done > "$P/DEBIAN/conffiles"
find "$P" -type d -exec chmod 755 {} +
deb_control "$P" kwick-update "$VER" all admin <<EOT
Replaces: kwick-base
Depends: kwick-core (>= $VER)
Recommends: curl
Description: KwickOS Updates, kernel manager and system snapshots
 kwick-update (checks, upgrades, automatic updates through crond),
 kwick-kernel (install, try once, default, roll back) with the boot
 confirmation service that settles one-shot kernel trials, and
 kwick-snapshot (Btrfs system snapshots before and after every package
 change, an hourly timeline, file restore and whole-system rollback), plus
 the base tools the desktop calls (kwick-shell with its prompt presets,
 kwick-vpn, kfetch). New images carry these in the base system; this package
 brings them to systems installed from an older image and keeps them current.
EOT
deb_script "$P" postinst <<'EOT'
#!/bin/sh
set -e
[ "$1" = configure ] || exit 0
B=/usr/share/kwick/base-etc
S=/var/lib/kwick/update/base-etc-seen
if [ -d "$B" ] && [ -f "$B.md5" ]; then
  desktop=0
  grep -qs Desktop /etc/kwick-edition 2>/dev/null && desktop=1
  mkdir -p /var/lib/kwick/update; touch "$S"
  (cd "$B" && find . -type f) | while read -r rel; do
    f=${rel#.}
    seen=; grep -qx "$f" "$S" && seen=1
    [ -n "$seen" ] || echo "$f" >> "$S"
    if [ "$desktop" = 1 ]; then
      case "$f" in /etc/dpkg/dpkg.cfg.d/excludes|/etc/kpkg.conf) continue ;; esac
    fi
    new=$(md5sum "$B$f" | cut -c1-32)
    if [ -e "$f" ]; then
      cur=$(md5sum "$f" 2>/dev/null | cut -c1-32)
      [ "$cur" = "$new" ] && continue
      grep -qx "$cur $f" "$B.md5" || continue
    elif [ -n "$seen" ]; then
      continue
    fi
    mkdir -p "$(dirname "$f")"
    cp "$B$f" "$f.kwick-new" && chmod 644 "$f.kwick-new" && mv "$f.kwick-new" "$f"
  done
fi
mkdir -p /etc/systemd/system/multi-user.target.wants
for u in kwick-kernel-confirm kwick-boot-ok kwick-hwcheck; do
  [ -e "/etc/systemd/system/multi-user.target.wants/$u.service" ] || ln -s "/usr/lib/systemd/system/$u.service" "/etc/systemd/system/multi-user.target.wants/$u.service"
done
if awk '$2 == "/.snapshots" && $3 == "btrfs" { f = 1 } END { exit !f }' /proc/mounts 2>/dev/null; then
  [ -e /etc/systemd/system/multi-user.target.wants/kwick-snapshot-boot.service ] || ln -s /usr/lib/systemd/system/kwick-snapshot-boot.service /etc/systemd/system/multi-user.target.wants/kwick-snapshot-boot.service
fi
mkdir -p /var/lib/kwick/update /var/lib/kwick/kernel-state
chmod 755 /var/lib/kwick /var/lib/kwick/update /var/lib/kwick/kernel-state
if [ ! -e /var/lib/kwick/update/ntpd-enabled ]; then
  other=
  for t in chrony chronyd systemd-timesyncd ntpsec ntp openntpd; do
    for w in /etc/systemd/system/*.wants/"$t".service; do
      [ -e "$w" ] && other=$t
    done
  done
  if [ -z "$other" ] && [ -x /usr/sbin/ntpd ]; then
    [ -e /etc/systemd/system/multi-user.target.wants/ntpd.service ] || ln -s /usr/lib/systemd/system/ntpd.service /etc/systemd/system/multi-user.target.wants/ntpd.service
    systemctl start ntpd >/dev/null 2>&1 || true
  fi
  : > /var/lib/kwick/update/ntpd-enabled
fi
[ -f /etc/kwick/update.conf ] || /usr/sbin/kwick-update auto init >/dev/null 2>&1 || true
for f in /etc/timezone /etc/vconsole.conf /etc/hostname /etc/hosts /etc/locale.conf; do
  if [ -f "$f" ] && [ ! -L "$f" ] && [ "$(stat -c %a "$f" 2>/dev/null)" != 644 ]; then chmod 644 "$f" 2>/dev/null || true; fi
done
if [ -f /etc/machine-id ] && [ ! -L /etc/machine-id ] && [ "$(stat -c %a /etc/machine-id 2>/dev/null)" != 444 ]; then chmod 444 /etc/machine-id 2>/dev/null || true; fi
for f in add-shell remove-shell; do
  [ -e /usr/sbin/$f ] || [ -L /usr/sbin/$f ] || cp /usr/lib/kwick/base/$f /usr/sbin/$f
done
if [ -f /etc/profile ] && ! grep -q ashrc /etc/profile; then
  printf '%s\n' 'if [ -z "${BASH_VERSION:-}${ZSH_VERSION:-}" ]; then ENV=/etc/ashrc; export ENV; fi' \
    'case $- in *i*) [ -z "${ZSH_VERSION:-}" ] && [ -r /etc/ashrc ] && . /etc/ashrc ;; esac' >> /etc/profile
fi
/usr/lib/kwick/openssl-pq || true
if [ -d /usr/share/kwick/settings ] && grep -qs Desktop /etc/kwick-edition; then
  case $(dpkg-query -W -f='${Status}' kwick-desktop 2>/dev/null) in
    *" installed") ;;
    *)
      echo "kwick-update: this desktop was installed from an image that did not register kwick-desktop; it is installed as soon as this apt run ends, so desktop updates arrive (progress: kwick-update log)"
      nohup setsid /usr/sbin/kwick-update adopt-desktop --wait >/dev/null 2>&1 &
      ;;
  esac
fi
exit 0
EOT
deb_script "$P" prerm <<'EOT'
#!/bin/sh
set -e
case "$1" in remove) [ -x /usr/lib/kwick/openssl-pq ] && /usr/lib/kwick/openssl-pq off || true ;; esac
exit 0
EOT
deb_build "$P" kwick-update "$VER" all
