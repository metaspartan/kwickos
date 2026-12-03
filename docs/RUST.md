# Rust tools

KwickOS tools that start often or run in the background are written in Rust for fast startup, low idle CPU and small memory use.
Each one replaces a former Python script at the same path with the same commands, flags, exit codes and output, so QML front ends
and scripts call them unchanged.

## Layout

Every tool is its own standalone Cargo crate under `src/rust/<tool>/`. There is no workspace file, so crates never share a lock
file or conflict with each other.

| File | Purpose |
|---|---|
| `Cargo.toml` | the crate (edition 2021) |
| `Cargo.lock` | committed, builds use `--locked` |
| `src/` | the code and its `#[cfg(test)]` unit tests with fixture `/proc`, `/sys` and files |
| `install-path` | where the binary goes in the image, one line per binary: `usr/bin/kwick-checksums` (binary named after the crate directory) or `kwick-notes-backend usr/lib/kwick/notes/backend` (binary name, then path) |

Keep dependencies few and well maintained (serde_json, libc, zbus, RustCrypto hashes); vendor nothing.

## Building

`scripts/build-rust.sh <amd64|arm64|riscv64|native|triple> <DESTDIR>` builds every crate in release mode and installs each binary
at its `install-path` inside `DESTDIR`. It runs in the official `rust:1-slim-trixie` image, so binaries link against Debian 13's
glibc. A target other than the host is cross-compiled with Debian's `gcc-<arch>-linux-gnu` linker, which the script installs.
Unless a crate has its own `[profile.release]`, the script builds with `opt-level = 3`, `lto = "thin"`, `codegen-units = 1`,
`panic = "abort"` and stripped symbols; a crate that needs unwinding (for example to catch a panic per request) keeps its own
profile and is only stripped. `scripts/build-rust.sh test` runs `cargo test` for every crate.

```sh
docker run --rm --cpus 6 -e CARGO_BUILD_JOBS=4 -v kwick-cargo:/usr/local/cargo/registry -v "$PWD:/w" -w /w \
  rust:1-slim-trixie nice -n 19 bash scripts/build-rust.sh native out/rust
```

`make rust ARCH=<arch>` does the same into `out/rust-<arch>`. `KWICK_RUST_TARGET` moves the build directory (default
`/tmp/kwick-rust/<crate>`), for example to a Docker volume; `KWICK_RUST_TARGET=crate` builds into each crate's own `target/`,
where the desktop tests also look.

## CI and packaging

Every consumer takes the binaries from `out/rust-<arch>` (or `RUST_OUT`) and stops if they are missing:

* `scripts/mkrootfs.sh` installs `kwick-nix-index` into the base rootfs after its line-ending pass, so `make rust` comes before
  `make rootfs` in `build.yml`, `apple.yml`, `rpi.yml`, `security.yml` and `desktop.yml`.
* `scripts/mkcorepkg.sh` ships `kwick-nix-index` in the per-architecture `kwick-core` (falling back to the rootfs tarball);
  `kwick-update` is architecture-independent and no longer carries it.
* `scripts/mkdesktoppkg.sh` copies the tree, minus `kwick-nix-index` which `kwick-core` owns, into `kwick-desktop` before it runs `kwick-keys generate`.
* `desktop.yml` runs the cargo tests, builds the crates natively into `out/rust-<arch>`, runs the desktop Python tests against
  them and copies them into the desktop image (`--build-context rustout=out/rust-<arch>`).
* `release.yml` cross-builds `out/rust-amd64`, `out/rust-arm64` and `out/rust-riscv64` before `kwick-core` and `kwick-desktop`
  are packed.

## Tests

Cargo unit tests cover parsing and logic. The Python tests in `desktop/tests` run the built binaries as black boxes:
`desktop/tests/rustbin.py` finds a binary in `out/rust` (or `KWICK_RUST_DEST`), `KWICK_RUST_BIN`, `CARGO_TARGET_DIR` or the crate's
`target/`, and the tests skip when it is not built.
