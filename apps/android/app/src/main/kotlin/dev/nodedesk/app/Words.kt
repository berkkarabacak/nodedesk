package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToLong

/** Why this phone is not signed in. */
@StringRes
fun words(problem: Problem) = when (problem) {
    Problem.NoInternet -> R.string.no_internet
    Problem.Cancelled -> R.string.out_cancelled
    Problem.Ended -> R.string.out_ended
    Problem.Removed -> R.string.out_removed
    Problem.Unavailable -> R.string.out_unavailable
    Problem.NoServices -> R.string.out_no_services
    Problem.Full -> R.string.out_full
    Problem.Failed -> R.string.out_failed
}

@StringRes
fun words(here: Here) = when (here) {
    Here.Yes -> R.string.here_yes
    Here.Off -> R.string.here_off
    Here.No -> R.string.here_no
}

/** Why the connection ended. */
@StringRes
fun words(why: Why) = when (why) {
    Why.Closed, Why.Unreachable -> R.string.unreachable
    Why.NoInternet -> R.string.no_internet
    Why.Removed -> R.string.removed
    Why.OldVersion -> R.string.old_version
    Why.Off -> R.string.off
    Why.Replaced -> R.string.replaced
    Why.EndedThere -> R.string.ended_there
}

/** What the helper of the PC is for, or what it is doing. */
fun words(state: HelperState, pc: String) = Words(
    when (state) {
        HelperState.Off -> R.string.helper_off
        HelperState.Ready -> R.string.helper_ready
        HelperState.Working -> R.string.helper_working
        HelperState.Paused -> R.string.helper_paused
    },
    pc,
)

/** The last thing that the helper said is a question, and nobody has answered it. */
fun asks(lines: List<Event.HelperLine>): Boolean {
    val said = lines.lastOrNull { it.who == Who.Helper || it.who == Who.Person }
    return said?.who == Who.Helper && said.text.trimEnd().lastOrNull() in setOf('?', '？', '؟')
}

/** A sentence with names or numbers in it. */
class Words(@param:StringRes val id: Int, vararg val about: String) {
    @Composable
    fun text() = stringResource(id, *about)
}

/** 1000 bytes are a KB, as on the PC. */
fun amount(bytes: Long): String {
    if (bytes < 1000) return if (bytes == 1L) "1 byte" else "$bytes bytes"
    val units = listOf("KB", "MB", "GB", "TB")
    var value = bytes / 1000.0
    var unit = 0
    // What would be rounded to 1000 belongs to the next one.
    while (value >= 999.5 && unit < units.size - 1) {
        value /= 1000
        unit++
    }
    val tenths = (value * 10).roundToLong()
    val number = if (tenths < 100 && tenths % 10 != 0L) "${tenths / 10}.${tenths % 10}" else "${value.roundToLong()}"
    return "$number ${units[unit]}"
}

/** What the PC offers. `null` if there are only folders. */
fun words(offer: Event.Offer): Words? {
    val size = amount(offer.files.sumOf { it.size })
    return when (offer.files.size) {
        0 -> null
        1 -> Words(R.string.files_offer, offer.files[0].name, size)
        else -> Words(R.string.files_offer_some, "${offer.files.size}", size)
    }
}

/** What is missing in the offer. */
@StringRes
fun missing(offer: Event.Offer) = if (offer.folders) R.string.files_folders else if (offer.more) R.string.files_many else null

/** What happens with files, or how it ended. */
fun words(files: Event.Files, pc: String): Words {
    val send = files.job == Job.Send
    val some = files.count > 1
    val name = files.name
    val what = if (some) "${files.count}" else name
    return when (files.state) {
        Going.Moving ->
            if (some) Words(if (send) R.string.files_sending_some else R.string.files_saving_some, "${files.nth}", what)
            else Words(if (send) R.string.files_sending else R.string.files_saving, name)
        Going.Done ->
            if (send) Words(if (some) R.string.files_sent_some else R.string.files_sent, what, pc)
            else Words(if (some) R.string.files_saved_some else R.string.files_saved, what)
        Going.Failed -> when (files.why) {
            Trouble.Full -> if (send) Words(R.string.files_full_there, pc, name) else Words(R.string.files_full, name)
            Trouble.Gone -> Words(R.string.files_gone, name)
            Trouble.Changed -> Words(R.string.files_changed, name)
            Trouble.Lost -> Words(R.string.files_lost, name)
            else -> Words(if (send) R.string.files_not_sent else R.string.files_not_saved, name)
        }
    }
}

/** How long ago something was. */
sealed interface Ago {
    data object Now : Ago
    data class Minutes(val count: Int) : Ago
    data class Hours(val count: Int) : Ago
    data object Yesterday : Ago
    data class On(val day: LocalDate, val thisYear: Boolean) : Ago
}

/** Both times are seconds since 1970. */
fun ago(at: Long, now: Long, zone: ZoneId): Ago {
    val minutes = ((now - at) / 60).toInt()
    val day = Instant.ofEpochSecond(at).atZone(zone).toLocalDate()
    val today = Instant.ofEpochSecond(now).atZone(zone).toLocalDate()
    return when {
        minutes < 1 -> Ago.Now
        minutes < 60 -> Ago.Minutes(minutes)
        day == today -> Ago.Hours(minutes / 60)
        day == today.minusDays(1) -> Ago.Yesterday
        else -> Ago.On(day, day.year == today.year)
    }
}

/** For example "Used 5 minutes ago". */
@Composable
fun used(at: Long?, now: Long): String {
    if (at == null) return stringResource(R.string.used_never)
    return when (val ago = ago(at, now, ZoneId.systemDefault())) {
        Ago.Now -> stringResource(R.string.used_now)
        is Ago.Minutes -> pluralStringResource(R.plurals.used_minutes, ago.count, ago.count)
        is Ago.Hours -> pluralStringResource(R.plurals.used_hours, ago.count, ago.count)
        Ago.Yesterday -> stringResource(R.string.used_yesterday)
        is Ago.On -> {
            val form = DateTimeFormatter.ofPattern(if (ago.thisYear) "d MMMM" else "d MMMM yyyy", Locale.ENGLISH)
            stringResource(R.string.used_on, ago.day.format(form))
        }
    }
}
