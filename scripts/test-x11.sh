#!/bin/sh
set -eu
# All displays are private to the test run. Keep each one alive
# between tests so a new client cannot race a reset after the last one exits.
case "${1:-}" in
  host)
    shift
    export OA_TEST_HOST="$DISPLAY"
    exec xvfb-run -a -f "$XAUTHORITY" -s "-screen 0 1024x800x24 -nolisten tcp -noreset" sh "$0" peer "$@"
    ;;
  peer)
    shift
    export OA_TEST_PEER="$DISPLAY"
    exec xvfb-run -a -f "$XAUTHORITY" -s "-screen 0 1440x900x24 -nolisten tcp -noreset" sh "$0" third "$@"
    ;;
  third)
    shift
    export OA_TEST_THIRD="$DISPLAY"
    exec xvfb-run -a -f "$XAUTHORITY" -s "-screen 0 1920x1700x24 -nolisten tcp -noreset" sh "$0" monitors "$@"
    ;;
  monitors)
    shift
    export OA_TEST_MONITORS="$DISPLAY"
    export DISPLAY="$OA_TEST_THIRD"
    unset WAYLAND_DISPLAY
    export XDG_SESSION_TYPE=x11
    if [ "$#" -gt 0 ]; then
      exec "$@" three_virtual_desktops --ignored --nocapture --test-threads=1
    fi
    exec cargo test --locked three_virtual_desktops -- --ignored --nocapture --test-threads=1
    ;;
  *)
    auth=$(mktemp)
    trap 'rm -f "$auth"' EXIT
    xvfb-run -a -f "$auth" -s "-screen 0 1280x720x24 -nolisten tcp -noreset" sh "$0" host "$@"
    ;;
esac
