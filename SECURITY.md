# Security and consent

Treat the controlling computer as having the same power as a person at your keyboard. Use it only on computers you own or have explicit permission to operate. Use a trusted local network. Keep TCP 44171 off the public internet.

## Hybrid key agreement

Omni Arrow 0.8.x requires TLS 1.3 with **X25519MLKEM768** for every LAN session. This [RFC 10024 group](https://www.rfc-editor.org/rfc/rfc10024.html) combines X25519 and [ML-KEM-768](https://csrc.nist.gov/pubs/fips/203/final). Our [TLS adapter](src/link/tls.rs) restricts [rustls with AWS-LC](https://docs.rs/rustls/latest/rustls/crypto/aws_lc_rs/kx_group/index.html) to that group and verifies the result before exchanging device metadata, pairing decisions, input or optional thumbnails. Resumption and early data are disabled. Upgrade **both** endpoints. Old peers cannot connect and there is no classical fallback.

The [device handshake](src/link.rs) keeps the existing Noise XX identity and three-group pairing check. It binds a fresh Ed25519 public key for each endpoint to that handshake. Both TLS peers require the exact [raw public key](https://www.rfc-editor.org/rfc/rfc7250.html) from the other device and verify its TLS signature. There is no general-purpose certificate authority or DNS trust on this connection.

## Device authentication

Both devices also have a persistent **ML-DSA-65** signing key, independent of the Noise key. Before any names, layout, input or preview data are exchanged, each peer verifies a role-specific [device proof](src/link/device.rs) made with [AWS-LC](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/signature/index.html). The proof binds the Noise handshake, the [TLS exporter](https://www.rfc-editor.org/rfc/rfc9266.html), the protocol version and both ordered ML-DSA public keys. Both sides compare a short code derived from this same transcript, then pin both identities. Each connection requires both proofs and both saved identities for unattended recognition. A changed signing key for a known device is rejected.

Version 0.5 stored only the Noise identity. The first run of 0.6 or newer copies the previous layout and identity, creates a new signing key and requires a fresh comparison on both devices. A previous approval cannot authenticate a new key. A failed or declined comparison does not enroll that key. Existing preview permissions never carry over. The on-disk migration leaves the old file intact. Upgrade all computers together.

[ML-DSA](https://csrc.nist.gov/pubs/fips/204/final) is used at the application layer. Noise X25519 and TLS Ed25519 operations still run. The operating system's publisher signatures are separate. The combined protocol is specific to Omni Arrow and has not been independently audited. The project makes no claim of FIPS validation or protection from a compromised endpoint.

## Before connecting

- Confirm the expected device and **all three groups** of the pairing code on both screens. Cancel if either screen differs or an unexpected request appears. A name or six-character connection code alone does not establish identity.
- If a host identity changes, verify the computer in person before removing trust and pairing again. Remove retired peers on the host and remove the saved host on the receiver.
- The controlling computer sees physical key events while sharing. Each selected receiver sees what is sent to it. Check the keyboard destination before entering sensitive information. Pause sharing during sensitive work.
- Keep a local way to disconnect. F12 returns both inputs to the host. It leaves sharing active. Stop sharing on the host or disconnect on the receiver to end a session. Running in the background or minimizing retains the connection. Quitting ends the session.
- Stopping on the host closes all input and preview sessions. With 0.8.4 or later on both ends, an open receiver with automatic retry enabled waits for that host by default. It connects only to the saved address and rechecks both identities. On the receiver, use **Disconnect** or **Cancel retry** to leave. Remove trust before sharing the computer with anyone else. Startup restoration is opt-in. A manual stop clears the local startup destination. Quitting alone keeps it.
- Retain system permission checks. Use the minimum permissions needed for the normal desktop. Do not turn off OS protections to run an unsigned build.

## Protect local data

Desktop launches use an in-process native interface. Only explicit `--no-open` mode starts the loopback HTTP server and prints a private console link. It grants control for the lifetime of that process. Never paste it or a screenshot of that terminal into an issue.

Treat both `device-v2.json` and the legacy `device-v1.json` as secrets. These files contain unencrypted private material and trust records. Keep the profile directory private and use a separate identity on every computer. Never sync, attach or commit either file. To replace a compromised identity, disconnect and quit on that computer, secure **both** files outside the profile, remove the old trust on all other devices and start again. Leaving a v1 file behind allows it to be imported again. Revoke a retired peer on both computers, including in any older installation you still use. Window settings and the language preference contain no device key.

## Optional images

The six-character connection code encodes a private IPv4 address and includes a typo check. It is public and reusable. Invitations still expire, and users must verify the independent pairing code on both machines.

Built-in art is the default. In the native app each sender must confirm a specific destination and image type. The confirmation dialog pauses incoming Omni Arrow input. Screen capture can include credentials, notifications and other private content. A wallpaper can contain personal photos. Wallpaper mode reads a local still. On Windows this can be the configured Wallpaper Engine poster in the active local project. The app never substitutes a screenshot. The browser console cannot grant or request image access.

To resume a mutual preview, each sender must have opted in locally for this peer and this mode after a successful exchange. The native client checks the saved device identity, signing-key pin and matching choice during a fresh authenticated connection. Older peers and one-way requests cannot enable automatic sending. A wallpaper choice never authorizes live capture. Revoke a saved choice in Preferences, end that exchange or stop sending from the tray. A receiver cannot revoke a sender’s stored choice on its behalf. The Windows uninstaller preserves the profile. Revoke permissions and forget devices before handing over an account.

A Mac user can select a local image or video in the system file picker. Only an explicitly confirmed still thumbnail can enter the active wallpaper exchange for that peer. Ending the exchange or connection discards the selection. Even a saved mutual wallpaper preference cannot restore a chosen file after disconnection. Omni Arrow does not persist the file, thumbnail or path.

An approved sender can keep sending while its own window is hidden. Revoke access with **停止发送** or the tray or menu bar action **停止发送画面**. Disconnection ends the active grant. A saved opt-in can create a new grant after reconnection. F12 changes input focus only. Stale thumbnails expire. Lock checks depend on the operating system and desktop environment. Close previews before sensitive work even if the monitor is off. A recipient can retain anything already received.

There is no input history feature, telemetry service, remote shell or shared clipboard protocol. The UI can copy the host IP at the user's request. The application cannot protect a compromised endpoint, a malicious local process with the user's permissions, or input entered on a deliberately trusted but unsafe machine. An unexpected process crash can interrupt normal key cleanup. The protocol and binaries have not undergone an independent security audit.

## Application updates

New desktop profiles contact GitHub Releases on first launch and every 24 hours while the window is visible. Upgrades preserve the saved setting. Disable **Check automatically each day** under **Settings → Updates** to contact GitHub only for manual updates. Downloading and activating a release require separate confirmation. The client accepts only verified metadata signed by the dedicated publisher key and verifies the exact file length and SHA-256 digest before activation. The host and its peers cannot trigger installation on another device. This distribution signature is independent of LAN authentication, Apple Developer ID and Windows Authenticode. The portable Windows executable is not Authenticode-signed. Check the origin of a first install separately. See [updating and signing](docs/updates.md).

## Reporting

Contact the repository maintainers privately. If no private channel is available, ask for a contact without including sensitive details in a public post. Include the version, platform, role, impact and minimal reproduction using disposable test devices. Omit keys, console links, pairing codes, local addresses and anything typed during use. This preview has no long-term support branch.
