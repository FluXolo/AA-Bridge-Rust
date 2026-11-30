**Release 5: no more safety pause, and the head unit server starts by itself.**

Everything in Release 4, plus:

- **No more safety pause / "not available while driving" when parked.** Release 4 already sent Android Auto the "parked" driving status. This also reports the parking brake as on, the gear as Park and the speed as 0, which is what a real car sends.
- **Optional: start the head unit server automatically (Shizuku).** In Settings, turn on *Start head unit server automatically*. When you plug into the car, AA Bridge starts Android Auto's head unit server for you. About 10 seconds after you unplug, it stops it again.
  - Needs the [Shizuku](https://shizuku.rikka.app/) app running, and you approve AA Bridge in Shizuku's own prompt. Off by default.
  - If Android Auto refuses the start (some versions only allow it with Shizuku in root mode), you get the usual "tap Start head unit server" message, so nothing is worse than before.
- **TRABIZA 67 can be switched off** in Settings (*TRABIZA 67 start screen*). Off brings back the plain "Starting…" screen.

Security: Shizuku gives an app shell-level rights, so this is kept narrow. The only command AA Bridge ever runs through it is `am` (start/stop service, force-stop), aimed only at Android Auto's own package. It runs without a shell, so nothing can be injected. Nothing outside the app can trigger it, and it does nothing unless you switch it on and approve it.

⚠️ Android Auto always thinks the car is parked, so it won't lock the keyboard while you drive. Don't type on the move.

Install: download the APK below and open it on your phone. It installs over Releases 1–4.
