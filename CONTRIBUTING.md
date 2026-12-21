# Contributing to Omni Arrow

Start with the [architecture](docs/architecture.md) and [safety notes](SECURITY.md). The Rust application has a native eframe desktop window and an optional React and TypeScript maintenance console. Keep the input path independent of the user interface and avoid recording any real input during debugging.

## Local checks

Use current stable Rust with rustfmt and Clippy, the platform linker and C/C++ toolchain, Node.js 22.12+ and npm. Check the [AWS-LC build prerequisites](https://aws.github.io/aws-lc-rs/requirements/index.html) for the target, including CMake or NASM when needed. Python 3.11+ is useful for packaging and smoke tests. Run these commands from the repository root.

```sh
npm ci --prefix web
npm run check --prefix web
npm run build --prefix web
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Run the web build **before** compiling Rust whenever changing icons or the console. Cargo embeds the last completed `web/dist` and `web/dist-native`. Both lockfiles belong in version control. Run `npm run format --prefix web` to format the console.

Desktop tests use an inert adapter and local egui pointer events. On Windows, run `python scripts/test_window_windows.py target/release/omniarrow.exe` in an interactive session to exercise the close button, tray restore and quit on disposable profiles. For screenshots, build with `--features ui-preview`, set `OA_PREVIEW` to `desktop`, `empty`, `desktop-dark`, `desktop-close`, `single-ultrawide`, `single-receiver`, `single-focused` or `small-full` and set `OA_PREVIEW_TO` to a new PNG path. Run the preview with `--config-dir` pointing at an empty temporary directory. Leave this feature off in all distributions.

Use `cargo test --locked desktop::board::links` for board geometry and animation checks. The tests sample egui shapes at known times to check both travel directions, the steady state, reduced motion and disconnects without a screen recorder. Set `OA_PREVIEW_LANG` to `en`, `zh` or `ja` for the sample screenshots. The preview freezes motion so that two captures are comparable.

### Languages and first-run experience

The native interface, menu, errors and maintenance console share [one catalog](locales/README.md). Keep all three strings and all argument slots together. Translate the action on each computer explicitly. Never localize a protocol identifier, a user-defined device name or a comparison code. Follow the font subset instructions whenever a new CJK character is introduced.

Use a fresh temporary profile for the guide, then a profile with saved test devices for the upgrade path. Check both roles, back, skip, replay, network choices and pairing in Chinese, English and Japanese. Try the minimum window size, long device names, dark appearance and 100%, 125%, 150% and 200% scale. Verify mixed digits, Japanese and Latin letters remain aligned. Run `cargo test --locked japanese_latin` for the font regression. In a synthetic screenshot build, set `OA_PREVIEW_LANG` to `zh`, `en` or `ja` and `OA_PREVIEW` to `empty-welcome`, `empty-guided-add` or `pair-upgrade-small`. Only publish screenshots of these synthetic profiles.

When working on the protocol, run both the two-peer tests and migration tests. Compare the displayed groups on both machines before accepting a first connection. A known peer must reconnect with its saved keys, and an unverified new signing identity must never enroll automatically. Test the released build once more after signing.

### Browser integration

```sh
cd web
npx playwright install chromium
npm test
```

Playwright starts three loopback consoles backed by the Rust test binary. They use actual transport sessions with inert desktop adapters. The loopback exception for the LAN protocol only exists in test builds. The suite checks bilateral approval, layout, pinning, three policies, responsive widths, reload and stop. To use an installed Chrome, set `OA_BROWSER` to `chrome`. To save screenshots, set `OA_EVIDENCE` to a private output directory. Cross builds can set `OMNIARROW_TEST_BIN` to an absolute path to the target test executable.

### Desktop integration

For macOS exit checks, run a disposable profile as a child process. Enter and leave native full screen, change a setting, focus the connection code field and dismiss the panel. Verify the red button followed by Quit, the stored Quit choice and the menu bar Quit item. Require a zero exit code and check for new crash reports for each test PID. A window disappearing is insufficient.

After each Windows test, including failures and interrupted runs, release only the test sessions and processes you started. Dispose of each temporary working directory in a `finally` block. Run `python -B scripts/finish_test.py` for the read-only release audit. Follow [the project cleanup rules](AGENTS.md) and verify the current release independently on each platform before marking it accepted. Review the plan with `--accepted windows=VERSION` and any other accepted platforms. Add `--apply` only for a verified plan on Windows with the Python package Send2Trash installed. Keep unknown files for manual review. Never empty the Recycle Bin.

On Linux install `xvfb` and `xauth` and run `sh scripts/test-x11.sh`. This creates three temporary X servers. The ignored desktop test uses synthetic input there. Never point this test at a real user's display.

Run `/usr/bin/python3 scripts/check_x11_session.py` to test preview availability with a private D-Bus daemon and Xvfb. On Debian and Ubuntu this also uses `dbus-daemon`, `python3-dbus`, `python3-gi`, `x11-utils` and `x11-xserver-utils`. The test covers a desktop launcher outside the login scope, conflicting session data, locking and resuming. It reads no real screen pixels.

On any supported graphical desktop, `python scripts/smoke.py target/release/omniarrow` checks three launches against temporary settings without enabling sharing. Append `.exe` on Windows. On a Linux build server use `xvfb-run -a python3 scripts/smoke.py target/release/omniarrow`.

### Windows setup

Build the portable archive first. Run `python scripts/package_windows.py dist/OmniArrow-0.9.0-windows-x64.zip` with NSIS 3 on PATH. Substitute the current version. The unmodified portable executable also renders the native setup and removal windows. Setup runs as the current user.

On an isolated Windows test account without an existing entry or shortcut, run `python scripts/test_setup_windows.py dist/OmniArrow-0.9.0-windows-x64-setup.exe dist/OmniArrow-0.9.0-windows-x64.zip`. The script installs, repairs and removes the app. It checks the installed file against the archive and verifies that unrelated files survive. Also test a custom local path with spaces and non-ASCII text, cancellation, locked files, upgrade in place and downgrade rejection. Use disposable profiles and verify that the portable copy never edits the installation record.


To assemble a local archive after building, use `python scripts/package.py TARGET PATH_TO_BINARY` with the Rust target triple. The script checks the embedded assets and collects notices for installed dependencies. Packaging does not sign or publish binaries.

### Linux ARM packages

After building the console, run `sh scripts/build-linux.sh arm64` or `sh scripts/build-linux.sh armhf` on an x86-64 Linux build machine. Use `amd64` to build for the host. Install rustup, Python 3.11+, dpkg, Xvfb, xauth, qemu-user-static and the ARM cross-runtime packages listed in CI. For Clippy, install the matching C cross compiler (`gcc-aarch64-linux-gnu` or `gcc-arm-linux-gnueabihf` on Ubuntu). Activate a Python environment with `ziglang==0.14.1` and `cargo-zigbuild==0.25.1`. The script runs the test suite, isolated X11 checks and a smoke test under QEMU for ARM. The GNU targets load X11 and graphics libraries from the installed desktop. Use a separate settings directory for each running test process.

### macOS app

Use macOS with Xcode command line tools and a built web console. The app includes an icon, menu bar controls and both architectures. The following produces a local ad-hoc signature and runs Apple's signature validation. Public distribution requires separate developer signing and notarization.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=12.0
cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
python3 scripts/package_macos.py target/aarch64-apple-darwin/release/omniarrow target/x86_64-apple-darwin/release/omniarrow
```

For prebuilt Mach-O binaries from a cross builder, pass `--rcodesign /path/to/rcodesign`. The script checks each ad-hoc code directory and resource seal. Confirm the archive on a Mac with `codesign --verify --strict --verbose "Omni Arrow.app"` and perform the manual checks below.

For Developer ID distribution, follow the [macOS signing and notarization guide](docs/macos-release.zh-CN.md). From a checkout with the trusted preview ZIP and its SHA-256 manifest in `dist`, use `python3 scripts/release_macos.py check`. Run `python3 scripts/package_macos_kit.py` to prepare a portable maintainer ZIP in `target`. Keep the kit separate from public downloads. Run `python3 -m unittest discover -s scripts -p "test_*.py"` on any platform to test the release logic with simulated Apple tools. CI requires no signing credentials.

### Layout and release checks

Run `cargo test --locked layout`, `cargo test --locked router` and `cargo test --locked update` for changes to placement, routing or updates. Check an offset pair, a three-screen row, a wide gap, multiple targets on one edge, and the loss of the middle connection. On Windows, the optional `cargo test --locked native_popup_dismiss -- --ignored` needs an interactive desktop using the normal contrast mode. It briefly displays and dismisses a test menu. Run only in a session where that is appropriate.

Read [publishing a stable release](docs/updates.md#publishing-a-stable-release). CI uses disposable test keys. Never include a signing key or a user profile in test data or build outputs.

### Manual acceptance

Use two authorized test computers and a blank scratch document. Verify the following in each supported host/receiver combination.

- Match the entire pairing code, reject once, then reconnect and approve. Ensure the host cannot send input until approval.
- Try each edge in both directions with unequal dimensions. Dragging within one desktop should stay on that desktop.
- In Smart mode, type then cross immediately. Scroll, wait and type again. The second key should stay on the original desktop. A subsequent left click should transfer the keyboard.
- Compare Click and Always. Pin the keyboard with F11, click elsewhere and change the preference. Verify the pin remains until explicitly released. Check F12 recovery.
- Disconnect during a held modifier and mouse press. Verify release and local recovery. Check restart, saved layout, forgotten peers and denied permissions.

- With two verified receivers, stop once on the host. Cancel retry on one receiver and restart the host. Only the waiting receiver should rejoin, with its saved position. Also remove a paused peer and verify that its retry cannot take a fresh invitation.
- On macOS, test the menu bar, Dock and window focus while hiding and restoring the app. Run `cargo test --locked selected_movie_decodes_an_actual_cgimage` on a Mac. Its four-frame 64 × 36 H.264 sample is synthetic solid blue. Never use personal media for unattended tests.

In a change proposal describe what you tested and identify untested platform combinations. Include an anonymized screenshot for UI changes. Do not include console URLs, pairing codes, private keys, device configuration or real user input.
