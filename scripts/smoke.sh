#!/usr/bin/env bash
# Starts a built Viper Music, waits for it to settle, and fails if it exited on its own, such as from a
# crash at startup. CI runs it on each platform after the tests. On Linux without a display it runs
# under Xvfb.
#
# Usage: scripts/smoke.sh <path to the app's executable> [seconds to wait, default 15]
set -euo pipefail

app="${1:?Usage: scripts/smoke.sh <path to the executable> [seconds]}"
wait_seconds="${2:-15}"
[[ -x "$app" ]] || { echo "$app is not an executable." >&2; exit 1; }

log="$(mktemp)"
launch=("$app")
if [[ "$(uname -s)" == Linux && -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
  command -v xvfb-run > /dev/null || { echo "xvfb-run is required without a display." >&2; exit 1; }
  launch=(xvfb-run --auto-servernum "$app")
fi

"${launch[@]}" > "$log" 2>&1 &
pid=$!
sleep "$wait_seconds"

if ! kill -0 "$pid" 2> /dev/null; then
  status=0
  wait "$pid" || status=$?
  echo "Viper Music exited within $wait_seconds seconds, with status $status:" >&2
  cat "$log" >&2
  exit 1
fi

echo "Viper Music was still running after $wait_seconds seconds. Its output:"
cat "$log"
# Under xvfb-run the app is a child of $pid, so stop the children first.
pkill -P "$pid" 2> /dev/null || true
kill "$pid" 2> /dev/null || true
wait "$pid" 2> /dev/null || true
