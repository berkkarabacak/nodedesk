package dev.nodedesk.app

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import kotlinx.coroutines.delay

/** What another app on this phone shares with NodeDesk. */
class Shared(val files: List<Uri>, /** There is nothing but text, or a link. */ val text: Boolean)

/** `null` if nobody shares anything. [mine] is the name of this app. */
fun shared(intent: Intent?, mine: String): Shared? {
    if (intent == null || intent.action != Intent.ACTION_SEND && intent.action != Intent.ACTION_SEND_MULTIPLE) return null
    // From the list of the last apps the same comes again, long after it was sent.
    if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
    // Any app can fill this with whatever it likes.
    val named = runCatching {
        if (intent.action == Intent.ACTION_SEND) listOfNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
        else IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)?.filterNotNull()
    }.getOrNull().orEmpty()
    val all = named.ifEmpty { runCatching { addresses(intent.clipData) }.getOrDefault(emptyList()) }
    return Shared(foreign(all, mine), text = all.isEmpty())
}

private fun addresses(clip: ClipData?) = (0 until (clip?.itemCount ?: 0)).mapNotNull { clip?.getItemAt(it)?.uri }

/**
 * The page for files from another app. The person chooses a PC, and sees how it goes on. [to] is the PC that was
 * chosen already. It is the only page then, so that no PC is shown or heard behind it.
 */
@Composable
fun SharePage(model: Model, shared: Shared, to: String?, send: (String) -> Unit, close: () -> Unit) = CompositionLocalProvider(LocalRoom provides currentRoom()) {
    val account = model.account
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(account) {
        while (true) {
            now = System.currentTimeMillis() / 1000
            delay(30_000)
        }
    }
    val edge = LocalRoom.current.edge
    val pcs = account.devices.filter { it.pc }
    val internet = internet(model.online, account)
    // What arrived says so for a moment. Then the person is back where they shared it.
    val says = to != null && model.saysAbout(to)
    var said by remember { mutableStateOf(false) }
    LaunchedEffect(says) { if (says) said = true else if (said) close() }
    Surface(color = roles.background) {
        Sheet(stringResource(R.string.share_to), close, large = false) { below ->
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(edge, 8.dp), Arrangement.spacedBy(GAP)) {
                val problem = when {
                    shared.text -> R.string.share_text
                    shared.files.isEmpty() -> R.string.share_none
                    pcs.isEmpty() -> R.string.no_pc_text
                    else -> null
                }
                if (problem != null) Text(stringResource(problem), Modifier.padding(8.dp), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
                else if (to == null) pcs.forEachIndexed { place, pc ->
                    val seen = Seen(status(pc, model.online, internet), internet, account.asking, now)
                    // What waits for a PC goes on by itself, but only while the app is there. So one that is away is not offered.
                    val grey = grey(pc, seen.status, pc.id in model.post.older)
                    Surface({ send(pc.id) }, Modifier.fillMaxWidth(), enabled = grey == null, shape = below(corner(place, pcs.size)), color = roles.surfaceContainer) {
                        Row(Modifier.heightIn(min = 76.dp).padding(horizontal = 16.dp).alpha(if (grey == null) 1f else 0.6f), verticalAlignment = Alignment.CenterVertically) {
                            if (!LocalRoom.current.huge) PcTile(seen.online, 44)
                            Column(Modifier.weight(1f).padding(16.dp, 12.dp), Arrangement.spacedBy(2.dp)) {
                                Text(pc.name, color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                                StatusSign(seen, pill = false)
                                // The sign says the other reasons.
                                if (grey != null && !seen.away) Text(grey.text(), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                            }
                        }
                    }
                } else PostBars(model, to, 3)
            }
            if (to != null || problemOnly(shared)) MainButton(R.string.share_done, Modifier.fillMaxWidth().padding(edge, 8.dp, edge, 16.dp + below), onClick = close)
        }
    }
}

private fun problemOnly(shared: Shared) = shared.text || shared.files.isEmpty()
