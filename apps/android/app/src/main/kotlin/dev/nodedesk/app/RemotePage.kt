package dev.nodedesk.app

import android.content.ClipboardManager
import android.content.Context
import android.content.res.Configuration
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay

/** These take longer to read than the others. */
private val longNotices = listOf(
    R.string.notice_admin, R.string.notice_admin_all, R.string.notice_microphone_off, R.string.notice_microphone_refused,
)

/** The screen of the PC and everything that lies on it. */
@Composable
fun RemotePage(model: Model, remote: Remote, choose: () -> Unit, listen: () -> Unit, speak: () -> Unit) {
    val context = LocalContext.current
    val view = remember { RemoteView(context, model, remote) }
    var toolbar by remember { mutableStateOf(false) }
    var help by remember { mutableStateOf(false) }
    var row by remember { mutableIntStateOf(0) }
    var wrote by remember { mutableStateOf(false) }
    val usable = remote.usable

    val lying = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    val helper = remote.helper
    val talking = usable && remote.helperOpen && helper != null
    // While the person types there is no room for it on a phone that lies.
    val waits = helper == HelperState.Paused && !(lying && view.typing)
    val bar = usable && !talking && (helper == HelperState.Working || waits)
    var room by remember { mutableStateOf(IntSize.Zero) }
    val below = if (bar || talking && !lying) room.height else 0
    val beside = if (talking && lying) room.width else 0

    FullScreen()
    Picture(view, if (view.typing) row else 0, below, beside)
    LaunchedEffect(model.choices.touchpad) { view.touchpad(model.choices.touchpad) }
    LaunchedEffect(usable) {
        if (!usable) {
            wrote = view.typing
            view.type(false)
            view.rightNext(false)
            toolbar = false
            help = false
        } else if (wrote) view.type(true) // It was only a short interruption.
        else if (model.choices.newToFingers()) help = true
    }
    LaunchedEffect(view.typing) { if (view.typing) remote.helperOpen = false }
    LaunchedEffect(remote.link) { view.keepScreenOn = remote.link != LinkState.Ended }
    // The link is stuck when nothing is heard for a while.
    LaunchedEffect(remote.link, remote.heard) {
        delay(3_000)
        if (remote.link == LinkState.Connected) remote.speed = Speed.VerySlow
    }
    LaunchedEffect(model.notice) {
        delay(if (model.notice in longNotices) 7_000 else 3_000)
        model.notice = null
    }
    BackHandler {
        when {
            help -> help = false
            view.typing -> view.type(false)
            toolbar -> toolbar = false
            talking -> remote.helperOpen = false
            usable && view.rightNext -> view.rightNext(false)
            !usable || model.notice == R.string.notice_leave -> model.leave()
            else -> model.notice = R.string.notice_leave
        }
    }

    Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        Column(Modifier.align(Alignment.BottomCenter)) {
            if (view.typing) Unfinished(view.writer.unfinished)
            if (bar) HelperBar(model, remote, Modifier.align(Alignment.CenterHorizontally).onSizeChanged { room = it }.padding(8.dp))
            if (view.typing) KeyRow(view, Modifier.onSizeChanged { row = it.height })
        }
    }
    if (talking) BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        val wide = min(340.dp * LocalDensity.current.fontScale.coerceAtLeast(1f), maxWidth * 0.45f)
        // The picture gets the rest, so that the person sees both.
        val place = if (lying) Modifier.align(Alignment.CenterEnd).width(wide).fillMaxHeight()
        else Modifier.align(Alignment.BottomCenter).widthIn(max = 600.dp).fillMaxWidth().fillMaxHeight(0.5f)
        HelperPanel(model, remote, maxHeight < 280.dp, listen, view::takeKeys, place.onSizeChanged { room = it }.padding(8.dp))
    }
    Box(Modifier.fillMaxSize().padding(end = with(LocalDensity.current) { beside.toDp() })) {
        if (usable) {
            val lift = with(LocalDensity.current) { (below + if (view.typing) row else 0).toDp() }
            Toolbar(model, remote, view, toolbar, Modifier.windowInsetsPadding(WindowInsets.safeDrawing).padding(bottom = lift), { toolbar = it }, choose, speak) {
                toolbar = false
                help = true
            }
        } else Cover(model, remote)
        Row(
            Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.safeDrawing).padding(8.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
        ) {
            if (usable) when {
                !model.online -> LinkLine(R.string.no_internet, Bad)
                remote.speed == Speed.Slow -> LinkLine(R.string.slow, Warning)
                remote.speed == Speed.VerySlow -> LinkLine(R.string.very_slow, Bad)
            }
            // Also while the PC is locked: nobody may be heard without knowing it.
            if (remote.mic != Mic.Off) MicSign { model.microphone(false) }
        }
        FileBars(model, remote, if (model.notice == null) 56.dp else 112.dp)
    }
    if (help) Help(model.choices.touchpad) { help = false }
    Notice(model.notice)
}

/** Hides the bars of the system while the PC can be seen. */
@Composable
private fun FullScreen() {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(window) {
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()) }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Picture(view: RemoteView, row: Int, below: Int, beside: Int) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val camera = WindowInsets.displayCutout
    val keyboard = WindowInsets.ime.getBottom(density)
    // A keyboard that floats can be seen, but it takes no room.
    val open = WindowInsets.isImeVisible
    val turned = LocalConfiguration.current.orientation
    var before by remember { mutableIntStateOf(turned) }
    // Whoever closes the keyboard is done with typing. Changing to another one closes it only for a moment.
    // After the phone was turned Android brings it back, which can take seconds.
    LaunchedEffect(open) {
        if (open) before = turned
        if (open || !view.typing) return@LaunchedEffect
        delay(if (turned == before) 300 else 3_000)
        if (!view.writer.changing) view.type(false)
    }
    // It is asked before the picture hears of the event, and only about fingers that are on the picture.
    val fingers = Modifier.pointerInput(view) {
        awaitPointerEventScope {
            while (true) view.lands = awaitPointerEvent(PointerEventPass.Initial).changes.any { it.changedToDownIgnoreConsumed() }
        }
    }
    AndroidView({ view }, Modifier.fillMaxSize().then(fingers)) {
        val insets = Box(
            camera.getLeft(density, direction).toFloat(), camera.getTop(density).toFloat(),
            (camera.getRight(density, direction) + beside).toFloat(), (camera.getBottom(density) + below).toFloat(),
        )
        it.room(insets, (keyboard + row + below).toFloat())
    }
}

/** What keeps the person from using the PC, and what to do about it. */
@Composable
private fun Cover(model: Model, remote: Remote) {
    val ended = remote.link == LinkState.Ended
    // The buttons move when the reason changes, and the second tap of two would hit the wrong one.
    var still by remember(remote, remote.why) { mutableStateOf(false) }
    LaunchedEffect(remote, remote.why) {
        delay(500)
        still = true
    }
    Box(
        // The last picture stays visible.
        Modifier.fillMaxSize().background(if (remote.picture == null) Background else Color.Black.copy(alpha = 0.7f))
            .pointerInput(Unit) { detectTapGestures {} }.windowInsetsPadding(WindowInsets.safeDrawing),
        Alignment.Center,
    ) {
        Surface(Modifier.padding(16.dp).widthIn(max = 420.dp).fillMaxWidth(), Corners, Card, border = Edge) {
            Column(
                Modifier.verticalScroll(rememberScrollState()).padding(24.dp, 28.dp, 24.dp, 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                val symbol = when {
                    ended -> R.drawable.ic_no_link
                    remote.link != LinkState.Connected || remote.screen == ScreenState.Shown -> null
                    remote.screen == ScreenState.Locked -> R.drawable.ic_locked
                    else -> R.drawable.ic_no_screen
                }
                if (symbol == null) CircularProgressIndicator(Modifier.size(48.dp).padding(4.dp), strokeWidth = 3.dp) else Tile(symbol, tint = Quiet)
                // Without a network it is tried all the same, but the person should know why nothing happens.
                val sentence = if (model.online || ended) sentence(remote) else R.string.no_internet
                Text(
                    stringResource(sentence, remote.name),
                    Modifier.padding(vertical = 20.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge,
                )
                when (remote.why) {
                    null, Why.OldVersion -> {}
                    else -> MainButton(R.string.try_again, Modifier.fillMaxWidth()) { if (still) model.connect(remote.id) }
                }
                TextButton({ if (still) model.leave() }, Modifier.padding(top = 4.dp).size(width = 240.dp, height = 48.dp)) {
                    Text(stringResource(if (ended) R.string.to_computers else R.string.leave))
                }
            }
        }
    }
}

/** What the page says while the PC cannot be used. */
@StringRes
fun sentence(remote: Remote): Int = when (remote.link) {
    LinkState.Connecting -> R.string.connecting
    LinkState.Reconnecting -> R.string.reconnecting
    LinkState.Ended -> words(remote.why ?: Why.Unreachable)
    LinkState.Connected -> when (remote.screen) {
        ScreenState.Shown -> R.string.connecting // Until the first picture is there.
        ScreenState.Locked -> R.string.locked
        ScreenState.Off -> R.string.no_screen
    }
}

/** The PC has its tabs and fields there, so the words do not stay and taps go through. */
@Composable
private fun LinkLine(@StringRes text: Int, color: Color) {
    var words by remember(text) { mutableStateOf(true) }
    LaunchedEffect(text) {
        delay(4_000)
        words = false
    }
    Row(
        Modifier.background(Card.copy(alpha = 0.9f), Corners).border(Edge, Corners)
            .padding(if (words) 12.dp else 6.dp, 6.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
    ) {
        Symbol(R.drawable.ic_quality, color, 16.dp, if (words) null else stringResource(text))
        if (words) Text(stringResource(text), color = color, style = MaterialTheme.typography.labelMedium)
    }
}

/** Stays as long as the PC hears this phone. A tap turns the microphone off. */
@Composable
private fun MicSign(off: () -> Unit) = Row(
    Modifier.clip(Corners).background(Accent).clickable(onClickLabel = stringResource(R.string.microphone_turn_off), role = Role.Button, onClick = off)
        .heightIn(min = 40.dp).padding(12.dp, 6.dp),
    Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
) {
    Symbol(R.drawable.ic_speak, OnAccent, 16.dp)
    Text(stringResource(R.string.microphone_on), color = OnAccent, style = MaterialTheme.typography.labelMedium)
    Symbol(R.drawable.ic_close, OnAccent, 16.dp)
}

/** Letters that wait to become Chinese or Japanese characters. */
@Composable
private fun Unfinished(letters: String) {
    if (letters.isNotEmpty()) Surface(Modifier.padding(8.dp), Corners, Card, border = Edge) {
        Text(letters, Modifier.padding(16.dp, 8.dp), style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun Notice(@StringRes notice: Int?) = Box(
    // Below the line about the link. At the bottom are the keyboard and what Android shows after copying.
    Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(16.dp, 56.dp), Alignment.TopCenter,
) {
    var last by remember { mutableIntStateOf(R.string.app_name) }
    if (notice != null) last = notice
    AnimatedVisibility(notice != null, enter = fadeIn(), exit = fadeOut()) {
        Text(
            stringResource(last),
            Modifier.background(Ink, Corners).padding(16.dp, 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
            Background, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium,
        )
    }
}

/** What the PC offers, and how far files are. Below the line about the link and the notice. */
@Composable
private fun FileBars(model: Model, remote: Remote, top: Dp) = Box(
    Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(16.dp, top, 16.dp, 16.dp), Alignment.TopCenter,
) {
    Column(Modifier.widthIn(max = 420.dp), Arrangement.spacedBy(8.dp)) {
        remote.unread?.let { Bar(stringResource(R.string.files_not_sent, it), R.string.dismiss, { remote.unread = null }) }
        for (files in remote.jobs.values) key(files.job) { Progress(model, remote, files) }
        remote.offer?.takeIf { !remote.taken }?.let { offer ->
            val what = words(offer)
            val missing = missing(offer)?.let { stringResource(it) }
            Bar(
                what?.text() ?: missing.orEmpty(), R.string.dismiss, { remote.offer = null },
                more = missing.takeIf { what != null }, save = if (what == null) null else model::saveFiles,
            )
        }
    }
}

@Composable
private fun Progress(model: Model, remote: Remote, files: Event.Files) {
    val moving = files.state == Going.Moving
    fun close() { remote.jobs -= files.job }
    LaunchedEffect(files) {
        // A bad end waits for the person.
        if (files.state != Going.Done) return@LaunchedEffect
        delay(8_000)
        close()
    }
    Bar(
        words(files, remote.name).text(), if (moving) R.string.cancel else R.string.dismiss,
        { if (moving) model.cancelFiles(files.job) else close() },
        part = if (!moving) null else if (files.size > 0) files.bytes.toFloat() / files.size else 0f,
    )
}

@Composable
private fun Bar(
    text: String, @StringRes end: Int, onEnd: () -> Unit, more: String? = null, save: (() -> Unit)? = null, part: Float? = null,
) = Surface(Modifier.fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, Corners, Card, border = Edge) {
    Column(Modifier.padding(16.dp, 4.dp, 8.dp, 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite }) {
                Text(text, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                if (more != null) Text(more, color = Quiet, style = MaterialTheme.typography.labelMedium)
            }
            TextButton(onEnd) { Text(stringResource(end), color = if (save == null) Accent else Quiet) }
            if (save != null) TextButton(save) { Text(stringResource(R.string.save)) }
        }
        if (part != null) LinearProgressIndicator({ part }, Modifier.fillMaxWidth().padding(end = 8.dp, bottom = 12.dp), Accent, Line)
    }
}

/** What the fingers do. */
@Composable
private fun Help(touchpad: Boolean, close: () -> Unit) = Box(
    Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.7f)).pointerInput(Unit) { detectTapGestures { close() } }
        .windowInsetsPadding(WindowInsets.safeDrawing),
    Alignment.Center,
) {
    val lines = if (touchpad) listOf(
        R.string.help_drag to R.string.help_pointer,
        R.string.help_tap to R.string.help_click,
        R.string.help_two_tap to R.string.right_click,
        R.string.help_two_drag to R.string.help_scroll,
        R.string.help_tap_drag to R.string.help_move,
        R.string.help_two_spread to R.string.help_zoom_only,
    ) else listOf(
        R.string.help_tap to R.string.help_click,
        R.string.help_drag to R.string.help_scroll,
        R.string.help_hold to R.string.right_click,
        R.string.help_hold_drag to R.string.help_move,
        R.string.help_two to R.string.help_zoom,
    )
    Surface(Modifier.padding(16.dp).widthIn(max = 460.dp).pointerInput(Unit) { detectTapGestures {} }, Corners, Card, border = Edge) {
        Column(Modifier.padding(20.dp, 20.dp, 20.dp, 16.dp)) {
            Text(stringResource(if (touchpad) R.string.help_touchpad else R.string.help_touch), style = MaterialTheme.typography.headlineSmall)
            Column(Modifier.weight(1f, false).verticalScroll(rememberScrollState()).padding(vertical = 16.dp), Arrangement.spacedBy(14.dp)) {
                for ((gesture, meaning) in lines) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
                    Text(stringResource(gesture), Modifier.weight(1f), Quiet, style = MaterialTheme.typography.bodyLarge)
                    Text(stringResource(meaning), Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                }
            }
            MainButton(R.string.help_done, Modifier.fillMaxWidth(), onClick = close)
        }
    }
}

/** Sends what is copied on the phone and pastes it on the PC. Returns what to say if that is not possible. */
@StringRes
fun paste(context: Context, model: Model, view: RemoteView): Int? {
    val clip = context.getSystemService(ClipboardManager::class.java).primaryClip
    val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString().orEmpty()
    if (text.isEmpty()) return R.string.notice_nothing
    if (!model.giveClipboard(text)) return R.string.notice_too_long
    view.writer.forget()
    view.keys.together(Vk.CTRL, 'V'.code)
    return null
}
