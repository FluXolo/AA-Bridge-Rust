package dev.caraalink.aa

/**
 * Reads a `uiautomator dump` of Android Auto's settings screen and finds what
 * to tap: the "Start head unit server" menu item, or the ⋮ overflow button
 * that opens the menu. Pure parsing with no Android calls, so it's unit-tested.
 *
 * Only nodes that belong to Android Auto's package are ever returned, so a tap
 * can't land in another app that happens to be on screen.
 */
object HeadUnitUi {
    const val AA_PACKAGE = "com.google.android.projection.gearhead"

    data class Node(
        val text: String,
        val desc: String,
        val pkg: String,
        val clickable: Boolean,
        val left: Int,
        val top: Int,
        val right: Int,
        val bottom: Int,
    ) {
        val centerX get() = (left + right) / 2
        val centerY get() = (top + bottom) / 2
        val label get() = "$text $desc".trim()
        /** For the log: what was tapped and where. */
        val where get() = "'${label.take(40)}' [$left,$top][$right,$bottom]"
    }

    private val NODE = Regex("<node\\b[^>]*?/?>")
    private fun attr(tag: String, name: String): String =
        Regex("\\s$name=\"([^\"]*)\"").find(tag)?.groupValues?.get(1)?.let(::unescape) ?: ""
    private val BOUNDS = Regex("^\\[(\\d{1,5}),(\\d{1,5})]\\[(\\d{1,5}),(\\d{1,5})]$")

    private fun unescape(s: String) = s.replace("&quot;", "\"").replace("&apos;", "'")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")

    fun parse(xml: String): List<Node> = NODE.findAll(xml).mapNotNull { m ->
        val tag = m.value
        val b = BOUNDS.find(attr(tag, "bounds"))?.groupValues ?: return@mapNotNull null
        val (l, t, r, bt) = b.drop(1).map(String::toInt)
        if (r <= l || bt <= t) return@mapNotNull null
        Node(attr(tag, "text"), attr(tag, "content-desc"), attr(tag, "package"),
            attr(tag, "clickable") == "true", l, t, r, bt)
    }.toList()

    /** Android Auto's developer menu items. They're not translated, but match loosely anyway. */
    private val START = Regex("start\\s+head\\s*unit\\s+server", RegexOption.IGNORE_CASE)
    private val STOP = Regex("stop\\s+head\\s*unit\\s+server", RegexOption.IGNORE_CASE)
    /** The ⋮ button's description: English, Arabic, or the generic "options". */
    private val OVERFLOW = Regex("more options|^options$|خيارات|المزيد", RegexOption.IGNORE_CASE)

    fun onlyAa(nodes: List<Node>) = nodes.filter { it.pkg == AA_PACKAGE }

    /** True when Android Auto owns the screen (its nodes are there and no other app's are, ignoring the system UI). */
    fun aaInFront(nodes: List<Node>): Boolean {
        val apps = nodes.map { it.pkg }.filter { it.isNotEmpty() && it != "com.android.systemui" }.toSet()
        return apps == setOf(AA_PACKAGE)
    }

    fun startItem(nodes: List<Node>): Node? = onlyAa(nodes).firstOrNull { START.containsMatchIn(it.label) }

    fun stopItem(nodes: List<Node>): Node? = onlyAa(nodes).firstOrNull { STOP.containsMatchIn(it.label) }

    /**
     * The ⋮ overflow button: by its description first, else (only with
     * [guessByPosition]) the right-most icon-shaped clickable Android Auto node in
     * the top fifth of the screen. Menu rows are wide, so they never match, and
     * a labelled icon (the back arrow, search) is never guessed at.
     */
    fun overflowButton(nodes: List<Node>, guessByPosition: Boolean = true): Node? {
        val aa = onlyAa(nodes)
        aa.firstOrNull { it.desc.isNotEmpty() && OVERFLOW.containsMatchIn(it.desc) }?.let { return it }
        if (!guessByPosition) return null
        val height = nodes.maxOfOrNull { it.bottom } ?: return null
        return aa.filter { it.clickable && it.bottom <= height / 5 && it.text.isEmpty() && it.desc.isEmpty() && (it.right - it.left) * 2 <= (it.bottom - it.top) * 3 }
            .maxByOrNull { it.right }
    }

    /** A tap target must be a real on-screen point. */
    fun validPoint(x: Int, y: Int) = x in 0..20_000 && y in 0..20_000
}
