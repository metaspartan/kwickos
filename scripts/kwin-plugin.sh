KWIN_PLUGIN_DEPS="build-essential cmake extra-cmake-modules pkg-config kwin-dev libepoxy-dev libwayland-dev qt6-base-dev qt6-base-private-dev qt6-declarative-dev libkf6config-dev libkf6coreaddons-dev libkf6windowsystem-dev libkdecorations3-dev"
KWICK_CROSS=${KWICK_CROSS:-}
if [ -n "$KWICK_CROSS" ] && [ "$KWICK_CROSS" = "$(dpkg --print-architecture)" ]; then KWICK_CROSS=; fi
case $KWICK_CROSS in
  "") KWICK_TRIPLET= ;;
  amd64) KWICK_TRIPLET=x86_64-linux-gnu ;;
  arm64) KWICK_TRIPLET=aarch64-linux-gnu ;;
  riscv64) KWICK_TRIPLET=riscv64-linux-gnu ;;
  *) echo "kwin-plugin.sh: no cross toolchain known for $KWICK_CROSS" >&2; exit 1 ;;
esac
KWICK_STRIP=${KWICK_TRIPLET:+$KWICK_TRIPLET-}strip
KWICK_CROSS_HOST_DEPS="qt6-base-dev qt6-base-dev-tools qt6-declarative-dev qt6-declarative-dev-tools qt6-wayland-dev qt6-wayland-dev-tools qt6-shadertools-dev qt6-tools-dev-tools"

kwick_host_tool() {
  case $1 in
    build-essential|cmake|pkg-config|curl|ca-certificates|xz-utils|patch|binutils|gettext|wayland-protocols|*-dev-tools) return 0 ;;
  esac
  return 1
}

kwick_apt() {
  local want="" missing="" p
  if [ -n "$KWICK_CROSS" ]; then
    dpkg --print-foreign-architectures | grep -qx "$KWICK_CROSS" || dpkg --add-architecture "$KWICK_CROSS"
    want="crossbuild-essential-$KWICK_CROSS $KWICK_CROSS_HOST_DEPS"
    for p in "$@"; do
      if kwick_host_tool "$p"; then want="$want $p"; else want="$want $p:$KWICK_CROSS"; fi
    done
  else
    want="$*"
  fi
  for p in $want; do dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing="$missing $p"; done
  [ -n "$missing" ] || return 0
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $missing
}

kwick_cmake_toolchain() {
  [ -n "$KWICK_CROSS" ] || return 0
  local f=/tmp/kwick-cross-$KWICK_CROSS.cmake
  local p
  case $KWICK_CROSS in amd64) p=x86_64 ;; arm64) p=aarch64 ;; *) p=$KWICK_CROSS ;; esac
  cat > "$f" <<EOF
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR $p)
set(CMAKE_C_COMPILER $KWICK_TRIPLET-gcc)
set(CMAKE_CXX_COMPILER $KWICK_TRIPLET-g++)
set(CMAKE_LIBRARY_ARCHITECTURE $KWICK_TRIPLET)
set(PKG_CONFIG_EXECUTABLE $KWICK_TRIPLET-pkg-config CACHE FILEPATH "")
set(QT_HOST_PATH /usr)
set(QT_HOST_PATH_CMAKE_DIR /usr/lib/$(gcc -dumpmachine)/cmake)
set(CMAKE_INSTALL_LIBDIR lib/$KWICK_TRIPLET CACHE PATH "")
set(KDE_INSTALL_LIBDIR lib/$KWICK_TRIPLET CACHE PATH "")
set(KDE_INSTALL_QTPLUGINDIR lib/$KWICK_TRIPLET/qt6/plugins CACHE PATH "")
set(KDE_INSTALL_QMLDIR lib/$KWICK_TRIPLET/qt6/qml CACHE PATH "")
EOF
  echo "-DCMAKE_TOOLCHAIN_FILE=$f"
}

kwin_plugin_build() {
  kwick_apt $KWIN_PLUGIN_DEPS
  W=$(mktemp -d)
  trap 'rm -rf "$W"' EXIT
  cmake -S "$1" -B "$W/build" $(kwick_cmake_toolchain) -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DBUILD_TESTING=OFF >/dev/null
  cmake --build "$W/build" -j"$(nproc)" >/dev/null
  DESTDIR="$2" cmake --install "$W/build" >/dev/null
}

kwin_plugin_copyright() {
  mkdir -p "$1/usr/share/doc/$2"
  cat > "$1/usr/share/doc/$2/copyright"
}
