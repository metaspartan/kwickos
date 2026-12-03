#!/bin/bash
set -euo pipefail
export LC_ALL=C.UTF-8
DEST=${1:?destdir}
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=${NATIVE_SRC:-$HERE/../src}
DEPS="build-essential cmake extra-cmake-modules pkg-config qt6-base-dev qt6-base-private-dev qt6-declarative-dev qt6-svg-dev libkf6config-dev libkf6coreaddons-dev libkf6dbusaddons-dev libkf6kio-dev liblayershellqtinterface-dev libpoppler-qt6-dev libarchive-dev libssl-dev libnautilus-extension-dev cargo rustc"
if ! dpkg -s $DEPS >/dev/null 2>&1; then
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $DEPS
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
for app in kwick-quicklook kwick-capture kwick-nearby; do
  cmake -S "$SRC/$app" -B "$W/$app" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -Wno-dev >/dev/null
  cmake --build "$W/$app" -j"$(nproc)" >/dev/null
  DESTDIR="$DEST" cmake --install "$W/$app" --strip >/dev/null
done
(
  cd "$SRC/kwick-notes"
  export CARGO_TARGET_DIR="$W/kwick-notes" CARGO_HOME="$W/cargo-home" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$(nproc)}
  cargo test --release --offline --locked --quiet >/dev/null
  cargo build --release --offline --locked --quiet
)
install -D -m 755 "$W/kwick-notes/release/kwick-notes-backend" "$DEST/usr/lib/kwick/notes/backend"
mkdir -p "$DEST/usr/share/kglobalaccel"
ln -sf ../applications/kwick-capture.desktop "$DEST/usr/share/kglobalaccel/kwick-capture.desktop"
mkdir -p "$DEST/usr/share/doc/kwick-native"
cat > "$DEST/usr/share/doc/kwick-native/copyright" <<'COPYRIGHT'
kwick-quicklook (Glance previews for Files, Nautilus and Search, with a Dolphin
Space-key hook), kwick-capture (screenshots, screen recording, markup, text
recognition and color picking), kwick-nearby (Send Nearby: file and text sharing
with nearby devices over the LocalSend protocol v2, with a Nautilus menu extension)
and the Notes storage, index and search helper (/usr/lib/kwick/notes/backend)

Source: src/kwick-quicklook, src/kwick-capture, src/kwick-nearby and src/kwick-notes in the KwickOS repository.
License of the source: MIT, Copyright (c) 2026 Carsen Klock.

The binaries link against Qt, KDE Frameworks (KConfig, KCoreAddons, KIO,
KDBusAddons), LayerShellQt, Poppler, libarchive, OpenSSL (libcrypto) and
libnautilus-extension.
COPYRIGHT
find "$DEST/usr" -type f \( -name kwick-quicklook -o -name kwick-capture -o -name kwick-nearby -o -name 'kwick_quicklook_dolphin.so' -o -name 'libkwick-nearby-nautilus.so' -o -path '*/kwick/notes/backend' \)
