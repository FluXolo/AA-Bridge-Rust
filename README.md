<p align="center">
  <img src="docs/logo.svg" alt="rustAAbridge" width="480" />
</p>

# rustAAbridge

**rustAAbridge** (`FluXolo/AA-Bridge-Rust`, Android package `io.github.fluxolo.rustaabridge`) is a Rust-core rebuild by **Fluxolo** based on [CarAALink](https://github.com/JObersi10/CarAALink) and [AA-Bridge](https://github.com/Trabiz0/AA-Bridge). All core protocols, transports, session state machines, Shizuku UI verification, and diagnostics run in Rust (`rust/`) via JNI (`libaabridge.so`), paired with a thin Kotlin Android shell (`app/`).

rustAAbridge brings Android Auto to cars whose screen only supports CarbitLink (also called EasyConnection) or QDLink phone mirroring.

The app runs on your phone. It starts a local Android Auto session and sends it to the car, over a USB cable or wirelessly (both **QDLink 2.4 GHz Wi-Fi / Hotspot** and **CarbitLink Wi-Fi Direct**). Touches and hardware Back/media keys on the car screen go back to Android Auto.

<p align="center">
  <img src="docs/screenshots/android-auto-starting.webp" alt="Android Auto starting on the screen of a 2026 Geely Emgrand" width="640" />
</p>

## Screenshots

<p align="center">
  <img src="docs/screenshots/home-searching.png" alt="AA Bridge looking for the car" height="440" />
  <img src="docs/screenshots/nearby-cars.jpg" alt="Choosing the car from the Nearby cars list, with the car screen on its phone-link page" height="440" />
  <img src="docs/screenshots/home-connected.jpg" alt="AA Bridge connected, with Android Auto on the car screen" height="440" />
</p>
<p align="center">
  <img src="docs/screenshots/car-screen.jpg" alt="Android Auto with Google Maps and media on the car screen" width="640" />
</p>
<p align="center"><sub>2026 Geely Emgrand (head unit EC-KY-4350), connected wirelessly.</sub></p>

## Will it work in my car?

- **Tested:** 2026 Geely Emgrand (Egypt, head unit EC-KY-4350), over cable and wireless. One other CarbitLink head unit over cable. A 2026 Geely Emgrand with QDLink over cable.
- **Likely to work:** cars from Geely, Chery, Jetour, BAIC, JAC, GAC and Proton whose screen has CarbitLink, EasyConnection or a "phone link" app. This list comes from adapter listings and owner guides, not from our own tests.
- **Tried it in your car?** Open an [issue](../../issues) with the car model and year, the name of the phone-link app on the car screen, cable or wireless, and whether it worked.

## What you need

- An Android 10 or newer phone with Android Auto
- A car whose screen has CarbitLink, EasyConnection or QDLink
- A USB data cable, or Wi-Fi turned on for wireless

## Download

Download the latest release from [Releases](https://github.com/FluXolo/AA-Bridge-Rust/releases/latest):

- **Universal (`*-universal.apk`):** works on all supported devices (`arm64-v8a`, `armeabi-v7a`, `x86_64`).
- **64-bit ARM (`*-arm64-v8a.apk`):** smaller APK for modern `v8a` Android phones.
- **64-bit x86 (`*-x86_64.apk`):** smaller APK for `x64` devices and emulators.

Android asks once to allow installs from your browser or chat app. The app checks for updates by itself.

## Setup

The app walks you through this the first time:

1. Allow notifications, location and the microphone.
2. Turn on Android Auto developer mode: open Android Auto settings and tap Version 10 times.
3. Start Android Auto's server: tap ⋮, then Start head unit server.
4. Connect to your car:
   - **Cable:** plug the phone into the car's USB port, then choose AA Bridge and Always.
   - **Wireless:** tap Connect without a cable, then tap your car. Keep the car screen on the phone-link page.

## Every drive

- **Spare-Phone Wireless Relay (for USB-only cars like Geely Emgrand Luxury 12.3" in Egypt):**
  Turn any old Android 10+ spare phone left plugged into your car's USB port into a **Car Dongle** (`Settings / Home → Wireless & Spare Phone`), set your daily phone to **Main Phone (Stays in Pocket)**, match the 4-digit Pairing Code, and stream wireless Android Auto over your phone's hotspot while audio routes to the car via Bluetooth.
- **Wireless (Built-in Car Wi-Fi — CarbitLink Wi-Fi Direct / QDLink Wi-Fi):** open `Wireless & Spare Phone → My car has built-in Wi-Fi`.
- **Cable:** plug in. Includes optional **Direct H.264 Passthrough**, **Match-Car FPS sync**, **Multi-Touch pinch-to-zoom**, and instant connect (`0 ms` delay when AA server is already running).
- **Optional Shizuku automation:** enable in **Settings → Auto-start Android Auto (Shizuku)** with configurable auto-stop delay (`5s` / `1m` / `5m` / `Never`) and signature-verified updates from `FluXolo/AA-Bridge-Rust`.
- **Simple Everyday UI + Guarded Advanced Settings:** everyday options stay clean on the main Settings screen, with a warning gate and **Reset to defaults** button inside Advanced Settings.

Plugging in the cable while connected wirelessly switches over without restarting Android Auto. Music, navigation voice and calls play through the phone's Bluetooth to the car, so keep the phone paired with the car.

## If something goes wrong

- **"Android Auto needs a tap":** Android Auto's server stops when the phone restarts. Tap the notification, then ⋮ and Start head unit server.
- **Stuck on "Starting…":** go to Settings → Apps → Android Auto → Force stop, then start the server again.
- **The QDLink app opens instead:** go to Settings → Apps → QDLink → Open by default, clear it, then plug in again and choose AA Bridge.
- **Can't find your car:** make sure the car screen is on and showing the phone-link page, Wi-Fi is on, and the phone is close by.

## Known limits

- Android Auto's developer mode is not an official feature, so an Android Auto update can break it.
- Stock QDLink mobile app must be force-stopped or uninstalled when using Wireless QDLink so UDP port `18463` is free.

See [docs/RELEASE_SIGNING.md](docs/RELEASE_SIGNING.md) for generating your own private signing key.

## Building

Needs JDK 17, Android SDK + NDK (`27.2.12479018`), Rust (`stable`), and `cargo-ndk`.

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk

cd rust
cargo test --workspace
cargo build --release -p aabridge-jni
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o ../app/src/main/jniLibs build --release -p aabridge-jni
cd ..

./gradlew assembleRelease
# Or for debug APKs + JVM JNI unit tests:
./gradlew assembleDebug testDebugUnitTest
```

Release builds are signed with `keystore.properties` (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`, gitignored) when present, or fall back to `app/debug.keystore`.

## Credits

Built by **Fluxolo** with a Rust core, forked from [Trabiz0/AA-Bridge](https://github.com/Trabiz0/AA-Bridge), which is based on [CarAALink](https://github.com/JObersi10/CarAALink) by JObersi10. The Android Auto head unit certificate comes from aasdk, see [PROVENANCE.md](app/src/main/assets/aa/PROVENANCE.md).

## License

GPL-3.0, see [LICENSE](LICENSE).

Android Auto is a trademark of Google LLC. rustAAbridge is not affiliated with Google or the makers of CarbitLink or QDLink.
