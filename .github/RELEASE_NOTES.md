**1.7.03: Shizuku commands actually run now.**

- **Fixed: head unit server auto-start.** In 1.7.01 and 1.7.02 every Shizuku command was cancelled the moment it started ("process hasn't exited" in the log), so nothing was ever tapped.
- **Fixed: auto-stop.** With the switch on, the head unit server is stopped about 5 seconds after you unplug, even if you started it by hand. It does this by closing Android Auto (force-stop). Plugging back in within that time keeps it running.
- **Fixed: silent in-app updates through Shizuku.** They had the same bug. If Shizuku can't install, Android's own update prompt now appears instead.
- Taps and keys only go to the phone's own screen, never the car's, and it never guesses at items inside an open menu.
- The TRABIZA 67 start screen is always on; its switch is gone.

**Updating from 1.7.02 in the app:** 1.7.02's silent install is the broken one. Stop Shizuku first, then use Settings > Updates and confirm Android's prompt. Start Shizuku again afterwards. Or install the APK below by hand.

Android Auto is always told the car is parked, so it won't lock the keyboard while you drive. Don't type on the move.
