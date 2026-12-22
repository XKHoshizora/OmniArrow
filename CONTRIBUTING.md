# Contributing to Omni Arrow

Start with the [architecture](docs/architecture.md) and [safety notes](SECURITY.md). The Rust application has a native eframe desktop window and an optional React and TypeScript maintenance console. Keep the input path independent of the user interface and avoid recording any real input during debugging.

## Local checks

Use current stable Rust with rustfmt and Clippy, the platform linker and C/C++ toolchain, Node.js 22.12+ and npm. Check the [AWS-LC build prerequisites](https://aws.github.io/aws-lc-rs/requirements/index.html) for the target, including CMake or NASM when needed. Python 3.11+ is useful for packaging and smoke tests. Run these commands from the repository root.

```sh
npm ci --prefix web
npm run check --prefix web
npm run build --prefix web
cargo fmt --all -- --check
python -B scripts/target_cache.py run cargo clippy --locked --all-targets -- -D warnings
python -B scripts/target_cache.py run cargo test --locked
python -B scripts/target_cache.py run cargo build --locked --release
```

Run the web build **before** compiling Rust whenever changing icons or the console. Cargo embeds the last completed `web/dist` and `web/dist-native`. Both lockfiles belong in version control. Run `npm run format --prefix web` to format the console.

Desktop tests use an inert adapter and local egui pointer events. On Windows, run `python -B scripts/target_cache.py run python -B scripts/test_window_windows.py target/release/omniarrow.exe` in an interactive session to test minimize and restore with two offline screens, as well as the close button, tray and quit on disposable profiles. The test checks window responsiveness and idle CPU use. For screenshots, build with `--features ui-preview`, set `OA_PREVIEW` to `desktop`, `empty`, `desktop-dark`, `desktop-close`, `single-ultrawide`, `single-receiver`, `single-focused` or `small-full` and set `OA_PREVIEW_TO` to a new PNG path. Run the preview with `--config-dir` pointing at an empty temporary directory. Leave this feature off in all distributions.

Use `python -B scripts/target_cache.py run cargo test --locked desktop::board::links` for board geometry and animation checks. In Breathe, highlights move apart in symmetric pairs, widen and brighten, then return over a 2.8-second cycle. Still and idle Traffic should schedule no extra repaints. Tests cover geometry, brightness, handoffs in both directions, reduced motion and disconnects. Set `OA_PREVIEW_LANG` to `en`, `zh` or `ja`. Still captures freeze motion except for the update indicator. Use `desktop-settings-updatetab-checking-movie` for the four-second progress loop, `desktop-settings-devicetab-saved` for saved preview choices and `desktop-sharing-manager` for a group of devices. These scenes use simulated data.

Append `-static`, `-traffic` (idle) or `-traffic-demo` (synthetic input and two-way pictures) to a cable scene. The opt-in Traffic display observes successful local input sends or receives for 750 ms and complete thumbnail writes or assemblies for 1,350 ms. It keeps only transient timestamps. The UI receives boolean hints. It does not infer activity from focus, heartbeats, preview requests or route geometry. Verify with `encrypted_bidirectional_fixture_input_and_grant_isolation` using synthetic input and images over loopback. Successful writes indicate direction, without guaranteeing remote delivery.

For a synthetic motion sequence, point `OA_PREVIEW_TO` at an empty directory. Use `cable-drag-movie` to cross the branch threshold in both directions, `cable-drag-drop-movie` to check release, or `cable-long-movie` to check input handoffs. Append `-reduced` for the same trajectory with reduced motion. Each sequence renders 96 numbered frames at 24 frames per simulated second. These samples exercise drawing, not live hardware.

Movie capture forces repaints. To assess real frame pacing, measure elapsed time between updates in an isolated window with a fixed synthetic layout, no pointer movement and no screenshot requests. Compare a visible active route with reduced motion and an open dialog. Only the active route should add frames to the normal status refresh.

### Check Windows handoff and canvas cursors

The regular Windows suite covers denied entry, delayed completion, key and button releases, lock transitions, and two loopback peers during a capture restart. It also checks cursor hotspots at ten sizes. On a Windows test machine with a native Rust toolchain, run the two private desktop cases separately after building the web assets.

```powershell
python -B scripts/target_cache.py run cargo test --locked qa_capture_recovery -- --ignored --test-threads=1
python -B scripts/target_cache.py run cargo test --locked qa_canvas_cursor_window -- --ignored --test-threads=1
```

Both tests create a temporary desktop that stays inactive. Keep the filters in place. Other ignored tests can move the real pointer. For a physical comparison use the same build, peer and screen edge in both runs. Check a normal foreground window, the affected window, then the normal window again. Compare hook delivery, edge detection, placement and completed round trips. Keep desktop contents and keystrokes out of diagnostics.

### Measure live link motion

With the owner's consent, launch the native app with `--config-dir PATH --session-stats --compare-links` and keep the canvas visible. Start sharing and approve previews through the ordinary interface. The comparison changes only the local visualization. It cycles through Still, Breathe and Traffic in 30-second Unix time slots, so machines with synchronized clocks can be compared. Choosing a style manually cancels the override. The comparison never writes the temporary style to preferences.

The one-second JSON reports on standard output include `display.frame_us`, the time between consecutive native canvas updates in microseconds, not monitor presentation times. Skip the first samples of each phase, hidden windows, intervals marked `changed` or `dropped`, and sessions without advancing preview counters. The `bidirectional` field counts recent two-way picture indicators only in Traffic. An idle Still canvas needs few redraws. Compare CPU and memory separately and report both the rate of preview delivery and the pacing of the canvas.

### Local build and test cleanup

Use `python -B scripts/target_cache.py run <command> [arguments...]` for local tests, builds and packaging. The dedicated Windows WSL launcher below already manages its own storage. A plain Cargo or shell command outside these entry points has no cleanup hook.

- Store disposable test profiles, copies and unpacked packages under the command's `OA_TEST_TEMP`. The launcher also directs standard temporary directories there. Keep evidence in a separate directory. Each test must still close its own processes, listeners and mounts in a finally block.
- The launcher locks `target/.omniarrow-cache`, removes abandoned work, and repeats cleanup on exit, including failure. If forcibly interrupted, cleanup resumes on the next run after the lock is free. [Cargo's build directory](https://doc.rust-lang.org/cargo/reference/build-cache.html) separates intermediates from finished binaries. The local cache drops groups unused for 14 days and evicts the oldest groups above 10 GiB. Unrecognized locations and earlier build trees are preserved.
- Inspect with `python -B scripts/target_cache.py status`. A build never approves a release. On Windows, run `python -B scripts/finish_test.py` for the release inventory. Pass `--accepted PLATFORM=VERSION` only for individually tested platforms with verified artifacts. Review the preview before adding `--apply`. Never retire a rollback copy for an installation still in use.

An owned Windows scratch directory can contain read-only Git objects. Cleanup retries a read-only file through an exclusive handle after checking its identity. Busy files keep the ownership marker for a later pass. Linked read-only files and reparse points are preserved.

### Languages and first-run experience

The native interface, menu, errors and maintenance console share [one catalog](locales/README.md). Keep all three strings and all argument slots together. Translate the action on each computer explicitly. Never localize a protocol identifier, a user-defined device name or a comparison code. Follow the font subset instructions whenever a new CJK character is introduced.

Use a fresh temporary profile for the guide, then a profile with saved test devices for the upgrade path. Check both roles, back, skip, replay, network choices and pairing in Chinese, English and Japanese. Try the minimum window size, long device names, dark appearance and 100%, 125%, 150% and 200% scale. Verify mixed digits, Japanese and Latin letters remain aligned. Run `cargo test --locked japanese_latin` for the font regression. In a synthetic screenshot build, set `OA_PREVIEW_LANG` to `zh`, `en` or `ja` and `OA_PREVIEW` to `empty-welcome`, `empty-guided-add` or `pair-upgrade-small`. Only publish screenshots of these synthetic profiles.

When working on the protocol, run both the two-peer tests and migration tests. Compare the displayed groups on both machines before accepting a first connection. A known peer must reconnect with its saved keys, and an unverified new signing identity must never enroll automatically. Test the released build once more after signing.

### Browser integration

```sh
cd web
npx playwright install chromium
python -B ../scripts/target_cache.py run npm test
```

Playwright starts three loopback consoles backed by the Rust test binary. They use actual transport sessions with inert desktop adapters. The loopback exception for the LAN protocol only exists in test builds. The suite checks bilateral approval, layout, pinning, three policies, responsive widths, reload and stop. To use an installed Chrome, set `OA_BROWSER` to `chrome`. To save screenshots, set `OA_EVIDENCE` to a private output directory. Cross builds can set `OMNIARROW_TEST_BIN` to an absolute path to the target test executable.

### Desktop integration

For macOS exit checks, run a disposable profile as a child process. Enter and leave native full screen, change a setting, focus the connection code field and dismiss the panel. Verify the red button followed by Quit, the stored Quit choice and the menu bar Quit item. Require a zero exit code and check for new crash reports for each test PID. A window disappearing is insufficient.

After each Windows test, including failures and interrupted runs, release only the test sessions and processes you started. Dispose of each temporary working directory in a `finally` block. Run `python -B scripts/finish_test.py` for the read-only release audit. Follow [the project cleanup rules](AGENTS.md) and verify the current release independently on each platform before marking it accepted. Review the plan with `--accepted windows=VERSION` and any other accepted platforms. Add `--apply` only for a verified plan on Windows with the Python package Send2Trash installed. Keep unknown files for manual review. Never empty the Recycle Bin.

On Linux install `xvfb` and `xauth` and run `sh scripts/test-x11.sh`. This creates three temporary X servers. The ignored desktop test uses synthetic input there. Never point this test at a real user's display.

Run `/usr/bin/python3 scripts/check_x11_session.py` to test preview availability with a private D-Bus daemon and Xvfb. On Debian and Ubuntu this also uses `dbus-daemon`, `python3-dbus`, `python3-gi`, `x11-utils` and `x11-xserver-utils`. The test covers a desktop launcher outside the login scope, conflicting session data, locking and resuming. It reads no real screen pixels.

On any supported graphical desktop, `python scripts/smoke.py target/release/omniarrow` checks three launches against temporary settings without enabling sharing. Append `.exe` on Windows. On a Linux build server use `xvfb-run -a python3 scripts/smoke.py target/release/omniarrow`.

### Dedicated WSL builds on Windows

If your workstation has the provisioned `OmniArrow-Build` WSL 2 distribution on E, run these commands in PowerShell from the checkout on the same drive. Other environments can use the standard platform instructions.

```powershell
python -B scripts/build_wsl.py status
python -B scripts/build_wsl.py test --offline
python -B scripts/build_wsl.py all --offline
python -B scripts/build_wsl.py windows --export
python -B scripts/build_wsl.py prune
```

The launcher verifies the distribution, disk location, user and 32 GiB filesystem limit. It never falls back to the default distribution. It copies the working versions of Git-tracked files, including edits. Add new source files to Git before building. Omit `--offline` if the SDK needs to fetch dependencies.

Use `fmt` to format tracked Rust sources via the dedicated distribution. The `test-windows`, `test-arm64` and `web-assets` actions write only to an active `OA_TEST_TEMP` directory. Invoke them from a test driver under `python -B scripts/target_cache.py run` and consume the results before it exits. The `test` action uses four private Xvfb servers, including one for a same-size RandR monitor change during a drag.

Use `windows`, `amd64`, `arm64`, `armhf` or `all` for packaging. By default the temporary output is discarded after validation. With `--export` the launcher rechecks each copy and writes a separate directory under `E:\OmniArrow-Build\artifacts` with `SHA256SUMS.local.txt`. Keep only the candidate packages you need. Local builds leave `dist` and published releases untouched.

The Windows export includes the standalone executable used for in-app updates. Compare it with the executable inside the portable ZIP. The `all --export` command also collects the dependency notices for every target. For an offline release, cache the complete Cargo dependency set first. Complete the [release checks](docs/updates.md#publishing-a-stable-release) before signing.

Each build takes an exclusive lock and checks free space. Allow 8 GiB on C, 24 GiB on E and 7 GiB inside WSL. The launcher checks again during builds with a 4 GiB guest floor. Before and after each run it removes its own abandoned work directories and disposable caches unused for 14 days. It then evicts the least recently used cache groups until they occupy at most 10 GiB. This budget covers compiler, Zig and npm outputs. It excludes the OS, SDK, Cargo registry, exported packages and backups. The launcher preserves unfamiliar directories. Use `prune` to preview a manual cleanup and `prune --apply` to apply it after review.

### Windows setup

Build the portable archive first. Run `python scripts/package_windows.py dist/OmniArrow-0.9.6-windows-x64.zip` with NSIS 3 on PATH. Substitute the current version. The unmodified portable executable also renders the native setup and removal windows. Setup runs as the current user.

On an isolated Windows test account without an existing entry or shortcut, run `python scripts/test_setup_windows.py dist/OmniArrow-0.9.6-windows-x64-setup.exe dist/OmniArrow-0.9.6-windows-x64.zip`. The script installs, repairs and removes the app. It checks the installed file against the archive and verifies that unrelated files survive. Also test a custom local path with spaces and non-ASCII text, cancellation, locked files, upgrade in place and downgrade rejection. Use disposable profiles and verify that the portable copy never edits the installation record.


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
