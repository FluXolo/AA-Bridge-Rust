package dev.caraalink.aa

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The service name is the only outside value that reaches a Shizuku command, so it must be a plain Android Auto class. */
class HeadUnitAutoStartTest {
    @Test
    fun acceptsAndroidAutosHeadUnitService() {
        assertTrue(HeadUnitAutoStart.isSafeServiceName(
            "com.google.android.projection.gearhead.companion.DeveloperHeadUnitNetworkService"))
    }

    @Test
    fun rejectsAnythingElse() {
        listOf(
            "",
            "DeveloperHeadUnitNetworkService",
            "com.evil.app.DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearheadx.DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead.companion.OtherService",
            "com.google.android.projection.gearhead.a;reboot;.DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead.a b.DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead.\$(id).DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead.a\n.DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead..DeveloperHeadUnitNetworkService",
            "com.google.android.projection.gearhead." + "a".repeat(300) + ".DeveloperHeadUnitNetworkService",
        ).forEach { assertFalse(it, HeadUnitAutoStart.isSafeServiceName(it)) }
    }
}
