**1.7.02: in-app updates, and Shizuku auto-start waits for Shizuku.**

Everything in 1.7.01, plus:

- **Update from inside the app.** Settings > **Updates**: tap to check this fork's latest GitHub release, then tap again to download and install it.
  - **With Shizuku set up:** it installs silently, like `adb install`, and the app restarts on the new version.
  - **Without Shizuku:** Android shows its normal "Update this app?" prompt. The first time, Android may ask you to allow AA Bridge to install apps.
  - **Before installing, AA Bridge checks the download:** it came over HTTPS from this fork's releases, it's AA Bridge, it's newer than what you have, and it's signed with the same key as your installed copy. Otherwise it refuses. Android checks the key again too.
  - Unplug from the car before updating, because the app restarts.
- **Fixed: Shizuku auto-start gave up before Shizuku was ready.** Plugging into the car starts AA Bridge from scratch, and Shizuku connects to an app a moment after it starts. Your log shows AA Bridge checked Shizuku 0.5 s after launch, decided it "isn't running", and left the server to you, while Shizuku was actually there 1.8 s later. Now it waits up to 10 s.

From the same log: Android Auto ran for 50 minutes without a problem, and the "parked" sensors went out as they should.

Install: download the APK below and open it on your phone. It installs over earlier releases. From now on, you can also update from Settings > Updates.
