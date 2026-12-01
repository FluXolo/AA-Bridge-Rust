**1.7.02: Shizuku auto-start waits for Shizuku.**

Everything in 1.7.01, plus:

- **Fixed: auto-start gave up before Shizuku was ready.** Plugging into the car starts AA Bridge from scratch, and Shizuku connects to an app a moment after it starts. Your log shows AA Bridge checked Shizuku 0.5 s after launch, decided it "isn't running", and left the server to you, while Shizuku was actually connected 1.8 s later. Now it waits up to 10 s for Shizuku before deciding.

From the same log: Android Auto ran for 50 minutes without a problem, and the "parked" sensors went out as they should.

Install: download the APK below and open it on your phone. It installs over earlier releases.
