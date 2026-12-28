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

/** A sentence with names or numbers in it, or with other words. */
class Words(@param:StringRes val id: Int, vararg val about: Any) {
    @Composable
    fun text(): String {
        val parts = Array(about.size) { n -> about[n].let { if (it is Words) it.text() else it } }
        return stringResource(id, *parts)
    }
}

/** Several sentences, one after the other. */
@Composable
fun List<Words>.text(): String {
    val all = StringBuilder()
    for (one in this) all.append(if (all.isEmpty()) "" else " ").append(one.text())
    return "$all"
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

/** What a line about files says: what it is about, and what happens with it. */
class Lines(val title: Words, val text: List<Words>)

/** The name of the one file. While the engine still looks at them, it may not know how many there are. */
private fun what(name: String?, files: Int): Any =
    name ?: if (files == 1) Words(R.string.post_one) else if (files > 0) Words(R.string.post_some, "$files") else Words(R.string.post_unknown)

/** For example "letter.pdf to Office". */
fun whole(name: String?, files: Int, to: Goal) =
    if (name == null && files == 0) Words(R.string.post_unknown_to, to.name) else Words(R.string.post_to, what(name, files), to.name)

/** So many [seconds] are left. */
fun time(seconds: Long): Words {
    val minutes = seconds / 60
    val hours = minutes / 60
    return when {
        minutes < 1 -> Words(R.string.post_less)
        minutes == 1L -> Words(R.string.post_minute)
        hours < 1 -> Words(R.string.post_minutes, "$minutes")
        hours == 1L -> Words(R.string.post_hour)
        hours < 24 -> Words(R.string.post_hours, "$hours")
        else -> Words(R.string.post_day)
    }
}

/** What waits behind others. */
fun next(job: Giving) = Words(R.string.post_next, whole(job.name, job.files, job.to))

/** Files on their way. [behind] comes after them and has no line of its own. */
fun words(job: Giving, behind: Giving? = null): Lines {
    val pc = job.to.name
    val all = whole(job.name, job.files, job.to)
    val much = if (job.size > 0) listOf(Words(R.string.post_much, amount(job.bytes), amount(job.size))) else emptyList()
    return when (job.step) {
        Phase.Looking -> Lines(all, listOf(Words(R.string.post_looking, pc)))
        Phase.Checking -> Lines(all, listOf(Words(R.string.post_checking, pc)))
        Phase.Waiting -> when (job.why) {
            null -> Lines(next(job), much)
            Holds.Away -> Lines(all, listOf(Words(R.string.post_waits, pc)))
            Holds.NoInternet -> Lines(all, listOf(Words(R.string.post_waits_internet)))
            Holds.Off -> Lines(all, listOf(Words(R.string.post_waits_off, pc)))
            Holds.Older -> Lines(all, listOf(Words(R.string.post_waits_older, pc)))
        }
        Phase.Moving -> {
            val title = if (job.files > 1 && job.nth > 0) Words(R.string.post_some_to, "${job.nth}", "${job.files}", pc) else all
            Lines(
                if (job.left == null) title else Words(R.string.post_with_time, title, time(job.left)),
                if (job.direct == false) listOf(Words(R.string.post_slow)) else if (behind != null) listOf(next(behind)) else much,
            )
        }
    }
}

/** Why [name] did not get there, or everything. */
fun words(why: Reason, name: Any, pc: String) = when (why) {
    Reason.Full -> Words(R.string.post_full, pc)
    Reason.Gone -> Words(R.string.files_gone, name)
    Reason.Changed -> Words(R.string.post_changed, name)
    Reason.InUse -> Words(R.string.post_in_use, name)
    Reason.Denied -> Words(R.string.post_denied, name)
    Reason.Long -> Words(R.string.post_long, name)
    Reason.Many -> Words(R.string.post_many)
    Reason.Folders -> Words(R.string.post_folders, pc)
    Reason.Removed -> Words(R.string.post_removed, pc)
    Reason.Late -> Words(R.string.post_late, pc)
    Reason.Closed -> Words(R.string.post_closed, name)
    Reason.Cancelled, Reason.Failed -> Words(R.string.files_not_sent, name)
}

/** The sentence [good] if everything arrived, otherwise what did not. */
private fun result(past: Given, good: Words): List<Words> {
    val pc = past.to.name
    val first = past.first
    if (past.end == End.Failed) return listOf(words(past.why ?: first?.why ?: Reason.Failed, first?.name ?: what(past.name, past.files), pc))
    return listOfNotNull(
        if (past.failed > 0) Words(R.string.post_part, "${past.failed}", "${past.files}") else good,
        first?.takeIf { past.failed > 0 }?.let { words(it.why, it.name, pc) },
        if (past.links == 1) Words(R.string.post_link) else if (past.links > 1) Words(R.string.post_links, "${past.links}") else null,
    )
}

/** How it ended, for the moment after it. [time]: how long ago. */
fun ended(past: Given, time: String): Lines {
    val one = past.name != null || past.files == 1
    return when (past.end) {
        End.Cancelled -> Lines(whole(past.name, past.files, past.to), told(past, time))
        End.Failed -> Lines(Words(R.string.post_failed, what(past.name, past.files), past.to.name), told(past, time))
        End.Done -> Lines(whole(past.name, past.files, past.to), result(past, Words(if (one) R.string.post_there else R.string.post_there_some)))
    }
}

/** The same in the list of what was sent. */
fun told(past: Given, time: String): List<Words> {
    val pc = past.to.name
    if (past.end == End.Cancelled) return listOf(if (past.why == null) Words(R.string.post_cancelled, time) else Words(R.string.post_cancelled_there, pc, time))
    // Another sentence comes after it only then.
    val end = if (past.links > 0) "." else ""
    return result(past, Words(R.string.post_downloads, pc, "$time · ${amount(past.size)}$end"))
}

/** Why no files can go to this PC now. `null` if they can, also while nobody knows whether it is there. */
fun grey(pc: Device, status: Status?, older: Boolean): Words? = when {
    status?.mark == Mark.Offline -> Words(R.string.post_no, pc.name)
    status?.mark == Mark.Off -> Words(R.string.off, pc.name)
    older -> Words(R.string.post_older, pc.name)
    else -> null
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

/** For example "5 minutes ago". It goes on in the middle of a sentence. */
@Composable
fun ago(at: Long, now: Long): String = when (val ago = ago(at, now, ZoneId.systemDefault())) {
    Ago.Now -> stringResource(R.string.ago_now)
    is Ago.Minutes -> pluralStringResource(R.plurals.ago_minutes, ago.count, "${ago.count}")
    is Ago.Hours -> pluralStringResource(R.plurals.ago_hours, ago.count, "${ago.count}")
    Ago.Yesterday -> stringResource(R.string.ago_yesterday)
    is Ago.On -> {
        val form = DateTimeFormatter.ofPattern(if (ago.thisYear) "d MMMM" else "d MMMM yyyy", Locale.ENGLISH)
        stringResource(R.string.ago_on, ago.day.format(form))
    }
}

/** What is known about a PC. [Old] is only what it said some time ago, and must never look like [Online]. */
enum class Mark { Online, Off, Offline, Old, Unknown }

/** What the list says about a PC. [at] is the time in the sentence, if there is one. */
data class Status(val mark: Mark, @param:StringRes val id: Int, val at: Long? = null) {
    @Composable
    fun text(now: Long) = if (at == null) stringResource(id) else stringResource(id, ago(at, now))
}

/**
 * `null` if there is nothing true to say. [network]: Android says that this phone has one. [internet]: nothing says
 * that this phone has no internet connection, see [internet]. Without it no PC can answer, so silence proves nothing.
 */
fun status(pc: Device, network: Boolean, internet: Boolean): Status? = when (pc.here.takeIf { network && (internet || it != Here.No) }) {
    Here.Yes -> Status(Mark.Online, R.string.here_yes)
    Here.Off -> Status(Mark.Off, R.string.here_off)
    Here.No -> if (pc.seen == null) Status(Mark.Offline, R.string.here_no) else Status(Mark.Offline, R.string.here_no_seen, pc.seen)
    null -> when {
        pc.seen != null -> Status(Mark.Old, R.string.here_seen, pc.seen)
        internet -> Status(Mark.Unknown, R.string.here_unknown)
        else -> null
    }
}

/** False if this phone has no internet connection. A PC that answers proves more than a Google that does not. */
fun internet(network: Boolean, account: Event.Account) =
    network && (account.problem != Problem.NoInternet || account.devices.any { it.here == Here.Yes || it.here == Here.Off })
