package dev.nodedesk.app

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** From so many PCs on there is a field for finding one. */
private const val MANY = 8

/** A PC that is suddenly silent is asked twice, each time for six seconds. */
private const val PATIENCE = 13_000L

/**
 * The PC that was used last is the first one. [before] was that until now and stays it while it is there, so that
 * nothing moves below the finger.
 */
fun ordered(pcs: List<Device>, before: String?) = pcs.sortedBy { it.id != before }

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
    val order = ordered(pcs, kept)
    LaunchedEffect(order.firstOrNull()?.id) { order.firstOrNull()?.let { kept = it.id } }
    val shown = if (finding) find(order, sought) else order
    val room = LocalRoom.current
    val edge = room.edge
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
        Sheet(
            stringResource(R.string.app_name), corner = { if (past.isNotEmpty()) SentButton(past) { sent = true }; SettingsButton(model) },
            front = { Image(painterResource(R.drawable.mark), null, Modifier.padding(end = 6.dp).size(26.dp)) },
        ) { edgeBelow ->
            // The bars about files are then below the list and keep the distance to the edge themselves.
            val bars = !typing && model.saysAbout(null)
            val bottom = if (bars) 0.dp else edgeBelow
            BoxWithConstraints(if (typing) Modifier.weight(1f).imePadding() else Modifier.weight(1f)) {
                val high = maxHeight - 32.dp - bottom
                LazyColumn(Modifier, list, contentPadding = PaddingValues(edge, 8.dp, edge, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(GAP)) {
                    if (!internet) item("offline") { NoInternet(Modifier.padding(bottom = 12.dp).animateItem()) }
                    if (pcs.isEmpty()) item("none") { NoPc(account.email, Modifier.heightIn(min = high).animateItem().then(spoken)) }
                    if (pcs.size >= MANY) item("find") { Find(sought, { sought = it }, { typing = it }, Modifier.padding(bottom = 12.dp).animateItem()) }
                    itemsIndexed(shown, { _, it -> it.id }) { place, it ->
                        ComputerRow(model, it, seen(it), send(it, seen(it)), below(corner(place, shown.size)), Modifier.animateItem(), spoken)
                    }
                    if (finding && shown.isEmpty()) item("nobody") {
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
                Modifier.background(roles.surfaceContainer, CircleShape).padding(12.dp, 6.dp, 14.dp, 6.dp),
                Arrangement.spacedBy(8.dp), Alignment.CenterVertically,
            ) {
                Image(painterResource(R.drawable.google), null, Modifier.size(16.dp))
                Text(it, color = roles.onSurface, style = MaterialTheme.typography.bodyMedium)
            }
        }
        MainButton(R.string.link, Modifier.padding(top = 20.dp)) { sendLink(context) }
        Text(stringResource(R.string.no_pc_wait), Modifier.padding(top = 12.dp), roles.onSurfaceVariant, textAlign = align, style = MaterialTheme.typography.bodyMedium)
    }
    if (room.low && room.width != Width.Compact) Row(modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(28.dp), Alignment.CenterVertically) {
        Tile(R.drawable.ic_pc, size = 56.dp)
        Column { text(TextAlign.Start) }
    } else Column(modifier.fillMaxWidth().padding(8.dp, 24.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        if (!room.huge) Tile(R.drawable.ic_pc, Modifier.padding(bottom = 20.dp), size = 56.dp)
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

/** A PC with a dot that says whether it is there. It is a ring for what is not known now, so nobody takes it for the present. */
@Composable
fun PcMark(seen: Seen) {
    val mark = seen.status?.mark
    val meaning = when (mark) {
        Mark.Online -> States.online
        Mark.Off -> States.warning
        else -> null
    }
    val color by animateColorAsState(meaning?.color ?: roles.onSurfaceVariant, Motion.fade(), label = "status")
    val breath = rememberBreath(seen.asking && (mark == Mark.Old || mark == Mark.Unknown))
    Box {
        Tile(R.drawable.ic_pc, tint = if (seen.online) roles.onSurface else roles.onSurfaceVariant, size = 40.dp)
        if (mark != null) Box(
            Modifier.align(Alignment.BottomEnd).offset(3.dp, 3.dp).size(14.dp).background(roles.surfaceContainer, CircleShape).padding(2.dp)
                .graphicsLayer { alpha = breath() }.then(if (meaning != null) Modifier.background(color, CircleShape) else Modifier.border(1.5.dp, color, CircleShape)),
        )
    }
}

/** What [PcMark] shows, in words. It changes in place when an answer comes. */
@Composable
fun StatusText(seen: Seen) {
    val status = seen.status ?: return
    val color by animateColorAsState(if (status.mark == Mark.Off) States.warning.color else roles.onSurfaceVariant, Motion.fade(), label = "status")
    Text(status.text(seen.now), color = color, style = MaterialTheme.typography.bodyMedium)
}

/** A tap anywhere connects. The button is there so that everybody sees that. */
@Composable
private fun ComputerRow(model: Model, pc: Device, seen: Seen, send: Send, shape: Shape, modifier: Modifier, spoken: Modifier) {
    val open = model.isOpen(pc)
    val room = LocalRoom.current
    val connect = { model.choose(pc.id) }
    val label = stringResource(if (open) R.string.open_go else R.string.connect_to, pc.name)
    Surface(connect, modifier.fillMaxWidth().semantics { onClick(label, null) }.then(spoken), shape = shape, color = roles.surfaceContainer) {
        Row(Modifier.heightIn(min = 68.dp).padding(start = 14.dp, end = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!room.huge) PcMark(seen)
            Column(Modifier.weight(1f).padding(14.dp, 10.dp, 8.dp, 10.dp)) {
                Text(pc.name, color = roles.onSurface, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                StatusText(seen)
            }
            if (open || seen.online && !room.large) Button(
                connect, Modifier.height(34.dp).semantics { contentDescription = label }, contentPadding = PaddingValues(horizontal = 14.dp),
                colors = if (open) ButtonDefaults.buttonColors() else ButtonDefaults.buttonColors(roles.primaryContainer, roles.onPrimaryContainer),
            ) { Text(stringResource(if (open) R.string.open_mark else R.string.connect), style = MaterialTheme.typography.labelMedium) }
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

/** Phones cannot be controlled. They are here so that a lost one can be removed. */
@Composable
fun PhoneRow(model: Model, phone: Device, shape: Shape) = Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
    Row(Modifier.heightIn(min = 52.dp).padding(start = 16.dp, end = 2.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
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
    IconButton({ open = true }, Modifier.size(44.dp, 48.dp)) { Symbol(R.drawable.ic_more, roles.onSurfaceVariant, 20.dp, stringResource(R.string.options, device.name)) }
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
fun WishDialog(model: Model, wish: Wish) {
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
