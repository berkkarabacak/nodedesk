package dev.nodedesk.app

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay

/** From so many PCs on there is a field for finding one. */
private const val MANY = 8

/** A PC that is suddenly silent is asked twice, each time for six seconds. */
private const val PATIENCE = 13_000L

/**
 * Which PC gets the large card: the one that was used last. [before] had it until now and keeps it while it is there,
 * so that nothing moves below the finger.
 */
fun largest(pcs: List<Device>, before: String?) = pcs.find { it.id == before } ?: pcs.firstOrNull()

/** The PCs with this in their name. */
fun find(pcs: List<Device>, text: String) = text.trim().let { sought -> pcs.filter { it.name.contains(sought, ignoreCase = true) } }

/** The other devices of the account. A tap on a PC connects. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DevicesPage(model: Model, account: Event.Account, choose: (String) -> Unit) {
    val (pcs, phones) = account.devices.partition { it.pc }
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(account) {
        while (true) {
            now = System.currentTimeMillis() / 1000
            delay(30_000)
        }
    }
    LaunchedEffect(model.refreshing) {
        if (!model.refreshing) return@LaunchedEffect
        // Without a PC or a network there is no answer that could end it.
        delay(if (pcs.isEmpty() || !model.online) 2_000 else PATIENCE)
        model.refreshed()
    }
    val internet = internet(model.online, account)
    var kept by remember { mutableStateOf(pcs.firstOrNull()?.id) }
    var sought by rememberSaveable { mutableStateOf("") }
    var typing by remember { mutableStateOf(false) }
    val finding = pcs.size >= MANY && sought.isNotBlank()
    val large = if (finding) null else largest(pcs, kept)
    LaunchedEffect(large) { if (large != null) kept = large.id }
    val others = if (finding) find(pcs, sought) else pcs - setOfNotNull(large)
    val room = LocalRoom.current
    val edge = room.edge
    // Cards beside each other. One alone gets the whole line.
    val beside = if (room.large || others.size < 2) 1 else if (room.width == Width.Compact) 2 else 3
    val seen = { pc: Device -> Seen(status(pc, model.online, internet), internet, account.asking, now) }
    val send = { pc: Device, seen: Seen -> Send(grey(pc, seen.status, pc.id in model.post.older)) { choose(pc.id) } }
    // Pulling is nothing for people who cannot see the page.
    val refresh = stringResource(R.string.refresh)
    val spoken = Modifier.semantics { customActions = listOf(CustomAccessibilityAction(refresh) { model.refresh(); true }) }

    val list = rememberLazyListState()
    var sent by rememberSaveable { mutableStateOf(false) }
    val past = model.post.past
    // Nothing is left to show.
    LaunchedEffect(past.isEmpty()) { if (past.isEmpty()) sent = false }
    if (sent && past.isNotEmpty()) return SentPage(model, now) { sent = false }

    val pull = rememberPullToRefreshState()
    PullToRefreshBox(model.refreshing, model::refresh, state = pull, indicator = {
        PullToRefreshDefaults.Indicator(
            pull, model.refreshing, Modifier.align(Alignment.TopCenter).windowInsetsPadding(WindowInsets.statusBars.union(WindowInsets.displayCutout)),
            roles.surfaceContainerHigh, roles.primary,
        )
    }) {
        Sheet(stringResource(R.string.computers), first = true, corner = { if (past.isNotEmpty()) SentButton(past) { sent = true }; SettingsButton(model) }) { edgeBelow ->
            // The bars about files are then below the list and keep the distance to the edge themselves.
            val bars = !typing && model.saysAbout(null)
            val bottom = if (bars) 0.dp else edgeBelow
            BoxWithConstraints(if (typing) Modifier.weight(1f).imePadding() else Modifier.weight(1f)) {
                val high = maxHeight - 32.dp - bottom
                LazyColumn(Modifier, list, contentPadding = PaddingValues(edge, 8.dp, edge, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (!internet) item("offline") { NoInternet(Modifier.animateItem()) }
                    if (pcs.isEmpty()) item("none") { NoPc(account.email, Modifier.heightIn(min = high).animateItem().then(spoken)) }
                    if (pcs.size >= MANY) item("find") { Find(sought, { sought = it }, { typing = it }, Modifier.animateItem()) }
                    if (large != null) item(large.id) { LargeCard(model, large, seen(large), send(large, seen(large)), Modifier.animateItem(), spoken) }
                    items(others.chunked(beside), { it.first().id }) { line ->
                        if (beside == 1) return@items ComputerRow(model, line[0], seen(line[0]), send(line[0], seen(line[0])), Modifier.animateItem(), spoken)
                        Row(Modifier.animateItem().height(IntrinsicSize.Min), Arrangement.spacedBy(12.dp)) {
                            for (it in line) ComputerCard(model, it, seen(it), send(it, seen(it)), Modifier.weight(1f).fillMaxHeight(), spoken)
                            repeat(beside - line.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                    if (finding && others.isEmpty()) item("nobody") {
                        Text(stringResource(R.string.find_none), Modifier.padding(16.dp).animateItem(), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
            if (bars) PostBars(model, null, if (room.low) 1 else 3, Modifier.padding(edge, 8.dp, edge, 8.dp + edgeBelow))
        }
    }
    model.wish?.let { WishDialog(model, it) }
}

@Composable
private fun NoInternet(modifier: Modifier) = Row(
    modifier.fillMaxWidth().background(roles.errorContainer, MaterialTheme.shapes.medium).padding(16.dp, 12.dp)
        .semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
    Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Symbol(R.drawable.ic_no_link, roles.onErrorContainer, 20.dp)
    Text(stringResource(R.string.no_internet), color = roles.onErrorContainer, style = MaterialTheme.typography.bodyMedium)
}

@Composable
private fun Find(text: String, change: (String) -> Unit, typing: (Boolean) -> Unit, modifier: Modifier) {
    val focus = LocalFocusManager.current
    OutlinedTextField(
        text, change, modifier.fillMaxWidth().onFocusChanged { typing(it.isFocused) },
        placeholder = { Text(stringResource(R.string.find)) },
        leadingIcon = { Symbol(R.drawable.ic_search, roles.onSurfaceVariant, 20.dp) },
        trailingIcon = if (text.isEmpty()) null else ({ SymbolButton(R.drawable.ic_close, stringResource(R.string.find_clear)) { change("") } }),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search), keyboardActions = KeyboardActions { focus.clearFocus() },
        singleLine = true, shape = CircleShape,
    )
}

/** Nothing is wrong here, the PC only comes later. */
@Composable
private fun NoPc(email: String?, modifier: Modifier) {
    val room = LocalRoom.current
    val context = LocalContext.current
    val text = @Composable { align: TextAlign ->
        Text(stringResource(R.string.no_pc), Modifier.semantics { heading() }, roles.onSurface, textAlign = align, style = MaterialTheme.typography.headlineSmall)
        Text(stringResource(R.string.no_pc_text), Modifier.padding(top = 8.dp, bottom = 16.dp), roles.onSurfaceVariant, textAlign = align, style = MaterialTheme.typography.bodyLarge)
        email?.let {
            Row(
                Modifier.background(roles.surfaceContainer, CircleShape).padding(14.dp, 8.dp, 18.dp, 8.dp),
                Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
            ) {
                Image(painterResource(R.drawable.google), null, Modifier.size(18.dp))
                Text(it, color = roles.onSurface, style = MaterialTheme.typography.bodyLarge)
            }
        }
        MainButton(R.string.link, Modifier.padding(top = 24.dp).widthIn(max = 400.dp).fillMaxWidth()) { sendLink(context) }
        Text(stringResource(R.string.no_pc_wait), Modifier.padding(top = 16.dp), roles.primary, textAlign = align, style = MaterialTheme.typography.bodyMedium)
    }
    if (room.low && room.width != Width.Compact) Row(modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(28.dp), Alignment.CenterVertically) {
        Tile(R.drawable.ic_pc, size = 80.dp)
        Column { text(TextAlign.Start) }
    } else Column(modifier.fillMaxWidth().padding(8.dp, 24.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        if (!room.huge) Tile(R.drawable.ic_pc, Modifier.padding(bottom = 28.dp), size = 96.dp)
        text(TextAlign.Center)
    }
}

/** The way for files to a PC. [grey]: why there is none at the moment. */
private class Send(val grey: Words?, val choose: () -> Unit)

/** What is known about a PC, ready to be shown. */
class Seen(val status: Status?, val internet: Boolean, val asking: Boolean, val now: Long) {
    val online get() = status?.mark == Mark.Online

    /** Connecting will hardly work, but the answer can be old, so it stays possible. */
    val away get() = !internet || status?.mark == Mark.Off || status?.mark == Mark.Offline
}

/**
 * It changes in place when an answer comes. What was only true some time ago is quiet and has a ring in place of the
 * dot, so nobody takes it for the present. [pill]: with a background of its own.
 */
@Composable
fun StatusSign(seen: Seen, pill: Boolean) {
    val status = seen.status ?: return
    val meaning = when (status.mark) {
        Mark.Online -> States.online
        Mark.Off -> States.warning
        else -> null
    }
    val color by animateColorAsState(meaning?.color ?: roles.onSurfaceVariant, Motion.fade(), label = "status")
    val back by animateColorAsState(meaning?.container ?: roles.surfaceContainerHigh, Motion.fade(), label = "pill")
    val breath = rememberBreath(seen.asking && (status.mark == Mark.Old || status.mark == Mark.Unknown))
    val shape = if (pill) Modifier.background(back, RoundedCornerShape(16.dp)) else Modifier
    Row(
        shape.animateContentSize(Motion.move()).then(if (pill) Modifier.padding(12.dp, 6.dp) else Modifier),
        Arrangement.spacedBy(8.dp),
    ) {
        val dot = if (meaning != null) Modifier.background(color, CircleShape) else Modifier.border(1.5.dp, color, CircleShape)
        // As large as the letters are, and in the middle of a capital one.
        val size = with(LocalDensity.current) { 8.sp.toDp() }
        Box(Modifier.alignBy { it.measuredHeight * 9 / 8 }.graphicsLayer { alpha = breath() }.size(size).then(dot))
        Text(status.text(seen.now), Modifier.alignByBaseline(), color, style = MaterialTheme.typography.bodyMedium)
    }
}

/** The PC is one of those that are open. */
@Composable
private fun OpenMark() = Text(
    stringResource(R.string.open_mark), Modifier.background(roles.primary, CircleShape).padding(horizontal = 10.dp, vertical = 2.dp), roles.onPrimary,
    style = MaterialTheme.typography.labelMedium,
)

@Composable
fun PcTile(online: Boolean, size: Int, bright: Boolean = false) = Tile(
    R.drawable.ic_pc, tint = if (!online) roles.onSurfaceVariant else if (bright) States.online.on else States.online.color, size = size.dp,
    color = if (!online) (if (bright) roles.surfaceContainerHighest else roles.surfaceContainerHigh) else if (bright) States.online.color else States.online.container,
)

/** The PC that was used last. The whole card connects, not only the button. */
@Composable
private fun LargeCard(model: Model, pc: Device, seen: Seen, send: Send, modifier: Modifier, spoken: Modifier) {
    val room = LocalRoom.current
    val connect = { model.choose(pc.id) }
    val open = model.isOpen(pc)
    val label = stringResource(if (open) R.string.open_go else R.string.connect_to, pc.name)
    val grey = send.grey?.text()
    // A card that shines says from afar that the PC is there.
    val light by animateColorAsState(if (seen.online) States.online.container else roles.surfaceContainerHigh, Motion.fade(), label = "light")
    val dark = roles.surfaceContainer
    val text = @Composable {
        Text(pc.name, color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.headlineSmall)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            StatusSign(seen, pill = false)
            if (open) OpenMark()
        }
        // The sign says the other reasons.
        if (grey != null && !seen.away) Text(grey, color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
    val buttons = @Composable { width: Modifier ->
        Row(width, Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            MainButton(if (open) R.string.open_there else R.string.connect, Modifier.weight(1f).semantics { contentDescription = label }, quiet = seen.away, onClick = connect)
            SendButton(pc, send)
        }
    }
    Surface(
        connect, modifier.fillMaxWidth().semantics { onClick(label, null) }.then(spoken), shape = MaterialTheme.shapes.extraLarge, color = roles.surfaceContainer,
    ) {
        val back = Modifier.drawBehind { drawRect(Brush.linearGradient(listOf(light, dark), Offset.Zero, Offset(size.width, size.height))) }
        if (room.low && room.width != Width.Compact && !room.large) Row(
            back.padding(20.dp, 16.dp, 8.dp, 16.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
        ) {
            PcTile(seen.online, 56, bright = true)
            Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) { text() }
            buttons(Modifier.width(240.dp))
            Menu(model, pc)
        } else Column(back.padding(20.dp), Arrangement.spacedBy(6.dp)) {
            Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), verticalAlignment = Alignment.Top) {
                if (!room.huge) PcTile(seen.online, 64, bright = true)
                Spacer(Modifier.weight(1f))
                Menu(model, pc)
            }
            text()
            buttons(Modifier.padding(top = 14.dp).fillMaxWidth())
        }
    }
}

/** Sends files to the PC without opening it. */
@Composable
private fun SendButton(pc: Device, send: Send) {
    val name = stringResource(R.string.post_send, pc.name)
    val grey = send.grey?.text()
    val colors = IconButtonDefaults.filledIconButtonColors(roles.secondaryContainer, roles.onSecondaryContainer)
    FilledIconButton(send.choose, Modifier.size(56.dp).semantics { contentDescription = name; if (grey != null) stateDescription = grey }, enabled = grey == null, colors = colors) {
        Icon(painterResource(R.drawable.ic_files), null, Modifier.size(24.dp))
    }
}

/** One of several PCs beside each other. */
@Composable
private fun ComputerCard(model: Model, pc: Device, seen: Seen, send: Send, modifier: Modifier, spoken: Modifier) {
    val open = model.isOpen(pc)
    val label = stringResource(if (open) R.string.open_go else R.string.connect_to, pc.name)
    Surface(
        { model.choose(pc.id) }, modifier.semantics { onClick(label, null) }.then(spoken), shape = MaterialTheme.shapes.large, color = roles.surfaceContainer,
    ) {
        Column(Modifier.padding(start = 16.dp, bottom = 16.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
                Box(Modifier.padding(top = 16.dp)) { PcTile(seen.online, 44) }
                Spacer(Modifier.weight(1f))
                Menu(model, pc, send)
            }
            Column(Modifier.padding(top = 14.dp, end = 12.dp), Arrangement.spacedBy(4.dp)) {
                Text(pc.name, color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                StatusSign(seen, pill = false)
                if (open) OpenMark()
            }
        }
    }
}

@Composable
private fun ComputerRow(model: Model, pc: Device, seen: Seen, send: Send, modifier: Modifier, spoken: Modifier) {
    val open = model.isOpen(pc)
    val label = stringResource(if (open) R.string.open_go else R.string.connect_to, pc.name)
    Surface(
        { model.choose(pc.id) }, modifier.fillMaxWidth().semantics { onClick(label, null) }.then(spoken),
        shape = MaterialTheme.shapes.large, color = roles.surfaceContainer,
    ) {
        Row(Modifier.heightIn(min = 76.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!LocalRoom.current.huge) PcTile(seen.online, 44)
            Column(Modifier.weight(1f).padding(16.dp, 12.dp), Arrangement.spacedBy(2.dp)) {
                Text(pc.name, color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                if (open) OpenMark()
                StatusSign(seen, pill = false)
            }
            Menu(model, pc, send)
        }
    }
}

/** Opens the list of files that were sent or came. A dot says that one of them did not get there. */
@Composable
private fun SentButton(past: List<Given>, open: () -> Unit) = Box {
    SymbolButton(R.drawable.ic_sent, stringResource(sentName(past)), open)
    if (past.any { it.bad }) Box(Modifier.align(Alignment.TopEnd).padding(10.dp).size(8.dp).background(roles.error, CircleShape))
}

@Composable
private fun SentPage(model: Model, now: Long, back: () -> Unit) {
    BackHandler(onBack = back)
    val past = model.post.past
    Sheet(stringResource(sentName(past)), back, { TextButton(model::clearFiles) { Text(stringResource(R.string.find_clear)) } }) { bottom ->
        LazyColumn(contentPadding = PaddingValues(LocalRoom.current.edge, 8.dp, LocalRoom.current.edge, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(GAP)) {
            itemsIndexed(past, { _, it -> it.id }) { place, it -> SentRow(model, it, now, below(corner(place, past.size)), Modifier.animateItem()) }
        }
    }
}

/** The phones of the account, in the settings. */
@Composable
fun PhonesPage(model: Model, phones: List<Device>, back: () -> Unit) {
    Sheet(stringResource(R.string.phones), back) { bottom ->
        Rolling(bottom) { Column(verticalArrangement = Arrangement.spacedBy(GAP)) { phones.forEachIndexed { place, it -> PhoneRow(model, it, below(corner(place, phones.size)), Modifier) } } }
    }
    model.wish?.let { WishDialog(model, it) }
}

/** Phones cannot be controlled. They are here so that a lost one can be removed. */
@Composable
private fun PhoneRow(model: Model, phone: Device, shape: Shape, modifier: Modifier) = Surface(modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
    Row(Modifier.heightIn(min = 64.dp).padding(start = 20.dp, end = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Symbol(R.drawable.ic_phone, roles.onSurfaceVariant, 20.dp)
        Text(
            phone.name, Modifier.weight(1f).padding(vertical = 8.dp), roles.onSurface,
            maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge,
        )
        Menu(model, phone)
    }
}

@Composable
private fun Menu(model: Model, device: Device, send: Send? = null) = Box {
    var open by remember { mutableStateOf(false) }
    SymbolButton(R.drawable.ic_more, stringResource(R.string.options, device.name)) { open = true }
    DropdownMenu(open, { open = false }, shape = MaterialTheme.shapes.medium, containerColor = roles.surfaceContainerHigh) {
        if (send != null) DropdownMenuItem(
            {
                Column(Modifier.padding(end = 24.dp).alpha(if (send.grey == null) 1f else 0.6f)) {
                    Text(stringResource(R.string.files), color = roles.onSurface, style = MaterialTheme.typography.bodyLarge)
                    send.grey?.let { Text(it.text(), Modifier.padding(bottom = 8.dp), roles.onSurfaceVariant, style = MaterialTheme.typography.bodySmall) }
                }
            },
            { open = false; send.choose() }, enabled = send.grey == null,
            leadingIcon = { Symbol(R.drawable.ic_files, roles.onSurface.copy(alpha = if (send.grey == null) 1f else 0.6f), 20.dp) },
        )
        model.pcs.find { it.id == device.id }?.let {
            DropdownMenuItem(
                { Text(stringResource(R.string.leave), Modifier.padding(end = 24.dp), roles.onSurface, style = MaterialTheme.typography.bodyLarge) },
                { open = false; model.close(it) }, leadingIcon = { Symbol(R.drawable.ic_leave, roles.onSurface, 20.dp) },
            )
        }
        for (remove in listOf(false, true)) {
            val color = if (remove) roles.error else roles.onSurface
            DropdownMenuItem(
                { Text(stringResource(if (remove) R.string.remove else R.string.rename), Modifier.padding(end = 24.dp), color, style = MaterialTheme.typography.bodyLarge) },
                { open = false; model.wish = Wish(device, remove) },
                leadingIcon = { Symbol(if (remove) R.drawable.ic_remove else R.drawable.ic_rename, color, 20.dp) },
            )
        }
    }
}

/** It stays open until Google has the change. */
@Composable
private fun WishDialog(model: Model, wish: Wish) {
    val close = model::dropWish
    val name = wish.device.name
    val problem = wish.problem?.let { stringResource(if (it == Problem.NoInternet || it == Problem.Full) words(it) else R.string.failed) }
    if (wish.remove) return Question(stringResource(R.string.remove_title, name), R.string.remove, close, model::remove, bad = true, busy = wish.busy) {
        Text(stringResource(R.string.remove_text, name), style = MaterialTheme.typography.bodyLarge)
        problem?.let { Text(it, Modifier.padding(top = 16.dp), roles.error, style = MaterialTheme.typography.bodyMedium) }
    }
    var text by remember(wish) { mutableStateOf(TextFieldValue(name, TextRange(0, name.length))) }
    val focus = remember { FocusRequester() }
    val save = { model.rename(text.text) }
    Question(stringResource(if (wish.device.pc) R.string.rename_pc else R.string.rename_phone), R.string.save, close, save, busy = wish.busy) {
        OutlinedTextField(
            text, { text = it }, Modifier.fillMaxWidth().focusRequester(focus), readOnly = wish.busy,
            label = { Text(stringResource(R.string.rename_label)) },
            supportingText = { Text(problem ?: stringResource(R.string.rename_empty)) }, isError = problem != null,
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions { save() }, singleLine = true, shape = MaterialTheme.shapes.medium,
        )
        LaunchedEffect(Unit) { focus.requestFocus() }
    }
}
