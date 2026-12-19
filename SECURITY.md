# Security and consent

Omni Arrow is an early preview. Treat the controlling computer as having the same power as a person at your keyboard. Use it only on computers you own or have explicit permission to operate. Use a trusted local network. Keep TCP 44171 off the public internet.

## Hybrid key agreement

Omni Arrow 0.5.0 requires TLS 1.3 with **X25519MLKEM768** for every LAN session. This [RFC 10024 group](https://www.rfc-editor.org/rfc/rfc10024.html) combines X25519 and [ML-KEM-768](https://csrc.nist.gov/pubs/fips/203/final). Our [TLS adapter](src/link/tls.rs) restricts [rustls with AWS-LC](https://docs.rs/rustls/latest/rustls/crypto/aws_lc_rs/kx_group/index.html) to that group and verifies the result before exchanging device metadata, pairing decisions, input or optional thumbnails. Resumption and early data are disabled. Upgrade **both** endpoints. Old peers cannot connect and there is no classical fallback.

The [device handshake](src/link.rs) keeps the existing Noise XX identity and three-group pairing check. It binds a fresh Ed25519 public key for each endpoint to that handshake. Both TLS peers require the exact [raw public key](https://www.rfc-editor.org/rfc/rfc7250.html) from the other device and verify its TLS signature. There is no general-purpose certificate authority or DNS trust on this connection. Saved device fingerprints remain usable after the upgrade.

The post-quantum component applies to **session key establishment**. Device authentication and signatures still use classical algorithms. The device handshake, its binding to TLS and the application protocol are specific to Omni Arrow. They have not received an independent security audit. No claim of FIPS validation is made.

## Before connecting

- Confirm the expected device and **all three groups** of the pairing code on both screens. Cancel if either screen differs or an unexpected request appears. A name or six-character connection code alone does not establish identity.
- If a host identity changes, verify the computer in person before removing trust and pairing again. Remove retired peers on the host and remove the saved host on the receiver.
- The controlling computer sees physical key events while sharing. Each selected receiver sees what is sent to it. Check the keyboard destination before entering sensitive information. Pause sharing during sensitive work.
- Keep a local way to disconnect. F12 returns both inputs to the host. It leaves sharing active. Stop sharing on the host or disconnect on the receiver to end a session. Running in the background or minimizing retains the connection. Quitting ends the session.
- Retain system permission checks. Use the minimum permissions needed for the normal desktop. Do not turn off OS protections to run an unsigned build.

## Protect local data

Desktop launches use an in-process native interface. Only explicit `--no-open` mode starts the loopback HTTP server and prints a private console link. It grants control for the lifetime of that process. Never paste it or a screenshot of that terminal into an issue.

The user configuration file contains an unencrypted device private key and trust records. Keep its directory private. Use a separate identity on every computer. Do not sync or commit the file. To replace a compromised identity, stop sharing, exit, move the configuration file to secure storage, remove the old trust on other devices, restart and pair again.

## Optional images

The six-character connection code encodes a private IPv4 address and includes a typo check. It is public and reusable. Invitations still expire, and users must verify the independent pairing code on both machines.

Every connection starts with built-in art. In the native app each sender must confirm a specific destination and image type. The confirmation dialog pauses incoming Omni Arrow input. Screen capture can include credentials, notifications and other private content. A wallpaper can contain personal photos. Wallpaper mode reads a local still. On Windows this can be the configured Wallpaper Engine poster in the active local project. The app never substitutes a screenshot. The browser console cannot grant or request image access.

An approved sender can keep sending while its own window is hidden. Revoke access with **停止发送** or the tray or menu bar action **停止发送画面**. Disconnecting also clears the grant. F12 changes input focus only. Stale thumbnails expire. Lock checks depend on the operating system and desktop environment. Close previews before sensitive work even if the monitor is off. A recipient can retain anything already received.

There is no input history feature, telemetry service, remote shell or shared clipboard protocol. The UI can copy the host IP at the user's request. The application cannot protect a compromised endpoint, a malicious local process with the user's permissions, or input entered on a deliberately trusted but unsafe machine. An unexpected process crash can interrupt normal key cleanup. The protocol and binaries have not undergone an independent security audit.

## Reporting

Contact the repository maintainers privately. If no private channel is available, ask for a contact without including sensitive details in a public post. Include the version, platform, role, impact and minimal reproduction using disposable test devices. Omit keys, console links, pairing codes, local addresses and anything typed during use. This preview has no long-term support branch.
