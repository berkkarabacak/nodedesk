package dev.nodedesk.app

import androidx.annotation.StringRes
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Row
import androidx.compose.ui.Alignment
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

    /** But it can get one, and how far that is. */
    Possible(R.string.check_possible),
    Working(R.string.check_working),
    Restart(R.string.check_restart),
    Refused(R.string.check_refused),
    Failed(R.string.check_failed),
    Off(R.string.check_off),
    Starting(R.string.talk_wait),

    /** Its NodeDesk cannot say what it hears. */
    Older(R.string.check_older),
    Speak(R.string.check_speak),
    Arrives(R.string.check_arrives),
    Lost(R.string.check_lost),
}

/** The PC can get a virtual microphone, or somebody can try that again. */
private val MENDS = setOf(Voice.Possible, Voice.Refused, Voice.Failed)

/** The programs do not hear the person, but what they say can be typed. */
private val WITHOUT = setOf(Voice.None, Voice.Lost, Voice.Restart, Voice.Refused, Voice.Failed)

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
fun voice(can: Boolean, mic: Mic, checks: Boolean, cable: Boolean = false, cabling: Cable? = null): Voice? = when {
    !can -> when (cabling) {
        Cable.Working -> Voice.Working
        Cable.Restart -> Voice.Restart
        Cable.Refused -> Voice.Refused
        Cable.Failed -> Voice.Failed
        Cable.Ready, null -> if (cable) Voice.Possible else Voice.None
    }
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
    val fixed = voice(remote.microphone, remote.mic, remote.checks, remote.cable, remote.cabling)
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
        val now = fixed ?: said
        Title(R.string.check_voice)
        val verdict = @Composable {
            Verdict(now, stringResource(now.says, remote.name))
            if (now in MENDS) MainButton(R.string.check_set_up, Modifier.fillMaxWidth(), onClick = model::setUpCable)
        }
        // As long as nobody can be heard there, the bars say little, and on a low page the button would be out of sight.
        if (!remote.microphone) verdict()
        // From above to below it is the way that the voice takes.
        Way {
            Lane(R.drawable.ic_phone, stringResource(R.string.check_here), null) { here }
            if (remote.checks) Lane(R.drawable.ic_pc, stringResource(R.string.check_hears, remote.name), remote.used?.microphone) { if (remote.mic == Mic.On) remote.levels.microphone else 0 }
        }
        if (remote.microphone) verdict()
        if (now == Voice.Off) MainButton(R.string.check_turn_on, Modifier.fillMaxWidth(), quiet = true, onClick = microphone)
        if (now in WITHOUT && model.talk.there) MainButton(R.string.talk, Modifier.fillMaxWidth(), quiet = true, onClick = talk)
        Title(R.string.check_sound, Modifier.padding(top = 12.dp))
        Way {
            if (remote.checks) Lane(R.drawable.ic_pc, stringResource(R.string.check_plays, remote.name), remote.used?.speaker) { remote.levels.speaker }
            Lane(R.drawable.ic_phone, stringResource(R.string.check_plays_here), null) { plays }
        }
        if (!model.choices.sound) MainButton(R.string.check_sound_on, Modifier.fillMaxWidth(), quiet = true) { model.sound(true) }
        else if (remote.checks) MainButton(R.string.check_test, Modifier.fillMaxWidth(), quiet = true, onClick = model::chime)
    }
    MainButton(R.string.close, Modifier.fillMaxWidth(), onClick = close)
}

@Composable
private fun Title(@StringRes text: Int, modifier: Modifier = Modifier) =
    Text(stringResource(text), modifier.semantics { heading() }, style = MaterialTheme.typography.titleLarge)

/** Both ends of a way for sound, one below the other. */
@Composable
private fun Way(lanes: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.fillMaxWidth().background(roles.surfaceContainerHigh, MaterialTheme.shapes.large).padding(16.dp), Arrangement.spacedBy(16.dp), content = lanes)

/** One end: how loud it was there in the last seconds. [device]: what the sound comes from or goes to, as Windows calls it. */
@Composable
private fun Lane(@DrawableRes symbol: Int, name: String, device: String?, level: () -> Int) = Row(
    Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    if (!LocalRoom.current.huge) Tile(symbol, tint = roles.onSurface, size = 44.dp, color = roles.surfaceContainerHighest)
    Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
        Text(name, style = MaterialTheme.typography.labelMedium)
        Wave({ level() / 100f }, high = 32.dp)
        if (device != null) Text(device, color = roles.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelSmall)
    }
}

/** The answer, so large that a look is enough. */
@Composable
private fun Verdict(voice: Voice, text: String) {
    val meaning = when (voice) {
        Voice.Arrives -> States.online
        Voice.Lost, Voice.None, Voice.Possible, Voice.Restart, Voice.Refused, Voice.Failed -> States.warning
        else -> null
    }
    val symbol = when (voice) {
        Voice.Arrives -> R.drawable.ic_check
        Voice.Lost, Voice.None, Voice.Older, Voice.Possible, Voice.Restart, Voice.Refused, Voice.Failed -> R.drawable.ic_problem
        Voice.Off -> R.drawable.ic_speak_off
        else -> R.drawable.ic_speak
    }
    val color = meaning?.color ?: roles.onSurface
    Row(
        Modifier.fillMaxWidth().background(meaning?.container ?: roles.surfaceContainerHigh, MaterialTheme.shapes.medium).padding(16.dp, 14.dp),
        Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
    ) {
        Symbol(symbol, color, 22.dp)
        Text(text, Modifier.weight(1f).semantics { liveRegion = LiveRegionMode.Polite }, color, style = MaterialTheme.typography.bodyLarge)
    }
}
