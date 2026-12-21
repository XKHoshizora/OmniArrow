# Updating Omni Arrow

## For users

Install 0.9.4 manually once when upgrading from 0.6.1 or earlier. Quit the old app before replacing it. Keep using the same profile on that computer. Open **Settings → Updates** in the native app. The maintenance console has no installer.

A spinning ring beside **Checking for updates** means Omni Arrow is waiting for version information. Switch tabs at any time. The check can finish in the background and the panel will show the result when you return. If a check fails, you can retry without changing your update preference.

![The Updates panel with daily checks enabled](updates.png)

1. From 0.8.2, a new desktop profile checks GitHub on first launch and every 24 hours. Hiding the window defers a due check until you reopen it. A blue dot on **Settings** takes you to **Updates**. Upgrades preserve the saved switch, including an off value from earlier versions. Turn off **Check automatically each day** for manual checks only. Selecting **Check for updates** also resets the interval.
2. If a newer stable release is available, review the version and size. Confirm the download. The in-memory copy can be cancelled or discarded. Closing the app discards any uninstalled portable download.
3. Stop sharing on the host. A receiver that is already waiting can install directly. Confirm installation separately on each computer. Desktop replacements restart the app and retain your settings, device identities and pairings. Check for updates on each computer separately.

After an explicit **Stop sharing**, restart the host and choose **Start sharing**. Receivers left waiting with automatic reconnection enabled can rejoin the saved host. If a receiver has restarted without startup resume, select the saved host under **Join host**. A manual stop clears the startup destination even when startup resume is enabled.

| Installation | File used by the updater | What happens |
| --- | --- | --- |
| Windows x64, installed or portable | `omniarrow.exe` | Replaces the program at its current path. The folder must be writable. The installed copy refreshes its Windows version record on launch. |
| macOS Universal | Notarized ZIP | Checks the bundle identifier, the same Apple developer team as the installed copy, its signature and Gatekeeper approval. Replaces the whole app. Copy the app out of the DMG first. |
| Linux portable | Architecture-specific tar.gz | Replaces the program in place. Only the regular executable from the expected archive directory is extracted. |
| Debian package | Architecture-specific .deb | Opens the verified package in the desktop’s system handler. Complete installation there and reopen Omni Arrow. |

Windows setup is a separate first-install and repair download. Updating a ZIP copy in place keeps it portable. To add a Start menu entry, quit the old copy and run [setup](windows.md) once. Both editions use the same profile for this Windows account.

The updater contacts GitHub and its release download infrastructure over HTTPS. The request contains the project and file names. Like other download sites, those servers see the requesting network address. No pairing information, previews, profiles or input are sent. A network error leaves the current app usable. Manual downloads remain available on [GitHub Releases](https://github.com/XKHoshizora/OmniArrow/releases).

If a signature or file check fails, keep your current copy. Do not run the rejected file. If installation fails, check free space and write access. A read-only folder or a system-managed install may require reinstalling through the usual installer. On Debian, if a package handler is missing, open the verified .deb from the `updates` folder of the application profile with your system package manager.

## What stays on disk

The desktop checks its own update receipts in the background after startup. It leaves your Downloads folder, manually saved installers, settings, pairings and other applications alone. The installer never sweeps a directory for files that merely look old.

- A normal in-place update removes its temporary files when the attempt ends. If an interrupted extraction is at least a day old, a later launch can remove it after matching the receipt, installation path and expected contents. Unrecognized files and interrupted rollback copies stay available for recovery.
- On Windows the running program can keep its old file in use. After the replacement starts, Omni Arrow verifies both images before retiring the previous file. If it is busy, the app retries and can try again on the next launch.
- On Debian the system installer needs the downloaded package on disk. The desktop checks its signed receipt and file digest before removing a package for an installed version. Pending packages expire after 14 days. Interrupted writes expire after one day and can be retried immediately. This affects only files managed by Omni Arrow. Older downloads without receipts stay untouched.

## What is verified

The client reads [release metadata](https://github.com/XKHoshizora/OmniArrow/releases/latest/download/OmniArrow-update.json) from one project. The JSON envelope carries a UTF-8 payload string and a hex-encoded P-256 ECDSA signature over its exact bytes, using SHA-256 and the fixed 64-byte signature format. [The public key](../src/update/public-key.hex) is built into the executable. Only a strictly newer stable three-part version with the complete platform set is eligible. The app derives the versioned release URL itself, then checks the signed byte count and SHA-256 digest. The schema accepts no executable commands, file paths or external download URLs.

The portable installer stages beside the current program. It retains the previous image during replacement, attempts to restore it on rename or initial startup failure, and waits for the replacement to read the configuration and acknowledge its compiled version. This acknowledgement is an early startup check. A power failure or a later failure to initialize a graphical session can still require manual recovery. The system package manager owns Debian installation and rollback.

## Publishing a stable release

Only on the designated Windows release account, using PowerShell 7.2 or later, after all platform builds and Apple notarization have finished.

1. Review the release files and verify each of the eight updater assets against the tested builds. Write the review hashes to `SHA256SUMS.txt` in lowercase with two spaces before each filename.
2. Run `./scripts/sign_update.ps1 -Check`. This checks the current user’s local signing identity, policy and pinned public key. The private key remains in the Windows key store. Never send it to another device, CI, a repository, an archive or a support ticket.
3. Run `./scripts/sign_update.ps1 -Directory <staging-folder>` once. This creates `OmniArrow-update.json` without overwriting an existing one. Include that file’s digest in the final checksum list.
4. Set `OMNIARROW_VERIFY_RELEASE` to the staging folder. Run `cargo test --locked published_manifest_and_all_local_assets -- --ignored` from the same release sources. Verify the Windows setup, ordinary ZIP, DMG, source and license downloads separately.
5. Publish the tested files, metadata and checksums together on a new stable tag. Keep older tags and assets intact. Run `cargo test --locked published_update_round_trip -- --ignored` on a supported platform to check the public path. This downloads into memory and does not install anything.

The one-time setup option is for a new distribution with no pin. A missing key is a release blocker for this channel. Existing clients cannot trust a replacement automatically. If the key is lost, publish a clear migration notice and distribute a manually verified build with a new public key. Keep device authentication, Apple signing and update signing independent.
