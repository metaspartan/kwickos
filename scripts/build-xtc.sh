#!/bin/bash
set -euo pipefail
ARCH=${1:?arch}
SRC=${SRC:-/src}; OUT=${OUT:-/out}; CACHE=${CACHE:-/cache}
W=${W:-/build/xtc-$ARCH}
JOBS=${JOBS:-$(nproc)}
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-1767225600}
export LC_ALL=C TZ=UTC
case $ARCH in
  riscv64) T=riscv64-alpine-linux-musl; GARCH="--with-arch=rv64gc --with-abi=lp64d --enable-autolink-libatomic --disable-libquadmath" ;;
  arm64) T=aarch64-alpine-linux-musl; GARCH="--with-arch=armv8-a --with-abi=lp64 --disable-libquadmath" ;;
  *) echo "build-xtc.sh: no Alpine target for $ARCH" >&2; exit 1 ;;
esac
[ "$(uname -m)" = x86_64 ] || { echo "build-xtc.sh: runs on an x86_64 Alpine builder" >&2; exit 1; }
SOURCES="$SRC/config/xtc/sources"
H=x86_64-alpine-linux-musl
GV=$(awk '$1=="gcc" {print $2}' "$SOURCES"); GB=${GV%-r*}
BV=$(awk '$1=="binutils" {print $2}' "$SOURCES"); BB=${BV%-r*}
TAR="$OUT/xtc-$ARCH.tar.gz"
mkdir -p "$W" "$CACHE/xtc" "$OUT"

apk add --no-cache build-base bison flex texinfo gawk zip perl patch xz tar curl linux-headers \
  gmp-dev gmp-static mpfr-dev mpc1-dev isl-dev zlib-dev zlib-static zstd-dev zstd-static >/dev/null
for l in libz libzstd libgmp libmpfr libmpc libisl; do rm -f "/usr/lib/$l.so"; done

fetch() {
  local sum url f
  sum=$(awk -v n="$1" '$1==n {print $3}' "$SOURCES"); url=$(awk -v n="$1" '$1==n {print $4}' "$SOURCES")
  [ -n "$sum" ] || { echo "$1: not pinned in $SOURCES" >&2; exit 1; }
  f="$CACHE/xtc/${url##*/}"
  if ! printf '%s  %s\n' "$sum" "$f" | sha256sum -c - >/dev/null 2>&1; then
    rm -f "$f"
    local n=0
    until curl -fsSL --retry 3 --retry-delay 5 -o "$f.part" "$url"; do
      n=$((n + 1))
      [ $n -lt 6 ] || { rm -f "$f.part"; echo "$1: download failed: $url" >&2; exit 1; }
      sleep $((n * 20))
    done
    printf '%s  %s\n' "$sum" "$f.part" | sha256sum -c - >/dev/null || { rm -f "$f.part"; echo "$1: checksum mismatch for $url" >&2; exit 1; }
    mv "$f.part" "$f"
  fi
  FILE=$f
}
unpack() {
  fetch "$1"
  rm -rf "$W/$1"; mkdir -p "$W/$1"
  tar -xf "$FILE" -C "$W/$1" --strip-components=1
  local n
  for n in $(awk -v p="$1+" 'index($1, p) == 1 {print $1}' "$SOURCES"); do
    fetch "$n"
    patch -d "$W/$1" -p1 -s < "$FILE" || { echo "$n does not apply" >&2; exit 1; }
  done
}
log() { local n=$1; shift; "$@" >"$W/$n.log" 2>&1 || { tail -60 "$W/$n.log"; echo "!! $n failed" >&2; exit 1; }; }

R="$W/root"
rm -rf "$R"; mkdir -p "$R"
SYSROOT="$W/sysroot"
rm -rf "$SYSROOT"; mkdir -p "$SYSROOT/etc/apk"
cp /etc/apk/repositories "$SYSROOT/etc/apk/"
APKARCH=${T%%-*}
apk add --root "$SYSROOT" --arch "$APKARCH" --initdb --no-scripts --no-cache \
  --keys-dir "/usr/share/apk/keys/$APKARCH" --repositories-file /etc/apk/repositories musl-dev linux-headers >/dev/null

unpack binutils
mkdir -p "$W/binutils/build"
cd "$W/binutils/build"
log binutils-configure env CFLAGS="-O2" CXXFLAGS="-O2" ../configure --build=$H --host=$H --target=$T \
  --with-sysroot=/ --with-build-sysroot="$SYSROOT" --prefix=/usr --mandir=/usr/share/man --infodir=/usr/share/info --sysconfdir=/etc \
  --disable-shared --enable-plugins --disable-gold --disable-gdb --disable-gprofng --disable-multilib --disable-nls --disable-werror \
  --enable-64-bit-bfd --enable-colored-disassembly --enable-default-execstack=no --enable-default-hash-style=gnu \
  --enable-deterministic-archives --enable-ld=default --enable-new-dtags --enable-relro --enable-threads \
  --with-bugurl="https://gitlab.alpinelinux.org/alpine/aports/-/issues" --with-mmap --with-pic --with-system-zlib --with-zstd
log binutils-configure-ld make configure-ld
grep -q "genscripts.sh .* $H $T $T " ld/Makefile || { echo "ld/Makefile: genscripts call not found" >&2; exit 1; }
sed -i "/^GENSCRIPTS = /s/ $H $T $T / $T $T $T /" ld/Makefile
log binutils make -j"$JOBS"
log binutils-install make install DESTDIR="$R"
log binutils-host-install make install

unpack gcc
echo "$GB" > "$W/gcc/gcc/BASE-VER"
mkdir -p "$W/gcc/build"
cd "$W/gcc/build"
export libat_cv_have_ifunc=no
log gcc-configure env CFLAGS="-O2 -g0" CXXFLAGS="-O2 -g0" LDFLAGS="-static-libstdc++ -static-libgcc" ../configure \
  --prefix=/usr --mandir=/usr/share/man --infodir=/usr/share/info --build=$H --host=$H --target=$T \
  --enable-checking=release --disable-cet --disable-fixed-point --disable-libstdcxx-pch --disable-multilib --disable-nls \
  --disable-werror --disable-symvers --enable-__cxa_atexit --enable-default-pie --enable-default-ssp --enable-languages=c,c++ \
  --enable-link-serialization=2 --enable-linker-build-id $GARCH --disable-libssp --disable-libsanitizer --disable-bootstrap \
  --with-sysroot=/ --with-build-sysroot="$SYSROOT" --with-native-system-header-dir=/usr/include \
  --enable-shared --enable-threads --enable-tls --disable-libitm --disable-libgomp --disable-libatomic \
  --with-bugurl=https://gitlab.alpinelinux.org/alpine/aports/-/issues --with-system-zlib --with-linker-hash-style=gnu \
  --with-pkgversion="Alpine $GB" --with-as=/usr/bin/$T-as --with-ld=/usr/bin/$T-ld
log gcc-configure-gcc make configure-gcc
grep -q '^gcc_gxx_include_dir_add_sysroot' gcc/Makefile || { echo "gcc/Makefile: no gcc_gxx_include_dir_add_sysroot" >&2; exit 1; }
sed -i -e 's|^gcc_gxx_include_dir *=.*|gcc_gxx_include_dir = $(libsubdir)/$(libsubdir_to_prefix)include/c++/$(version)|'   -e 's|^gcc_gxx_include_dir_add_sysroot *=.*|gcc_gxx_include_dir_add_sysroot = 0|' gcc/Makefile
log gcc make -j"$JOBS" all-gcc all-lto-plugin
L="$R/usr/libexec/gcc/$T/$GB"
mkdir -p "$L"
for b in cc1 cc1plus; do install -m0755 "gcc/$b" "$L/$b"; done
install -m0755 lto-plugin/.libs/liblto_plugin.so "$L/liblto_plugin.so"
strip "$R"/usr/bin/* "$L/cc1" "$L/cc1plus" 2>/dev/null || true
strip --strip-unneeded "$L/liblto_plugin.so"
mkdir -p "$R/lib"
cp -L /lib/ld-musl-x86_64.so.1 "$R/lib/ld-musl-x86_64.so.1"
ln -sf ld-musl-x86_64.so.1 "$R/lib/libc.musl-x86_64.so.1"
for f in "$R"/usr/bin/* "$L"/*; do
  n=$(readelf -d "$f" | awk '/NEEDED/ {print $5}' | tr -d '[]' | grep -vx 'libc.musl-x86_64.so.1' || true)
  [ -z "$n" ] || { echo "$f needs $n" >&2; exit 1; }
done
rm -rf "$R/usr/share" "$R/usr/lib" "$R/usr/include" "$R/usr/$T"
printf 'gcc %s\nbinutils %s\ntarget %s\n' "$GV" "$BV" "$T" > "$R/xtc-version"
find "$R" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
tar -C "$R" --sort=name --owner=0 --group=0 --numeric-owner -czf "$TAR" .
ls -l "$TAR"
