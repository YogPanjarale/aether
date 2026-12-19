#!/usr/bin/env bash
# Runs an unpacked release away from Cargo's build folder: copies it to a
# temporary folder, hides the AETHER_RT_* variables, and checks, simulates
# and builds small programs with it.
#
#   dist/smoke.sh <unpacked release folder>
set -euo pipefail
src=$(cd "$1" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp -r "$src" "$tmp/aether"
cd "$tmp"
unset AETHER_RT_LIB AETHER_RT_OS_LIB AETHER_RT_WASM_LIB AETHER_RT_RP2040_LIB AETHER_RT_WINDOWS_LIB
unset AETHER_LLD AETHER_LLD_LINK AETHER_WASM_LD AETHER_MUSL_DIR AETHER_CC
# Only the system's own folders: no Homebrew linkers, no Rust toolchain.
export PATH=/usr/bin:/bin
for t in ld.lld lld-link wasm-ld rustc cargo; do
    if command -v $t >/dev/null; then echo "note: $t is on PATH at $(command -v $t)"; fi
done
aether=./aether/bin/aether

cat > sat.ae <<'AE'
@profile(realtime)
system Sat {
    task tick every 10 ms {
        log.info("tick")
    }
}
AE
cat > native.ae <<'AE'
@profile(native)
system Hello {
    async task main {
        log.info("hello from a release")
    }
}
AE
cat > page.ae <<'AE'
@profile(wasm_browser)
system Page {
    async task main {
        log.info("hello from a page")
    }
}
AE

# Each check stops the script if it fails.
check() {
    local what=$1
    shift
    if "$@"; then echo "ok: $what"; else echo "FAILED: $what"; exit 1; fi
}
has() { grep -q "$1" <<<"$2"; }

$aether --version
check "check" $aether check sat.ae
out=$($aether sim --for 25ms sat.ae)
check "sim" has "tick" "$out"
$aether build --out-dir out native.ae >/dev/null
out=$(./out/native)
check "native build and run" has "hello from a release" "$out"
$aether build --out-dir web page.ae >/dev/null
check "web page" test -f web/page.wasm
if [ -d aether/lib/aether/windows-x86_64 ]; then
    $aether build --target windows --out-dir win native.ae >/dev/null
    check "windows build" test -f win/native.exe
fi
cp -r "$src/../../../examples/shrike/blink" blink 2>/dev/null || true
if [ -f blink/src/main.ae ]; then
    $aether build --out-dir blink/out blink/src/main.ae >/dev/null
    check "rp2040 build" test -f blink/out/main.uf2
fi
check "native program is static" sh -c "file out/native | grep -q 'statically linked'"
echo "smoke test passed"
