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
    Problem.Leaving -> R.string.out_leaving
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

/** Why the connection ended if one of the two sides is too old, as far as this phone knows which one. */
@StringRes
fun older(offer: Newer?, state: Update, looking: Boolean, fault: Fault?) = when {
    offer != null -> R.string.old_version_here
    state == Update.Newest && !looking && fault == null -> R.string.old_version_there
    else -> R.string.old_version
}

/** What the person can do about a newer version. */
enum class Step(@param:StringRes val text: Int) {
    Update(R.string.news_update), Allow(R.string.news_allow_again), Install(R.string.news_install), Again(R.string.try_again),
    Website(R.string.news_website), Cancel(R.string.cancel), Later(R.string.news_later), Dismiss(R.string.dismiss),
}

/** What the card about a newer version says. [steps]: what can be done, the most useful one first. */
class Tale(
    val title: Words, val text: List<Words>, val steps: List<Step>,
    /** How much of it is there, from 0 to 1. */
    val part: Float? = null,
    /** The text changes all the time, so a screen reader only gets the title. */
    val restless: Boolean = false,
    /** Something takes a while, and nobody knows how long. */
    val works: Boolean = false,
    val bad: Boolean = false,
)

/** The first start of a new version. */
fun updated(version: String) = Tale(Words(R.string.news_done), listOf(Words(R.string.news_done_text, version)), listOf(Step.Dismiss))

/** `null` if there is nothing to say on a card. [loaded]: so many bytes are here. */
fun words(state: Update, offer: Newer?, loaded: Long, costs: Boolean): Tale? {
    if (state is Update.Failed) return failed(state, offer)
    if (offer == null) return null
    val size = amount(offer.size)
    val part = (loaded.toFloat() / offer.size).coerceIn(0f, 1f)
    val loading = Words(R.string.news_loading)
    val closes = Words(R.string.news_closes)
    return when (state) {
        Update.Unknown, Update.Newest, is Update.TooNew, is Update.Failed -> null
        is Update.There, Update.Asks -> {
            val refused = state == Update.There(refused = true)
            val next = if (refused) Words(R.string.news_not_allowed) else if (costs) Words(R.string.news_costs, size) else null
            Tale(
                Words(R.string.news_there), listOfNotNull(Words(R.string.news_what, offer.version, size), next, closes),
                listOf(if (refused) Step.Allow else Step.Update, Step.Later),
            )
        }
        is Update.Loading ->
            if (state.checking) Tale(loading, listOf(Words(R.string.news_checking)), listOf(Step.Cancel), 1f)
            else Tale(loading, listOf(Words(R.string.post_much, amount(loaded), size)), listOf(Step.Cancel), part, restless = true)
        is Update.Waits -> when (state.until) {
            Until.Pc -> Tale(loading, listOf(Words(R.string.news_waits_pc)), listOf(Step.Cancel), part)
            Until.Net -> Tale(loading, listOf(Words(R.string.news_waits_net)), listOf(Step.Cancel), part)
            Until.Back -> Tale(loading, listOf(Words(R.string.post_much, amount(loaded), size)), listOf(Step.Cancel), part, restless = true)
        }
        Update.Ready -> Tale(Words(R.string.news_ready, offer.version), listOf(closes), listOf(Step.Install, Step.Later))
        is Update.Installing -> Tale(
            Words(R.string.news_ready, offer.version), listOf(Words(R.string.news_installing)),
            if (state.again) listOf(Step.Install) else emptyList(), works = !state.again,
        )
    }
}

private fun failed(state: Update.Failed, offer: Newer?): Tale {
    val again = listOf(Step.Again, Step.Dismiss)
    val website = listOf(Step.Website, Step.Dismiss)
    val (text, steps) = if (state.last) Words(R.string.news_given_up) to website else when (state.fault) {
        Fault.NoInternet -> Words(R.string.no_internet) to again
        Fault.NoRoom -> Words(R.string.news_no_room, amount(offer?.let(::needs) ?: 0)) to again
        Fault.Gone -> Words(R.string.news_gone) to listOf(Step.Dismiss)
        Fault.Wrong -> Words(R.string.news_wrong) to again
        Fault.Android -> Words(R.string.news_android) to listOf(Step.Again, Step.Website, Step.Dismiss)
        Fault.Blocked -> Words(R.string.news_blocked) to website
        Fault.OtherCopy -> Words(R.string.news_other_copy) to website
        Fault.Unfit -> Words(R.string.news_unfit) to listOf(Step.Dismiss)
        Fault.Failed -> Words(R.string.failed) to again
    }
    return Tale(Words(R.string.news_failed), listOf(text), steps, bad = state.fault != Fault.Gone)
}

/** What is known about newer versions, in one line. [looks]: NodeDesk looks for them by itself. */
fun words(state: Update, offer: Newer?, looking: Boolean, fault: Fault?, looks: Boolean) = when {
    offer != null -> Words(R.string.news_row_there, offer.version)
    looking -> Words(R.string.news_looking)
    fault != null -> Words(if (fault == Fault.NoInternet) R.string.no_internet else R.string.failed)
    state is Update.TooNew -> Words(R.string.news_unfit_android)
    state == Update.Newest -> Words(R.string.news_newest)
    else -> Words(if (looks) R.string.news_unknown else R.string.news_off)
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

/** For example "letter.pdf to Office", or from there if they are not going [out]. */
fun whole(name: String?, files: Int, to: Goal, out: Boolean = true) =
    if (name == null && files == 0) Words(if (out) R.string.post_unknown_to else R.string.post_unknown_from, to.name)
    else Words(if (out) R.string.post_to else R.string.post_from, what(name, files), to.name)

val Giving.whole get() = whole(name, files, to, out)
val Given.whole get() = whole(name, files, to, out)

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

/** Everything has arrived and is looked at once more. */
fun reading(job: Giving) = if (job.out) Words(R.string.post_reading, job.to.name) else Words(R.string.post_reading_here)

/** What waits behind others. */
fun next(job: Giving) = Words(R.string.post_next, job.whole)

/** Files on their way. [behind] comes after them and has no line of its own. */
fun words(job: Giving, behind: Giving? = null): Lines {
    val pc = job.to.name
    val all = job.whole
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
            Holds.Far -> Lines(all, listOf(Words(R.string.post_waits_far, pc)))
            Holds.Paused -> Lines(Words(R.string.post_paused, all), much)
        }
        Phase.Reading -> Lines(if (job.left == null) all else Words(R.string.post_with_time, all, time(job.left)), listOf(reading(job)))
        Phase.Moving -> {
            val title = if (job.files > 1 && job.nth > 0) Words(if (job.out) R.string.post_some_to else R.string.post_some_from, "${job.nth}", "${job.files}", pc) else all
            Lines(
                if (job.left == null) title else Words(R.string.post_with_time, title, time(job.left)),
                if (job.direct == false) listOf(Words(R.string.post_slow)) else if (behind != null) listOf(next(behind)) else much,
            )
        }
    }
}

/** Why [name] did not get there, or everything. */
fun words(why: Reason, name: Any, pc: String, out: Boolean = true) = when (why) {
    Reason.Full -> if (out) Words(R.string.post_full, pc) else Words(R.string.post_full_here)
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
    Reason.Cancelled, Reason.Failed -> Words(if (out) R.string.files_not_sent else R.string.files_not_saved, name)
}

/** The sentence [good] if everything arrived, otherwise what did not. */
private fun result(past: Given, good: Words): List<Words> {
    val pc = past.to.name
    val first = past.first
    if (past.end == End.Failed) return listOf(words(past.why ?: first?.why ?: Reason.Failed, first?.name ?: what(past.name, past.files), pc, past.out))
    return listOfNotNull(
        if (past.failed > 0) Words(if (past.out) R.string.post_part else R.string.post_part_here, "${past.failed}", "${past.files}") else good,
        first?.takeIf { past.failed > 0 }?.let { words(it.why, it.name, pc, past.out) },
        if (past.links == 1) Words(R.string.post_link) else if (past.links > 1) Words(R.string.post_links, "${past.links}") else null,
    )
}

/** Everything was read again where it arrived and is as it was sent. */
private val Given.checked get() = same > 0 && same == files - failed

private fun there(out: Boolean, one: Boolean) =
    if (out) if (one) R.string.post_there else R.string.post_there_some else if (one) R.string.post_here else R.string.post_here_some

/** How it ended, for the moment after it. [time]: how long ago. */
fun ended(past: Given, time: String): Lines {
    val one = past.name != null || past.files == 1
    return when (past.end) {
        End.Cancelled -> Lines(past.whole, told(past, time))
        End.Failed -> Lines(if (!past.out) past.whole else Words(R.string.post_failed, what(past.name, past.files), past.to.name), told(past, time))
        End.Done -> Lines(past.whole, result(past, Words(there(past.out, one))) + listOfNotNull(
            if (past.checked) Words(R.string.post_same) else if (past.same > 0) Words(R.string.post_same_some, "${past.same}", "${past.files}") else null,
        ))
    }
}

/** The same in the list of what was sent and received. */
fun told(past: Given, time: String): List<Words> {
    val pc = past.to.name
    if (past.end == End.Cancelled) return listOf(if (past.why == null) Words(R.string.post_cancelled, time) else Words(R.string.post_cancelled_there, pc, time))
    // Another sentence comes after it only then.
    val end = if (past.links > 0) "." else ""
    val much = "$time · ${amount(past.size)}"
    val rest = if (past.checked) Words(R.string.post_checked, much, end) else much + end
    return result(past, if (past.out) Words(R.string.post_downloads, pc, rest) else Words(R.string.post_downloads_here, rest))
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
