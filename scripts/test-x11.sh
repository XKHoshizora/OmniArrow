#!/bin/sh
set -eu
# Keep both displays private. Neither server accepts TCP connections.
case "${1:-}" in
  host)
    shift
    export OA_TEST_HOST="$DISPLAY"
    exec xvfb-run -a -f "$XAUTHORITY" -s "-screen 0 1024x800x24 -nolisten tcp" sh "$0" peer "$@"
    ;;
  peer)
    shift
    export OA_TEST_PEER="$DISPLAY"
    unset WAYLAND_DISPLAY
    if [ "$#" -gt 0 ]; then
      exec "$@" two_virtual_desktops --ignored --nocapture --test-threads=1
    fi
    exec cargo test --locked two_virtual_desktops -- --ignored --nocapture --test-threads=1
    ;;
  *)
    auth=$(mktemp)
    trap 'rm -f "$auth"' EXIT
    xvfb-run -a -f "$auth" -s "-screen 0 1280x720x24 -nolisten tcp" sh "$0" host "$@"
    ;;
esac
