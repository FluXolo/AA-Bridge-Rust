package dev.caraalink.aa

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HeadUnitUiTest {
    private val aa = HeadUnitUi.AA_PACKAGE

    private fun node(text: String = "", desc: String = "", pkg: String = aa, clickable: Boolean = true, bounds: String) =
        """<node index="0" text="$text" resource-id="" class="android.widget.TextView" package="$pkg" content-desc="$desc" checkable="false" clickable="$clickable" bounds="$bounds" />"""

    private fun screen(vararg nodes: String) =
        """<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0">""" +
            """<node index="0" text="" package="$aa" content-desc="" clickable="false" bounds="[0,0][1080,2400]">""" +
            nodes.joinToString("") + "</node></hierarchy>"

    @Test
    fun findsStartItemInOpenMenu() {
        val nodes = HeadUnitUi.parse(screen(
            node(text = "Start head unit server", bounds = "[600,200][1060,320]"),
            node(text = "Quit developer mode", bounds = "[600,320][1060,440]"),
        ))
        val start = HeadUnitUi.startItem(nodes)
        assertNotNull(start)
        assertEquals(830, start!!.centerX)
        assertEquals(260, start.centerY)
        assertTrue(HeadUnitUi.aaInFront(nodes))
    }

    @Test
    fun recognisesServerAlreadyRunning() {
        val nodes = HeadUnitUi.parse(screen(node(text = "Stop head unit server", bounds = "[600,200][1060,320]")))
        assertNotNull(HeadUnitUi.stopItem(nodes))
        assertNull(HeadUnitUi.startItem(nodes))
    }

    @Test
    fun findsOverflowByDescriptionOrToolbarPosition() {
        val byDesc = HeadUnitUi.parse(screen(
            node(desc = "Navigate up", bounds = "[0,100][140,240]"),
            node(desc = "More options", bounds = "[940,100][1080,240]"),
        ))
        assertEquals("More options", HeadUnitUi.overflowButton(byDesc)!!.desc)

        val arabic = HeadUnitUi.parse(screen(node(desc = "خيارات إضافية", bounds = "[0,100][140,240]")))
        assertNotNull(HeadUnitUi.overflowButton(arabic))

        val byPosition = HeadUnitUi.parse(screen(
            node(desc = "", bounds = "[0,100][140,240]"),
            node(desc = "", bounds = "[940,100][1080,240]"),
            node(text = "General", bounds = "[0,900][1080,1040]"),
        ))
        assertEquals(940, HeadUnitUi.overflowButton(byPosition)!!.left)
    }

    @Test
    fun neverGuessesAMenuRow() {
        // Menu rows are clickable containers with no text of their own.
        val menu = HeadUnitUi.parse(screen(
            node(bounds = "[600,100][1060,220]"),
            node(text = "Quit developer mode", clickable = false, bounds = "[640,130][1000,190]"),
        ))
        assertNull(HeadUnitUi.overflowButton(menu))
        val icon = HeadUnitUi.parse(screen(node(bounds = "[940,100][1080,240]")))
        assertNotNull(HeadUnitUi.overflowButton(icon))
        assertNull(HeadUnitUi.overflowButton(icon, guessByPosition = false))
    }

    @Test
    fun neverGuessesTheBackArrow() {
        // Right-to-left: the back arrow sits where ⋮ usually is.
        val rtl = HeadUnitUi.parse(screen(
            node(desc = "Navigate up", bounds = "[940,100][1080,240]"),
            node(desc = "", bounds = "[0,100][140,240]"),
        ))
        assertEquals(0, HeadUnitUi.overflowButton(rtl)!!.left)
        val onlyBack = HeadUnitUi.parse(screen(node(desc = "Navigate up", bounds = "[940,100][1080,240]")))
        assertNull(HeadUnitUi.overflowButton(onlyBack))
    }

    @Test
    fun neverTargetsAnotherApp() {
        val nodes = HeadUnitUi.parse(screen(
            node(text = "Start head unit server", pkg = "com.evil.app", bounds = "[600,200][1060,320]"),
            node(desc = "More options", pkg = "com.evil.app", bounds = "[940,100][1080,240]"),
        ))
        assertNull(HeadUnitUi.startItem(nodes))
        assertNull(HeadUnitUi.overflowButton(nodes))
        assertFalse(HeadUnitUi.aaInFront(nodes))
    }

    @Test
    fun systemUiDoesNotHideAndroidAuto() {
        val nodes = HeadUnitUi.parse(screen(node(text = "12:00", pkg = "com.android.systemui", bounds = "[0,0][200,60]")))
        assertTrue(HeadUnitUi.aaInFront(nodes))
    }

    @Test
    fun skipsBadBoundsAndEmptyDumps() {
        assertTrue(HeadUnitUi.parse("").isEmpty())
        assertTrue(HeadUnitUi.parse("failed: java.lang.SecurityException").isEmpty())
        val bad = HeadUnitUi.parse(screen(
            node(text = "Start head unit server", bounds = "[600,200][500,100]"),
            node(text = "Start head unit server", bounds = "[-5,0][10,10]"),
            node(text = "Start head unit server", bounds = "[1,2][999999,10]"),
        ))
        assertNull(HeadUnitUi.startItem(bad))
        assertFalse(HeadUnitUi.validPoint(-1, 5))
        assertFalse(HeadUnitUi.validPoint(5, 30_000))
    }

    @Test
    fun decodesEscapedText() {
        val nodes = HeadUnitUi.parse(screen(node(text = "Start head unit server &amp; more", bounds = "[0,0][10,10]")))
        assertEquals("Start head unit server & more", nodes.last().text)
    }
}
