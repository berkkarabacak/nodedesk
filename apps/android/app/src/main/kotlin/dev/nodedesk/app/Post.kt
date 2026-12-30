package dev.nodedesk.app

import android.app.DownloadManager
import android.content.Intent
import android.widget.Toast
import androidx.annotation.DrawableRes
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

// Files that go to other devices without a screen, or come from them: the bars about those on their way, and the list of what is over.

/** So many of those that were sent are in the list before somebody wants to see all. */
const val FEW_SENT = 5

/** What ended well goes away after so many seconds in which somebody could see it. The list still says it. */
private const val STAYS = 8

/** There is something to say about files for the PC with the id [pc], or for any PC. */
fun Model.saysAbout(pc: String?) = unsent.isNotEmpty() || post.jobs.any { pc == null || it.to.id == pc } || endings(pc).isNotEmpty()

private fun Model.endings(pc: String?) = post.past.filter { it.id in ends && (pc == null || it.to.id == pc) }

/**
 * Files on their way and how they ended, for one PC or for all. First what moves, then what is over, then what waits.
 * Only [few] have a bar before the person wants to see all.
 */
@Composable
fun PostBars(model: Model, pc: String?, few: Int, modifier: Modifier = Modifier) {
    if (!model.saysAbout(pc)) return
    val jobs = model.post.jobs.filter { pc == null || it.to.id == pc }
    val ends = model.endings(pc)
    var all by rememberSaveable { mutableStateOf(false) }
    val count = jobs.size + ends.size
    LaunchedEffect(count <= few) { if (count <= few) all = false }
    val (waiting, going) = jobs.partition { it.step == Phase.Waiting }
    val lines = (going + ends + waiting).take(if (all) count else few)
    val high = LocalWindowInfo.current.containerDpSize.height / 2
    Column(modifier.fillMaxWidth().heightIn(max = high).verticalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
        if (model.unsent.isNotEmpty()) PostBar(R.drawable.ic_problem, model.unsent.text(), bad = true) {
            TextButton({ model.unsent = emptyList() }) { Text(stringResource(R.string.dismiss)) }
        }
        val first = going.firstOrNull()
        for (line in lines) when (line) {
            is Giving -> key(line.id) {
                val behind = waiting.find { it.why == null && it.to.id == line.to.id && it !in lines }
                GivingBar(model, line, behind, keep = line === first)
            }
            is Given -> key(line.id) { EndBar(model, line) }
        }
        if (count > lines.size) Surface(shape = MaterialTheme.shapes.large, color = if (pc == null) roles.background else roles.surfaceContainerHigh) {
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.post_more, "${count - lines.size}"), Modifier.weight(1f), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                TextButton({ all = true }) { Text(stringResource(R.string.post_all)) }
            }
        }
    }
}

/** [keep]: it says whether NodeDesk has to stay open. One of several is enough. */
@Composable
private fun GivingBar(model: Model, job: Giving, behind: Giving?, keep: Boolean) {
    val words = words(job, behind)
    val more = if (keep) stringResource(if (model.carrying.on) R.string.post_leave else R.string.post_keep) else null
    val name = job.whole.text()
    // The time and the amount change all the time. A screen reader gets only what stays, and the line says how far it is.
    val still = when {
        job.step == Phase.Moving -> name
        job.step == Phase.Reading -> "$name. " + reading(job).text().removeSuffix(".")
        job.why == Holds.Paused -> words.title.text()
        else -> null
    }
    PostBar(
        arrow(job.out), words.title.text(), words.text.text(), more, said = still?.let { listOfNotNull("$it.", more).joinToString(" ") },
        part = if (job.size > 0 && (job.step == Phase.Moving || job.step == Phase.Reading || job.bytes > 0)) (job.bytes.toFloat() / job.size).coerceIn(0f, 1f) else null,
    ) {
        // Only the device that sends can wait with them.
        if (job.out && job.step == Phase.Moving) TextButton({ model.pauseGiving(job.id, true) }) { Text(stringResource(R.string.post_pause)) }
        if (job.why == Holds.Paused) TextButton({ model.pauseGiving(job.id, false) }) { Text(stringResource(R.string.post_go_on)) }
        if (job.why == Holds.Far) TextButton({ model.giveAnyway(job.id) }) { Text(stringResource(R.string.post_anyway)) }
        TextButton({ model.cancelGiving(job.id) }) { Text(stringResource(R.string.cancel)) }
    }
}

@Composable
private fun EndBar(model: Model, past: Given) {
    val words = ended(past, stringResource(R.string.ago_now))
    // What went wrong waits for the person.
    if (!past.bad) LaunchedEffect(past.id) {
        var left = STAYS
        while (left > 0) {
            delay(1_000)
            if (model.seen || model.sharing) left--
        }
        model.putAway(past.id)
    }
    PostBar(if (past.bad) R.drawable.ic_problem else if (past.end == End.Done) R.drawable.ic_check else R.drawable.ic_close, words.title.text(), words.text.text(), bad = past.bad) {
        if (past.again) TextButton({ model.giveAgain(past.id) }) { Text(stringResource(R.string.try_again)) }
        OpenDownloads(past)
        TextButton({ model.putAway(past.id) }) { Text(stringResource(R.string.dismiss)) }
    }
}

/** [said]: what a screen reader gets in place of the text. [part]: how much of it is there, from 0 to 1. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PostBar(
    @DrawableRes symbol: Int, title: String, text: String = "", more: String? = null, said: String? = null, bad: Boolean = false,
    part: Float? = null, buttons: @Composable () -> Unit,
) = Surface(Modifier.fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.large, roles.surfaceContainerHigh) {
    Column(Modifier.padding(start = 20.dp, end = 8.dp)) {
        val words = @Composable { width: Modifier ->
            val spoken = if (said == null) Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }
            else Modifier.clearAndSetSemantics { contentDescription = said; liveRegion = LiveRegionMode.Polite }
            Row(width.padding(vertical = 12.dp).then(spoken), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Symbol(symbol, if (bad) roles.error else roles.primary, 20.dp)
                Column(Modifier.weight(1f)) {
                    Text(title, color = roles.onSurface, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleSmall)
                    for (line in listOfNotNull(text.ifEmpty { null }, more)) Text(line, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        if (LocalRoom.current.large) {
            words(Modifier.fillMaxWidth())
            FlowRow(Modifier.align(Alignment.End)) { buttons() }
        } else Row(verticalAlignment = Alignment.CenterVertically) {
            words(Modifier.weight(1f))
            Column(horizontalAlignment = Alignment.End) { buttons() }
        }
        if (part != null) LinearProgressIndicator(
            { part }, Modifier.fillMaxWidth().padding(end = 12.dp, bottom = 12.dp), roles.primary, roles.surfaceContainerHighest,
        )
    }
}

private fun arrow(out: Boolean) = if (out) R.drawable.ic_up else R.drawable.ic_down

/** For something that has arrived on this phone. */
@Composable
private fun OpenDownloads(past: Given) {
    if (past.out || past.end != End.Done || past.failed >= past.files) return
    val context = LocalContext.current
    TextButton({
        runCatching { context.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)) }
            .onFailure { Toast.makeText(context, R.string.post_no_downloads, Toast.LENGTH_LONG).show() }
    }) { Text(stringResource(R.string.post_open)) }
}

@Composable
fun SentTitle(model: Model, modifier: Modifier) = Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
    GroupTitle(stringResource(if (model.post.past.all { it.out }) R.string.post_sent else R.string.post_sent_received), Modifier.weight(1f))
    TextButton(model::clearFiles) { Text(stringResource(R.string.find_clear)) }
}

@Composable
fun SentRow(model: Model, past: Given, now: Long, shape: Shape, modifier: Modifier) = Surface(modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
    Row(Modifier.heightIn(min = 64.dp).padding(start = 20.dp, end = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Symbol(if (past.bad) R.drawable.ic_problem else arrow(past.out), if (past.bad) roles.error else roles.onSurfaceVariant, 20.dp)
        Column(Modifier.weight(1f).padding(end = 12.dp, top = 10.dp, bottom = 10.dp).semantics(mergeDescendants = true) {}) {
            Text(
                past.whole.text(), color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.bodyLarge,
            )
            Text(told(past, ago(past.at, now)).text(), color = if (past.bad) roles.error else roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        if (past.again) TextButton({ model.giveAgain(past.id) }) { Text(stringResource(R.string.try_again)) }
        OpenDownloads(past)
    }
}
