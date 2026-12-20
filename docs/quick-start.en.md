# Omni Arrow 0.8 · Your first crossing

Run the same version on both computers and connect them to the same trusted local network. Wallpaper and screen previews are off by default. Input sharing works with both off.

On Windows, choose [setup or portable ZIP](https://github.com/XKHoshizora/OmniArrow/blob/v0.8.3/docs/windows.md).

**On a Mac**, open the DMG and drag Omni Arrow from the left onto the folder on the right. After copying, eject the disk image in Finder. Press **⇧⌘A** in Finder to open Applications, then double-click Omni Arrow.

## Where are your keyboard and mouse?

1. **On this computer**. Choose this on the computer with the physical keyboard and mouse. If the laptop sits on your right, choose **Right**, leave the network on automatic and select **Create invite**. If you skipped Quick start, select **Add device**.
2. **On the other computer**. Choose this on the laptop. Enter the six-character connection code from the first computer, then select **Join host**. Letters are allowed. Approve any necessary system prompts locally.
3. **Check both screens**. Compare the device names and all three groups of the pairing code. Select **Codes match · Pair** on both computers only if all groups match and you recognize both devices. Otherwise cancel.

Release any held buttons or keys. Move the pointer past the right edge of the first screen. It should appear at the left of the laptop. Move back to the left or press **F12** on the host to bring input home. Press **F11** to pin or unpin the keyboard. The default Smart mode keeps your typing on the original screen while you write. Release the keys and click the new screen to switch.

## Arrange three or more computers

With 0.8.3 on both computers, move a screen on the host to update the pair’s relative positions on the receiver. The mouse and keyboard icons show where the next input will go. Press **F11** on the host to release a pinned keyboard.

On the host, drag any screen, including your own. Move it near a neighbour to snap their edges together. Drop on a screen’s centre to swap places. You can put two computers to the right of the host and move through them in order. With staggered screens, cross along the part where the edges meet. A gap, a corner or an offline computer breaks the route. Press **F12** to return home.

## When macOS needs permission

Use the Mac’s own controls. Read the explanation and select **Request access**. If macOS does not prompt you, select **Open System Settings** and find the named category under **Privacy & Security**. Turn on Omni Arrow and select **Check again** in the app. Quit from the menu bar and reopen if prompted.

- **Accessibility** lets a Mac receive clicks and keystrokes. A Mac hosting the keyboard also uses **Input Monitoring** to detect input. **Local Network** connects computers on the same network.
- **Files and Folders** is optional for protected wallpaper sources. Choose **Permission guide → Read wallpaper cover**. After a denial, expand Omni Arrow in this category and allow the matching folder or other apps’ data if you wish. You can keep the default artwork and still share input.
- **Screen & System Audio Recording** is for live thumbnails only. These can show windows and notifications. No audio is recorded. Wallpaper covers do not require screen recording.

## Next time

Choose **Start sharing** on the host. On the laptop choose **Join host** and select the saved host. Open **Settings** to change language or show Quick start again. Background mode keeps connections open. Quitting disconnects them.

**Reconnecting.** An interrupted link retries by default after both devices have verified each other. Manual disconnect cancels retry. To resume after quitting, enable **Resume sharing when Omni Arrow opens** in Preferences on both computers. Start the host first or keep automatic retry on. If the network address changes, connect manually. Signing in to Windows can launch the installed app independently of these choices.

Mutual previews ask again unless both devices opt in to the same mode. Revoke saved permissions in Preferences.

## Get updates

Install 0.8.3 manually once if you use 0.6.1 or earlier. New profiles check GitHub daily. A blue dot on **Settings** points to a new version. Manage daily checks or check manually under **Settings → Updates**. Upgrades preserve your preference. Confirm the download, stop sharing and choose **Restart and update**. Debian packages open in the system installer. Keep the app in a writable location.

**Coming from 0.5?** Update both computers. Compare the pairing codes again to recognize the new device identities. Your saved layout is kept. The short connection code only locates the host.

**Can’t connect?** Stop sharing and check both computers are on the same network. Recreate the invite, using the network options if needed. Check the host firewall on the trusted network and Wi-Fi client isolation. On macOS, allow Accessibility and, when hosting, Input Monitoring if prompted. On Linux use X11.

[Full English guide](https://github.com/XKHoshizora/OmniArrow/blob/v0.8.3/docs/README.en.md)
