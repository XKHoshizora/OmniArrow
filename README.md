# Omni Arrow

**English** · [简体中文](README.zh-CN.md) · [日本語](docs/README.ja.md)

Use one keyboard and mouse across **Windows, macOS and Linux** computers on the same LAN. Move the pointer past a screen edge to switch computers. Keep typing in your editor on Windows while you scroll through documentation on a Mac, or let the keyboard follow the pointer.

[Download 0.8.1](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.8.1) · [Quick start](docs/quick-start.en.md) · [User guide](docs/README.en.md) · [Troubleshooting](docs/troubleshooting.md) · [Contributing](CONTRIBUTING.md)

![Omni Arrow with a Windows host between a Linux desktop and a Mac. The mouse and keyboard are on the host.](docs/console.en.png)

Install the same native Rust app on each computer. Each one keeps its own desktop and apps. You can use it without an account, cloud service or browser. The screenshot shows sample devices. Sharing and previews are off until you turn them on.

**New in 0.8.1** · The Mac disk image shows where to drag the app and how to open it after copying.

You can drag the host as well as the other screens. Snap them into a row, stagger them or swap two positions. The blue line shows where the pointer can cross. A moving dot follows a change in focus and a dashed line marks an empty position or an offline neighbour. [Watch a five-second demo](docs/board-demo.gif) with sample devices.

## Install

| Platform | Install |
| --- | --- |
| Windows x64 | [Install for this user](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-windows-x64-setup.exe) or extract the [portable ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-windows-x64.zip) and open `omniarrow.exe`. Neither download is Authenticode-signed. Check the source and hash. |
| macOS 12 or later, Apple silicon or Intel | Open the [notarized DMG](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-macos-universal-notarized.dmg) and drag the Omni Arrow icon on the left onto the folder on the right. Once copying finishes, open Omni Arrow from **Applications**. A [ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-macos-universal-notarized.zip) with the signed app is also available. |
| Linux x86-64 | [Debian / Ubuntu amd64](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/omniarrow_0.8.1_amd64.deb) · [x64 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-linux-x64.tar.gz) |
| Linux 64-bit ARM | [arm64](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/omniarrow_0.8.1_arm64.deb) · [ARM64 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-linux-arm64.tar.gz) |
| Linux 32-bit ARMv7 or newer, hard float | [armhf](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/omniarrow_0.8.1_armhf.deb) · [ARMv7 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/OmniArrow-0.8.1-linux-armv7hf.tar.gz) |

Compare your download with [SHA256SUMS.txt](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.8.1/SHA256SUMS.txt). See the [platform commands](docs/troubleshooting.md#checksums) for Windows, macOS and Linux.

**Windows setup** shows the full installation path. Use **Change** to choose a parent folder on a writable local drive. Setup adds an Omni Arrow subfolder and a Start menu shortcut. A desktop shortcut and launching at sign-in are optional. Run setup again to repair the app or change these choices. Updates keep the selected location. To move it, uninstall in Windows Settings, then install in the new location.

The ZIP skips installation and startup registration. Both editions use the same Windows account’s settings and pairings. Quit the previous copy before switching. Uninstall keeps the profile, including saved trust and any automatic preview choices. For a shared computer, revoke access before uninstalling. [Windows setup guide](docs/windows.md)

- **Mac** · Grant Accessibility to the copy in Applications. If the keyboard and mouse are attached to that Mac, also grant Input Monitoring. Quit and reopen Omni Arrow after granting access. Live previews may require Screen Recording separately.
- **Linux** · Choose the package for your installed operating system. On Debian, Ubuntu or Raspberry Pi OS, check `dpkg --print-architecture`. Open the matching `.deb` in the software installer or extract the archive and run `./omniarrow`. You need a graphical X11 session, XInput 2.1, XTest, OpenGL and glibc 2.28 or later. Wayland, XWayland alone and headless systems are unsupported.

## Updating in the app

If you use 0.6.1 or earlier, quit Omni Arrow and install 0.8.1 manually once. Existing 0.6 and 0.7 pairings and screen positions carry over. Keep the same profile on the same computer.

1. Open **Settings → Updates → Check for updates**. This contacts GitHub. **Check automatically each day** is off by default.
2. Confirm the download. Omni Arrow checks the publisher’s signature and verifies the file for your platform.
3. Stop sharing, then choose **Restart and update**. The app needs write access to its folder. A Debian installation opens the verified package in your system installer for approval.

**Upgrading from [0.5.0](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.5.0)?** Update every computer to 0.8.1 before connecting. Quit the old app first. Your device name, screen layout, keyboard preference and original identity stay in place. Verify the pairing code again on the first connection to register the new signing keys.

## Pair two computers

The **host** is the computer with the physical keyboard and mouse. The **receiver** is the one you want to control. Start Omni Arrow on both computers on the same trusted network.

![The first-run guide asks which computer has the keyboard and mouse.](docs/guide.en.png)

1. **On the host**, choose **On this computer**. Select the side where the receiver sits, keep the automatic network selection and choose **Create invite**.
2. **On the receiver**, choose **On the other computer**, enter the six-character connection code and choose **Join host**. You can leave out the space.
3. **On both screens**, check the device names and all three groups of the pairing code. If everything matches, select **Codes match · Pair** on each computer. Cancel if anything differs. The short connection code locates the host. The comparison on both screens verifies who you are connecting to.
4. **Try it** by moving past the chosen edge. A computer on the right receives the pointer at its left edge. Move back across that edge or press **F12** to return both inputs to the host.

If you skipped the guide, use **Add device** and **Join host**. For a saved connection, select **Start sharing** on the host and choose the saved host on the receiver.

Omni Arrow follows the system language by default. Choose English, 简体中文 or 日本語 in the guide or under **Settings → Preferences → Language**. Changing language keeps the connection open.

## Arrange your desk

On the host, drag **any screen**, including the host itself. Edges snap together. Drop on another screen’s centre to swap places or press **Esc** to cancel. The direction buttons surround the host in the same order as your desk.

- **Three in a row** — Add two computers on the right. Move through the middle screen to reach the last one. Press **F11** to pin or unpin the keyboard. Press **F12** to return straight home.
- **Offset screens** — Move through the overlapping part of a shared edge. A corner, a gap or an offline middle computer breaks that route.
- **Start over** — Use **Arrange screens automatically** beside the layout heading when you have a custom layout. Changing the arrangement returns both inputs to the host.

![A host and two receivers in a row](docs/screen-row.png)

## Control where you type

| Mode | What happens when the pointer crosses |
| --- | --- |
| **Smart** · default | The keyboard follows unless you typed in the last 0.9 seconds or are holding a key. In that case, release the keys and left-click on the destination to switch. Waiting and scrolling keep your typing where it was. |
| **On click** | Only the pointer moves. Left-click to move the keyboard to that computer. |
| **Always** | Both inputs switch together on every successful crossing. |

- **F11** pins the keyboard to its current computer. Press it again to rejoin the pointer. You can also choose the keyboard target directly.
- **F12** returns both inputs to the host and clears the pin. On some laptops, hold **Fn** as well.
- Before you type, check the keyboard icon on the device card. Release mouse buttons before crossing. Dragging files across computers, clipboard sync and audio streaming are outside the scope of this release.

Closing the window asks what to do. **Run in background** keeps sharing active. **Quit** disconnects the devices. Select **Don’t ask again** to remember either choice. You can change this in Settings. Reopen the app from the Windows notification area, the Mac menu bar or the taskbar.

**Reconnecting.** An interrupted link retries by default after both devices have verified each other. Manual disconnect cancels retry. To resume after quitting, enable **Resume sharing when Omni Arrow opens** in Preferences on both computers. Start the host first or keep automatic retry on. If the network address changes, connect manually. Signing in to Windows can launch the installed app independently of these choices.

## Recognize each desktop

Click your own screen to change just your local preview. Click another device to request a view from it. **Pairing never starts a preview.** An invitation names the computer, the content and the direction. Each sender decides whether to allow a one-time or a recurring exchange.

| View | What appears on the card |
| --- | --- |
| **Default** | Built-in artwork. No desktop image is captured or sent. |
| **Wallpaper** | A still image without other windows, checked about every 30 seconds. Wallpaper Engine on Windows and Dynamic Wallpaper on macOS can supply a cover. If no suitable image is available, the built-in artwork remains. |
| **Live screen** | A 192 × 108 thumbnail up to once a second. It can include windows and notifications. Each active direction uses about 0.34 Mbps. |

Choose **View only** to request the other computer’s picture without sharing yours. Switching from wallpaper to live requires a new invitation.

**Remember a preview.** By default each new link asks again. After a successful two-way exchange, you can reuse the last choice. To skip the prompt, both people must opt in on their own computer for the same device and picture type. The app rechecks both identities on each connection. One-way requests cannot enable this. Choose **End sharing** on that device, revoke it in Preferences or use **Stop sending previews** in the tray to withdraw your permission. An approved sender can keep sending while its window is hidden. A hidden viewer stops requesting images.

## Network and trust

The host listens on TCP 44171 at the chosen private IPv4 address while sharing. Keep it on a trusted LAN. If the devices cannot connect, check the versions, network selection, guest Wi-Fi isolation and firewall permissions. Do not forward the port to the internet.

Connections are encrypted. The app checks a paired computer’s identity every time it reconnects. A changed identity stops the connection. Keep each device’s configuration private. Never copy a profile to another machine.

[How updates work](docs/updates.md) · [Security model](SECURITY.md) · [Architecture and protocol](docs/architecture.md) · [0.8.0 checks](docs/verification-0.8.0.zh-CN.md) · [0.6.0 Windows and Mac tests](docs/verification-0.6.0.zh-CN.md#lan-retest) (in Chinese)

## Build from source

Install stable Rust, Node.js 22.12 or later, npm and the [native build dependencies](CONTRIBUTING.md). From the repository root, run

```sh
npm ci --prefix web
npm run build --prefix web
cargo build --release --locked
```

Run `target/release/omniarrow` or `target\release\omniarrow.exe`. The app embeds the interface assets. The published apps run without Rust or Node.js.

See the [contribution guide](CONTRIBUTING.md) for tests, platform builds and the optional local maintenance console.

[MIT license](LICENSE)
