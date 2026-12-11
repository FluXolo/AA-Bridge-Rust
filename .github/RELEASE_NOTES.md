# AA Bridge Rust v2.0.0

Rebuilt from `Trabiz0/AA-Bridge` with the core protocol, transport, session, and diagnostic engine rewritten in Rust.

## What's New

- **Rust Core Architecture (`libaabridge.so` via JNI):**
  - `aa-proto`: Android Auto framing, protobuf helpers, identity/X.509 v1 certificate handling, TLS channel (`rustls`), night mode, service discovery, and full `AaSession` state machine.
  - `carlink-proto`: CarbitLink (`PXC`), QDLink, ADB transport, `CarHello`, Wi-Fi Direct nearby discovery, mirror routing, socket transport, and `CarSession`.
  - `bridge-core`: App/connection state tracking, display/touch coordinate math, link policy, rotating diagnostic logs + zip export, and release update checker.
  - `aabridge-jni`: Panic-safe JNI bridge (`dev.caraalink.nativebridge.NativeBridge`) serving a thin Android Kotlin/Compose shell.
- **Security Audit & Hardening:**
  - Verified zero Shizuku, root (`su`), or accessibility service usage.
  - Enforced HTTPS GitHub-only allowlisting (`https://github.com/` and `https://objects.githubusercontent.com/`) for release pages and APK downloads.
  - Set `android:usesCleartextTraffic="false"` in `AndroidManifest.xml`.
  - Restricted Android Auto TLS connections to loopback addresses (`127.0.0.1` / `::1` / `localhost`).
  - Properly escaped JSON strings in `CarHello` packets and verified `DownloadManager.STATUS_SUCCESSFUL` before launching the installer.

## Downloads

- **`AA-Bridge-Rust-v2.0.0-universal.apk`** — Universal APK (`arm64-v8a`, `armeabi-v7a`, `x86_64`); works on all supported Android devices.
- **`AA-Bridge-Rust-v2.0.0-arm64-v8a.apk`** — Smaller build for 64-bit ARM (`v8a`) phones.
- **`AA-Bridge-Rust-v2.0.0-x86_64.apk`** — Smaller build for 64-bit x86 (`x64`) devices/emulators.
- **`SHA256SUMS.txt`** — SHA-256 checksums for verification.

If you have the upstream AA Bridge installed with a different signing key, uninstall it first before installing this release.
