**1.7.05: head unit server auto-start recovers when Android Auto's settings close.**

From your logs: on the first drive of the day 1.7.04 tapped **Start head unit server** by itself and stopped it after you unplugged. On the next drive, right after Android Auto had been closed, the tap meant for the ⋮ menu sent the phone back to the home screen, so you had to start the server yourself.

- If Android Auto's settings close part-way, AA Bridge now opens them again and retries, up to twice.
- When it has to guess where the ⋮ button is, it never picks a labelled button such as the back arrow.
- The log now records exactly which button it tapped, so if it misses again we can see why.

Update: Settings > Updates (with Shizuku running it installs by itself), or download the APK below.
