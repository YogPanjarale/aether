#!/usr/bin/env bash
# Builds a release archive (DISTRIBUTION.md): the compiler and every
# runtime, laid out so the unpacked folder works with no Rust installed.
#
#   dist/build.sh            build dist/out/aether-<version>-linux-x86_64.tar.xz
#   dist/build.sh --no-tar   only the folder, for testing
#
# Then it runs the unpacked compiler away from Cargo's build folder
# (dist/smoke.sh), to show it finds everything next to itself.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
target_dir=${CARGO_TARGET_DIR:-target}
name="aether-$version-linux-x86_64"
out="dist/out/$name"

musl=x86_64-unknown-linux-musl
echo "building the compiler and the runtimes ($version)"
# The compiler with lld inside (DEVELOPING.md says how to build lld's
# libraries), so users need no linker.
cargo build -q --release -p aether --features bundled-lld
# The simulator's runtime for musl, in its own folder so it doesn't replace
# the native one, which is also built for musl.
CARGO_TARGET_DIR="$target_dir/sim-musl" cargo build -q --release -p aether_rt --target $musl
cargo build-os -q --release
cargo build-browser -q --release
cargo build-rp2040 -q --release
cargo build-windows -q --release

rm -rf "$out"
mkdir -p "$out/bin" "$out/lib/aether"/{sim,linux-x86_64,musl,wasm32,rp2040}
cp "$target_dir/release/aether" "$out/bin/"
cp "$target_dir/sim-musl/$musl/release/libaether_rt.a" "$out/lib/aether/sim/"
cp "$target_dir/$musl/release/libaether_rt.a" "$out/lib/aether/linux-x86_64/"
# musl's C library and start-up files, from Rust's musl target: programs
# link statically against them.
selfc="$(rustc --print sysroot)/lib/rustlib/$musl/lib/self-contained"
cp "$selfc"/{crt1.o,crti.o,crtn.o,crtbegin.o,crtend.o,libc.a,libunwind.a} "$out/lib/aether/musl/"
cp "$target_dir/wasm32-unknown-unknown/release/libaether_rt.a" "$out/lib/aether/wasm32/"
cp "$target_dir/thumbv6m-none-eabi/release/libaether_rt.a" "$out/lib/aether/rp2040/"
mkdir -p "$out/lib/aether/windows-x86_64/mingw"
cp "$target_dir/x86_64-pc-windows-gnu/release/libaether_rt.a" "$out/lib/aether/windows-x86_64/"
# MinGW-w64's start-up object, C runtime and import libraries, as Rust
# ships them for windows-gnu (DEVELOPING.md says where they come from).
mingw="$(ls -d "$HOME"/.cache/aether-mingw/rust-mingw-*/rust-mingw/lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained | head -1)"
cp "$(rustc --print sysroot)/lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained/crt2.o" "$out/lib/aether/windows-x86_64/mingw/"
for f in $(sed -n '/^pub const MINGW_FILES/,/^];/p' compiler/aether_llvm/src/link.rs | grep -o '"lib[^"]*"' | tr -d '"'); do
    cp "$mingw/$f" "$out/lib/aether/windows-x86_64/mingw/"
done
cp "$mingw/../../bin/self-contained/GCC-WARNING.txt" "$out/lib/aether/windows-x86_64/mingw/" 2>/dev/null || true

cp LICENSE* README.md "$out/" 2>/dev/null || true
strip "$out/bin/aether" 2>/dev/null || true
# The runtimes' debug sections; programs still link and run the same.
for a in "$out"/lib/aether/{sim,linux-x86_64,windows-x86_64,wasm32,rp2040}/*.a; do
    llvm-strip --strip-debug "$a" 2>/dev/null || strip --strip-debug "$a" 2>/dev/null || true
done

dist/smoke.sh "$out"

if [ "${1:-}" != "--no-tar" ]; then
    tar -C dist/out -cJf "dist/out/$name.tar.xz" "$name"
    echo "wrote dist/out/$name.tar.xz ($(du -h "dist/out/$name.tar.xz" | cut -f1))"
fi
