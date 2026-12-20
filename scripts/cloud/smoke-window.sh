#!/usr/bin/env bash
# Runs the windowed smoke test (`vectorfs --smoke-window`, docs/design/m8-windowed-smoke.md)
# under Xvfb on a software GPU, as the Windows and macOS CI steps run it on their desktops. It's
# evidence for agents on Linux, not the Windows gate.
#
#   smoke-window.sh [BINARY [ARGS...]]
#
# BINARY defaults to $CARGO_TARGET_DIR/release/vectorfs (scripts/env.sh sets the directory); build
# it with `cargo build --release -p vfs-app`. ARGS go to the app after --smoke-window. Settings go
# to an empty temporary VFS_CONFIG, so a developer's own aren't read or changed.
#
# Needs xvfb-run and libxkbcommon-x11 (`apt-get install -y xvfb libxkbcommon-x11-0`). Exits with
# the app's code, or 1 if the app exited 0 without printing its smoke-window line to stdout
# exactly once (the log's copy of it isn't counted), or with a new crash report.
set -euo pipefail

bin="${1:-${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR or give the binary}/release/vectorfs}"
shift $(( $# > 0 ? 1 : 0 ))
[[ -x "$bin" ]] || { echo "smoke-window.sh: no binary at $bin" >&2; exit 1; }
command -v xvfb-run > /dev/null || { echo "smoke-window.sh: xvfb-run isn't installed" >&2; exit 1; }

config="$(mktemp -d)"
log="$(mktemp)"
trap 'rm -rf -- "${config:?}" "${log:?}"' EXIT
crashes="$HOME/.local/state/vectorfs"
count_crashes() {
    # The app makes the folder, so before its first run there's none: that's 0 reports.
    [[ -d "$crashes" ]] || { echo 0; return; }
    find "$crashes" -maxdepth 1 -name 'crash-*' 2> /dev/null | wc -l
}
before="$(count_crashes)"

started="$(date +%s.%N)"
set +e
VFS_CONFIG="$config" xvfb-run -a -s "-screen 0 1600x900x24" "$bin" --smoke-window "$@" 2>&1 |
    while IFS= read -r line; do printf '%s %s\n' "$(date +%s.%N)" "$line"; done > "$log"
code="${PIPESTATUS[0]}"
set -e
ended="$(date +%s.%N)"
after="$(count_crashes)"

grep -v -e 'xkbcommon' -e '^[0-9.]* ALSA lib' "$log" | cut -d' ' -f2- | tail -n 20
lines="$(grep -c '^[0-9.]* smoke-window: .* drawn in .*; quitting$' "$log" || true)"
echo "== exit $code, $lines smoke-window line(s), crash reports $before before and $after after"
if [[ "$lines" -ge 1 ]]; then
    at="$(grep -m1 '^[0-9.]* smoke-window: .* drawn in .*; quitting$' "$log" | cut -d' ' -f1)"
    awk -v s="$started" -v a="$at" -v e="$ended" \
        'BEGIN { printf "== %.1f s to the line, %.1f s from the line to the exit\n", a - s, e - a }'
fi
if [[ "$code" -ne 0 ]]; then
    exit "$code"
fi
if [[ "$lines" -ne 1 || "$after" -ne "$before" ]]; then
    exit 1
fi
