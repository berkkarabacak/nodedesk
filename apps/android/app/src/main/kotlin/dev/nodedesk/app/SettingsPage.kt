package dev.nodedesk.app

import android.content.Context
import android.content.Intent
import android.os.SystemClock
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Checkbox
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** The pages behind the first one. */
private sealed interface Behind {
    data object News : Behind
    data object Account : Behind
    data object About : Behind
    data object Touch : Behind
    data object Keyboard : Behind
    data object Picture : Behind
    data object Sound : Behind
    data object Phone : Behind
    data object Toolbar : Behind
    data object Extras : Behind
    data class Fingers(val touchpad: Boolean) : Behind
    data class Pick(val touchpad: Boolean, val gesture: Gesture) : Behind
    data object Mines : Behind
    data object Shortcuts : Behind

    /** What does [deed]. */
    data class Way(val deed: Deed) : Behind

    /** A shortcut that the person makes or changes. The page [from] which this was opened uses a new one at once. */
    data class One(val mine: Mine, val from: Behind) : Behind
}

/**
 * Everything that can be chosen. It counts at once and is saved. The page is opened from the list, or it lies over the
 * screen of a PC. Then [sign] is always at the end of the title, and what is [said] comes below that. [speak] lets
 * Android ask whether NodeDesk may use the microphone.
 */
@Composable
fun SettingsPage(
    model: Model, account: Event.Account, speak: () -> Unit, modifier: Modifier = Modifier, close: () -> Unit,
    sign: @Composable () -> Unit = {}, said: @Composable () -> Unit = {},
) = CompositionLocalProvider(LocalSign provides sign) {
    var part by remember { mutableStateOf<Behind?>(if (model.toNews) Behind.News else null) }
    LaunchedEffect(Unit) { model.toNews = false }
    // Whoever comes back finds the same place again.
    val touch = rememberScrollState()
    val keyboard = rememberScrollState()
    val fingers = rememberScrollState()
    val shortcuts = rememberScrollState()
    val back = {
        when (val now = part) {
            null -> close()
            is Behind.Pick -> part = Behind.Fingers(now.touchpad)
            is Behind.One -> part = now.from
            is Behind.Fingers, Behind.Mines, is Behind.Way -> part = Behind.Shortcuts
            Behind.Extras -> part = Behind.Keyboard
            else -> part = null
        }
    }
    BackHandler(onBack = back)
    val choices = model.choices
    Box(modifier.fillMaxSize()) {
        when (val now = part) {
            null -> Menu(model, account, back) { part = it }
            Behind.News -> NewsPage(model.updates, choices.news, back)
            Behind.Account -> AccountPage(model, account, back)
            Behind.About -> AboutPage(back)
            Behind.Touch -> TouchPage(choices, touch, back)
            Behind.Shortcuts -> ShortcutsPage(choices, shortcuts, back) { part = it }
            is Behind.Way -> WayPage(choices, now.deed, back)
            Behind.Keyboard -> KeyboardPage(model, keyboard, back) { part = it }
            Behind.Picture -> PicturePage(model, back)
            Behind.Sound -> SoundPage(model, speak, back)
            Behind.Phone -> PhonePage(model, back)
            Behind.Toolbar -> ToolbarPage(choices, back) { part = it }
            Behind.Extras -> ExtrasPage(choices, back)
            is Behind.Fingers -> FingersPage(choices, now.touchpad, fingers, back) { part = it }
            is Behind.Pick -> PickPage(choices, now, back) { part = it }
            Behind.Mines -> MinesPage(choices, back) { part = Behind.One(it, now) }
            is Behind.One -> MinePage(model, now.mine, back) { saved ->
                part = now.from
                when (val from = now.from) {
                    is Behind.Pick -> {
                        choices.action(from.touchpad, from.gesture, saved)
                        part = Behind.Fingers(from.touchpad)
                    }
                    Behind.Toolbar -> if (choices.shortcuts.size < MOST_SHORTCUTS) choices.shortcuts(choices.shortcuts + saved)
                    else -> {}
                }
            }
        }
        Box(Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.safeDrawing).padding(16.dp, 64.dp, 16.dp, 0.dp)) { said() }
        DoubleTaps(part)
    }
}

/** What every one of these pages is made of. */
@Composable
fun Rolling(bottom: Dp, scroll: ScrollState = rememberScrollState(), content: @Composable ColumnScope.() -> Unit) {
    val edge = LocalRoom.current.edge
    Column(Modifier.fillMaxWidth().verticalScroll(scroll).padding(edge, 8.dp, edge, 24.dp + bottom), Arrangement.spacedBy(20.dp), content = content)
}

/** Everything at one glance. What there is to choose is one tap further. */
@Composable
private fun Menu(model: Model, account: Event.Account, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    val updates = model.updates
    val news = words(updates.state, updates.offer, updates.looking, updates.fault, model.choices.news).text()
    Sheet(stringResource(R.string.settings), back) { bottom ->
        Rolling(bottom) {
            if (updates.dot) Group { link(text(R.string.news), news, front = { Symbol(R.drawable.ic_new, roles.primary, 20.dp) }) { turn(Behind.News) } }
            if (account.state == AccountState.In) Group {
                link(account.email ?: text(R.string.account), text(R.string.account_text), front = { Image(painterResource(R.drawable.google), null, Modifier.size(20.dp)) }) { turn(Behind.Account) }
            }
            Group {
                part(text(R.string.set_touch), R.drawable.ic_touch) { turn(Behind.Touch) }
                part(text(R.string.set_ways), R.drawable.ic_screens) { turn(Behind.Shortcuts) }
                part(text(R.string.set_keyboard), R.drawable.ic_keyboard) { turn(Behind.Keyboard) }
                part(text(R.string.set_toolbar), R.drawable.ic_menu) { turn(Behind.Toolbar) }
                part(text(R.string.set_picture), R.drawable.ic_pc) { turn(Behind.Picture) }
                part(text(R.string.set_sounds), R.drawable.ic_speak) { turn(Behind.Sound) }
                part(text(R.string.set_phone), R.drawable.ic_phone) { turn(Behind.Phone) }
            }
            Group {
                if (updates.copy != null && !updates.dot) part(text(R.string.news), R.drawable.ic_again) { turn(Behind.News) }
                part(text(R.string.about), R.drawable.ic_about) { turn(Behind.About) }
            }
        }
    }
}

private fun Rows.part(title: String, @DrawableRes symbol: Int, open: () -> Unit) = link(title, front = { Symbol(symbol, roles.onSurfaceVariant, 20.dp) }, onClick = open)

/** Who is signed in, and the other phones of the account, so that a lost one can be removed. */
@Composable
private fun AccountPage(model: Model, account: Event.Account, back: () -> Unit) {
    val text = texts()
    var question by remember { mutableStateOf(false) }
    val phones = account.devices.filter { !it.pc }
    Sheet(stringResource(R.string.set_account), back) { bottom ->
        Rolling(bottom) {
            Group {
                said(account.email ?: text(R.string.account), text(R.string.account_name, account.name)) { Image(painterResource(R.drawable.google), null, Modifier.size(20.dp)) }
            }
            if (phones.isNotEmpty()) Group(text(R.string.phones)) { for (phone in phones) row(phone.id) { PhoneRow(model, phone, it) } }
            if (account.state == AccountState.In) Group { switch(text(R.string.set_together), text(R.string.set_together_text), model.together.on, model.together::turn) }
            if (account.state == AccountState.In) Group {
                link(text(R.string.sign_out), text(R.string.sign_out_text), R.drawable.ic_leave, bad = true) { question = true }
            }
        }
    }
    if (question) Question(text(R.string.sign_out_title), R.string.sign_out, { question = false }, { question = false; model.signOut() }, bad = true) {
        Text(text(R.string.sign_out_question), style = MaterialTheme.typography.bodyLarge)
    }
    model.wish?.let { WishDialog(model, it) }
}

/** Reads the sentences. The rows of a group are collected outside of the page, where Android is not at hand. */
class Texts(private val read: (Int, Array<out Any>) -> String) {
    operator fun invoke(@StringRes id: Int, vararg with: Any) = read(id, with)
}

@Composable
fun texts(): Texts {
    val resources = LocalResources.current
    return remember(resources) { Texts { id, with -> resources.getString(id, *with) } }
}

@Composable
private fun TouchPage(choices: Choices, scroll: ScrollState, back: () -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.set_touch), back) { bottom ->
        Rolling(bottom, scroll) {
            Group {
                choice(
                    text(R.string.set_mode), all = listOf(Choice(true, text(R.string.touchpad)), Choice(false, text(R.string.touch))), chosen = choices.touchpad,
                ) { choices.touchpad = it }
                row { shape -> TryOut(choices, shape) }
            }
            Group(text(R.string.set_pointer)) {
                slider(text(R.string.set_pointer_speed), text(R.string.set_pointer_speed_text), choices.pointerSpeed, SPEEDS, 0.25f, { times(it) }) { choices.pointerSpeed = it }
                switch(text(R.string.set_faster), text(R.string.set_faster_text), choices.faster) { choices.faster = it }
                choice(
                    text(R.string.set_pointer_size),
                    all = listOf(
                        Choice(PointerSize.Small, text(R.string.small)), Choice(PointerSize.Medium, text(R.string.medium)), Choice(PointerSize.Large, text(R.string.large)),
                    ),
                    chosen = choices.pointerSize,
                ) { choices.pointerSize = it }
            }
            Group(text(R.string.set_scrolling)) {
                slider(text(R.string.set_scroll_speed), null, choices.scrollSpeed, SPEEDS, 0.25f, { times(it) }) { choices.scrollSpeed = it }
                switch(text(R.string.set_reversed), text(R.string.set_reversed_text), choices.scrollReversed) { choices.scrollReversed = it }
            }
            Group(text(R.string.set_taps)) {
                slider(text(R.string.set_hold), text(R.string.set_hold_text), choices.hold, HOLDS, 0.05f, { stringResource(R.string.seconds, number(it)) }) { choices.hold = it }
                slider(text(R.string.set_slip), text(R.string.set_slip_text), choices.slip, SLIPS, 1f, { "${it.roundToInt()}" }) { choices.slip = it }
            }
        }
    }
}

@Composable
private fun KeyboardPage(model: Model, scroll: ScrollState, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    val choices = model.choices
    Sheet(stringResource(R.string.set_keyboard), back) { bottom ->
        Rolling(bottom, scroll) {
            Group {
                switch(text(R.string.set_opens), text(R.string.set_opens_text), choices.opens, model::opens)
                switch(text(R.string.set_clipboard), text(R.string.set_clipboard_text), choices.clipboard, model::shares)
                link(text(R.string.set_extras), text(R.string.set_extras_text)) { turn(Behind.Extras) }
            }
            Group { whichKeyboard(choices, text) }
        }
    }
}

@Composable
private fun PicturePage(model: Model, back: () -> Unit) {
    val text = texts()
    val choices = model.choices
    val turns = turns(LocalConfiguration.current.smallestScreenWidthDp)
    Sheet(stringResource(R.string.set_picture), back) { bottom ->
        Rolling(bottom) {
            Group {
                choice(text(R.string.quality), all = Quality.entries.map { Choice(it, text(it.title), text(it.about)) }, chosen = choices.quality, choose = model::quality)
                switch(text(R.string.set_thrifty), text(R.string.set_thrifty_text), choices.thrifty, model::thrifty)
            }
            Group {
                choice(
                    text(R.string.set_start), text(R.string.set_start_text),
                    listOf(Choice(false, text(R.string.whole)), Choice(true, text(R.string.fill))), choices.fills,
                ) { choices.fills = it }
                if (turns) choice(
                    text(R.string.set_turning), text(R.string.set_turning_text),
                    listOf(Choice(Turning.Phone, text(R.string.turning_phone)), Choice(Turning.Upright, text(R.string.turning_upright)), Choice(Turning.Lying, text(R.string.turning_lying))),
                    choices.turning,
                ) { choices.turning = it }
                choice(
                    text(R.string.fit), text(R.string.fit_text),
                    listOf(
                        Choice(Suits.Unseen, text(R.string.fit_unseen), text(R.string.fit_unseen_text)),
                        Choice(Suits.Always, text(R.string.fit_always), text(R.string.fit_always_text)),
                        Choice(Suits.Never, text(R.string.fit_never), text(R.string.fit_off_text)),
                    ),
                    choices.suits, model::suits,
                )
            }
        }
    }
}

@Composable
private fun SoundPage(model: Model, speak: () -> Unit, back: () -> Unit) {
    val text = texts()
    val context = LocalContext.current
    val choices = model.choices
    val hears = { it: Hears -> if (model.hears(it)) speak() }
    Sheet(stringResource(R.string.set_sounds), back) { bottom ->
        Rolling(bottom) {
            Group {
                switch(text(R.string.set_sound), on = choices.sound, change = model::sound)
                switch(text(R.string.set_silent), text(R.string.set_silent_text), choices.silentPc, model::silentPc)
            }
            Group {
                choice(
                    text(R.string.set_microphone), text(R.string.set_microphone_text),
                    listOf(
                        Choice(Hears.ByItself, text(R.string.hears_itself), text(R.string.hears_itself_text)),
                        Choice(Hears.Switched, text(R.string.hears_switched), text(R.string.hears_switched_text)),
                        Choice(Hears.Held, text(R.string.hears_held), text(R.string.hears_held_text)),
                    ),
                    choices.hears, hears,
                )
                // The button on the page of a PC does the same. But whoever looks for the reason looks here.
                if (choices.refused) link(text(R.string.microphone_refused), text(R.string.microphone_refused_text), R.drawable.ic_outside) { allow(context) }
                else if (choices.hears == Hears.ByItself && !choices.microphone)
                    link(text(R.string.microphone_again), text(R.string.microphone_again_text), R.drawable.ic_speak) { hears(Hears.ByItself) }
            }
            Group {
                choice(
                    text(R.string.set_writes), text(R.string.set_writes_text),
                    listOf(
                        Choice(Writes.Pc, text(R.string.writes_pc), text(R.string.writes_pc_text)),
                        Choice(Writes.Phone, text(R.string.writes_phone), text(R.string.writes_phone_text)),
                    ),
                    choices.writes,
                ) { choices.writes = it }
            }
        }
    }
}

@Composable
private fun PhonePage(model: Model, back: () -> Unit) {
    val text = texts()
    val choices = model.choices
    var question by remember { mutableStateOf(false) }
    Sheet(stringResource(R.string.set_phone), back) { bottom ->
        Rolling(bottom) {
            Group {
                if (model.lockable) switch(text(R.string.set_lock), text(R.string.set_lock_text), choices.locked, model::locked)
                else said(text(R.string.set_lock), text(R.string.set_lock_none))
                switch(text(R.string.set_awake), text(R.string.set_awake_text), choices.awake) { choices.awake = it }
                switch(text(R.string.set_vibration), text(R.string.set_vibration_text), choices.vibration) { choices.vibration = it }
            }
            Group {
                choice(
                    text(R.string.set_shade), text(R.string.set_shade_text),
                    listOf(Choice(Shade.Dark, text(R.string.shade_dark)), Choice(Shade.Light, text(R.string.shade_light)), Choice(Shade.Phone, text(R.string.shade_phone))),
                    choices.shade,
                ) { choices.shade = it }
                // Older phones cannot tell the colours, so the row is not there.
                if (knowsWallpaper) switch(text(R.string.set_wallpaper), text(R.string.set_wallpaper_text), choices.wallpaper) { choices.wallpaper = it }
            }
            Group { link(text(R.string.set_back), text(R.string.set_back_text), R.drawable.ic_undo) { question = true } }
        }
    }
    if (question) Question(text(R.string.set_back_title), R.string.set_back_yes, { question = false }, { question = false; model.putBack() }) {
        Text(text(R.string.set_back_question), style = MaterialTheme.typography.bodyLarge)
    }
}

/** Opens the page of Android about NodeDesk, with what it may do. */
private fun allow(context: Context) {
    val page = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, "package:${context.packageName}".toUri())
    runCatching { context.startActivity(page) }
}

/** 1.25, but 1 and not 1.0. The sentences around it are English, whatever the phone speaks. */
fun number(value: Float) = "%.2f".format(Locale.ENGLISH, value).trimEnd('0').trimEnd('.')

@Composable
private fun times(value: Float) = stringResource(R.string.times, number(value))

/** What each gesture does, for one of the two modes. */
@Composable
private fun FingersPage(choices: Choices, touchpad: Boolean, scroll: ScrollState, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.set_gestures), back) { bottom ->
        Rolling(bottom, scroll) {
            Group {
                choice(
                    text(R.string.set_gestures_for), all = listOf(Choice(true, text(R.string.touchpad)), Choice(false, text(R.string.touch))), chosen = touchpad,
                ) { turn(Behind.Fingers(it)) }
            }
            val actions = choices.actions(touchpad)
            Group {
                for (gesture in Gesture.entries) link(text(gesture.title), text.does(actions[gesture])) { turn(Behind.Pick(touchpad, gesture)) }
            }
            Hint(if (touchpad) R.string.set_gestures_fixed_pad else R.string.set_gestures_fixed)
        }
    }
}

/** What goes from one PC to another, and every other shortcut. */
@Composable
private fun ShortcutsPage(choices: Choices, scroll: ScrollState, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.set_ways), back) { bottom ->
        Rolling(bottom, scroll) {
            Group(text(R.string.ways_pcs)) {
                for (deed in listOf(Action.NextPc, Action.PreviousPc, Action.OpenPcs) + choices.pcs) link(text.does(deed), text.ways(choices, deed)) { turn(Behind.Way(deed)) }
            }
            Group(text(R.string.ways_else)) {
                link(text(R.string.set_gestures)) { turn(Behind.Fingers(choices.touchpad)) }
                link(text(R.string.mine), text(R.string.mine_text)) { turn(Behind.Mines) }
            }
        }
    }
}

/** The gestures and the button that do this. */
private fun Texts.ways(choices: Choices, deed: Deed): String {
    val button = if (deed is Knob && deed in choices.shortcuts) listOf(this(R.string.ways_button)) else emptyList()
    return (choices.gestures(deed).map { this(it.title) } + button).joinToString(" · ").ifEmpty { this(R.string.ways_none) }
}

/** Chooses the gesture for this, and for a PC also whether it has a button. */
@Composable
private fun WayPage(choices: Choices, deed: Deed, back: () -> Unit) {
    val text = texts()
    Sheet(text.does(deed), back) { bottom ->
        Rolling(bottom) {
            if (deed is Knob) Group {
                val on = deed in choices.shortcuts
                if (on || choices.shortcuts.size < MOST_SHORTCUTS) switch(text(R.string.ways_button), on = on) { choices.shortcuts(if (it) choices.shortcuts + deed else choices.shortcuts - deed) }
                else said(text(R.string.ways_button), text(R.string.ways_full))
            }
            Group(text(R.string.ways_gesture)) {
                val now = choices.gestures(deed)
                pick(text(R.string.ways_no), now.isEmpty()) { choices.gesture(deed, null) }
                for (gesture in Gesture.entries) {
                    val does = choices.actions(choices.touchpad)[gesture]
                    pick(text(gesture.title), gesture in now, if (gesture in now || does == Action.Nothing) null else text(R.string.ways_now, text.does(does))) { choices.gesture(deed, gesture) }
                }
            }
            Hint(R.string.ways_both)
        }
    }
}

/** What a gesture does, with the keys if it is a shortcut that the person has made. */
fun Texts.does(deed: Deed?) = when (deed) {
    is Mine -> whole(deed)
    is Action -> this(deed.title)
    is ToPc -> this(R.string.to_pc, deed.name)
    null -> this(Action.Nothing.title)
}

@Composable
fun Hint(@StringRes text: Int, vararg with: Any) =
    Text(stringResource(text, *with), Modifier.padding(horizontal = 16.dp), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)

@Composable
private fun PickPage(choices: Choices, part: Behind.Pick, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    val sideways = part.gesture.takes(Action.Sideways)
    Sheet(stringResource(part.gesture.title), back) { bottom ->
        Rolling(bottom) {
            val now = choices.actions(part.touchpad)[part.gesture]
            val choose = { deed: Deed ->
                choices.action(part.touchpad, part.gesture, deed)
                back()
            }
            if (sideways) Hint(if (part.touchpad) R.string.set_two_pad else R.string.set_two)
            // On top, because the other list is long.
            Group(text(R.string.mine)) {
                for (mine in choices.mine) pick(mine.name, mine == now, text.keys(mine).takeIf { it != mine.name }) { choose(mine) }
                newOne(text, choices) { turn(Behind.One(Mine(), part)) }
            }
            if (choices.pcs.isNotEmpty()) Group(text(R.string.ways_pcs)) {
                for (pc in choices.pcs) pick(text.does(pc), pc == now) { choose(pc) }
            }
            Group(text(R.string.set_actions)) {
                for (action in Action.entries.filter(part.gesture::takes)) pick(text(action.title), action == now) { choose(action) }
            }
        }
    }
}

/** One of many answers. */
private fun Rows.pick(name: String, on: Boolean, about: String? = null, choose: () -> Unit) = row { shape ->
    val buzz = rememberBuzz()
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
        Row(
            Modifier.selectable(on, role = Role.RadioButton) { buzz(Buzz.Tap); choose() }.heightIn(min = 48.dp).padding(16.dp, 6.dp),
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            RadioButton(on, null)
            Named(name, about, roles.onSurface)
        }
    }
}

@Composable
private fun Named(name: String, about: String?, color: Color) = Column {
    Text(name, color = color, style = MaterialTheme.typography.bodyLarge)
    if (about != null) Text(about, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
}

/** Which shortcuts there are, which buttons stand in the bar, and in which order. */
@Composable
private fun ToolbarPage(choices: Choices, back: () -> Unit, turn: (Behind) -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.set_toolbar), back) { bottom ->
        Rolling(bottom) {
            Hint(R.string.set_toolbar_about)
            val shortcuts = rememberOrder(choices.shortcuts, SHORTCUTS + choices.mine + choices.pcs)
            Group(text(R.string.set_shortcuts)) {
                val chosen = choices.shortcuts
                val full = chosen.size >= MOST_SHORTCUTS
                for (tool in shortcuts.rows) tool(tool, text, chosen, shortcuts, tool in chosen || !full, choices::shortcuts)
                newOne(text, choices) { turn(Behind.One(Mine(), Behind.Toolbar)) }
            }
            val buttons = rememberOrder(choices.tools, Tool.entries)
            Group(text(R.string.set_buttons)) {
                val chosen = choices.tools
                // Without the keyboard the bar would be of little use.
                // The shortcuts are always there too.
                val fixed = choices.shortcuts + Tool.Keyboard
                for (tool in buttons.rows) tool(tool, text, chosen, buttons, tool !in fixed, choices::tools, tool in chosen + fixed)
            }
            Hint(R.string.set_buttons_about)
            Group {
                choice(
                    text(R.string.set_button_size), text(R.string.set_button_size_text),
                    listOf(
                        Choice(ButtonSize.Small, text(R.string.small)), Choice(ButtonSize.Medium, text(R.string.medium)), Choice(ButtonSize.Large, text(R.string.large)),
                    ),
                    choices.buttonSize,
                ) { choices.buttonSize = it }
            }
        }
    }
}

@Composable
private fun <T : Knob> rememberOrder(chosen: List<T>, all: List<T>): Order<T> {
    val order = remember { Order(chosen, all) }
    LaunchedEffect(order.rows) {
        delay(1_500)
        order.settle()
    }
    return order
}

/** A button that can be [chosen], and moved then. [free]: the person can change whether it is there. [on]: it is. */
private fun <T : Knob> Rows.tool(
    tool: T, text: Texts, chosen: List<T>, order: Order<T>, free: Boolean, change: (List<T>) -> Unit, on: Boolean = tool in chosen,
) = row(tool) { shape ->
    val name = tool.called.text()
    val buzz = rememberBuzz()
    val place = chosen.indexOf(tool)
    // The person sees where it went.
    val color by animateColorAsState(if (tool == order.moved) roles.surfaceContainerHighest else roles.surfaceContainer, Motion.fade(), label = "tool")
    Surface(Modifier.fillMaxWidth(), shape, color) {
        Row(Modifier.padding(end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).toggleable(on, enabled = free, role = Role.Checkbox) {
                    buzz(Buzz.Tap)
                    change(order.turn(tool, it, chosen, SystemClock.uptimeMillis()))
                }.heightIn(min = 52.dp).padding(16.dp, 6.dp, 8.dp, 6.dp),
                Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
            ) {
                val color = roles.onSurface.copy(alpha = if (on || free) 1f else 0.38f)
                Checkbox(on, null, enabled = free)
                when (tool) {
                    is Tool -> Symbol(tool.symbol, color, 20.dp)
                    // As it stands on the button.
                    is Mine -> Box(Modifier.size(20.dp), Alignment.Center) { Letters(letters(tool.name), color, Modifier.requiredWidth(32.dp), 13.dp) }
                    is ToPc -> Box(Modifier.size(20.dp), Alignment.Center) { Letters(letters(tool.name), color, Modifier.requiredWidth(32.dp), 13.dp) }
                    Others -> {} // Nobody chooses it.
                }
                Named(name, (tool as? Mine)?.let(text::keys)?.takeIf { it != name }, color)
            }
            if (tool in chosen) for ((by, symbol, label) in listOf(Triple(-1, R.drawable.ic_up, R.string.move_up), Triple(1, R.drawable.ic_down, R.string.move_down))) {
                val can = place + by in chosen.indices
                IconButton({ buzz(Buzz.Tick); change(order.move(tool, by, chosen, SystemClock.uptimeMillis())) }, Modifier.size(48.dp), can) {
                    Symbol(symbol, roles.onSurface.copy(alpha = if (can) 1f else 0.38f), 20.dp, stringResource(label, name))
                }
            }
        }
    }
}

/** Which keys stand in the row above the phone's keyboard. */
@Composable
private fun ExtrasPage(choices: Choices, back: () -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.set_extras), back) { bottom ->
        Rolling(bottom) {
            Hint(R.string.set_extras_about)
            Group {
                for (key in Extra.entries) {
                    val long = text(key.long)
                    val short = text(key.short)
                    switch(short, long.takeIf { it != short }, key in choices.extras) { choices.extra(key, it) }
                }
            }
        }
    }
}

/** Fingers do the same here as on the screen of a PC, and the field says what it was taken for. No PC is needed. */
@Composable
private fun TryOut(choices: Choices, shape: Shape) {
    val density = LocalDensity.current.density
    val buzz by rememberUpdatedState(rememberBuzz())
    var said by remember { mutableStateOf(Words(R.string.try_start)) }
    // The same words can come twice, and each time something has happened.
    var times by remember { mutableIntStateOf(0) }
    var place by remember { mutableStateOf<Offset?>(null) }
    var down by remember { mutableStateOf(false) }
    val view = remember { Viewport() }
    val gestures = remember {
        Gestures(view, Outbox {}, density, { buzz(Buzz.Hold) }, {}).apply {
            noticed = { said = Words(it.title); times++ }
            act = { said = it.called; times++ }
        }
    }
    gestures.touchpad = choices.touchpad
    gestures.feel = choices.feel
    gestures.actions = choices.actions(choices.touchpad)
    LaunchedEffect(down) {
        while (gestures.tick(SystemClock.uptimeMillis())) withFrameNanos {}
        // Every try begins with the whole picture.
        if (!down) view.whole()
    }
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
        Box(
            Modifier.padding(16.dp).fillMaxWidth().height(140.dp)
                .clip(MaterialTheme.shapes.medium).background(roles.surfaceContainerHighest)
                .pointerInput(Unit) {
                    awaitPointerEventScope {
                        while (true) {
                            val (width, height) = size
                            if (width > 0 && height > 0) {
                                val all = Box(0f, 0f, width.toFloat(), height.toFloat())
                                view.screen(width, height)
                                view.picture(width, height)
                                view.room(all, all)
                            }
                            val event = awaitPointerEvent()
                            val fingers = event.changes.filter { it.pressed }
                            gestures.touch(event.changes.first().uptimeMillis, fingers.associate { it.id.value.toInt() to Point(it.position.x, it.position.y) })
                            // The page must not scroll meanwhile.
                            event.changes.forEach { it.consume() }
                            place = fingers.singleOrNull()?.position ?: place.takeIf { fingers.isNotEmpty() }
                            down = fingers.isNotEmpty()
                        }
                    }
                },
            Alignment.Center,
        ) {
            val color = roles.primary
            place?.let { at -> Canvas(Modifier.matchParentSize()) { drawCircle(color.copy(alpha = 0.25f), 28.dp.toPx(), at) } }
            Column(Modifier.padding(16.dp), Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally) {
                Text(
                    said.text(), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, if (times == 0) roles.onSurface else roles.primary,
                    textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLarge,
                )
                Text(
                    stringResource(if (times == 0) R.string.try_text else R.string.try_understood), color = roles.onSurfaceVariant,
                    textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
    }
}

private val Did.title
    @StringRes get() = when (this) {
        Did.Click -> R.string.help_click
        Did.DoubleClick -> R.string.act_double
        Did.RightClick -> R.string.right_click
        Did.MiddleClick -> R.string.act_middle
        Did.Pointer -> R.string.help_pointer
        Did.Scroll -> R.string.help_scroll
        Did.Drag -> R.string.did_drag
        Did.Zoom -> R.string.did_zoom
        Did.Move -> R.string.did_move
    }
