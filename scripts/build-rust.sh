#!/bin/bash
set -euo pipefail
export LC_ALL=C.UTF-8
HERE=$(cd "$(dirname "$0")" && pwd)
SRC=${RUST_SRC:-$HERE/../src/rust}
MODE=build
if [ "${1:-}" = test ]; then MODE=test; shift; fi
case "${1:-}" in
  ""|native) T=$(rustc -vV | sed -n 's/^host: //p') ;;
  amd64|x86_64) T=x86_64-unknown-linux-gnu ;;
  arm64|aarch64) T=aarch64-unknown-linux-gnu ;;
  riscv64) T=riscv64gc-unknown-linux-gnu ;;
  *-*) T=$1 ;;
  *) echo "usage: build-rust.sh [test] <amd64|arm64|riscv64|triple> [DESTDIR]" >&2; exit 2 ;;
esac
DEST=${2:-}
[ "$MODE" = test ] || [ -n "$DEST" ] || { echo "usage: build-rust.sh <amd64|arm64|riscv64|triple> DESTDIR" >&2; exit 2; }
HOST=$(rustc -vV | sed -n 's/^host: //p')
D=$(dpkg --print-architecture)
PROFILE="CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_DEBUG=false"
export CARGO_PROFILE_RELEASE_STRIP=true
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-$(nproc)} CARGO_TERM_COLOR=never
if [ "$T" != "$HOST" ]; then
  [ "$MODE" = build ] || { echo "build-rust.sh test runs natively only" >&2; exit 2; }
  case $T in
    x86_64-unknown-linux-gnu) G=x86-64-linux-gnu D=amd64 ;;
    aarch64-unknown-linux-gnu) G=aarch64-linux-gnu D=arm64 ;;
    riscv64gc-unknown-linux-gnu) G=riscv64-linux-gnu D=riscv64 ;;
    *) echo "no cross linker known for $T" >&2; exit 2 ;;
  esac
  rustup target list --installed | grep -qx "$T" || rustup target add "$T"
  if ! command -v "$G-gcc" >/dev/null; then
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends "gcc-$G" "libc6-dev-$D-cross" >/dev/null
  fi
  V=$(echo "$T" | tr 'a-z-' 'A-Z_')
  export "CARGO_TARGET_${V}_LINKER=$G-gcc"
fi
case $D in
  amd64) M=x86_64-linux-gnu ;;
  arm64) M=aarch64-linux-gnu ;;
  riscv64) M=riscv64-linux-gnu ;;
  *) M=$(gcc -dumpmachine 2>/dev/null || echo unknown) ;;
esac
SYSDEPS=$(cat "$SRC"/*/build-deps 2>/dev/null | tr -s ' \n' '  ' || true)
if [ -n "${SYSDEPS// /}" ]; then
  if [ "$D" != "$(dpkg --print-architecture)" ]; then
    dpkg --print-foreign-architectures | grep -qx "$D" || dpkg --add-architecture "$D"
    want="pkg-config"
    for p in $SYSDEPS; do want="$want $p:$D"; done
    export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/$M/pkgconfig:/usr/share/pkgconfig PKG_CONFIG_SYSROOT_DIR=/
  else
    want="pkg-config $SYSDEPS"
  fi
  missing=
  for p in $want; do dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing="$missing $p"; done
  if [ -n "$missing" ]; then
    echo "installing build dependencies:$missing"
    apt-get update -qq
    DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends $missing >/dev/null
  fi
fi
TD=${KWICK_RUST_TARGET:-${TMPDIR:-/tmp}/kwick-rust}
n=0
for m in "$SRC"/*/Cargo.toml; do
  [ -f "$m" ] || continue
  dir=$(dirname "$m"); name=$(basename "$dir")
  if [ "$TD" = crate ]; then td=$dir/target; else td=$TD/$name; fi
  if [ "$MODE" = test ]; then
    echo "== cargo test $name"
    cargo test --locked --manifest-path "$m" --target-dir "$td"
    n=$((n + 1))
    continue
  fi
  [ -s "$dir/install-path" ] || { echo "$name: missing install-path" >&2; exit 1; }
  if grep -q '^\[profile\.release\]' "$m"; then prof=; else prof=$PROFILE; fi
  env $prof cargo build --release --locked --target "$T" --manifest-path "$m" --target-dir "$td"
  while read -r a b; do
    [ -n "$a" ] || continue
    if [ -n "${b:-}" ]; then bin=$a dst=$b; else bin=$name dst=$a; fi
    install -D -m 755 "$td/$T/release/$bin" "$DEST/${dst#/}"
    echo "$name: $bin -> /${dst#/}"
  done < "$dir/install-path"
  n=$((n + 1))
done
[ "$n" -gt 0 ] || { echo "no crates under $SRC" >&2; exit 1; }
