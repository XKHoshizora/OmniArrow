<h1 align="center">
  <img src="web/public/cursor.svg" width="40" height="40" align="top" alt=""> Omni Arrow
</h1>

<p align="center">
  <strong>One keyboard and mouse for Windows, macOS and Linux.</strong>
</p>

<p align="center">
  <strong>English</strong> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="docs/README.ja.md">日本語</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/desk-still.svg">
    <img src="docs/desk.svg" alt="The keyboard stays pinned to Windows while the pointer moves between Linux, Windows and macOS.">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64-setup.exe"><img src="docs/get-windows.svg" alt="Download Windows x64 Setup" width="196"></a>
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.dmg"><img src="docs/get-macos.svg" alt="Download the universal macOS DMG" width="196"></a>
  <a href="#install"><img src="docs/get-linux.svg" alt="Choose a Linux package for x64 or ARM" width="196"></a>
</p>

<p align="center">
  <a href="https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6">v0.9.6</a> ·
  <a href="#install">All downloads</a> ·
  <a href="#pair-two-computers">Quick start</a> ·
  <a href="#read-the-lines-between-screens">Link motion</a>
</p>

**Type on one computer. Scroll on another.** Move the pointer across a screen edge to switch computers. Press <kbd>F11</kbd> to keep typing on your PC while you read on your Mac. Press <kbd>F12</kbd> to bring both inputs home.

Omni Arrow is an open-source **software KVM** for your local network. Each computer keeps its own desktop. Your devices connect directly over an encrypted link. No account or cloud relay required.

## Pair two computers

Install the same version on both computers and connect them to the same trusted LAN. The computer with the physical keyboard and mouse is the **host**.

![Create an invite on the host, enter the six-character code on the other computer, then verify the pairing on both.](docs/pairing.svg)

1. **On the host**, choose **On this computer**, pick the side where the other computer sits and select **Create invite**.
2. **On the second computer**, choose **On the other computer**, enter the six-character connection code and select **Join host**.
3. **On both screens**, compare the device names and all three groups of the pairing code. Select **Codes match · Pair** on both computers only if everything matches.

Move through the edge you picked. If you skipped the guide, use **Add device** and **Join host** instead.

[First-run guide](docs/quick-start.en.md) · [Connection help](docs/troubleshooting.md#english)

## Arrange your desk

Drag any screen to match your desk. While you drag, the highlighted edges show where the pointer will cross. Release to apply the layout. Gaps are fine. Place two laptops to the right, one above the other, and the right edge splits between them.

**Move around the canvas.** Drag empty space to pan, scroll to zoom, or double-click the background to see all screens. Undo and redo are at the bottom left.

**Take one computer out of the loop.** Click or right-click its screen and choose **Pause input**. The connection and any previews stay on. Click **Resume** on the card when you're ready, or choose **Disconnect device** to end that session.

With 0.8.3 or later on both computers, the receiver shows its position relative to the host. Look for the mouse and keyboard icons to see which computer each one controls.

**Two monitors on one computer?** Keep one card for that computer. Move across the outer edge facing the next computer. With 0.9.6 on both ends, the pointer skips gaps between monitors. You can rotate or reconnect a display without pairing again.

![The native app with a Windows PC, a MacBook and a Linux desktop in a row. The keyboard and mouse are both controlling the Mac.](docs/screen-row.png)

[Watch a switch](docs/board-demo.gif) · [Host in the middle](docs/console.en.png) · [Dark theme](docs/desktop-dark.png) · [Layout guide](docs/README.en.md#arrange-your-desk)

### Read the lines between screens

Choose **Settings → Preferences → Link motion**. Each computer remembers its own style. Changing it never starts a preview.

| Preview | Link motion |
| :---: | --- |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/link-breathe-still.svg"><img src="docs/link-breathe.svg" width="350" alt=""></picture> | **Breathe** (default) · Highlights move apart and back together to show where you can cross. A dot shows where your input moves when you switch. |
| <img src="docs/link-still.svg" width="350" alt=""> | **Still** · Reduce CPU use. Lines move only when you drag a screen or switch input. |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/link-traffic-still.svg"><img src="docs/link-traffic.svg" width="350" alt=""></picture> | **Traffic** · Blue arrows show where input goes. Teal double arrows show where previews go. They appear with activity and move at a fixed speed. |

[Three-computer test](docs/verification-0.9.2.zh-CN.md) · With live previews on, Breathe and active Traffic averaged about 60 canvas updates per second in steady use. Preview images still update at most once a second. On the six-core Jetson we tested, switching from Breathe to Still reduced average app CPU use from 12.74% to 0.49% of total capacity.

## Control where you type

**If the pointer stops at the edge of a Windows administrator window**, switch to a regular window first. To keep the administrator window in front, open **Settings → Preferences → Enhanced compatibility → Enable once** on the Windows host and review the Windows prompt. Only the input component runs as administrator. It closes when sharing stops. [Windows guide](docs/windows.md#english)

**Using Windows as the host?** Update both ends to 0.9.6. If the keyboard stops responding during a hold, the receiver can release the key even while the pointer and previews are still moving.

| When you want to… | Keyboard mode |
| --- | --- |
| Glance at a second screen without interrupting a sentence | **Smart** · The keyboard usually follows the pointer. If you just typed or are holding a key, it waits for a click. |
| Read and scroll on another computer while you type | **On click** · Your keyboard stays where it is until you left-click on another computer. |
| Switch computers in one motion | **Always** · The keyboard and mouse cross together. |

To type on the host again, move back and click a text field. If the keyboard is pinned, press <kbd>F12</kbd> to bring both inputs home.

When a Windows host controls a Linux desktop, holding a key uses the Linux desktop’s repeat settings. If Windows reports an input interruption, release the keys, check the active field and cross again. The app keeps the connection and discards uncertain input.

**<kbd>F11</kbd> Pin the keyboard** to its current computer. Press it again to follow the pointer. You can also select separate destinations in **Input control**.

**<kbd>F12</kbd> Return home** with both inputs and clear the pin. On some laptops, hold <kbd>Fn</kbd> with the shortcut. [How keyboard focus works](docs/README.en.md#decide-where-typing-goes)

## Install

| Platform | Downloads |
| --- | --- |
| **Windows** x64 | [Setup](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64-setup.exe) · [Portable ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64.zip) |
| **macOS** 12+ | [DMG](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.dmg) · [ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.zip) |
| **Linux** x64 | [amd64.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_amd64.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-x64.tar.gz) |
| **Linux** ARM64 | [arm64.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_arm64.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-arm64.tar.gz) |
| **Linux** ARMv7 HF | [armhf.deb](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_armhf.deb) · [tar.gz](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-armv7hf.tar.gz) |

[SHA-256 checksums](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/SHA256SUMS.txt) · [How to verify a download](docs/troubleshooting.md#checksums)

<details>
<summary><strong>Installation notes for Windows, macOS and Linux</strong></summary>

- **Windows** · The [installer](docs/windows.md) adds a Start menu entry and can launch the app at sign-in. Both editions use the same profile. Windows may show “Unknown publisher” because the executables lack Authenticode signatures.
- **macOS** · Drag Omni Arrow to Applications, then launch it there. The app explains which permissions it needs for the role you chose. You can skip previews and share just your keyboard and mouse. Both downloads contain the same signed and notarized app for Apple silicon and Intel. [See the installation example](docs/mac-install.png) · [Mac permissions](docs/quick-start.en.md#when-macos-needs-permission)
- **Linux** · Use an **X11 desktop**. ARMv7 requires hard float. Check the Debian package architecture with `dpkg --print-architecture`. On other distributions, extract the archive and run `./omniarrow`. Wayland, XWayland alone and headless sessions are unsupported. [Linux requirements](docs/README.en.md#linux-desktop).

</details>

## Privacy and updates

<details>
<summary><strong>What can another computer see?</strong></summary>

Previews are off by default. Keep the built-in artwork, request a wallpaper cover or ask for a live thumbnail. Live thumbnails can show windows and notifications and refresh at most once a second. Both computers must explicitly allow a recurring exchange.

Opening Settings or the close dialog keeps wallpapers visible and live previews updating. Minimizing the window or running in the background pauses incoming previews. Previously approved outgoing previews may continue.

With several previews open, click the device count to manage one at a time. **Stop all sending** ends outgoing previews and disables automatic sharing for those devices. You can keep using the keyboard and mouse. [Manage or revoke preview permissions](docs/README.en.md#optional-wallpaper-and-live-preview)

</details>

<details>
<summary><strong>What happens if I lose the connection?</strong></summary>

**Stop once, resume together.** With 0.8.4 or later on both sides, choose **Stop sharing** on the host. All connected receivers release held keys and buttons and stop exchanging previews. Leave the apps open. Choose **Start sharing** on the host to bring waiting computers back. Each verifies the saved host before accepting input. Choose **Cancel retry** to keep a receiver disconnected. To resume on launch, go to **Settings → Devices**. [Connection and trust](docs/README.en.md#connection-and-trust)

</details>

<details>
<summary><strong>Will Omni Arrow update itself?</strong></summary>

New profiles check GitHub daily while the window is visible. The indicator in **Settings → Updates** spins while the check runs. A blue dot on **Settings** signals a new version. You confirm the download and installation separately. Upgrades keep your previous setting. [Update settings and older versions](docs/updates.md)

</details>

<details>
<summary><strong>Can I drag files or sync a clipboard?</strong></summary>

Omni Arrow shares your keyboard and mouse. This release does not transfer files, synchronize clipboards or stream audio.

</details>

## Build from source

The native app is written in Rust. Install stable Rust, Node.js 22.12 or later, npm and the [native build dependencies](CONTRIBUTING.md). From the repository root, run

```sh
npm ci --prefix web
npm run build --prefix web
cargo build --release --locked
```

Run `target/release/omniarrow` or `target\release\omniarrow.exe`. The published apps run without Rust or Node.js.

[User guide](docs/README.en.md) · [Architecture](docs/architecture.md) · [Security](SECURITY.md) · [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE)

**Test reports** (in Chinese) · [Drag recovery and multiple monitors](docs/verification-0.9.6.zh-CN.md) · [Windows input](docs/verification-0.9.5.zh-CN.md) · [Preview continuity](docs/verification-0.9.4.zh-CN.md) · [Window recovery](docs/verification-0.9.3.zh-CN.md) · [Live preview performance](docs/verification-0.9.2.zh-CN.md) · [Interrupted holds and canvas routing](docs/verification-0.9.1.zh-CN.md) · [Canvas and pause controls](docs/verification-0.9.0.zh-CN.md) · [Three-computer keyboard handoff](docs/verification-0.8.7.zh-CN.md) · [Keyboard return and Wi-Fi latency](docs/verification-0.8.6.zh-CN.md) · [Windows and Linux ARM64](docs/verification-0.8.5.zh-CN.md) · [Update checks](docs/verification-0.8.2.zh-CN.md) · [Installation and reconnects](docs/verification-0.8.0.zh-CN.md) · [Windows and Mac field test](docs/verification-0.6.0.zh-CN.md#lan-retest)

## Star history

<p align="center">
  <a href="https://www.star-history.com/?repos=xkhoshizora%2Fomniarrow&type=date&legend=top-left">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=xkhoshizora%2Fomniarrow&type=date&legend=top-left&theme=dark">
      <img src="https://api.star-history.com/svg?repos=xkhoshizora%2Fomniarrow&type=date&legend=top-left" alt="Omni Arrow’s GitHub stars over time" width="800">
    </picture>
  </a>
</p>
