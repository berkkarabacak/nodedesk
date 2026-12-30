package dev.nodedesk.app

import androidx.annotation.StringRes
import kotlin.math.min

/** How what is sent gets to the PC. All but [Direct] go through a server, and then the name says why, if that is known. */
enum class Road(@param:StringRes val text: Int, val wire: String) {
    Direct(R.string.way_direct, "direct"),
    Other(R.string.way_other, "other"),
    VpnHere(R.string.way_vpn_here, "vpnHere"),
    VpnThere(R.string.way_vpn_there, "vpnThere"),
}

/** [detour] is empty in the first seconds. A newer core may know more reasons. */
fun road(direct: Boolean, detour: String): Road? {
    if (direct) return Road.Direct
    if (detour.isEmpty()) return null
    return Road.entries.firstOrNull { road -> road.wire == detour } ?: Road.Other
}

/** Something that is said at the top of the picture. */
sealed interface Sign {
    /** A sentence that disappears by itself. */
    data class Notice(@param:StringRes val text: Int) : Sign

    /** What is wrong with the connection. [bad]: worse than slow. */
    data class Link(@param:StringRes val text: Int, val bad: Boolean) : Sign
}

/**
 * What is said at the top, the most important first. Only the first one has all its words, the other one is a symbol
 * beside it. While the PC cannot be used, the page itself says what is wrong with the connection. The microphone has a
 * sign of its own, see [spot], so that nothing said here can hide it.
 */
fun signs(@StringRes notice: Int?, usable: Boolean, online: Boolean, speed: Speed): List<Sign> = listOfNotNull(
    notice?.let(Sign::Notice),
    when {
        !usable -> null
        !online -> Sign.Link(R.string.no_internet, true)
        speed == Speed.VerySlow -> Sign.Link(R.string.very_slow, true)
        speed == Speed.Slow -> Sign.Link(R.string.slow, false)
        else -> null
    },
)

/** What takes the touches around the small sign of the microphone, in dp. It is smaller where a picture is below it. */
private const val TOUCH = 48
private const val TOUCH_ON_PICTURE = 32

/** So much has to be free, in dp, or it is no place for the sign. */
private const val FREE = 24

/**
 * Where the small sign of the microphone is while the person works, as the place that takes its touches. Beside the
 * camera there is never a picture. Without a camera at the edge it lies above the picture or beside it. Only a picture
 * that fills the phone leaves nothing else than its upper edge, where windows have their empty title.
 *
 * [screen] is the whole phone, [open] what the [cameras] leave of it. Everything is in pixels, and [dp] has so many.
 */
fun spot(screen: Box, open: Box, picture: Box, cameras: List<Box>, dp: Float): Box {
    val full = TOUCH * dp
    val free = FREE * dp
    fun box(x: Float, y: Float, width: Float = full, height: Float = full) = Box(x, y, x + width, y + height)
    // The corners of a phone are round, so there must be some room beyond the sign.
    fun beside(from: Float, to: Float, start: Float) = if (from - full >= start + free) from - full else to
    val above = cameras.filter { it.top < open.top }.minByOrNull { it.left }
    if (above != null && open.top - screen.top >= free) {
        val high = min(full, open.top - screen.top)
        return box(beside(above.left, above.right, screen.left), screen.top + (open.top - screen.top - high) / 2, height = high)
    }
    for ((edge, wide) in listOf(screen.left to open.left - screen.left, open.right to screen.right - open.right)) {
        val camera = cameras.filter { it.left < edge + wide && edge < it.right }.minByOrNull { it.top } ?: continue
        if (wide < free) continue
        val size = min(full, wide)
        return box(edge + (wide - size) / 2, beside(camera.top, camera.bottom, screen.top), size)
    }
    val middle = (open.left + open.right) / 2
    if (picture.top - open.top >= free) return box(middle - full / 2, open.top, height = min(full, picture.top - open.top))
    val left = picture.left - open.left
    if (left >= free) return min(full, left).let { box(open.left + (left - it) / 2, open.top + free, it) }
    val small = TOUCH_ON_PICTURE * dp
    return box(middle - small / 2, open.top, small, small)
}
