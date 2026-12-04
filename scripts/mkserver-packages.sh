#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}; ROOT=${2:?root}
HERE=$(cd "$(dirname "$0")" && pwd)
export SRC=${SRC:-$(cd "$HERE/.." && pwd)}
. "$HERE/deb.sh"
[ "${KWICK_SERVER_PACKAGES:-1}" = 0 ] && { echo ">> server packages: skipped (KWICK_SERVER_PACKAGES=0)"; exit 0; }
[ -f "$ROOT/var/lib/dpkg/status" ] || { echo "mkserver-packages: missing $ROOT/var/lib/dpkg/status" >&2; exit 1; }

PKGS=(
  openssh-server openssh-client
  sudo ca-certificates curl bash libc-bin
  iproute2 nftables ethtool bind9-dnsutils iputils-ping
  tmux nano less htop rsync jq
  pciutils usbutils util-linux e2fsprogs dosfstools fdisk
  wireguard-tools chrony
  tar zstd gzip xz-utils unzip
)

MIRROR=${DEBIAN_MIRROR:-http://deb.debian.org/debian}
SECMIRROR=${DEBIAN_SECURITY_MIRROR:-http://deb.debian.org/debian-security}
A=$(mktemp -d)
trap 'rm -rf "$A"' EXIT
mkdir -p "$A/state/lists/partial" "$A/cache/archives/partial"
cp "$ROOT/var/lib/dpkg/status" "$A/state/status"
printf 'deb %s trixie main non-free-firmware\ndeb %s trixie-updates main non-free-firmware\ndeb %s trixie-security main non-free-firmware\n' \
  "$MIRROR" "$MIRROR" "$SECMIRROR" > "$A/sources.list"
APT=(apt-get -q -o APT::Architecture="$ARCH" -o APT::Architectures="$ARCH"
     -o Dir::Etc::SourceList="$A/sources.list" -o Dir::Etc::SourceParts=/nonexistent
     -o Dir::State="$A/state" -o Dir::State::status="$A/state/status"
     -o Dir::Cache="$A/cache" -o Debug::NoLocking=true -o Acquire::Retries=3
     -o APT::Sandbox::User=root -o APT::Install-Recommends=false -o APT::Install-Suggests=false)

"${APT[@]}" update >/dev/null
"${APT[@]}" install -y -d "${PKGS[@]}" >/dev/null

before=$(du -sk "$ROOT" | cut -f1)
count=0
for deb in "$A/cache/archives/"*.deb; do
  [ -f "$deb" ] || continue
  pkg=$(dpkg-deb -f "$deb" Package)
  grep -qx "Package: $pkg" "$ROOT/var/lib/dpkg/status" 2>/dev/null && continue
  deb_register "$ROOT" "$deb" >/dev/null
  count=$((count + 1))
done

deb_check_deps "$ROOT"

[ -x "$ROOT/usr/sbin/sshd" ] || { echo "mkserver-packages: missing /usr/sbin/sshd after unpack" >&2; exit 1; }
[ -f "$ROOT/usr/lib/systemd/system/ssh.service" ] || { echo "mkserver-packages: missing ssh.service after unpack" >&2; exit 1; }

if [ -f "$ROOT/etc/kpkg.conf" ]; then
  sed -i '/^lean-builds/d' "$ROOT/etc/kpkg.conf"
fi

mkdir -p "$ROOT/etc/pam.d"
for f in common-account common-auth common-password common-session common-session-noninteractive; do
  if [ ! -f "$ROOT/etc/pam.d/$f" ] && [ -f "$ROOT/usr/share/pam/$f" ]; then
    install -m 0644 "$ROOT/usr/share/pam/$f" "$ROOT/etc/pam.d/$f"
  fi
done

if [ -f "$ROOT/etc/sudoers" ]; then
  chmod 0440 "$ROOT/etc/sudoers"
fi
if [ -d "$ROOT/etc/sudoers.d" ]; then
  find "$ROOT/etc/sudoers.d" -type f -exec chmod 0440 {} +
fi

free_id() {
  local file=$1 id
  for id in $(seq 100 999); do
    if ! awk -F: -v i="$id" '$3 == i { f=1 } END { exit !f }' "$file" 2>/dev/null; then
      echo "$id"
      return 0
    fi
  done
  return 1
}

ensure_group() {
  local name=$1 gid
  grep -q "^$name:" "$ROOT/etc/group" 2>/dev/null && return 0
  gid=$(free_id "$ROOT/etc/group")
  printf '%s:x:%s:\n' "$name" "$gid" >> "$ROOT/etc/group"
  [ -f "$ROOT/etc/gshadow" ] && printf '%s:!::\n' "$name" >> "$ROOT/etc/gshadow"
}

ensure_user() {
  local name=$1 grp=$2 gecos=$3 home=$4 shell=$5 uid gid days
  grep -q "^$name:" "$ROOT/etc/passwd" 2>/dev/null && return 0
  ensure_group "$grp"
  gid=$(awk -F: -v g="$grp" '$1 == g { print $3; exit }' "$ROOT/etc/group")
  uid=$(free_id "$ROOT/etc/passwd")
  days=$(( $(date +%s) / 86400 ))
  printf '%s:x:%s:%s:%s:%s:%s\n' "$name" "$uid" "$gid" "$gecos" "$home" "$shell" >> "$ROOT/etc/passwd"
  [ -f "$ROOT/etc/shadow" ] && printf '%s:!:%s:0:99999:7:::\n' "$name" "$days" >> "$ROOT/etc/shadow"
}

ensure_user sshd nogroup "sshd user" /run/sshd /usr/sbin/nologin
ensure_user _chrony _chrony "Chrony daemon" /var/lib/chrony /usr/sbin/nologin

mkdir -p "$ROOT/etc/ssh/sshd_config.d" "$ROOT/etc/systemd/system/ssh.service.d" "$ROOT/etc/systemd/system/multi-user.target.wants"
if [ ! -f "$ROOT/etc/ssh/sshd_config" ] && [ -f "$ROOT/usr/share/openssh/sshd_config" ]; then
  install -m 0644 "$ROOT/usr/share/openssh/sshd_config" "$ROOT/etc/ssh/sshd_config"
fi
cat > "$ROOT/etc/ssh/sshd_config.d/50-kwick-server.conf" <<'EOF'
PubkeyAuthentication yes
PasswordAuthentication yes
PermitRootLogin prohibit-password
EOF
chmod 0644 "$ROOT/etc/ssh/sshd_config.d/50-kwick-server.conf"

cat > "$ROOT/etc/systemd/system/ssh.service.d/10-kwick-server.conf" <<'EOF'
[Service]
ExecStartPre=
ExecStartPre=/bin/sh -c 'mkdir -p /run/sshd && chmod 0755 /run/sshd'
ExecStartPre=/bin/sh -c 'ls /etc/ssh/ssh_host_*_key >/dev/null 2>&1 || /usr/bin/ssh-keygen -A'
ExecStartPre=/usr/sbin/sshd -t
EOF
chmod 0644 "$ROOT/etc/systemd/system/ssh.service.d/10-kwick-server.conf"
ln -sf /usr/lib/systemd/system/ssh.service "$ROOT/etc/systemd/system/multi-user.target.wants/ssh.service"
ln -sf /usr/lib/systemd/system/ssh.service "$ROOT/etc/systemd/system/sshd.service"

mkdir -p "$ROOT/etc/chrony" "$ROOT/var/lib/chrony" "$ROOT/var/log/chrony" "$ROOT/etc/systemd/system/chrony.service.d"
if [ ! -f "$ROOT/etc/chrony/chrony.conf" ] && [ -f "$ROOT/usr/share/chrony/chrony.conf" ]; then
  install -m 0644 "$ROOT/usr/share/chrony/chrony.conf" "$ROOT/etc/chrony/chrony.conf"
fi
if [ ! -f "$ROOT/etc/chrony/chrony.keys" ] && [ -f "$ROOT/usr/share/chrony/chrony.keys" ]; then
  install -m 0640 "$ROOT/usr/share/chrony/chrony.keys" "$ROOT/etc/chrony/chrony.keys"
fi
cuid=$(awk -F: '$1 == "_chrony" { print $3; exit }' "$ROOT/etc/passwd")
cgid=$(awk -F: '$1 == "_chrony" { print $4; exit }' "$ROOT/etc/passwd")
if [ -n "$cuid" ] && [ -n "$cgid" ]; then
  chown "$cuid:$cgid" "$ROOT/var/lib/chrony" "$ROOT/var/log/chrony"
  chmod 0750 "$ROOT/var/lib/chrony" "$ROOT/var/log/chrony"
  [ -f "$ROOT/etc/chrony/chrony.keys" ] && chown "0:$cgid" "$ROOT/etc/chrony/chrony.keys"
fi
cat > "$ROOT/etc/systemd/system/chrony.service.d/10-kwick-kinit.conf" <<'EOF'
[Service]
User=root
ExecStart=
ExecStart=/usr/sbin/chronyd -u _chrony $DAEMON_OPTS
EOF
chmod 0644 "$ROOT/etc/systemd/system/chrony.service.d/10-kwick-kinit.conf"

mkdir -p "$ROOT/etc/ssl/certs"
if [ ! -e "$ROOT/etc/ssl/certs/ca-certificates.crt" ] && [ -f "$ROOT/usr/share/kwick/ca-bundle.crt" ]; then
  ln -sf /usr/share/kwick/ca-bundle.crt "$ROOT/etc/ssl/certs/ca-certificates.crt"
  ln -sf certs/ca-certificates.crt "$ROOT/etc/ssl/cert.pem"
fi

echo server > "$ROOT/etc/kwick-edition"
echo kwick-server > "$ROOT/etc/hostname"
if [ -f "$ROOT/etc/hosts" ]; then
  sed -i '/^127\.0\.1\.1/d' "$ROOT/etc/hosts"
  printf '127.0.1.1\tkwick-server\n' >> "$ROOT/etc/hosts"
fi

VER=""
[ -f "$ROOT/etc/kwick-release" ] && VER=$(sed -n 's/^KwickOS //p' "$ROOT/etc/kwick-release" | head -n 1)
VER=${VER:-$(kwick_version)}
printf 'KwickOS Server %s \\n \\l\nOpenSSH ready (ssh.service enabled; set a password or ~/.ssh/authorized_keys)\n\n' "$VER" > "$ROOT/etc/issue"

cat > "$ROOT/etc/motd" <<'EOF'

  KwickOS Server

  OpenSSH server is enabled at boot (systemctl status ssh).
  Set a password with 'passwd' or add ~/.ssh/authorized_keys for remote login.

  kwick-installer              install KwickOS Server to disk
  apt install <pkg>            Debian 13 packages (glibc)
  apk add <pkg>                Alpine packages (musl)
  systemctl, journalctl        services and logs (kinit)
  kwick-update                 automatic security and system updates

EOF

after=$(du -sk "$ROOT" | cut -f1)
echo ">> server packages ($ARCH): $count packages installed, rootfs grew by $(( (after - before) / 1024 )) MiB"
