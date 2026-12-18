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

echo "building the compiler and the runtimes ($version)"
cargo build -q --release -p aether
cargo build -q --release -p aether_rt                  # the simulator's
cargo build-os -q --release
cargo build-browser -q --release
cargo build-rp2040 -q --release
have_windows=0
if rustup target list --installed 2>/dev/null | grep -q x86_64-pc-windows-msvc; then
    cargo build-windows -q --release
    have_windows=1
fi

rm -rf "$out"
mkdir -p "$out/bin" "$out/lib/aether"/{sim,linux-x86_64,wasm32,rp2040}
cp "$target_dir/release/aether" "$out/bin/"
cp "$target_dir/release/libaether_rt.a" "$out/lib/aether/sim/"
cp "$target_dir/x86_64-unknown-linux-gnu/release/libaether_rt.a" "$out/lib/aether/linux-x86_64/"
cp "$target_dir/wasm32-unknown-unknown/release/libaether_rt.a" "$out/lib/aether/wasm32/"
cp "$target_dir/thumbv6m-none-eabi/release/libaether_rt.a" "$out/lib/aether/rp2040/"
if [ $have_windows = 1 ]; then
    mkdir -p "$out/lib/aether/windows-x86_64"
    cp "$target_dir/x86_64-pc-windows-msvc/release/aether_rt.lib" "$out/lib/aether/windows-x86_64/"
fi
cp LICENSE* README.md "$out/" 2>/dev/null || true
strip "$out/bin/aether" 2>/dev/null || true

dist/smoke.sh "$out"

if [ "${1:-}" != "--no-tar" ]; then
    tar -C dist/out -cJf "dist/out/$name.tar.xz" "$name"
    echo "wrote dist/out/$name.tar.xz ($(du -h "dist/out/$name.tar.xz" | cut -f1))"
fi
