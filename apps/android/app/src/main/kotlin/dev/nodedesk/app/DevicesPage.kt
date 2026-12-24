package dev.nodedesk.app

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** The other devices of the account. A tap on a PC connects. */
@Composable
fun DevicesPage(model: Model, account: Event.Account) {
    val (pcs, phones) = account.devices.partition { it.pc }
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(account) {
        while (true) {
            now = System.currentTimeMillis() / 1000
            delay(30_000)
        }
    }
    val online = model.online && account.problem != Problem.NoInternet
    Sheet(stringResource(R.string.computers), corner = { AboutButton(model) }) { bottom ->
        if (!online) Row(Modifier.padding(20.dp, 0.dp, 20.dp, 12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            Symbol(R.drawable.ic_no_link, Bad, 20.dp)
            Text(stringResource(R.string.no_internet), color = Bad, style = MaterialTheme.typography.bodyMedium)
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            val room = maxHeight - 32.dp - bottom
            LazyColumn(Modifier, contentPadding = PaddingValues(16.dp, 8.dp, 16.dp, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (pcs.isEmpty()) item("none") { NoPc(account.email, room < 400.dp, Modifier.heightIn(min = if (phones.isEmpty()) room else 0.dp).animateItem()) }
                items(pcs, { it.id }) { ComputerRow(model, it, online, now, Modifier.animateItem()) }
                if (phones.isNotEmpty()) item("phones") {
                    Text(
                        stringResource(R.string.phones), Modifier.padding(4.dp, 16.dp, 4.dp, 0.dp).animateItem().semantics { heading() },
                        Quiet, style = MaterialTheme.typography.labelMedium,
                    )
                }
                items(phones, { it.id }) { PhoneRow(model, it, Modifier.animateItem()) }
            }
        }
    }
    model.wish?.let { WishDialog(model, it) }
}

/** Nothing is wrong here, the PC only comes later. */
@Composable
private fun NoPc(email: String?, lying: Boolean, modifier: Modifier) {
    val text = @Composable { align: TextAlign ->
        Text(stringResource(R.string.no_pc), Modifier.semantics { heading() }, Ink, textAlign = align, style = MaterialTheme.typography.headlineSmall)
        Text(stringResource(R.string.no_pc_text), Modifier.padding(top = 8.dp, bottom = 20.dp), Quiet, textAlign = align, style = MaterialTheme.typography.bodyLarge)
        email?.let {
            Surface(shape = CircleShape, color = Card, border = Edge) {
                Row(Modifier.padding(14.dp, 8.dp, 18.dp, 8.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    Image(painterResource(R.drawable.google), null, Modifier.size(18.dp))
                    Text(it, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }
        Text(stringResource(R.string.no_pc_wait), Modifier.padding(top = 20.dp), Accent, textAlign = align, style = MaterialTheme.typography.bodyMedium)
    }
    if (lying) Row(modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(28.dp), Alignment.CenterVertically) {
        Tile(R.drawable.ic_pc, size = 80.dp)
        Column { text(TextAlign.Start) }
    } else Column(modifier.fillMaxWidth().padding(16.dp, 32.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Tile(R.drawable.ic_pc, Modifier.padding(bottom = 28.dp), size = 80.dp)
        text(TextAlign.Center)
    }
}

@Composable
private fun ComputerRow(model: Model, pc: Device, online: Boolean, now: Long, modifier: Modifier) {
    // Without a network the last answer means nothing any more.
    val here = pc.here.takeIf { online }
    val color = when (here) {
        Here.Yes -> Accent
        Here.Off -> Warning
        Here.No, null -> Quiet
    }
    Surface({ model.connect(pc.id) }, modifier.fillMaxWidth(), shape = Corners, color = Card, border = Edge) {
        Row(Modifier.heightIn(min = 100.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Tile(R.drawable.ic_pc, tint = if (here == Here.Yes) Accent else Quiet)
            Column(Modifier.weight(1f).padding(16.dp, 14.dp), Arrangement.spacedBy(3.dp)) {
                Text(pc.name, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                if (online) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (here != null) Box(Modifier.alignBy { it.measuredHeight }.size(8.dp).background(color, CircleShape))
                    Text(stringResource(here?.let(::words) ?: R.string.here_unknown), Modifier.alignByBaseline(), color, style = MaterialTheme.typography.bodyMedium)
                }
                Text(used(pc.used, now), color = Quiet, style = MaterialTheme.typography.bodyMedium)
            }
            Menu(model, pc)
        }
    }
}

/** Phones cannot be controlled. They are here so that a lost one can be removed. */
@Composable
private fun PhoneRow(model: Model, phone: Device, modifier: Modifier) =
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 4.dp, end = 5.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Symbol(R.drawable.ic_phone, Quiet, 20.dp)
        Text(phone.name, Modifier.weight(1f), Ink, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
        Menu(model, phone)
    }

@Composable
private fun Menu(model: Model, device: Device) = Box {
    var open by remember { mutableStateOf(false) }
    SymbolButton(R.drawable.ic_more, stringResource(R.string.options, device.name)) { open = true }
    DropdownMenu(open, { open = false }, border = Edge) {
        for ((symbol, text, remove) in listOf(Triple(R.drawable.ic_rename, R.string.rename, false), Triple(R.drawable.ic_remove, R.string.remove, true)))
            DropdownMenuItem(
                { Text(stringResource(text), Modifier.padding(end = 24.dp), style = MaterialTheme.typography.bodyLarge) },
                { open = false; model.wish = Wish(device, remove) },
                leadingIcon = { Symbol(symbol, Quiet, 20.dp) },
            )
    }
}

/** It stays open until Google has the change. */
@Composable
private fun WishDialog(model: Model, wish: Wish) {
    val close = { model.wish = null }
    val name = wish.device.name
    val problem = wish.problem?.let { stringResource(if (it == Problem.NoInternet || it == Problem.Full) words(it) else R.string.failed) }
    if (wish.remove) return Question(stringResource(R.string.remove_title, name), R.string.remove, close, model::remove, Bad, wish.busy) {
        Text(stringResource(R.string.remove_text, name), style = MaterialTheme.typography.bodyLarge)
        problem?.let { Text(it, Modifier.padding(top = 16.dp), Bad, style = MaterialTheme.typography.bodyMedium) }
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
            keyboardActions = KeyboardActions { save() }, singleLine = true,
        )
        LaunchedEffect(Unit) { focus.requestFocus() }
    }
}
