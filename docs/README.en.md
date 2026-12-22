# <img src="../web/public/cursor.svg" width="40" height="40" align="top" alt=""> Omni Arrow user guide

[Project overview](../README.md)

[简体中文](../README.zh-CN.md) · **English** · [日本語](README.ja.md) · [Quick start](quick-start.en.md) · [Security](../SECURITY.md) · [Build and test](../CONTRIBUTING.md)

Move your pointer across the edge of a screen to use a second computer. You can keep typing on Windows while scrolling through a document on your Mac. Each computer keeps its own display. The same Rust app runs on every device, with no account or cloud relay.

![Omni Arrow on Windows with a Linux computer on the left and a Mac on the right. Smart is selected.](console.en.png)

This illustration uses the native app and sample devices. Sharing and previews are off by default.

**In 0.9.6** · [Multiple monitors and drag recovery](#arrange-your-desk) · [Test results in Chinese](verification-0.9.6.zh-CN.md) · [Windows enhanced compatibility](windows.md#english)

Blue links mark active routes. A bright dot moves in the direction of a focus change. A dashed line marks an empty slot or a paused or offline neighbour. [See the animation](board-demo.gif).

## Download 0.9.6

**Update all computers together.** Versions 0.5 and earlier cannot connect to 0.9. If you are moving from [0.5.0](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.5.0), quit the old app before replacing it. Your name, layout, keyboard policy and original identity are retained. Compare the three groups one more time when you reconnect to enroll the new signing keys.

| Platform | Install |
| --- | --- |
| Windows x64 | [Install for this user](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64-setup.exe) or extract the [portable ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-windows-x64.zip) and open `omniarrow.exe`. Neither download is Authenticode-signed. Check the source and hash. |
| macOS 12 or later, Apple silicon or Intel | Open the [notarized DMG](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.dmg) and drag the Omni Arrow icon on the left onto the folder on the right. Once copying finishes, open Omni Arrow from **Applications**. A [ZIP](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-macos-universal-notarized.zip) with the signed app is also available. |
| Linux x86-64 | [Debian / Ubuntu amd64](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_amd64.deb) · [x64 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-x64.tar.gz) |
| Linux 64-bit ARM | [arm64](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_arm64.deb) · [ARM64 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-arm64.tar.gz) |
| Linux 32-bit ARMv7 or newer, hard float | [armhf](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/omniarrow_0.9.6_armhf.deb) · [ARMv7 archive](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/OmniArrow-0.9.6-linux-armv7hf.tar.gz) |

Compare the SHA-256 hash with [SHA256SUMS.txt](https://github.com/XKHoshizora/OmniArrow/releases/download/v0.9.6/SHA256SUMS.txt) on the [release page](https://github.com/XKHoshizora/OmniArrow/releases/tag/v0.9.6). Use `Get-FileHash .\filename.zip` on Windows, `shasum -a 256 filename.dmg` on macOS or `sha256sum filename.deb` on Linux. Substitute the actual filename. Stop if the values differ.

**Windows setup** shows the full installation path. Use **Change** to choose a parent folder on a writable local drive. Setup adds an Omni Arrow subfolder and a Start menu shortcut. A desktop shortcut and launching at sign-in are optional. Run setup again to repair the app or change these choices. Updates keep the selected location. To move it, uninstall in Windows Settings, then install in the new location.

The ZIP skips installation and startup registration. Both editions use the same Windows account’s settings and pairings. Quit the previous copy before switching. Uninstall keeps the profile, including saved trust and any automatic preview choices. For a shared computer, revoke access before uninstalling. [Windows setup guide](windows.md)

**Mac permissions.** Accessibility lets the Mac receive clicks and keystrokes. A Mac hosting the keyboard and mouse also uses Input Monitoring. Local Network lets the computers connect. Select **Open System Settings** to find the relevant switch. Use the copy in Applications. If needed, click **+** to add it, then select **Check again**. [When macOS needs permission](quick-start.en.md#when-macos-needs-permission)

### Linux desktop

Use `dpkg --print-architecture` on Debian-based systems. Choose the package for the installed OS, including on Raspberry Pi, ARM laptops and development boards. Use a software installer to open the .deb, or extract the archive and run `./omniarrow` from your desktop session. The app requires glibc 2.28+, OpenGL and an X11 desktop with XInput 2.1 and XTest. Check that `echo "$XDG_SESSION_TYPE"` prints `x11`. Wayland, XWayland alone, headless systems and ARMv6 are unsupported.

## Updating in the app

If you use 0.6.1 or earlier, quit Omni Arrow and install 0.9.6 manually once. Existing 0.6, 0.7 and 0.8 pairings and screen positions carry over. Keep the same profile on the same computer.

1. Open **Settings → Updates**. A spinning ring shows a check is in progress. New profiles check GitHub once every 24 hours while the window is open. Upgrades keep your saved preference. Turn off **Check automatically each day** to check manually with **Check for updates**.
2. Confirm the download. Omni Arrow checks the publisher’s signature and verifies the file for your platform.
3. Stop sharing, then choose **Restart and update**. The app needs write access to its folder. A Debian installation opens the verified package in your system installer for approval.

[See the updater](updates.png) · [How updates work](updates.md)

## Connect for the first time

![Quick start with the choice of where your keyboard and mouse are connected](guide.en.png)

1. Start the app on both computers on the same trusted LAN. On first launch, choose a language. Later you can change it in **Settings → Preferences → Language** while connected. The system option chooses Simplified Chinese for Chinese, Japanese for Japanese and English otherwise.
2. On the computer with the physical keyboard and mouse, choose **On this computer**. This is the host. Select the side where the other computer sits. Leave network selection on automatic and choose **Create invite**.
3. On the other computer, choose **On the other computer**. Enter the six-character connection code and select **Join host**. Spaces and letter case are optional. You can also paste the host's private IPv4 address.
4. Check the device names and **all three groups of the pairing code** on the two screens. Select **Codes match · Pair** on both computers only if you recognize the devices and every group matches. Otherwise cancel. The invite and verification each have a 90-second limit. The connection code just locates an address and can repeat.
5. Release held buttons and keys. If your laptop is on the right, move past the right edge to enter it from the left. Come back across the same edge or press **F12**.

Skipped the guide? Choose **Add device** on the host or **Join host** on the other computer. **Settings → Show quick start** reopens the guide. If a receiver is idle, choose the saved host under **Join host**.

**Stop once, resume together.** With 0.8.4 or later on both sides, choose **Stop sharing** on the host. All connected receivers release held keys and buttons and stop exchanging previews. Leave the apps open. Choose **Start sharing** on the host to bring waiting computers back. Each verifies the saved host before accepting input.

Automatic reconnection is on by default. Choose **Cancel retry** or **Disconnect** on one computer to keep it off the desk until you join again. If the host address changes, connect manually. To resume after quitting, enable **Resume sharing when Omni Arrow opens** under **Settings → Devices** on each computer. A manual stop clears that computer’s startup destination.

Closing the window normally asks what to do. **Run in background** keeps the link active. Reopen from the notification area on Windows, the menu bar on Mac or the taskbar when no tray is available. **Quit** stops sharing. **Don’t ask again** saves a choice when you select background or quit. You can reset it in Settings.

On Mac, **Run in background** keeps the menu bar icon and hides the running app from the Dock. Open it from the menu bar to restore the window and Dock icon. A shortcut pinned to the Dock stays in place.

## Arrange your desk

Use 0.8.3 or later on both computers. The receiver shows its own position relative to the host, including offsets. It also shows separate mouse and keyboard targets and the host’s follow mode. Other receivers’ names and positions stay on the host. An older host can still send input but cannot provide this layout.

Move any screen, including the host. Drag near a neighbour to snap, drop on its centre to swap or press **Esc** to cancel. You can cross a gap or move diagonally between two screens. Small offsets in an L-shaped layout keep the two main routes stable. If two computers sit to the right, one above the other, cross high on the right edge for the upper one or low for the lower one. Follow the blue lines as you drag.

**More than one monitor on a computer?** Keep a single card. Cross at the outermost edge facing the neighbouring computer. The pointer skips empty space between monitors. When the receiver’s display layout changes, an active drag ends. Move back across the edge before clicking again. Upgrade both ends for automatic remapping.

- Drag the background to pan. Scroll to zoom around the pointer. Double-click the background or press **F** to fit all screens. Use the controls at the bottom left to find the host, undo or redo a move.
- Click or right-click a remote screen and choose **Pause input** to keep its connection and any active previews. Choose **Resume** on its card to use it again. **Disconnect device** ends that connection and keeps the pairing and position. Press **F12** to bring both inputs home.

- **Three in a row** — Add two computers on the right. Move through the middle screen to reach the last one. Press **F11** to pin or unpin the keyboard. Press **F12** to return straight home.
- **Shared edges** — Staggered neighbours use part of an edge. An offline or paused middle computer drops out of the route.
- **To rearrange the desk** — Use **Auto-arrange** next to the heading. Layout history lasts until the device list changes or you quit. A saved pause survives reconnection. Resuming leaves the current input targets alone.

![A host and two receivers in a row](screen-row.png)

### Read the lines between screens

Choose **Settings → Preferences → Link motion**. Each computer remembers its own style. Changing it never starts a preview.

| Preview | Link motion |
| :---: | --- |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="link-breathe-still.svg"><img src="link-breathe.svg" width="350" alt=""></picture> | **Breathe** (default) · Highlights move apart and back together to show where you can cross. A dot shows where your input moves when you switch. |
| <img src="link-still.svg" width="350" alt=""> | **Still** · Reduce CPU use. Lines move only when you drag a screen or switch input. |
| <picture><source media="(prefers-reduced-motion: reduce)" srcset="link-traffic-still.svg"><img src="link-traffic.svg" width="350" alt=""></picture> | **Traffic** · Blue arrows show where input goes. Teal double arrows show where previews go. They appear with activity and move at a fixed speed. |

[Three-computer test](verification-0.9.2.zh-CN.md) · With live previews on, Breathe and active Traffic averaged about 60 canvas updates per second in steady use. Preview images still update at most once a second. On the six-core Jetson we tested, switching from Breathe to Still reduced average app CPU use from 12.74% to 0.49% of total capacity.

[Keyboard and layout checks](verification-0.9.1.zh-CN.md) · [Canvas checks](verification-0.9.0.zh-CN.md) · [Three-computer keyboard test](verification-0.8.7.zh-CN.md) (in Chinese)

## Decide where typing goes

**If the pointer stops at the edge of a Windows administrator window**, switch to a regular window first. To keep the administrator window in front, open **Settings → Preferences → Enhanced compatibility → Enable once** on the Windows host and review the Windows prompt. Only the input component runs as administrator. It closes when sharing stops.

| Keyboard mode | When you cross an edge |
| --- | --- |
| **Smart**, the default | The keyboard follows unless you have just typed within 0.9 seconds or are holding a key. In that case release the keys and left-click on the new screen. Waiting and scrolling keep the current target. |
| **On click** | Move the pointer freely. Left-click on a screen to send typing there. |
| **Always** | Switch the keyboard on every successful crossing. |

If Windows reports an interruption, release the keys, check the active field and cross again. The connection stays open. Omni Arrow discards any keystrokes with an uncertain destination.

Choose a keyboard target to pin it independently of the mouse. **F11** toggles the pin. Unpinning moves the keyboard to the pointer. **F12** brings both inputs home and clears the pin. Some keyboards require Fn. Check the keyboard icon before typing private data. Dragging with a mouse button down does not cross an edge.

Keys are sent by physical position. Layouts, IMEs, media keys, games, elevated windows and protected shortcuts can behave differently. The Windows key maps to Command on Mac. Each computer has one rectangular area. Reconnect after display changes. Clipboard and file transfers are outside this release.

## Optional wallpaper and live preview

If macOS blocks a wallpaper, open **Permission guide** on the sending Mac. Choose **Choose an image or video…**, select a local file or an exported copy and review the still thumbnail. Check the named recipient or **Only on this Mac** before confirming. Omni Arrow keeps the thumbnail in memory for this preview only. It never sends the file or its path. You can also keep the default art or review **Privacy & Security → Files and Folders** for the original wallpaper. Only live thumbnails need screen recording.

Choose **Previews** to change your own card. For another computer, click its screen on the host and choose **Set preview**. Pairing alone gives no permission to see a desktop.

- **Wallpaper** uses a still image without app windows. The app checks again about every 30 seconds. Wallpaper Engine on Windows and Dynamic Wallpaper on Mac can provide a local cover when a matching source is available. Other apps may leave the system background in place. Missing covers fall back to the built-in art. Wallpaper mode never starts a screen capture.
- **Live screen** can include private windows and notifications. Thumbnails are 192 × 108 at up to one frame a second, roughly 0.34 Mbps per active direction. This is the primary display on Windows and macOS and the X11 desktop on Linux. Locking pauses capture. A sleeping computer cannot refresh a preview. Turning off a monitor alone may leave the computer awake.
- Choose **Share both wallpapers** or **Share both screens**, check the device name and confirm the invitation. The other computer must open **View invite** and agree locally. Choose **View only** first to request one direction. The invitation expires after two minutes. Changing to live screen requires fresh consent.
- Stop the exchange on a device card to end previews without disconnecting the keyboard and mouse.

**Several previews.** Click the device count in the banner to manage each device. **Stop all sending** turns off outgoing previews and automatic sharing for those devices. View-only sessions and input remain connected.

**Remember a preview.** By default each new link asks again. After a successful two-way exchange, you can reuse the last choice. To skip the prompt, both people must opt in on their own computer for the same device and picture type. The app rechecks both identities on each connection. One-way requests cannot enable this. Choose **End sharing** on that device, revoke it in **Settings → Devices** or use **Stop sending previews** in the tray to withdraw your permission.

**While the canvas is visible.** Settings, the close dialog and switching to another app leave approved previews running. Minimize Omni Arrow or send it to the background to pause incoming previews. Restoring the window requests fresh images. Approved outgoing previews may continue while the window is hidden.

## Connection and trust

The host listens only while sharing, on TCP 44171 at the selected private IPv4 address. Avoid port forwarding. If the connection fails, check that both versions match and the network allows devices to reach one another. Check the firewall for this app on the trusted network. Stop sharing, create another invite and check network options if the host has multiple adapters.

Your connection is encrypted and saved identities are verified each time. A changed identity stops the connection. Verify the device before removing an old trust record and pairing again. Do not share the profile or copy it between machines. Both `device-v1.json` and `device-v2.json` contain secrets.

For details see the [security model](../SECURITY.md), [protocol](architecture.md) and [update verification report in Chinese](verification-0.8.2.zh-CN.md).

## Build from source

Use stable Rust, Node.js 22.12+ and npm. Run `npm ci --prefix web`, `npm run build --prefix web`, then `cargo build --release --locked`. The executable in `target/release` embeds its console. See [Contributing](../CONTRIBUTING.md) for native dependencies and tests.

[MIT license](../LICENSE)
