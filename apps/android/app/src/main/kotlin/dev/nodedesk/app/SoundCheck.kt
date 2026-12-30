package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** The bars move so often, in milliseconds. */
private const val BEAT = 100L

/** From here on it is a voice, from 0 to 100. The PC may hear it a bit less loud. */
private const val VOICE = 45
private const val ARRIVES = 25

/** Somebody has to speak for so long before it is clear that nothing arrives. It also has to get there first. */
private const val SPOKEN = 1_500L

/** What has arrived counts for so long. */
private const val COUNTS = 6_000L

/** What the sound check says about the voice of the person. */
enum class Voice(@param:StringRes val says: Int) {
    /** The PC has no virtual microphone. */
    None(R.string.check_none),
    Off(R.string.check_off),
    Starting(R.string.talk_wait),

    /** Its NodeDesk cannot say what it hears. */
    Older(R.string.check_older),
    Speak(R.string.check_speak),
    Arrives(R.string.check_arrives),
    Lost(R.string.check_lost),
}

/** Listens to both ends: how loud it is here and how loud it gets there. */
class Proof {
    private var spoken = 0L
    private var arrived = Long.MIN_VALUE / 2
    private var before: Long? = null

    /** [now] in milliseconds. Is called again and again. */
    fun next(now: Long, here: Int, there: Int): Voice {
        val passed = (now - (before ?: now)).coerceIn(0, 2 * BEAT)
        before = now
        if (there >= ARRIVES) {
            arrived = now
            spoken = 0
        } else if (here >= VOICE) spoken += passed
        return if (spoken >= SPOKEN) Voice.Lost else if (now - arrived < COUNTS) Voice.Arrives else Voice.Speak
    }
}

/** What there is to say without listening, or `null` if both ends can be compared. */
fun voice(can: Boolean, mic: Mic, checks: Boolean): Voice? = when {
    !can -> Voice.None
    mic == Mic.Off -> Voice.Off
    mic == Mic.Starting -> Voice.Starting
    !checks -> Voice.Older
    else -> null
}

/** The card of the sound check: both directions, with a bar for each end. [microphone] and [talk] do what the buttons with these names do. */
@Composable
fun ColumnScope.SoundCheck(model: Model, remote: Remote, microphone: () -> Unit, talk: () -> Unit, close: () -> Unit) {
    var here by remember { mutableIntStateOf(0) }
    var plays by remember { mutableIntStateOf(0) }
    val fixed = voice(remote.microphone, remote.mic, remote.checks)
    var said by remember { mutableStateOf(Voice.Speak) }
    LaunchedEffect(fixed) {
        val proof = Proof()
        said = Voice.Speak
        var now = 0L
        while (true) {
            // Asking also begins to measure anew, so nobody else may ask meanwhile.
            here = if (remote.mic == Mic.On) model.level(true) else 0
            plays = model.level(false)
            if (fixed == null) said = proof.next(now, here, remote.levels.microphone)
            delay(BEAT)
            now += BEAT
        }
    }
    val scroll = rememberScrollState()
    Column(Modifier.weight(1f, false).fadeBelow(scroll, roles.surfaceContainer).verticalScroll(scroll).padding(bottom = 16.dp), Arrangement.spacedBy(12.dp)) {
        Title(R.string.check_voice)
        Meter(stringResource(R.string.check_here), null) { here }
        if (remote.checks) Meter(stringResource(R.string.check_hears, remote.name), remote.used?.microphone) { if (remote.mic == Mic.On) remote.levels.microphone else 0 }
        val now = fixed ?: said
        Text(
            stringResource(now.says, remote.name), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            when (now) {
                Voice.Arrives -> States.online.color
                Voice.Lost, Voice.None -> States.warning.color
                else -> roles.onSurfaceVariant
            },
            style = MaterialTheme.typography.bodyMedium,
        )
        if (now == Voice.Off) MainButton(R.string.check_turn_on, Modifier.fillMaxWidth(), quiet = true, onClick = microphone)
        if ((now == Voice.None || now == Voice.Lost) && model.talk.there) MainButton(R.string.talk, Modifier.fillMaxWidth(), quiet = true, onClick = talk)
        Title(R.string.check_sound)
        if (remote.checks) Meter(stringResource(R.string.check_plays, remote.name), remote.used?.speaker) { remote.levels.speaker }
        Meter(stringResource(R.string.check_plays_here), null) { plays }
        if (!model.choices.sound) MainButton(R.string.check_sound_on, Modifier.fillMaxWidth(), quiet = true) { model.sound(true) }
        else if (remote.checks) MainButton(R.string.check_test, Modifier.fillMaxWidth(), quiet = true, onClick = model::chime)
    }
    MainButton(R.string.close, Modifier.fillMaxWidth(), onClick = close)
}

@Composable
private fun Title(@StringRes text: Int) =
    Text(stringResource(text), Modifier.padding(top = 4.dp).semantics { heading() }, style = MaterialTheme.typography.titleLarge)

/** [device]: what the sound comes from or goes to, as Windows calls it. */
@Composable
private fun Meter(name: String, device: String?, level: () -> Int) = Column(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(6.dp)) {
    Text(name, style = MaterialTheme.typography.labelLarge)
    Loudness({ level() / 100f }, high = 12.dp)
    if (device != null) Text(device, color = roles.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
}
