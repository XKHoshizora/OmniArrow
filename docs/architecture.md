# How Omni Arrow moves input

Every computer runs the same executable. At launch the desktop adapter reports its size, settings are loaded and a native window opens. Sharing starts only after a user action. The host owns the physical keyboard, mouse and layout. A receiver initiates a connection to a host and applies input to its own desktop. Neither role can relay input through another machine.

```text
Host                                                Receiver
native input → Router → bounded queue → TLS 1.3/TCP → Receiver → native desktop
                  ↑                                      ↓
           local console                         local disconnect
```

## Window lifecycle

One header contains the product name, session actions and the window controls. On Windows the app reports [native hit-test results for Snap Layouts](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu). On macOS [full-size content](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/fullsizecontentview) keeps AppKit's traffic lights and native full-screen behavior. On X11 the app requests dragging and resizing through the window manager.

The desktop event loop and the input workers have separate lifetimes. Choosing to run in the background hides or minimizes the window and keeps the current session. Quitting stops the session. Cancelling a close request restores the previous panel and clears the pending checkbox. Only confirmed choices can update `window-v1.json`. On macOS, the background action checks the menu bar item before switching to AppKit’s accessory activation policy. If no menu is available it minimizes the window. Reopening restores the regular policy before activating the window. A user-pinned shortcut is left alone.

Windows may skip a requested redraw after the window hides. The event loop switches from polling to waiting in this case, so an idle tray icon does not consume a CPU core. On macOS, an Apple event handler routes a reopen request from Finder to the existing window. Restoring the window leaves the session and input destinations intact.

## First launch and language

The native [quick start](../src/desktop/welcome.rs) is offered to a clean idle profile. It asks where the physical input devices are and reuses the normal invitation and connection panels. Entering or dismissing the guide cannot approve a pairing, send a preview, or start an input session. The user can reopen it from Settings. A successful guided connection shows a direction-specific hint on the host and identifies the controller on the receiver. The guide flag is stored alongside the close behavior in `window-v1.json`.

A single process owns its profile. [Language selection](../src/i18n.rs) follows the OS by default, with an explicit preference in `language-v1.json`. The native app, tray and optional console use the same [catalogue](../locales/messages.json). A live switch reuses the connection and input workers. The Mac permission description comes from the localized bundle resources selected by macOS. The [localization guide](../locales/README.md) covers placeholders and fonts.

## Focus and coordinates

Since 0.8.3, the encrypted introduction advertises an optional `board: 1` capability. After pairing, the host publishes the receiver's offset from the host in layout units, a mouse owner, a keyboard owner, the pin state and the follow policy. Owners are relative to the recipient (host, this receiver or another device). The packet carries no other peer names, IDs or positions. The receiver renders this as a read-only view. It neither changes its own saved layout nor sends these packets back.

The writer coalesces pending updates into one slot behind queued input. A receiver checks the sender's role, capability and offset bounds before updating session state. A new connection starts with no received layout. Peers without that capability keep the existing input protocol and show a layout-unavailable hint on a new receiver.

`src/router.rs` makes the routing decisions. It owns two destinations, a temporary keyboard pin, the last text-like keydown time and held input owners. The follow policy is a saved preference. The pin and destinations last only for the session.

| Policy | On successful crossing | On left press with no other input held |
| --- | --- | --- |
| Smart (default) | Follow when previously together, no held key and no typing in the preceding 900 ms. Otherwise leave the keyboard where it was. | Align the keyboard to the pointer. |
| Click | Keep the previous keyboard destination. | Align the keyboard to the pointer. |
| Always | Move both. | Keep both together. |
| Keyboard pinned | Leave the keyboard where it was, regardless of policy. | Leave it pinned. |

The host samples the typing window once when crossing. There is no timer that moves focus during a pause. Scrolling and right clicks only go to the pointer destination. Typing detection uses physical key categories and time, with no text reconstruction. Keys held during a transition retain ownership. After a remote release, their repeats are consumed until the physical key comes up.

Choosing a keyboard destination pins it. Changing policy preserves the pin. F11 toggles the pin and releasing it aligns both inputs immediately. F12, layout changes and loss of a focused peer reset both inputs to the host. Choosing Always when unpinned aligns immediately. Changing to Smart or Click leaves a pending click intact.

[Layout](../src/layout.rs) is owned by the host and saved by device ID. Coordinates are signed logical centres. One display spans 1,000 units on each axis. Old cardinal slots become adjacent centres around the host. Repeated additions extend a row or column. Dropping close to a seam snaps it, leaving deliberate offsets intact. A central drop exchanges devices. Overlap and invalid coordinates are rejected before committing any settings. Window resizing affects only the drawing transform.

The router considers outward motion toward online neighbours sharing a positive length of edge. Pixel coordinates project onto that shared span at the destination resolution. Corners alone never connect. At a choice of two edges, the stronger outward component wins. The landing is six pixels inside the destination. Relative motion while away is clamped and delivered in absolute coordinates. The host can route directly from one receiver to another, with no peer-to-peer connection or intermediate local warp. A failed middle link returns input to the host if it breaks the path to the focused screen. Layout changes return input home as well. Dragging blocks a crossing. Unpinned local modifier chords also block leaving the host. Always waits for held local keys to be released before leaving.

## Consent and transport

1. The host uses the preferred local route when available. The public six-character locator in `src/connect_code.rs` encodes an RFC 1918 address and a check symbol. Resolution is offline, with no discovery service or new listener. The same IP produces the same locator. `src/app.rs` starts TCP 44171 on the chosen private IPv4 address. A new receiver needs a free slot and an invitation valid for 90 seconds. A previously paired receiver can reconnect explicitly while sharing is enabled.
2. The receiver initiates `Noise_XX_25519_ChaChaPoly_BLAKE2s` through [snow](https://docs.rs/snow/) in `src/link.rs`. Its prologue and initial payload are `OmniArrow/LAN/3/TLS13/X25519MLKEM768`. The second and third handshake payloads each carry the sender's freshly generated Ed25519 SubjectPublicKeyInfo. A two-byte big-endian length bounds each Noise message to 2,048 bytes. Device IDs still come from SHA-256 fingerprints of the static Noise public keys.
3. On the same socket, `src/link/tls.rs` requires a full TLS 1.3 handshake with ALPN `omniarrow/3`, [X25519MLKEM768](https://www.rfc-editor.org/rfc/rfc10024.html), and mutual [raw public key](https://www.rfc-editor.org/rfc/rfc7250.html) authentication. Each peer verifies both the exact key from Noise and the rustls signature check. Resumption, early data and protocol fallback are disabled.
4. Inside TLS each side sends a 1,952-byte ML-DSA-65 public key, followed by a 3,309-byte signature. These two fixed-width exchanges are separate from application framing. [Device authentication](../src/link/device.rs) computes SHA-256 over the protocol string from step 2, the 32-byte Noise handshake hash, the 32-byte [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266.html) TLS exporter with empty context and both signing public keys in host, receiver order. Each side signs the fixed prefix `OmniArrow/LAN/3/device-proof/`, its ASCII role (`host` or `receiver`), a zero byte and that digest. The verifier expects the opposite role. AWS-LC implements the [FIPS 204](https://csrc.nist.gov/pubs/fips/204/final) primitive. These device signatures are separate from TLS raw public key authentication.
5. After proof verification each endpoint checks saved identity bindings. The receiver checks the host address. The host assigns a screen position independently of the peer's metadata. If either side needs confirmation, both display the first six digest bytes as three groups of four hexadecimal characters. Both people must compare the groups and the expected device names before confirming within 90 seconds. The successful ready exchange precedes the activation of input routing. A saved signing fingerprint mismatch terminates the attempt.
6. Within TLS a two-byte big-endian length precedes each 1–2,048 byte payload. JSON control messages include heartbeats. Input flows from host to receiver only. The receiver validates coordinates, keys, buttons and scroll bounds. Session teardown attempts to release every held input.

With `--session-stats` enabled on both peers, diagnostics include the negotiated group and cipher suite reported by rustls, the device signature scheme, the time through device proof verification and sampled round-trip times. These local counters do not include the pairing code or image content. The optional loopback HTTP maintenance console is separate from this LAN transport.

A socket writer drains a 256-event queue. The first pointer position across a seam is preserved. Subsequent adjacent moves can replace each other. Button and key transitions preserve order. Saturation closes the queue and restores local focus. Idle writers send a heartbeat about every 700 ms. The read deadline is three seconds per frame. Network writes and disk I/O stay outside the input callback. The app may take its state lock followed by the router lock. Native callbacks never take the app lock.

Both native and console receivers release held input, restore a parked pointer and clear the view and board before waiting. They retry verified transport interruptions by default with a backoff of 1 to 20 seconds. Starting with 0.8.4, peers advertise `wait_for_host: 1` in the encrypted introduction. With mutual support the host sends a one-byte pause (5) on stop. Waiting receivers retry the saved address every 1, 2, then 4 seconds. Disconnect (3) remains terminal for removal and legacy peers. Only the host can send either marker. An automatic attempt uses `resume_only: true`. An unknown device cannot claim a new invitation through a retry. An authenticated refusal ends the wait. Each reconnection requires the previous device and signing identity.

An explicit local stop clears that computer’s startup target. The host keeps its stopped address in memory for a one-click restart if the interface and a verified pairing still exist. On a receiver, manual disconnection, cancelling retry and disabling retry during a wait all end the current attempt. Optional native startup restoration uses the last verified role and address. The headless console does not restore on launch and has no picture grants.

## Optional thumbnails

The Mac permission guide separates input, local network, wallpaper file access and screen recording. A foreground confirmation temporarily pauses incoming controls. For a wallpaper in a protected location, the sender checks the location before querying file metadata. A local request applies to the current source and expires if the read has not started within five seconds. Dismissal cancels a queued request. A denial stops further reads of that source until another local action. Failed cover generation leaves the built-in artwork in place. The live view requires a separate grant. Accessibility and Input Monitoring are checked according to the role, independently of preview permissions.

On Mac, the exact current poster and matching movie have independent access checks. When only one is accessible the other is skipped on refresh. An explicit retry or change of wallpaper resets the denial state. The system file panel also lets the user choose a local still or movie. A background decoder builds a 192 × 108 preview. A second confirmation checks the recipient and current wallpaper grant again. A manual cover never triggers desktop capture or a search for nearby files. A disconnect, replacement or ended exchange invalidates the selection and any pending confirmation.

Both devices must advertise preview and invitation support during introduction. The native UI binds an explicit grant to the current in-memory peer, connection number and mode. Connections start without a grant or subscription unless a saved bilateral choice is revalidated. A remote request can update interest only. The receiving desktop pauses Omni Arrow input during local confirmation. Local-only previews have no outgoing socket. The browser console advertises no preview capability.

The optional `resume_view` field in the encrypted introduction names the mode saved by a native sender. Each side checks its local device record and signing pin. Both peers must advertise invitation support, confirm prior trust, and specify the same non-static mode. The grant is checked again locally before activation. An absent field leaves previews off. A resumed exchange uses identifier zero on that new channel. One-way requests cannot create it. The profile stores the selected type, device name and optional pin, never a thumbnail.

A type 6 control message carries the request, acceptance, refusal or cancellation together with a mode, direction flag and per-invitation 64-bit identifier. A pending outbound grant cannot transmit. Only an acceptance matching the locally confirmed invitation on that connection activates it. Cancel, timeout, replacement and disconnection invalidate outstanding replies. A one-way request leaves the requester without a grant. Control records have their own bounded queue, behind input and ahead of replaceable thumbnails. A mutual preview can reuse a sent frame on the local card.

After mutual approval, encrypted records beginning with zero carry the viewer's requested mode, the sender's permitted mode and a payload type. Modes 0, 1 and 2 mean built-in art, wallpaper and live desktop respectively. Payload types 0, 3, 4 and 5 carry state, pause, unavailability and unchanged wallpaper. Types 1 and 2 carry a zero-based chunk number and at most 1,920 bytes of little-endian RGB565 pixels. Each complete 192 × 108 image has exactly 41,472 bytes. A new first chunk discards partial data. The remote endpoint supplies no image format, dimensions, decoder settings or file paths.

The sender captures on a separate worker, checks interest and the grant again after capture, and keeps only the latest pending thumbnail. Input takes priority between chunks. The same TCP connection remains subject to transport congestion. A viewer renews interest roughly once per second. A 2.8-second lease bounds stale images and work when the viewer stops renewing. An explicit hide drops the request. System sleep interrupts updates. Wall-clock expiry covers suspend and resume. Stills refresh about every 30 seconds. Live capture runs at most once per second per peer. A full image normally uses 22 unpadded TLS records. Five bytes of chunk header, two bytes of length and 22 bytes of TLS overhead per chunk bring this to about 42,110 bytes before TCP/IP and separate controls.

Choosing a mouse or keyboard target keeps the board subscribed. Local viewing and remote delivery have separate lifetimes. A viewer heartbeat or a local visibility update changes the demand byte on any queued chunks with a matching, still-wanted grant. Revocation, a pause or a remote stop discards those chunks. Worker polling includes capture time in its interval to avoid accumulating capture latency on every frame.

The adapters under `src/preview` read stills separately from the live capture path. On Windows, wallpaper mode looks for the selected primary Wallpaper Engine project's local still in the Steam workshop or provider project folder. An unavailable poster leaves the artwork in place. Live mode stretches the primary desktop into a small DIB. macOS uses ImageIO for still wallpaper and AVAssetImageGenerator for the matching local Dynamic Wallpaper movie while that provider runs. It samples the movie at three seconds, comparing a one-second frame when needed and reserving the opening frame for short or otherwise unusable clips. It preserves highlights and applies a bounded shadow lift only to very dark video covers before quantization. It disables external media references and checks the system wallpaper again before returning. Live capture uses ScreenCaptureKit on macOS 14 and later, and Core Graphics on older supported releases. X11 reads bounded bands of the root drawable. The Linux adapter requires an unlocked logind session and inactive X screen saver. Missing facilities or permissions leave the built-in artwork in place.

## Platform adapters

| File under `src/native` | Host | Receiver |
| --- | --- | --- |
| `windows.rs` | Low-level hooks on one message loop, virtual desktop bounds | Scan codes and absolute coordinates via SendInput |
| `macos.rs` | Quartz event tap, primary display in logical points | Quartz mouse events, scroll axes and physical key map |
| `linux.rs` | XInput 2.1 for local activity, separate X11 grabs and pointer queries | XTest with evdev-based X11 keycodes |

`mod.rs` tracks held inputs and cleans up on loss of focus or connection. Windows hides the local cursor and parks it close to the departure edge. macOS parks an idle pointer along the lower edge, away from hot corners. The router uses one desktop rectangle per computer. Reconnect after changes to monitor geometry.

## Release updates

[Native updates](updates.md) run on worker threads separate from the router and the preview queues. A new desktop profile checks on first launch and at 24-hour intervals while visible. The app retains an existing preference and defers checks while hidden. The user approves download and installation separately. The latter requires an idle application. The LAN protocol and local web console expose no update command. The client trusts one embedded public key, a fixed asset set and stable versioned URLs. Desktop installation and restart use a separate single-instance handoff.

## Local control

The desktop app runs eframe on the main thread. The layout, controls and dialogs in `src/desktop` draw with egui and read an in-process `Snapshot`. Both interfaces issue the same typed `Command` to the Rust core. The native path opens no HTTP listener. The Windows and macOS menus can restore the window, return input to the host, stop sharing or quit. Linux uses the X11 backend and sets `Terminal=false` in its desktop entry.

A per-directory file lock prevents competing instances. A second desktop launch posts an empty marker to the owner. A worker watches that marker and the native tray even when drawing is suspended. By default closing the window asks whether to hide it or quit, with a cancel action. Hiding retains the session, falling back to minimize when the tray is unavailable. Quit waits for input cleanup. The window settings file stores only the confirmed close policy and the theme. Preferences are written by atomic replacement and reset to asking if the file is unreadable.

For controlled local testing the native app accepts `--session-stats` together with an isolated `--config-dir PATH`. Once per second it writes connection state, focus switch count, capture duration, modes and counters to standard output. `tx` counts queued images, `rx` complete images and `drawn` distinct received images submitted for painting on a visible remote card. A paint submission does not guarantee presentation by the compositor. The logs omit pixels, device names and identifiers, addresses and input contents.

Only when both peers explicitly enable diagnostics and finish pairing, a transient `timing` capability enables an application round trip measurement. The host queues one fixed byte (1) about every 137 ms and the receiver queues the fixed reply (2). One request can be outstanding. Both travel through the encrypted connection behind normal input and ahead of replaceable thumbnails. Only the host measures elapsed time. Its `rtt_us` array holds up to 32 samples since the last report. This measures queue, transport and process scheduling delay. It excludes OS input injection and display latency. Diagnostics do not initiate pairing, grant access, start listeners or persist capabilities.

The explicit `--no-open` option starts the maintenance console. The React console in `web/src` is compiled before Rust and embedded using `include_dir`. `src/console.rs` binds an ephemeral IPv4 loopback port and generates a per-launch random capability. The console reads the URL fragment once and removes it from the visible URL. Requests use a bearer header, host validation and origin checks. `GET /api/state` exposes current state. `POST /api/action` sends one typed command. No input events are sent through the web UI.

`src/config.rs` writes a temporary file, syncs it and replaces the previous JSON file. The v2 profile holds the Noise secret key, an independently generated 32-byte signing seed, SHA-256 signing-key fingerprints by Noise ID, name, layout, trusted hosts and follow mode. If v2 is absent, import v1 without modifying it or trusting any signing key. Missing follow preferences default to Smart. A malformed existing v2 file fails closed. Forgetting a device removes its signing fingerprint when no host or receiver record still refers to it. See [security notes](../SECURITY.md) for trust assumptions.

### macOS termination

The confirmation dialog, stored quit preference and tray quit action share a single termination path. The app cancels the viewport close, posts to the AppKit main queue, stops the sharing session and asks NSApplication to terminate while WinitView is still alive. This avoids the Touch Bar observer failure reproduced on the test Mac. The [related upstream issue](https://github.com/storytold/craft-libs/issues/3) describes the same exception. The exit hook also calls the idempotent stop method when macOS initiates termination. Check both the process exit status and fresh diagnostic reports in macOS acceptance tests.
