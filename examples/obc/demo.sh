#!/usr/bin/env bash
# The M1 demo, step by step (see DEMO.md at the top of the repository).
#
#   bash examples/obc/demo.sh             pauses before each step: press Enter
#   bash examples/obc/demo.sh --no-pause  runs straight through
#
# (`bash` because the repository may not record the executable bit.)
#
# `aether` must be on PATH, or named by $AETHER. Each mistake is made in a
# temporary copy of the program, so the real one is never changed. Needs
# bash, GNU sed and diff.
set -u

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
aether="${AETHER:-aether}"
pause=1
if [ "${1:-}" = "--no-pause" ]; then
    pause=0
fi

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

# Makes one mistake in a copy of the program and checks it:
# reject <title> <sed expression>.
reject() {
    local title="$1" edit="$2"
    local copy
    copy="$(mktemp -d)"
    cp -r "$here/aether.toml" "$here/src" "$copy/"
    sed -i "$edit" "$copy/src/main.ae"
    echo "-- $title"
    echo
    # The change, without diff's headers.
    diff -U0 "$here/src/main.ae" "$copy/src/main.ae" | grep -v '^\(---\|+++\|@@\)'
    echo
    (cd "$copy" && run check 2>&1)
    rm -rf "$copy"
    echo
}

cd "$here"

step "1. The program passes every check, and the compiler reports its memory and timing"
run check && echo "(no errors)"
echo
run report memory
echo
run report schedule

step "2. Ten simulated seconds on SimSat: telemetry reaches the ground station"
run sim

step "3. An eclipse: the battery sags, the link drops for a second, the ADC fails"
echo "\$ aether sim --script test/eclipse.sim | grep -v 'LowBattery, ignored'"
echo "(health_check raises PowerFault.LowBattery every 100 ms from 5.6 s; those lines are left out)"
"$aether" sim --script test/eclipse.sim | grep -v 'LowBattery, ignored'

step "4. Four one-line mistakes the compiler rejects before the program runs"
reject "Two tasks own the ADC" \
    's/^        on fault ignore$/        owns adc = board.adc1\n        on fault ignore/'
reject "A real-time task can block: the readings channel waits when full" \
    's/channel readings: Channel<Reading, capacity = 16, overflow = drop_oldest>/channel readings: Channel<Reading, capacity = 16, overflow = block>/'
reject "Volts added to degrees" \
    's/if r.battery < 3.3 V {/if r.battery + r.temp < 3.3 V {/'
reject "A deadline the schedule can't meet" \
    's/task sample every 100 ms deadline 20 ms priority 3/task sample every 100 ms deadline 1 ms priority 3/'

step "5. Three more: a frame used after it was sent, the wrong message type, a pool over budget"
reject "Use after send" \
    '/if let Err(Full(_)) = frames.tx.send(frame) {/{n;n;s/$/\n        frame.len = 0/}'
reject "The wrong message type" \
    's/to_health.tx.send(r)/to_health.tx.send(r.temp)/'
reject "A pool over the memory budget" \
    's/pool frame_pool: Pool<TelemetryFrame, 32>/pool frame_pool: Pool<TelemetryFrame, 64>/'

echo "== Done"
