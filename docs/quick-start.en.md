# Omni Arrow 0.9 · Your first crossing

Run the same version on both computers and connect them to the same trusted local network. Wallpaper and screen previews are off by default. Input sharing works with both off.

On Windows, choose [setup or portable ZIP](https://github.com/XKHoshizora/OmniArrow/blob/v0.9.6/docs/windows.md).

**On a Mac**, open the DMG and drag Omni Arrow from the left onto the folder on the right. After copying, eject the disk image in Finder. Press **⇧⌘A** in Finder to open Applications, then double-click Omni Arrow.

## Where are your keyboard and mouse?

1. **On this computer**. Choose this on the computer with the physical keyboard and mouse. If the laptop sits on your right, choose **Right**, leave the network on automatic and select **Create invite**. If you skipped Quick start, select **Add device**.
2. **On the other computer**. Choose this on the laptop. Enter the six-character connection code from the first computer, then select **Join host**. Letters are allowed. Approve any necessary system prompts locally.
3. **Check both screens**. Compare the device names and all three groups of the pairing code. Select **Codes match · Pair** on both computers only if all groups match and you recognize both devices. Otherwise cancel.

Release any held buttons or keys. Move the pointer past the right edge of the first screen. It should appear at the left of the laptop. Move back to the left or press **F12** on the host to bring input home. Press **F11** to pin or unpin the keyboard. The default Smart mode keeps your typing on the original screen while you write. Release the keys and click the new screen to switch.

## Arrange three or more computers

With 0.9.6 on both computers, move a screen on the host to update the pair’s relative positions on the receiver. The mouse and keyboard icons show where the next input will go. Press **F11** on the host to release a pinned keyboard.

**Multiple monitors on one computer** share a card. Cross at the outer edge on your neighbour’s side. After a display change, move back to that computer before starting a new drag.

A **solid blue line** marks an available crossing. When the mouse or keyboard switches screens, a dot travels toward the computer taking control.

Choose a style on each computer under **Settings → Preferences → Link motion**.

- **Breathe** is the default. Pairs of highlights glide apart and back together on available routes. Only the handoff dot points to the device taking control.
- **Still** only animates when you drag a screen or switch input.
- **Traffic** shows recent transfers. Single blue arrows indicate input and double teal arrows indicate previews. Arrow speed is independent of network speed. If there is no direct crossing, arrows beside the remote computer point down for transfers to it and up for transfers from it.

Move any screen, including the host. Drag near a neighbour to snap, drop on its centre to swap or press **Esc** to cancel. A gap no longer stops the pointer. If two computers sit to the right, one above the other, cross high on the right edge for the upper one or low for the lower one. Follow the blue lines as you drag.

- Drag the background to pan. Scroll to zoom around the pointer. Double-click the background or press **F** to fit all screens. Use the controls at the bottom left to find the host, undo or redo a move.
- Click or right-click a remote screen and choose **Pause input** to keep its connection and any active previews. Choose **Resume** on its card to use it again. **Disconnect device** ends that connection and keeps the pairing and position. Press **F12** to bring both inputs home.

**If the pointer stops at the edge of a Windows administrator window**, switch to a regular window first. To keep the administrator window in front, open **Settings → Preferences → Enhanced compatibility → Enable once** on the Windows host and review the Windows prompt. Only the input component runs as administrator. It closes when sharing stops.

## When macOS needs permission

Use the Mac’s own controls. Read the explanation and select **Request access**. If macOS does not prompt you, select **Open System Settings** and find the named category under **Privacy & Security**. Turn on Omni Arrow and select **Check again** in the app. Quit from the menu bar and reopen if prompted.

- **Accessibility** lets a Mac receive clicks and keystrokes. A Mac hosting the keyboard also uses **Input Monitoring** to detect input. **Local Network** connects computers on the same network.
- If macOS blocks a wallpaper, open **Permission guide** on the sending Mac. Choose **Choose an image or video…**, select a local file or an exported copy and review the still thumbnail. Check the named recipient or **Only on this Mac** before confirming. Omni Arrow keeps the thumbnail in memory for this preview only. It never sends the file or its path. You can also keep the default art or review **Privacy & Security → Files and Folders** for the original wallpaper. Only live thumbnails need screen recording.
- **Screen & System Audio Recording** is for live thumbnails only. These can show windows and notifications. No audio is recorded. Wallpaper covers do not require screen recording.

## Next time

**Stop once, resume together.** With 0.8.4 or later on both sides, choose **Stop sharing** on the host. All connected receivers release held keys and buttons and stop exchanging previews. Leave the apps open. Choose **Start sharing** on the host to bring waiting computers back. Each verifies the saved host before accepting input.

Automatic reconnection is on by default. Choose **Cancel retry** or **Disconnect** on one computer to keep it off the desk until you join again. If the host address changes, connect manually. To resume after quitting, enable **Resume sharing when Omni Arrow opens** under **Settings → Devices** on each computer. A manual stop clears that computer’s startup destination.

On Mac, **Run in background** keeps the menu bar icon and hides the running app from the Dock. Open it from the menu bar to restore the window and Dock icon. A shortcut pinned to the Dock stays in place.

Mutual previews ask again unless both devices opt in to the same mode. Revoke saved permissions in **Settings → Devices**.

## Get updates

Install 0.9.6 manually once if you use 0.6.1 or earlier. New profiles check GitHub daily. A blue dot on **Settings** points to a new version. Manage daily checks or check manually under **Settings → Updates**. Upgrades preserve your preference. Confirm the download, stop sharing and choose **Restart and update**. Debian packages open in the system installer. Keep the app in a writable location.

**Coming from 0.5?** Update both computers. Compare the pairing codes again to recognize the new device identities. Your saved layout is kept. The short connection code only locates the host.

**Can’t connect?** Stop sharing and check both computers are on the same network. Recreate the invite, using the network options if needed. Check the host firewall on the trusted network and Wi-Fi client isolation. On macOS, allow Accessibility and, when hosting, Input Monitoring if prompted. On Linux use X11.

[Full English guide](https://github.com/XKHoshizora/OmniArrow/blob/v0.9.6/docs/README.en.md)
