package dev.nodedesk.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.changedToDownIgnoreConsumed
import androidx.compose.ui.input.pointer.changedToUpIgnoreConsumed
import androidx.compose.ui.input.pointer.motionEventSpy
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** These take longer to read than the others. */
private val longNotices = listOf(
    R.string.notice_admin, R.string.notice_admin_all, R.string.notice_microphone_failed, R.string.notice_microphone_missing, R.string.notice_microphone_refused,
    R.string.notice_apart, R.string.notice_apart_here, R.string.notice_picture, R.string.notice_picture_old,
    R.string.notice_most, R.string.notice_dark, R.string.notice_lit, R.string.notice_fit_taken, R.string.notice_talk_forgotten, R.string.notice_talk_network, R.string.notice_talk_failed, R.string.notice_talk_refused,
)

/** The screen of the PC jumps when it changes, so a phone that is being turned or unfolded waits so long. */
private const val STILL = 1_000L

/** After so many milliseconds without the PC the person is asked whether to try again. */
private const val LONG = 8_000L

/** How long the sign of the microphone has words, and what is behind it stays open. */
private const val WORDS = 4_000L
private const val ABOUT = 8_000L

/** A sentence with a button stays so long. */
private const val OFFER = 12_000L

/** A microphone that has failed is tried once more after so many milliseconds. */
private const val REST = 2_000L

/** After so many it has worked long enough to forget an old failure. */
private const val LASTS = 60_000L

/** The screen of the PC and everything that lies on it. */
@Composable
fun RemotePage(model: Model, remote: Remote, choose: () -> Unit, listen: () -> Unit, speak: () -> Unit) {
    val context = LocalContext.current
    val view = remember { RemoteView(context, model, remote) }
    var toolbar by remember { mutableStateOf(false) }
    var help by remember { mutableStateOf(false) }
    var cards by remember { mutableStateOf(false) }
    var settings by remember { mutableStateOf(false) }
    var row by remember { mutableIntStateOf(0) }
    var wrote by remember { mutableStateOf(false) }
    // What is behind the sign of the microphone.
    var about by remember { mutableStateOf(false) }
    val usable = remote.usable
    val choices = model.choices
    val hands = remember {
        Hands(
            model, remote, view,
            {
                toolbar = it
                // The menu has the same button, and the sentence would lie on it.
                if (it && model.notice == R.string.notice_hear) model.notice = null
            },
            choose, speak, { toolbar = false; help = true }, { toolbar = false; settings = true }, { cards = true },
        )
    }

    val lying = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
    val helper = remote.helper
    // It may open by itself when it is ready. While the person types on the PC it waits.
    val talking = usable && remote.helperOpen && helper != null && !view.typing
    // While the person types there is no room for it on a phone that lies.
    val waits = helper == HelperState.Paused && !(lying && view.typing)
    val bar = usable && !talking && (helper == HelperState.Working || waits)
    var room by remember { mutableStateOf(IntSize.Zero) }
    val lap = LocalLap.current
    val below = if (bar || talking && !lying && !lap.on) room.height else 0
    val beside = if (talking && lying && !lap.on) room.width else 0

    FullScreen()
    Picture(view, if (view.typing) row else 0, below, beside, lap.high) { about = false }
    Turned(choices.turning, remote.picture != null)
    LaunchedEffect(choices.touchpad, choices.feel, choices.actions(choices.touchpad), choices.pointerSize, choices.fills) {
        view.touchpad(choices.touchpad)
        view.choose(choices)
    }
    Fits(model, lap)
    val resting = usable && !talking && !settings
    val latin = LocalConfiguration.current.locales[0].latin()
    var hid by remember(lap.on) { mutableStateOf(false) }
    LaunchedEffect(lap.high, resting) {
        view.lap(lap.high)
        // Like the keys of a laptop, they are there until the person hides them.
        if (lap.on && resting && !hid && latin) view.type(true)
    }
    LaunchedEffect(view.typing) { if (lap.on && resting) hid = !view.typing }
    LaunchedEffect(Unit) {
        model.talk.type = view::say
        view.others = {
            when (it) {
                Action.Keyboard -> hands.keyboard()
                Action.Menu -> toolbar = true
                Action.Microphone -> hands.microphone()
                Action.Talk -> hands.talk()
                Action.NextPc -> hands.next(1)
                Action.PreviousPc -> hands.next(-1)
                Action.OpenPcs -> hands.pcs()
                is ToPc -> hands.to(it.id)
                else -> {}
            }
        }
    }
    // Whoever speaks needs no keyboard.
    SideEffect { view.free = !toolbar && !help && !settings && !cards && !talking && !model.asksToHear && !remote.checking && !model.talk.on }
    LaunchedEffect(settings) { if (settings || view.behind) view.behind(settings) }
    LaunchedEffect(usable) {
        if (!usable) {
            wrote = view.typing
            view.type(false)
            view.rightNext(false)
            toolbar = false
            help = false
            model.check(false)
        } else {
            if (wrote) view.type(true) // It was only a short interruption.
            else if (choices.newToFingers) help = true
            if (!help) model.ready()
        }
    }
    val hears = remote.mic != Mic.Off
    val patience = LocalAccessibilityManager.current
    LaunchedEffect(hears) { if (!hears) about = false }
    LaunchedEffect(remote.words) {
        if (!remote.words) return@LaunchedEffect
        delay(patience?.calculateRecommendedTimeoutMillis(WORDS, containsText = true) ?: WORDS)
        remote.words = false
    }
    LaunchedEffect(about) {
        delay(patience?.calculateRecommendedTimeoutMillis(ABOUT, containsText = true, containsControls = true) ?: ABOUT)
        about = false
    }
    LaunchedEffect(remote.rests) {
        delay(REST)
        if (remote.rests) model.rested()
    }
    LaunchedEffect(remote.mic) {
        delay(LASTS)
        if (remote.mic == Mic.On) model.lasted()
    }
    LaunchedEffect(view.typing) { if (view.typing) remote.helperOpen = false }
    LaunchedEffect(remote.link, choices.awake) { view.keepScreenOn = choices.awake && remote.link != LinkState.Ended }
    QuickWifi(remote.link != LinkState.Ended)
    LaunchedEffect(remote.link) { if (remote.link == LinkState.Ended) settings = false }
    // The link is stuck when nothing is heard for a while.
    LaunchedEffect(remote.link, remote.heard) {
        delay(3_000)
        if (remote.link == LinkState.Connected) remote.speed = Speed.VerySlow
    }
    LaunchedEffect(model.notice) {
        val long = model.notice == R.string.notice_hear
        delay(if (long) patience?.calculateRecommendedTimeoutMillis(OFFER, containsText = true, containsControls = true) ?: OFFER else if (model.notice in longNotices) 7_000 else 3_000)
        model.notice = null
    }
    val done = {
        help = false
        choices.knowsFingers()
        model.ready()
    }
    // Something new is on the page, or everything has moved. The second tap of two was meant for what was there before.
    val shown = listOf(view.typing, help, settings, cards, model.asksToHear, remote.checking)
    // Screen readers must not find what is behind a card.
    val covered = help || cards || model.asksToHear || remote.checking
    val behind = if (covered) Modifier.clearAndSetSemantics {} else Modifier
    LaunchedEffect(covered, settings) { if (!settings) view.covered(covered) }
    BackHandler {
        when {
            help -> done()
            cards -> cards = false
            model.asksToHear -> model.toldWhatHears(false)
            remote.checking -> model.check(false)
            about -> about = false
            view.typing -> view.type(false)
            model.talk.on -> model.talk.stop()
            toolbar -> toolbar = false
            talking -> remote.helperOpen = false
            usable && view.rightNext -> view.rightNext(false)
            !usable -> model.leave()
            model.notice == R.string.notice_home -> view.keep { if (model.remote === remote) model.home() }
            else -> model.notice = R.string.notice_home
        }
    }

    val signs = signs(model.notice, usable, model.online, remote.speed)
    val said = if (!hears) Said.Nothing else if (about) Said.All else if (remote.words) Said.Words else Said.Nothing
    val words = @Composable { MicWords(said, { about = !about }) { model.microphone(false) } }
    if (settings) {
        SettingsPage(
            model, model.account, speak, Modifier.background(roles.background).pointerInput(Unit) { detectTapGestures {} }, { settings = false },
            // Nobody may be heard without knowing it.
            { if (hears) MicDot(Modifier.size(48.dp)) { about = !about } },
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                words()
                Signs(signs) {
                    settings = false
                    hands.hear()
                }
            }
        }
        return DoubleTaps(shown)
    }
    if (lap.on && usable && !talking) LapKeys(view, choices, lap, Modifier.then(behind))
    // Below the fold there is only what lies on the table. The phone's own keyboard can be there too.
    val open = if (lap.on && !(view.typing && !view.own)) Modifier.windowInsetsPadding(WindowInsets.displayCutout).padding(bottom = lap.high.asDp())
    else Modifier.windowInsetsPadding(WindowInsets.safeDrawing)
    Box(Modifier.fillMaxSize().then(behind).then(open)) {
        Column(Modifier.align(Alignment.BottomCenter)) {
            if (view.typing) Unfinished(view.writer.unfinished)
            if (bar) HelperBar(model, remote, Modifier.align(Alignment.CenterHorizontally).onSizeChanged { room = it }.padding(8.dp))
            val high = Modifier.onSizeChanged { row = it.height }
            if (view.own && lap.on) Unit else if (view.own) SeeThrough(view, choices, high.align(Alignment.CenterHorizontally)) else if (view.typing) KeyRow(view, choices.extras, high)
        }
    }
    if (talking) BoxWithConstraints(Modifier.fillMaxSize().then(behind).windowInsetsPadding(WindowInsets.safeDrawing)) {
        val wide = min(340.dp * LocalDensity.current.fontScale.coerceAtLeast(1f), maxWidth * 0.45f)
        // The picture gets the rest, so that the person sees both.
        val place = if (lap.on) Modifier.align(Alignment.BottomCenter).widthIn(max = 720.dp).fillMaxWidth().height((lap.high - lap.gap).asDp())
        else if (lying) Modifier.align(Alignment.CenterEnd).width(wide).fillMaxHeight()
        else Modifier.align(Alignment.BottomCenter).widthIn(max = 600.dp).fillMaxWidth().fillMaxHeight(0.5f)
        HelperPanel(model, remote, maxHeight < 280.dp, listen, view::takeKeys, place.onSizeChanged { room = it }.padding(8.dp))
    }
    val spot by rememberSpot(view, beside)
    Box(Modifier.fillMaxSize().then(behind).padding(end = with(LocalDensity.current) { beside.toDp() })) {
        if (usable) {
            val lift = with(LocalDensity.current) { (below + if (view.typing) row else 0).toDp() }
            // The place stays free also while the microphone is off, so that nothing jumps when somebody turns it on.
            val free = if (lap.on) Modifier.windowInsetsPadding(WindowInsets.displayCutout).padding(bottom = (lap.high + below).asDp())
            else Modifier.windowInsetsPadding(WindowInsets.safeDrawing).padding(bottom = lift)
            Toolbar(hands, toolbar, spot.box.takeIf { remote.microphone }, free)
        } else Cover(model, remote) { cards = true }
        // At the upper edge the small sign has the first place.
        val under = with(LocalDensity.current) { if (hears && spot.middle) spot.box.height.toDp() else 0.dp }
        Column(
            Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.safeDrawing).padding(top = under).padding(8.dp),
            Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally,
        ) {
            if (model.talk.on) TalkBar(model, remote) { view.act(Action.Enter) }
            words()
            Signs(signs, hands::hear)
            FileBars(model, remote)
        }
    }
    if (remote.checking) Over(stringResource(R.string.check), { model.check(false) }) {
        SoundCheck(
            model, remote, hands::microphone,
            {
                model.check(false)
                hands.talk()
            },
        ) { model.check(false) }
    }
    if (cards) Over(stringResource(R.string.open_pcs), { cards = false }, 760.dp) { OpenPcs(model, remote) { cards = false } }
    if (help) Help(choices.touchpad, choices.actions(choices.touchpad), done)
    // Nothing may cover it, not even the help.
    if (hears) MicDot(Modifier.place(spot.box)) {
        if (help) done()
        about = !about
    }
    if (model.asksToHear) MicQuestion(remote.name) {
        model.toldWhatHears(it)
        if (it) speak()
    }
    DoubleTaps(shown)
}

/** The PC hears how much place there is for its screen, but not before the phone has come to rest. */
@Composable
private fun Fits(model: Model, lap: Lap) {
    val metrics = LocalResources.current.displayMetrics
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val camera = WindowInsets.displayCutout
    val window = LocalWindowInfo.current.containerSize
    val width = window.width - camera.getLeft(density, direction) - camera.getRight(density, direction)
    val height = window.height - camera.getTop(density) - if (lap.on) lap.high else camera.getBottom(density)
    val room = Space(width, height, dots(metrics.xdpi, metrics.densityDpi))
    LaunchedEffect(model, room) {
        delay(STILL)
        if (room.width > 0 && room.height > 0) model.room(room)
    }
}

/** The phone stays upright or lying while there is a picture, if the person wants that. */
@Composable
private fun Turned(turning: Turning, picture: Boolean) {
    val activity = LocalActivity.current ?: return
    val turns = turns(LocalConfiguration.current.smallestScreenWidthDp)
    DisposableEffect(activity, turning, picture, turns) {
        activity.requestedOrientation = when (turning.takeIf { picture && turns }) {
            Turning.Upright -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
            Turning.Lying -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            else -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
        onDispose { activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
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

@OptIn(ExperimentalLayoutApi::class, ExperimentalComposeUiApi::class)
@Composable
private fun Picture(view: RemoteView, row: Int, below: Int, beside: Int, lap: Int, touched: () -> Unit) {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val camera = WindowInsets.displayCutout
    val keyboard = WindowInsets.ime.getBottom(density)
    // A keyboard that floats can be seen, but it takes no room.
    val open = WindowInsets.isImeVisible
    val turned = LocalConfiguration.current.orientation
    var before by remember { mutableIntStateOf(turned) }
    // After the phone was turned Android brings the keyboard back, which can take seconds.
    LaunchedEffect(open) {
        val wait = view.keyboard(open)
        if (open) before = turned
        if (open || !view.typing) return@LaunchedEffect
        delay(if (turned == before) wait else 3_000)
        view.closed()
    }
    // It may still hide the keyboard for that a moment later.
    LaunchedEffect(open, turned) {
        delay(3_000)
        if (open) before = turned
    }
    val there by rememberUpdatedState(open)
    LaunchedEffect(view.typing, view.asks) {
        if (view.typing && view.byItself && !comes({ there }, view::askAgain) { delay(it) }) view.giveUp()
    }
    // It is asked before the picture hears of the event, and only about fingers that are on the picture.
    val fingers = Modifier.pointerInput(view) {
        awaitPointerEventScope {
            while (true) {
                val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                view.lands = changes.any { it.changedToDownIgnoreConsumed() }
                if (view.lands) touched()
                // Nobody has used it up before, so the system took the touch away.
                if (changes.all { it.changedToUpIgnoreConsumed() && it.isConsumed }) view.lost()
            }
        }
    }.motionEventSpy(view::besides) // It only looks. A filter would keep the movements of a real mouse from the picture.
    AndroidView({ view }, Modifier.fillMaxSize().then(fingers)) {
        val insets = Box(
            camera.getLeft(density, direction).toFloat(), camera.getTop(density).toFloat(),
            (camera.getRight(density, direction) + beside).toFloat(), (camera.getBottom(density) + below).toFloat(),
        )
        if (lap > 0) return@AndroidView it.room(insets.copy(bottom = (lap + below).toFloat()), maxOf(lap + below, keyboard + if (it.own) 0 else row).toFloat(), 0f)
        // The picture makes no room for the see-through keyboard.
        val over = if (it.own) row else 0
        it.room(insets, (keyboard + row - over + below).toFloat(), over.toFloat())
    }
}

/** What lies on the table while the phone is half open: the keys, if they are wanted, and the touchpad. Fingers on it reach the picture's own page behind it. */
@Composable
private fun LapKeys(view: RemoteView, choices: Choices, lap: Lap, modifier: Modifier) = Box(modifier.fillMaxSize(), Alignment.BottomCenter) {
    val high = (lap.high - lap.gap).asDp()
    Column(Modifier.fillMaxWidth().height(high).background(roles.background), horizontalAlignment = Alignment.CenterHorizontally) {
        if (view.own) SeeThrough(view, choices, Modifier, lapRow(high.value).dp)
        val name = stringResource(R.string.touchpad)
        Box(
            Modifier.weight(1f).widthIn(max = 720.dp).fillMaxWidth().padding(12.dp).background(roles.surfaceContainerLow, MaterialTheme.shapes.large)
                .border(1.dp, roles.outlineVariant, MaterialTheme.shapes.large).semantics { contentDescription = name },
        )
    }
}

/** What keeps the person from using the PC, and what to do about it. */
@Composable
private fun Cover(model: Model, remote: Remote, cards: () -> Unit) {
    val ended = remote.link == LinkState.Ended
    val again = remote.link == LinkState.Reconnecting && remote.picture != null
    var long by remember(remote, again) { mutableStateOf(false) }
    LaunchedEffect(remote, again) {
        delay(LONG)
        long = again
    }
    val updates = model.updates
    val old = remote.why == Why.OldVersion
    val newer = old && updates.offer != null
    // The buttons move when the reason changes, and the second tap of two would hit the wrong one.
    var still by remember(remote, remote.why, again, long, newer) { mutableStateOf(false) }
    LaunchedEffect(remote, remote.why, again, long, newer) {
        delay(500)
        still = true
    }
    // Without a network it is tried all the same, but the person should know why nothing happens.
    val words = when {
        !model.online && !ended -> R.string.no_internet
        ended && old -> older(updates.offer, updates.state, updates.looking, updates.fault)
        else -> sentence(remote)
    }
    val sentence = stringResource(words, remote.name)
    val said = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
    val leave = { if (still) model.leave() }
    Box(
        // The last picture stays visible.
        Modifier.fillMaxSize().background(if (remote.picture == null) roles.background else Color.Black.copy(alpha = 0.6f))
            .pointerInput(Unit) { detectTapGestures {} }.windowInsetsPadding(WindowInsets.safeDrawing).padding(bottom = LocalLap.current.high.asDp()).padding(16.dp),
        Alignment.Center,
    ) {
        // Most interruptions are over in a moment.
        if (again && !long) return@Box Row(
            Modifier.widthIn(max = 480.dp).background(roles.surfaceContainer, RoundedCornerShape(28.dp)).heightIn(min = 56.dp).padding(20.dp, 4.dp, 8.dp, 4.dp),
            Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
        ) {
            Wheel(24.dp)
            Text(sentence, said.weight(1f, false), roles.onSurface, style = MaterialTheme.typography.bodyMedium)
            TextButton(leave, Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.leave)) }
        }
        Surface(Modifier.widthIn(max = 420.dp).fillMaxWidth(), MaterialTheme.shapes.extraLarge, roles.surfaceContainer) {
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
                if (symbol == null) Wheel(48.dp, 4.dp) else Tile(symbol, tint = roles.onSurfaceVariant, size = 56.dp)
                Text(sentence, said.padding(vertical = 20.dp), textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
                if (newer) MainButton(R.string.news_update, Modifier.fillMaxWidth()) { if (still) model.updateNow() }
                else if (long || remote.why != null && !old)
                    MainButton(R.string.try_again, Modifier.fillMaxWidth()) { if (still) model.connect(remote.id) }
                // The others can still be used.
                if (model.pcs.size > 1) TextButton({ if (still) cards() }, Modifier.padding(top = 4.dp).widthIn(min = 240.dp).heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.open_pcs))
                }
                TextButton(leave, Modifier.padding(top = 4.dp).widthIn(min = 240.dp).heightIn(min = 48.dp)) {
                    Text(stringResource(if (ended) R.string.to_computers else R.string.leave))
                }
            }
        }
    }
}

/** What the page says while the PC cannot be used. */
@StringRes
fun sentence(remote: Remote): Int = when (remote.link) {
    LinkState.Connecting -> if (remote.waking) R.string.waking else R.string.connecting
    LinkState.Reconnecting -> R.string.reconnecting
    LinkState.Ended -> if (remote.waking && remote.why == Why.Unreachable) R.string.not_woken else words(remote.why ?: Why.Unreachable)
    LinkState.Connected -> when (remote.screen) {
        ScreenState.Shown -> R.string.connecting // Until the first picture is there.
        ScreenState.Locked -> R.string.locked
        ScreenState.Off -> R.string.no_screen
    }
}

/** The only place where something is said about the connection. Only the first sign has words. [hear]: the PC should hear this phone. */
@Composable
private fun Signs(signs: List<Sign>, hear: () -> Unit) {
    val link = signs.filterIsInstance<Sign.Link>().firstOrNull()
    // The PC has its tabs and fields there, so the words about the connection do not stay.
    var words by remember(link) { mutableStateOf(true) }
    LaunchedEffect(link) {
        delay(4_000)
        words = false
    }
    AnimatedContent(
        signs, transitionSpec = { fadeIn(Motion.fade()) togetherWith fadeOut(Motion.fade()) using SizeTransform(clip = false) },
        contentAlignment = Alignment.TopCenter, label = "signs",
    ) { shown ->
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            shown.forEachIndexed { place, sign ->
                when (sign) {
                    is Sign.Notice -> if (sign.text == R.string.notice_hear) Offered(sign.text, R.string.hear_set_up, Modifier.weight(1f, false), hear) else Text(
                        stringResource(sign.text),
                        Modifier.weight(1f, false).widthIn(max = 480.dp).background(roles.inverseSurface, RoundedCornerShape(24.dp)).padding(20.dp, 12.dp)
                            .semantics { liveRegion = LiveRegionMode.Polite },
                        roles.inverseOnSurface, style = MaterialTheme.typography.bodyMedium,
                    )
                    is Sign.Link -> LinkSign(sign, place == 0 && words)
                }
            }
        }
    }
}

/** A sentence with the button that helps. */
@Composable
private fun Offered(@StringRes text: Int, @StringRes button: Int, modifier: Modifier, click: () -> Unit) = Row(
    modifier.widthIn(max = 480.dp).background(roles.inverseSurface, RoundedCornerShape(28.dp)).pointerInput(Unit) { detectTapGestures {} }.padding(start = 20.dp, end = 6.dp),
    Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
) {
    Text(
        stringResource(text), Modifier.weight(1f, false).padding(vertical = 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
        roles.inverseOnSurface, style = MaterialTheme.typography.bodyMedium,
    )
    TextButton(click, Modifier.heightIn(min = 48.dp)) { Text(stringResource(button), color = roles.inversePrimary, style = MaterialTheme.typography.labelLarge) }
}

/** Taps go through it to the PC. */
@Composable
private fun LinkSign(sign: Sign.Link, words: Boolean) {
    val color = if (sign.bad) roles.error else States.warning.color
    val text = stringResource(sign.text)
    Row(
        Modifier.background(roles.surfaceContainer.copy(alpha = 0.92f), CircleShape).heightIn(min = 32.dp).padding(if (words) 14.dp else 8.dp, 6.dp),
        Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
    ) {
        Symbol(R.drawable.ic_quality, color, 16.dp, if (words) null else text)
        if (words) Text(text, color = color, style = MaterialTheme.typography.labelMedium)
    }
}

/** Where the small sign of the microphone is. [middle]: at the upper edge, where the words and the other signs begin. */
private class Spot(val box: Box, val middle: Boolean)

@Composable
private fun rememberSpot(view: RemoteView, beside: Int): State<Spot> {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val camera = WindowInsets.displayCutout
    val screen = LocalWindowInfo.current.containerSize.run { Box(0f, 0f, width.toFloat(), height.toFloat()) }
    val open = Box(
        camera.getLeft(density, direction).toFloat(), camera.getTop(density).toFloat(),
        screen.right - camera.getRight(density, direction) - beside, screen.bottom - camera.getBottom(density),
    )
    val cameras = ViewCompat.getRootWindowInsets(LocalView.current)?.displayCutout?.boundingRects.orEmpty()
        .map { Box(it.left.toFloat(), it.top.toFloat(), it.right.toFloat(), it.bottom.toFloat()) }
    return remember(view, screen, open, cameras, density) {
        derivedStateOf {
            val box = spot(screen, open, view.area, cameras, density.density)
            Spot(box, box.top >= open.top && (open.left + open.right) / 2 in box.left..box.right)
        }
    }
}

private fun Modifier.place(box: Box) = layout { inside, _ ->
    val sign = inside.measure(Constraints.fixed(box.width.roundToInt(), box.height.roundToInt()))
    layout(sign.width, sign.height) { sign.place(box.left.roundToInt(), box.top.roundToInt()) }
}

/** The PC hears this phone. It is there as long as that is true. Only its own place takes touches, and they turn nothing off. */
@Composable
private fun MicDot(modifier: Modifier, open: () -> Unit) {
    val name = stringResource(R.string.microphone_on)
    val meaning = States.microphone
    Box(
        modifier.clip(CircleShape).clickable(onClickLabel = stringResource(R.string.microphone_open), role = Role.Button, onClick = open)
            .semantics { contentDescription = name }.drawBehind {
                // The dark edge makes it visible on a bright picture.
                drawCircle(meaning.on, 8.dp.toPx())
                drawCircle(meaning.color, 7.dp.toPx())
            },
        Alignment.Center,
    ) { Symbol(R.drawable.ic_speak, meaning.on, 10.dp) }
}

/** What the sign of the microphone says besides its dot. */
private enum class Said { Nothing, Words, All }

/** Only the button [off] ends it. Everything else opens or closes the words. */
@Composable
private fun MicWords(said: Said, turn: () -> Unit, off: () -> Unit) = AnimatedContent(
    said, transitionSpec = { fadeIn(Motion.fade()) togetherWith fadeOut(Motion.fade()) using SizeTransform(clip = false) },
    contentAlignment = Alignment.TopCenter, label = "microphone",
) { now ->
    val name = stringResource(R.string.microphone_on)
    val live = Modifier.semantics { liveRegion = LiveRegionMode.Polite }
    when (now) {
        Said.Nothing -> {}
        Said.Words -> Box(
            Modifier.clip(CircleShape).background(States.microphone.color)
                .clickable(onClickLabel = stringResource(R.string.microphone_open), role = Role.Button, onClick = turn).heightIn(min = 48.dp).padding(20.dp, 6.dp),
            Alignment.Center,
        ) { Text(name, live, States.microphone.on, style = MaterialTheme.typography.labelLarge) }
        Said.All -> Row(
            Modifier.widthIn(max = 480.dp).clip(MaterialTheme.shapes.large).background(roles.surfaceContainerHigh)
                .clickable(onClickLabel = stringResource(R.string.dismiss), onClick = turn).padding(20.dp, 12.dp, 12.dp, 12.dp),
            Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f, false)) {
                Text(name, live, States.microphone.color, style = MaterialTheme.typography.titleMedium)
                Text(stringResource(R.string.microphone_on_text), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
            Button(off, Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.microphone_turn_off), style = MaterialTheme.typography.labelLarge) }
        }
    }
}

/** Says what the microphone is for, before Android asks for the permission. */
@Composable
private fun MicQuestion(pc: String, answer: (Boolean) -> Unit) = Over(stringResource(R.string.microphone), {}) {
    // The second tap of two on what was here before must not answer it.
    var new by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) {
        delay(400)
        new = false
    }
    Tile(R.drawable.ic_speak, Modifier.align(Alignment.CenterHorizontally), States.microphone.color, 56.dp, States.microphone.container)
    Text(
        stringResource(R.string.microphone_ask, pc), Modifier.weight(1f, false).verticalScroll(rememberScrollState()).padding(vertical = 20.dp).semantics { heading() },
        textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLarge,
    )
    MainButton(R.string.microphone_yes, Modifier.fillMaxWidth()) { if (!new) answer(true) }
    TextButton({ if (!new) answer(false) }, Modifier.padding(top = 4.dp).fillMaxWidth().heightIn(min = 48.dp)) { Text(stringResource(R.string.microphone_no)) }
}

/** Letters that wait to become Chinese or Japanese characters. */
@Composable
private fun Unfinished(letters: String) {
    if (letters.isNotEmpty()) Surface(Modifier.padding(8.dp), MaterialTheme.shapes.medium, roles.surfaceContainerHigh) {
        Text(letters, Modifier.padding(16.dp, 8.dp), style = MaterialTheme.typography.bodyLarge)
    }
}

/** What the PC offers, and how far files are. */
@Composable
private fun FileBars(model: Model, remote: Remote) = Column(Modifier.widthIn(max = 480.dp), Arrangement.spacedBy(8.dp)) {
    // The picture needs the room, so there is one line until the person wants to see more.
    PostBars(model, remote.id, 1)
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
) = Surface(Modifier.fillMaxWidth().pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.large, roles.surfaceContainerHigh) {
    Column(Modifier.padding(20.dp, 4.dp, 8.dp, 4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite }) {
                Text(text, maxLines = 3, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium)
                if (more != null) Text(more, color = roles.onSurfaceVariant, style = MaterialTheme.typography.labelMedium)
            }
            TextButton(onEnd) { Text(stringResource(end), color = if (save == null) roles.primary else roles.onSurfaceVariant) }
            if (save != null) TextButton(save) { Text(stringResource(R.string.save)) }
        }
        if (part != null) LinearProgressIndicator({ part }, Modifier.fillMaxWidth().padding(end = 12.dp, bottom = 12.dp), roles.primary, roles.surfaceContainerHighest)
    }
}

/** What the fingers do now: a gesture and what it is good for. */
fun lines(touchpad: Boolean, actions: Map<Gesture, Deed>): List<Pair<Int, Words>> = buildList {
    fun add(@StringRes name: Int, @StringRes meaning: Int) = add(name to Words(meaning))
    fun add(@StringRes name: Int, gesture: Gesture) = actions[gesture]?.takeIf { it != Action.Nothing && it != Action.Sideways }?.let { add(name to it.called) }
    add(R.string.help_tap, R.string.help_click)
    add(R.string.help_drag, if (touchpad) R.string.help_pointer else R.string.help_scroll)
    // Most people learn one of the two ways, and it does not matter which one.
    if (actions[Gesture.Hold] == actions[Gesture.TwoTap]) add(R.string.help_hold, Gesture.Hold)
    else for (gesture in listOf(Gesture.Hold, Gesture.TwoTap)) add(gesture.title, gesture)
    add(if (touchpad) R.string.help_tap_drag else R.string.help_hold_drag, R.string.help_move)
    add(R.string.help_two_drag, if (touchpad) R.string.help_scroll else R.string.help_scroll_or_pan)
    for (gesture in listOf(Gesture.TwoLeft, Gesture.TwoRight)) add(gesture.title, gesture)
    add(R.string.help_two_spread, R.string.help_zoom)
    add(Gesture.ThreeTap.title, Gesture.ThreeTap)
    if (actions[Gesture.Left] == actions[Gesture.Right]) add(R.string.help_sideways, Gesture.Left)
    else for (gesture in listOf(Gesture.Left, Gesture.Right)) add(gesture.title, gesture)
    for (gesture in listOf(Gesture.Up, Gesture.Down)) add(gesture.title, gesture)
}

/** A card that lies over the picture and everything on it. Screen readers say its [name] when it opens. */
@Composable
private fun Over(name: String, beside: () -> Unit, widest: Dp = 480.dp, content: @Composable ColumnScope.() -> Unit) = Box(
    Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f)).pointerInput(Unit) { detectTapGestures { beside() } }
        .windowInsetsPadding(WindowInsets.safeDrawing).padding(bottom = LocalLap.current.high.asDp()),
    Alignment.Center,
) {
    Surface(
        Modifier.padding(16.dp).widthIn(max = widest).semantics { paneTitle = name }.pointerInput(Unit) { detectTapGestures {} }, MaterialTheme.shapes.extraLarge, roles.surfaceContainer,
    ) { Column(Modifier.padding(24.dp, 24.dp, 24.dp, 16.dp), content = content) }
}

@Composable
private fun Help(touchpad: Boolean, actions: Map<Gesture, Deed>, close: () -> Unit) = Over(stringResource(R.string.help), close) {
    val scroll = rememberScrollState()
    Text(
        stringResource(if (touchpad) R.string.help_touchpad else R.string.help_touch), Modifier.semantics { heading() },
        style = MaterialTheme.typography.headlineSmall,
    )
    Column(
        Modifier.weight(1f, false).fadeBelow(scroll, roles.surfaceContainer).verticalScroll(scroll).padding(vertical = 16.dp), Arrangement.spacedBy(14.dp),
    ) {
        for ((gesture, meaning) in lines(touchpad, actions)) Row(
            Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(16.dp),
        ) {
            Text(stringResource(gesture), Modifier.weight(1f), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            Text(meaning.text(), Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        }
        Text(
            stringResource(if (touchpad) R.string.help_to_touch else R.string.help_to_touchpad), Modifier.padding(top = 2.dp), roles.onSurfaceVariant,
            style = MaterialTheme.typography.bodyMedium,
        )
    }
    MainButton(R.string.help_done, Modifier.fillMaxWidth(), onClick = close)
}

/** Sends what is copied on the phone and pastes it on the PC. If that is not possible, a notice says so. */
fun paste(context: Context, model: Model, view: RemoteView) {
    val clip = context.getSystemService(ClipboardManager::class.java).primaryClip
    val copied = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)
    val text = copied?.text?.toString().orEmpty()
    val picture = copied?.uri?.takeIf { text.isEmpty() && isPicture(context, clip, it) }
    val press = {
        view.writer.forget()
        view.keys.together(Vk.CTRL, 'V'.code)
    }
    val apart = model.apart(picture != null)
    model.notice = when {
        apart != null -> apart
        picture != null -> return (context.applicationContext as NodeDesk).paste(picture, Pasting(press))
        text.isEmpty() -> R.string.notice_nothing
        model.giveClipboard(text) -> null.also { press() }
        else -> R.string.notice_too_long
    }
}

/** Some apps do not say with the copy what it is. */
private fun isPicture(context: Context, clip: ClipData, address: Uri) = clip.description.hasMimeType("image/*") ||
    runCatching { context.contentResolver.getType(address) }.getOrNull()?.startsWith("image/") == true
