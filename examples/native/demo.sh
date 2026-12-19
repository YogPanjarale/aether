#!/usr/bin/env bash
# The M3 demo, step by step (see "The M3 demo" in DEMO.md at the top of the
# repository): a ground station written in Aether, between the simulated
# satellite and the M2 dashboard.
#
#   bash examples/native/demo.sh                       pauses before each step: press Enter
#   bash examples/native/demo.sh --no-pause --no-live  runs straight through, without the live step
#
# `aether` must be on PATH, or named by $AETHER, with the runtimes built
# (`cargo build-os` and `cargo build-browser`). The live step also needs
# python3 and a browser. Each mistake is made in a temporary copy, so the
# real programs are never changed. Needs bash, GNU sed, tar and diff.
set -u

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
examples="$(cd "$here/.." && pwd)"
aether="${AETHER:-aether}"
pause=1
live=1
for arg in "$@"; do
    case "$arg" in
        --no-pause) pause=0 ;;
        --no-live) live=0 ;;
        *) echo "unknown option $arg; options: --no-pause --no-live" >&2; exit 2 ;;
    esac
done

step() {
    echo
    echo "== $1"
    if [ "$pause" = 1 ]; then
        read -r -p "   (Enter) " _
    fi
    echo
}

# Shows a command, runs it, and shows its exit code if it failed.
run() {
    echo "\$ aether $*"
    "$aether" "$@"
    local code=$?
    if [ "$code" != 0 ]; then
        echo "(exit code $code)"
    fi
}

# Makes one mistake in a copy of the satellite and the ground station and
# checks a project: reject <title> <project dir, relative to examples/>
# <file, relative to examples/> <sed expression>.
reject() {
    local title="$1" project="$2" file="$3" edit="$4"
    local copy
    copy="$(mktemp -d)"
    mkdir -p "$copy/examples/native"
    tar -C "$examples" --exclude=target -cf - obc native/ground | tar -C "$copy/examples" -xf -
    sed -i "$edit" "$copy/examples/$file"
    echo "-- $title"
    echo
    echo "   $file:"
    diff -U0 "$examples/$file" "$copy/examples/$file" | grep -v '^\(---\|+++\|@@\)'
    echo
    (cd "$copy/examples/$project" && run check 2>&1)
    rm -rf "$copy"
    echo
}

# Opens a page in the presenter's browser: Windows from WSL, Linux, macOS.
open_page() {
    if command -v cmd.exe >/dev/null 2>&1; then
        cmd.exe /c start "$1" 2>/dev/null
    elif command -v xdg-open >/dev/null 2>&1; then
        xdg-open "$1" >/dev/null 2>&1
    elif command -v open >/dev/null 2>&1; then
        open "$1"
    else
        echo "(open $1 in a browser)"
    fi
}

cd "$here/ground"

step "1. One packet, three programs: the ground station uses the satellite's own Housekeeping"
echo "\$ grep -A1 '^\[dependencies\]' aether.toml"
grep -A1 '^\[dependencies\]' aether.toml
echo
echo "\$ grep -n '^import\|decode(\|fn stored' src/main.ae"
grep -n '^import\|decode(\|fn stored' src/main.ae
echo
run check && echo "(no errors)"

step "2. Three mistakes the compiler rejects before anything runs"
reject "Counting a packet as stored before it's on disk" native/ground native/ground/src/main.ae \
    's/Ok(durable) => stored(seq, durable),/Ok(durable) => stored(seq, pending),/'
reject "A temperature taken as a voltage" native/ground native/ground/src/main.ae \
    's/            let temp = h.temp$/            let temp: Volt = h.temp/'
reject "The satellite opening a socket" obc obc/src/main.ae \
    '0,/^import /s/^import /import net.tcp\nimport /'

step "3. What the ground station takes on trust"
run report assumptions

step "4. Live: satellite, ground station and dashboard"
# Whether something already listens on a local port.
in_use() {
    (echo >"/dev/tcp/127.0.0.1/$1") 2>/dev/null
}

if [ "$live" = 1 ] && { in_use 8000 || in_use 8090 || in_use 8091; }; then
    echo "Ports 8000 (the page), 8090 (the ground station) and 8091 (the satellite's link) must be free; one is in use."
    echo "Stop what's using it (another server, or a simulator left running), then run the demo again."
elif [ "$live" = 1 ]; then
    for dir in "$here/ground" "$examples/web/dashboard"; do
        if ! built="$(cd "$dir" && "$aether" build 2>&1)"; then
            echo "$built"
            exit 1
        fi
    done
    # The archive goes in a directory of its own.
    work="$(mktemp -d)"
    station() {
        (cd "$work" && exec setsid "$here/ground/target/host/debug/ground") &
        ground=$!
    }
    # Each in its own process group (`setsid`), so stopping it stops its
    # children too, and never this script.
    (cd "$examples/web/dashboard" && exec setsid python3 -m http.server 8000 --bind 127.0.0.1 >/dev/null 2>&1) &
    server=$!
    (cd "$examples/obc" && exec setsid "$aether" sim --for 600s --link 8091 --script test/eclipse.sim >/dev/null 2>&1) &
    sim=$!
    echo "\$ aether sim --for 600s --link 8091 --script test/eclipse.sim   (in examples/obc)"
    echo "\$ target/host/debug/ground   (in $work)"
    station
    sleep 1
    echo "The page: http://localhost:8000/web/"
    open_page "http://localhost:8000/web/"
    echo "The ground station's lines show each packet received, then stored. On the page, the battery sags and packet 5 is lost."
    echo "Choose Safe and press Send: the command goes through the ground station, and the satellite's next packet says Safe."
    read -r -p "   (Enter: stop the ground station) " _
    kill -- -"$ground" 2>/dev/null
    wait "$ground" 2>/dev/null
    echo "The page says \"disconnected\". The archive keeps what was stored:"
    ls -l "$work/telemetry.ccsds"
    read -r -p "   (Enter: start it again) " _
    station
    read -r -p "   (Enter: stop everything) " _
    kill -- -"$ground" -"$sim" -"$server" 2>/dev/null
    wait 2>/dev/null
    rm -rf "$work"
else
    echo "(skipped with --no-live)"
fi

echo
echo "== Done"
