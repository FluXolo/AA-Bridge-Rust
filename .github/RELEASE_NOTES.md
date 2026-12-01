**Release 5.1 (1.7.01): the head unit server really starts by itself now.**

Everything in Release 5, plus:

- **Shizuku auto-start fixed.** Release 5 tried to start Android Auto's head unit service directly. Android blocks that (the service is private to Android Auto, and Shizuku without root can't start it), so you still had to do it by hand. Now AA Bridge does what you do by hand: it opens Android Auto's settings, opens ⋮, taps **Start head unit server**, and goes back. You'll see Android Auto's settings flash on the phone for a second or two.
  - **Phone locked with a PIN or pattern?** It waits until you unlock, then does it.
  - With Shizuku in root mode, it starts the service directly instead, with no taps.
  - **After you unplug:** about 10 seconds later it stops the server by closing Android Auto (`force-stop`).
- **Detailed logs.** Every step is logged under `hu-autostart` in AA Bridge's logs, so if it still doesn't work on your phone, the logs say exactly where it stopped.

Security: Shizuku gives shell-level rights, so all of it sits in one file with a fixed list of commands:
- `am` to open Android Auto's settings or close Android Auto
- `input` to wake the phone, go back or tap
- `uiautomator dump` to read the screen
- `wm dismiss-keyguard` to clear a swipe-only lock screen

Nothing goes through a shell. A tap only happens while Android Auto is the app in front, and only on one of Android Auto's own buttons. Unit tests check that other apps' buttons are never tapped. Nothing outside AA Bridge can trigger it.

⚠️ Android Auto always thinks the car is parked, so it won't lock the keyboard while you drive. Don't type on the move.

Install: download the APK below and open it on your phone. It installs over earlier releases.
