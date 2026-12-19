#!/bin/sh
# Build the X11 desktop bundle. GL, X11 and fonts are loaded from the host.
set -eu
case "${1:-}" in
  arm64)
    triple=aarch64-unknown-linux-gnu
    set -- qemu-aarch64-static -cpu cortex-a53 -L "${OA_CROSS_ROOT:-/usr}/aarch64-linux-gnu"
    ;;
  armhf)
    triple=armv7-unknown-linux-gnueabihf
    set -- qemu-arm-static -cpu cortex-a7 -L "${OA_CROSS_ROOT:-/usr}/arm-linux-gnueabihf"
    ;;
  amd64) triple=x86_64-unknown-linux-gnu; set -- ;;
  *) echo "Usage: sh scripts/build-linux.sh arm64|armhf|amd64" >&2; exit 2 ;;
esac
rustup target add "$triple"
cargo clippy --target "$triple" --locked --all-targets -- -D warnings
report=$(mktemp)
trap 'rm -f "$report"' EXIT
cargo zigbuild --release --locked --target "$triple.2.28" --tests --message-format=json-render-diagnostics > "$report"
tests=$(python3 -c '
import json, sys
program, = (a["executable"] for a in map(json.loads, sys.stdin)
            if a.get("executable") and a["profile"]["test"] and a["target"]["name"] == "omniarrow")
print(program)
' < "$report")
"$@" "$tests" --test-threads=1
sh scripts/test-x11.sh "$@" "$tests"
if [ "$triple" = x86_64-unknown-linux-gnu ]; then
    python3 scripts/interop.py "$tests" "$tests"
fi
cargo zigbuild --release --locked --target "$triple.2.28"
binary="${CARGO_TARGET_DIR:-target}/$triple/release/omniarrow"
env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 xvfb-run -a python3 scripts/smoke.py "$binary" "$@"
python3 scripts/package.py --deb "$triple" "$binary"
