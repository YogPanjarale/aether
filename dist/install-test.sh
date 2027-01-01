#!/bin/sh
# Tests dist/install.sh offline: small made-up releases served from file://
# URLs, and stand-ins for `uname`, `getconf` and `ldd` on PATH. It changes
# nothing outside its own temporary folder. Needs curl and xz.
#
#   dist/install-test.sh           run with sh
#   dist/install-test.sh dash      run the installer with another shell
set -eu
cd "$(dirname "$0")/.."
script=$(pwd)/dist/install.sh
shell=${1:-sh}
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
platform=linux-x86_64

# release <version> [script]: an archive whose `aether` is a small script.
release() {
    name="aether-$1-$platform"
    mkdir -p "$t/src/$name/bin" "$t/dl/v$1"
    printf '#!/bin/sh\n%s\n' "${2:-echo \"aether $1\"}" >"$t/src/$name/bin/aether"
    chmod +x "$t/src/$name/bin/aether"
    tar -C "$t/src" -cJf "$t/dl/v$1/$name.tar.xz" "$name"
    (cd "$t/dl/v$1" && sha256sum "$name.tar.xz" >"$name.tar.xz.sha256")
}

# stub <name> <script>: a command the installer finds before the real one.
stub() {
    printf '#!/bin/sh\n%s\n' "$2" >"$t/stubs/$1"
    chmod +x "$t/stubs/$1"
}
platform_stubs() {
    stub uname 'case "$1" in -m) echo x86_64 ;; *) echo Linux ;; esac'
    stub getconf 'echo "glibc 2.39"'
    stub sudo 'touch "'"$t"'/sudo-ran"'
    rm -f "$t/stubs/ldd"
}

# run [args]: runs the installer as `curl ... | sh` does. Sets out, status.
run() {
    status=0
    out=$(PATH="$t/stubs:$PATH" HOME="$t/user" AETHER_HOME="$home" AETHER_VERSION="$version" \
        AETHER_BASE_URL="$base" AETHER_API_URL="$api" AETHER_FEED_URL="$feed" \
        "$shell" -s -- "$@" <"$script" 2>&1) || status=$?
}

fail() {
    printf 'FAILED: %s\n--- exit %s, output:\n%s\n' "$1" "$status" "$out"
    exit 1
}
ok() { echo "ok: $1"; }
# expect <what> <status> <text in the output>
expect() {
    [ "$status" -eq "$2" ] || fail "$1"
    case "$out" in *"$3"*) ;; *) fail "$1 (no \"$3\")" ;; esac
}
current_is() { [ "$(readlink "$home/current")" = "versions/aether-$2-$platform" ] || fail "$1: current"; }
no_leftovers() { [ -z "$(find "$home" -maxdepth 1 -name '.install.*')" ] || fail "$1: temporary files left"; }
untouched() { [ ! -e "$home" ] || fail "$1: made $home"; }
defaults() {
    home="$t/my home"
    version=
    base="file://$t/dl"
    api="file://$t/releases.json"
    feed="file://$t/releases.atom"
    platform_stubs
}

mkdir "$t/stubs" "$t/user"
release 0.1.0
release 0.2.0
# As GitHub sends them: newest first, a release with no archive for this
# platform at the top, and an archive's URL in a release's text.
cat >"$t/releases.json" <<JSON
[
  { "tag_name": "v0.3.0", "prerelease": true, "assets": [
      { "browser_download_url": "https://x/v0.3.0/aether-0.3.0-macos-arm64.tar.xz" } ],
    "body": "curl -LO https://x/v9.9.9/aether-9.9.9-$platform.tar.xz\r\n" },
  { "tag_name": "v0.2.0", "prerelease": true, "assets": [
      { "browser_download_url": "https://x/v0.2.0/aether-0.2.0-$platform.tar.xz" },
      { "browser_download_url": "https://x/v0.2.0/aether-0.2.0-$platform.tar.xz.sha256" } ] },
  { "tag_name": "v0.1.0", "prerelease": true, "assets": [
      { "browser_download_url": "https://x/v0.1.0/aether-0.1.0-$platform.tar.xz" } ] }
]
JSON
cat >"$t/releases.atom" <<'ATOM'
<link rel="alternate" type="text/html" href="https://x/releases"/>
<link rel="alternate" type="text/html" href="https://x/releases/tag/v0.1.0"/>
ATOM

defaults
run --help
expect "--help" 0 "AETHER_VERSION"
untouched "--help"
run --nope
expect "an unknown option" 1 "unknown option: --nope"
ok "options"

run
expect "a fresh install" 0 "export PATH=\"$home/current/bin:\$PATH\""
current_is "a fresh install" 0.2.0
no_leftovers "a fresh install"
[ "$("$home/current/bin/aether" --version)" = "aether 0.2.0" ] || fail "the installed compiler runs"
[ -z "$(ls -A "$t/user")" ] || fail "nothing written to HOME"
ok "a fresh install, in a folder with a space"

base="file://$t/nowhere"
touch "$home/mine"
run
expect "a second run" 0 "Aether 0.2.0 is already in"
current_is "a second run" 0.2.0
ok "a second run downloads nothing"

base="file://$t/dl"
version=v0.1.0
run
expect "AETHER_VERSION" 0 "aether 0.1.0"
current_is "AETHER_VERSION" 0.1.0
[ -d "$home/versions/aether-0.2.0-$platform" ] && [ -f "$home/mine" ] || fail "other files kept"
ok "two versions side by side"

release 0.4.0
printf 'x' >>"$t/dl/v0.4.0/aether-0.4.0-$platform.tar.xz"
version=0.4.0
run
expect "a tampered archive" 1 "checksum is wrong"
[ ! -e "$home/versions/aether-0.4.0-$platform" ] || fail "a tampered archive was installed"
current_is "a tampered archive" 0.1.0
no_leftovers "a tampered archive"
echo "<html>" >"$t/dl/v0.4.0/aether-0.4.0-$platform.tar.xz.sha256"
run
expect "a bad checksum file" 1 "doesn't hold a SHA-256"
ok "a wrong checksum is refused"

version=7.7.7
run
expect "a missing version" 1 "can't download"
no_leftovers "a missing version"
version=../../x
run
expect "a bad version" 1 "isn't a version"
version=0.1/../x
run
expect "a bad version" 1 "isn't a version"
ok "missing and malformed versions"

release 0.5.0 'echo "aether: error while loading shared libraries: libxml2.so.2" >&2; exit 127'
version=0.5.0
stub ldd 'echo "	libxml2.so.2 => not found"; echo "	libc.so.6 => /lib/libc.so.6 (0x0)"'
run
expect "missing libraries" 1 "sudo apt install libffi8 libzstd1 libxml2"
expect "missing libraries" 1 "  libxml2.so.2"
current_is "missing libraries" 0.1.0
[ ! -e "$t/sudo-ran" ] || fail "sudo was run"
ok "missing libraries: the apt line, and current unchanged"

defaults
home="$t/feed"
api="file://$t/no-such-file"
run
expect "the Atom feed" 0 "aether 0.1.0"
home="$t/none"
feed=$api
run
expect "no list of releases" 1 "can't find the newest release"
untouched "no list of releases"
ok "the newest version: from the API, else the feed, else an error"

defaults
home="$t/theirs"
mkdir -p "$home/current"
run
expect "a folder named current" 1 "didn't make it"
[ -d "$home/current" ] && [ ! -e "$home/versions" ] || fail "a folder named current was changed"
rmdir "$home/current"
ln -s /somewhere "$home/current"
run
expect "someone's link named current" 1 "didn't make"
[ "$(readlink "$home/current")" = /somewhere ] || fail "someone's link was changed"
ok "a \`current\` it didn't make is left alone"

defaults
home="$t/refused"
refuse() {
    run
    expect "$1" 1 "$2"
    untouched "$1"
}
stub getconf 'echo "glibc 2.35"'
refuse "glibc 2.35" "has glibc 2.35, and the compiler needs 2.39"
stub getconf 'exit 1'
stub ldd 'echo "ldd (Ubuntu GLIBC 2.31-0ubuntu9) 2.31"'
refuse "glibc 2.31, from ldd" "has glibc 2.31"
stub ldd 'echo "musl libc (x86_64)" >&2; echo "Version 1.2.5" >&2; exit 1'
refuse "musl" "can't find glibc"
platform_stubs
stub getconf 'echo "glibc 3.0"'
version=0.1.0
home="$t/glibc3"
run
expect "glibc 3.0" 0 "aether 0.1.0"
home="$t/refused"
platform_stubs
stub uname 'case "$1" in -m) echo arm64 ;; *) echo Darwin ;; esac'
refuse "macOS" "isn't available for macOS yet"
stub uname 'case "$1" in -m) echo x86_64 ;; *) echo MINGW64_NT-10.0 ;; esac'
refuse "Windows" "wsl --install -d Ubuntu-24.04"
stub uname 'case "$1" in -m) echo aarch64 ;; *) echo Linux ;; esac'
refuse "Linux on ARM" "on aarch64"
ok "unsupported systems are refused before anything is made"

# Cut off anywhere before the last line, the script must do nothing.
defaults
home="$t/cut"
whole=$script
size=$(($(wc -c <"$whole") - 12))
script="$t/cut.sh"
n=1
while [ "$n" -lt "$size" ]; do
    head -c "$n" "$whole" >"$script"
    run
    untouched "cut off after $n bytes"
    case "$out" in *Downloading* | *Installed*) fail "cut off after $n bytes" ;; esac
    n=$((n + 101))
done
head -c "$size" "$whole" >"$script"
run
untouched "cut off before the last line"
ok "a cut-off script does nothing"

echo "install test passed"
