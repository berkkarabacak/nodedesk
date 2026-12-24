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
