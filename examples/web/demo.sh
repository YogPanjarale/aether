#!/usr/bin/env bash
# The M2 demo, step by step (see "The M2 demo" in DEMO.md at the top of the
# repository): the satellite's telemetry on a web page compiled from Aether.
#
#   bash examples/web/demo.sh                       pauses before each step: press Enter
#   bash examples/web/demo.sh --no-pause --no-live  runs straight through, without the live step
#
# `aether` must be on PATH, or named by $AETHER, and the browser runtime
# built (`cargo build-browser --release`). The live step also needs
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

# Copies the satellite and one web example into a temporary tree with the
# same layout (the dashboard depends on ../../obc), without build output.
copy_examples() {
    local copy="$1" project="$2"
    mkdir -p "$copy/examples/web"
    tar -C "$examples" --exclude=target -cf - obc "web/$project" | tar -C "$copy/examples" -xf -
}

# Makes one mistake in a copy and checks the project:
# reject <title> <project> <file, relative to examples/> <sed expression>.
reject() {
    local title="$1" project="$2" file="$3" edit="$4"
    local copy
    copy="$(mktemp -d)"
    copy_examples "$copy" "$project"
    sed -i "$edit" "$copy/examples/$file"
    echo "-- $title"
    echo
    echo "   $file:"
    diff -U0 "$examples/$file" "$copy/examples/$file" | grep -v '^\(---\|+++\|@@\)'
    echo
    (cd "$copy/examples/web/$project" && run check 2>&1)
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

cd "$here/dashboard"

step "1. One packet, two programs: the page uses the satellite's own Housekeeping"
echo "\$ grep -A1 '^\[dependencies\]' aether.toml"
grep -A1 '^\[dependencies\]' aether.toml
echo
echo "\$ grep -n 'import\|decode(' src/main.ae"
grep -n 'import\|decode(' src/main.ae
echo
run check && echo "(no errors)"

step "2. Three mistakes the compiler rejects before anything runs"
reject "The page reads a field the satellite doesn't send" dashboard web/dashboard/src/main.ae \
    's/panel.samples.set_int(h.samples as Int64)/panel.samples.set_int(h.current as Int64)/'
reject "The battery shown in the wrong unit" dashboard web/dashboard/src/main.ae \
    's/h.battery.value_in(V)/h.battery.value_in(degC)/'
reject "A loop that never gives the page back (the panel example)" panel web/panel/src/main.ae \
    '0,/            button.next_event(.Click).await/{/            button.next_event(.Click).await/d}'

step "3. What the page downloads, and a budget it doesn't fit"
run report size
echo
copy="$(mktemp -d)"
copy_examples "$copy" dashboard
sed -i 's/^download = "64 KiB"/download = "16 KiB"/' "$copy/examples/web/dashboard/aether.toml"
echo "-- The same page with a 16 KiB budget"
echo
diff -U0 aether.toml "$copy/examples/web/dashboard/aether.toml" | grep -v '^\(---\|+++\|@@\)'
echo
(cd "$copy/examples/web/dashboard" && run build --release 2>&1)
rm -rf "$copy"

step "4. Live: the simulated satellite's telemetry on the page"
# Whether something already listens on a local port.
in_use() {
    (echo >"/dev/tcp/127.0.0.1/$1") 2>/dev/null
}

if [ "$live" = 1 ] && { in_use 8000 || in_use 8090; }; then
    echo "Ports 8000 (the page) and 8090 (the simulator's bridge) must be free; one is in use."
    echo "Stop what's using it (another server, or a simulator left running), then run the demo again."
elif [ "$live" = 1 ]; then
    if ! built="$("$aether" build 2>&1)"; then
        echo "$built"
        exit 1
    fi
    # Each in its own process group (`setsid`), so stopping it stops its
    # children too, and never this script.
    setsid python3 -m http.server 8000 --bind 127.0.0.1 >/dev/null 2>&1 &
    server=$!
    sleep 1
    echo "The page: http://localhost:8000/web/ (it says \"no simulator\" and tries every second)"
    open_page "http://localhost:8000/web/"
    read -r -p "   (Enter: start the satellite, with the eclipse script) " _
    (cd "$examples/obc" && exec setsid "$aether" sim --for 600s --bridge 8090 --script test/eclipse.sim >/dev/null 2>&1) &
    sim=$!
    echo "\$ aether sim --for 600s --bridge 8090 --script test/eclipse.sim   (in examples/obc)"
    echo "In ten seconds: the battery sags, faults climb, packet 5 is lost when the link drops."
    echo "Then choose Safe and press Send: the satellite's log on the page says it took the command, and its next packet says Safe."
    read -r -p "   (Enter: stop the satellite and the page's server) " _
    kill -- -"$sim" -"$server" 2>/dev/null
    wait 2>/dev/null
else
    echo "(skipped with --no-live)"
fi

step "5. For people learning the language"
echo "The guide's \"Try it in the browser\" page runs six of these programs beside their source,"
echo "including Corridors, a small first-person maze game written in Aether."
echo "  cd docs && npm install && npm run build && python3 -m http.server -d book"
echo "  then open http://localhost:8000/getting-started/in-the-browser.html"

echo
echo "== Done"
