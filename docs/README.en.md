# Omni Arrow

Share one mouse and keyboard across computers on a private network. Each machine keeps its own display. Keep typing on one computer while scrolling through documentation on another.

[中文](../README.md) · [Implementation](architecture.md) · [Contributing](../CONTRIBUTING.md) · [Security](../SECURITY.md)

![The local console with three simulated desktop devices and Smart selected](console.png)

## Connect

Install [Omni Arrow 0.5.0](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.5.0) on each desktop and verify the [checksums](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.5.0/SHA256SUMS.txt). Exit older instances first. This version opens a native Rust window in Simplified Chinese with an integrated title bar and an optional dark theme.

**Upgrade both endpoints together.** Existing device identities are retained. Every LAN session now requires TLS 1.3 with [X25519MLKEM768](https://www.rfc-editor.org/rfc/rfc10024.html). Older versions cannot connect. The hybrid component protects session key establishment. Authentication remains classical. See the [security notes](../SECURITY.md#hybrid-key-agreement).

- Windows x64 · Extract the portable ZIP and double-click `omniarrow.exe`. This release has no Authenticode signature. Use the blue arrow in the notification area to reopen the console, stop sharing or quit.
- macOS 12+ · Open the Universal 2 DMG or unzip the release ZIP, drag `Omni Arrow.app` into Applications and launch it. The menu bar arrow reopens the console. Both Apple Silicon and Intel use the same archive.
- Linux · Install the matching `.deb` through the desktop package installer, then open Omni Arrow in the applications menu. A portable tarball with `./omniarrow` is also available. Launch again to reopen the console.

The close button asks every time by default. **后台运行** keeps connections alive in the tray, or minimizes the window when a tray is unavailable. **退出应用** ends sharing and quits. **取消** and Esc leave the previous screen intact. Check **不再询问** to remember a confirmed action. To restore the prompt, open **设置 → 关闭窗口时 → 每次询问**. These preferences live in `window-v1.json` alongside the separate device settings.

Check `dpkg --print-architecture` on Debian, Ubuntu or Raspberry Pi OS. Choose `arm64` for AArch64 desktops, `armhf` for 32-bit ARMv7-A hard-float desktops or `amd64` for x86-64. The tarballs labeled `linux-arm64`, `linux-armv7hf` and `linux-x64` require glibc 2.28+, X11, OpenGL libraries and a Chinese font such as Noto Sans CJK. Examples include Raspberry Pi computers, ARM laptops and Jetson boards running a compatible desktop. ARMv6 is unsupported.

1. On the computer with the physical mouse and keyboard, click **添加设备** (add device) and choose where the other computer sits. Clicking **+** on an edge preselects that direction. The app selects a network automatically. Click **创建邀请** (create invitation).
2. On the other computer, choose **连接主机** (connect to host). Enter the six-character connection code or the host's LAN address. The code identifies an address and stays the same for that address. It does not authenticate a device. Check all three groups of the pairing code on both screens and approve on both computers.
3. Move across the configured edge, then move back across the entry edge. Drag a device to change its position. There is one slot on each of four edges.
4. To reconnect, start sharing on the host (**启动共享**) and connect from the receiver. Use **停止共享** to stop.

If a VPN or a virtual adapter interferes, open **网络选项** on the host to select the shared network. Click the copy icon on the local display to copy its address.

The host listens on TCP 44171 at the chosen private IPv4 address only while sharing. Do not forward the port to the internet. Pair only with computers you own or are authorized to operate.

If a local network permission prompt interrupted the first connection, allow access on your trusted network and retry. Check the selected adapter and the host's inbound rule if the problem persists.

When the pointer moves to a peer, the Windows host hides its stationary pointer without taking keyboard focus. Moving back or pressing **F12** returns control. On macOS the app parks the idle pointer along the bottom edge of the main display, away from hot corners. A small part of some cursor shapes may remain visible. You can move it with the trackpad. On disconnect, the app restores a parked pointer only if it is still there.

## Device previews

Click your own display or **设备画面** for local previews. Each connection starts with built-in art. Click a connected display and choose **互看桌面壁纸** (wallpaper covers) or **互看实时屏幕** (live thumbnails). Confirm the invitation on the initiating computer. On the other computer, review the device and mode under **查看邀请** and accept or decline. For one-way viewing, choose **只看对方** above the two preview options. Your computer will receive images only. Requests expire in two minutes. Changing the mode ends the previous session and requires a new decision. Either computer can end the exchange without stopping input sharing. Both devices need a native build with invitation support.

On Windows, Omni Arrow looks for the current Wallpaper Engine project's local poster. It never runs the project or captures the screen to obtain a poster. On macOS, if Dynamic Wallpaper is running and the current JPEG has a matching local MP4 in the expected provider folder, Omni Arrow extracts a still with AVFoundation. Other animated wallpaper may have a poster, expose an underlying still, or be unavailable. The last case uses the built-in art. Live thumbnails include visible notifications and windows on the primary display or the entire X11 desktop. macOS requires Screen Recording permission. Images are 192 × 108 at up to one frame per second, about 0.34 Mbps per live destination. The app keeps images in memory only. System sleep interrupts updates. Display power alone is an unreliable indicator of system sleep.

Hiding the viewing window pauses requests. An authorized sender can continue in the background. Choose **结束互看** or **停止分享** for one peer or **停止发送画面** in the tray or menu bar for all peers. Either keeps the keyboard and mouse connected. Opening the mouse or keyboard target selector keeps the preview visible and subscribed.

## Focus

- **智能跟随 · Smart** is the default. A crossing moves both devices unless you have been typing within the past 900 ms. In that case, the keyboard stays put until you release held keys and left-click the destination. A pause or wheel movement never completes a pending transfer.
- **点击跟随 · Click** lets you browse with the mouse and switch the keyboard on a left click.
- **始终同步 · Always** transfers the keyboard with every successful edge crossing.
- Select a keyboard destination to pin it. Changing policy preserves a pin. **F11** toggles the pin. **F12** returns both inputs to the host and clears the pin.

Linux needs a native X11 session with XInput 2.1 and XTest. Check `echo "$XDG_SESSION_TYPE"` inside the desktop. Native Wayland, XWayland-only and headless sessions are unsupported. [Current Raspberry Pi OS desktops default to Wayland](https://www.raspberrypi.com/documentation/computers/configuration.html#switch-between-wayland-and-x11). Both ARM builds have been tested under QEMU with virtual X servers.

On macOS open System Settings → Privacy & Security → Accessibility and enable Omni Arrow. If missing, use the plus button to select the app in Applications. Only the host also needs Input Monitoring. Allow local network access if prompted, then quit from the menu bar and relaunch. The release DMG and ZIP contain the Developer ID signed, notarized app. [Apple's security checks](https://support.apple.com/102445) may prevent a locally built ad-hoc preview from opening.

The protocol carries physical keys, three mouse buttons, two wheel axes and optional thumbnails. Clipboard, file transfers and remote commands are unsupported. OS security prompts, lock screens, different key layouts, IMEs, media keys and games can behave differently. On macOS use the main display. Reconnect after display changes.

## Build

Use stable Rust, Node.js 22.12 or newer and npm. From the repository root run `npm ci --prefix web`, `npm run build --prefix web` and `cargo build --release --locked`. The single executable in `target/release` contains the console assets.

[MIT](../LICENSE)
