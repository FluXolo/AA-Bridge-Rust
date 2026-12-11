# rustAAbridge v2.1.0

Built by **Fluxolo** with a Rust core (`aa-proto`, `carlink-proto`, `bridge-core`, `aabridge-jni`) and a Rust-red Android shell (`io.github.fluxolo.rustaabridge`).

## What's New

- **Wired (USB) Latency & Pixelation Fixes:**
  - Fixed mid-frame H.264 stream corruption in `AdbStream::clear_backlog()` so in-flight video frames finish cleanly instead of leaving partial chunks that pixelate the car decoder.
  - Moved USB ADB packet writes onto a dedicated writer thread (`AdbTransport-writer`), skipping per-chunk checksums when `VERSION_SKIP_CHECKSUM` is negotiated.
  - Tightened queuing (`MAX_PULL_QUEUE = 1`, `MAX_PUSH_LAG_MS = 80`), reduced AA video buffering (`max_unacked = 4`), dropped touch move throttle to 16 ms (60 Hz), configured 2s keyframes with zero B-frames (`VBR`), and defaulted to **1080p @ 60 fps / 8 Mbps** (ignoring low car USB bitrate caps).
- **Parked Driving Status (No Lockouts While Parked):**
  - Advertises and reports `DRIVING_STATUS_UNRESTRICTED`, speed `0`, `GEAR_PARK`, and parking brake on so Android Auto does not block typing/search while parked.
- **Opt-In Shizuku Integration (Off by Default):**
  - Automatically starts Android Auto's head unit server when plugged in / connected and stops it 5 seconds after disconnecting.
  - Supports silent verified updates from `FluXolo/AA-Bridge-Rust` GitHub releases (verified by repo URL allowlist, package ID, newer `versionCode`, and SHA-256 signing certificate match).
  - UI tree parsing runs in Rust (`bridge_core::head_unit_ui`) and Shizuku commands use allowlisted system binaries only (no shell).
- **UX & Complete Rebrand to rustAAbridge:**
  - Rust-red launcher icon and dark ember UI theme, **Made by Fluxolo**, all donation popups and third-party payment links removed.
  - New **Skip** button on first-time setup, **one-tap Shizuku status card** on Home, **custom car startup message** setting, and **auto-minimize when streaming**.

## Downloads

- **`rustAAbridge-v2.1.0-universal.apk`** — Universal APK (`arm64-v8a`, `armeabi-v7a`, `x86_64`); works on all supported Android devices.
- **`rustAAbridge-v2.1.0-arm64-v8a.apk`** — Smaller build for 64-bit ARM (`v8a`) phones.
- **`rustAAbridge-v2.1.0-x86_64.apk`** — Smaller build for 64-bit x86 (`x64`) devices/emulators.
- **`SHA256SUMS.txt`** — SHA-256 checksums for verification.

> Note: The package ID changed to `io.github.fluxolo.rustaabridge`, so this installs cleanly alongside or after uninstalling previous `AA Bridge` builds.
