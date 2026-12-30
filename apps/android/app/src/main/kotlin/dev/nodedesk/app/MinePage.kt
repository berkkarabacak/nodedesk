package dev.nodedesk.app

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp

/** The shortcuts that the person has made. */
@Composable
fun MinesPage(choices: Choices, back: () -> Unit, open: (Mine) -> Unit) {
    val text = texts()
    Sheet(stringResource(R.string.mine), back) { bottom ->
        Rolling(bottom) {
            Hint(R.string.mine_about)
            Group {
                for (mine in choices.mine) link(mine.name, text.keys(mine).takeIf { it != mine.name }) { open(mine) }
                newOne(text, choices) { open(Mine()) }
            }
            if (choices.mine.isNotEmpty()) Hint(R.string.mine_where)
        }
    }
}

/** The row for making another one. */
fun Rows.newOne(text: Texts, choices: Choices, open: () -> Unit) =
    if (choices.mine.size < MOST_MINE) link(text(R.string.mine_new), symbol = R.drawable.ic_add, onClick = open)
    else said(text(R.string.mine_full))

/** Makes a shortcut or changes one. [done] gets it as it is saved now. Whoever goes back or deletes it only leaves. */
@Composable
fun MinePage(model: Model, start: Mine, back: () -> Unit, done: (Mine) -> Unit) {
    val text = texts()
    val choices = model.choices
    // One that is called like its keys goes on doing so.
    val first = remember(start) { if (start.name == text.usual(start)) start.copy(name = "") else start }
    var now by remember(start) { mutableStateOf(first) }
    // Hardly any shortcut goes without a key, so a new one begins there.
    var begins by remember(start) { mutableStateOf(start.id == 0) }
    if (begins) return KeyPage(null, back) {
        now = now.copy(key = it)
        begins = false
    }
    var chooses by remember { mutableStateOf(false) }
    var question by remember { mutableStateOf<Int?>(null) }
    var tried by remember(now) { mutableStateOf(false) }
    val leave = { if (now == first) back() else question = R.string.mine_leave_title }
    BackHandler(onBack = leave)
    // Whoever comes back with a key goes on where the page was.
    val scroll = rememberScrollState()
    if (chooses) {
        KeyPage(now.key, { chooses = false }) {
            now = now.copy(key = it)
            chooses = false
        }
        return DoubleTaps(true)
    }
    val wrong = now.wrong
    Sheet(stringResource(if (start.id == 0) R.string.mine_new else R.string.mine_one), leave, large = false) { bottom ->
        Box(Modifier.imePadding()) {
            Rolling(bottom, scroll) {
                OutlinedTextField(
                    now.name, { now = now.copy(name = name(it)) }, Modifier.fillMaxWidth(), label = { Text(stringResource(R.string.mine_name)) },
                    supportingText = { Text(stringResource(R.string.mine_name_text)) },
                    keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                    singleLine = true, shape = MaterialTheme.shapes.medium,
                )
                Group(text(R.string.mine_keys)) {
                    for ((vk, title) in HOLDS_DOWN) switch(text(title), on = vk in now.held) { now = now.copy(held = if (it) now.held + vk else now.held - vk) }
                    link(text(R.string.mine_key), now.key?.let(text::key) ?: text(R.string.mine_choose)) { chooses = true }
                }
                Column(Modifier.padding(horizontal = 16.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite }, Arrangement.spacedBy(4.dp)) {
                    Text(text.keys(now).ifEmpty { text(R.string.mine_empty) }, color = roles.primary, style = MaterialTheme.typography.titleLarge)
                    Text(stringResource(wrong ?: R.string.mine_pressed), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    MainButton(R.string.save, Modifier.fillMaxWidth(), enabled = wrong == null) {
                        choices.keep(now.copy(name = now.name.trim().ifEmpty { text.usual(now) }))?.let(done) ?: back()
                    }
                    val remote = model.remote?.takeIf { it.usable }
                    if (remote != null) {
                        MainButton(R.string.mine_try, Modifier.fillMaxWidth(), quiet = true, enabled = wrong == null) {
                            ExtraKeys(Outbox { model.send(it, remote) }).act(now)
                            tried = true
                        }
                        if (tried) Text(
                            stringResource(R.string.mine_tried, remote.name), Modifier.padding(horizontal = 16.dp).semantics { liveRegion = LiveRegionMode.Polite },
                            roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium,
                        )
                    }
                }
                if (start.id > 0) Group { link(text(R.string.mine_delete), symbol = R.drawable.ic_remove, bad = true) { question = R.string.mine_delete_title } }
            }
        }
    }
    DoubleTaps(false)
    val close = { question = null }
    when (question) {
        R.string.mine_leave_title -> Question(text(R.string.mine_leave_title), R.string.mine_leave_yes, close, back) {
            Text(text(R.string.mine_leave_text), style = MaterialTheme.typography.bodyLarge)
        }
        R.string.mine_delete_title -> Question(
            text(R.string.mine_delete_title, start.name), R.string.mine_delete_yes, close, { choices.drop(start); back() }, bad = true,
        ) { Text(text(if (choices.uses(start)) R.string.mine_used else R.string.mine_unused), style = MaterialTheme.typography.bodyLarge) }
    }
}

/** All keys that a shortcut can end with. */
@Composable
private fun KeyPage(chosen: Int?, back: () -> Unit, choose: (Int?) -> Unit) {
    val text = texts()
    BackHandler(onBack = back)
    Sheet(stringResource(R.string.mine_choose), back, large = false) { bottom ->
        Rolling(bottom) {
            if (chosen == null) Hint(R.string.mine_choose_text)
            for (keys in KEYS) Group(text(keys.title)) { keys(text, keys, chosen, choose) }
            Group { link(text(R.string.mine_none), text(R.string.mine_none_text), R.drawable.ic_close) { choose(null) } }
        }
    }
}

private fun Rows.keys(text: Texts, keys: Keys, chosen: Int?, choose: (Int) -> Unit) = row { shape ->
    val buzz = rememberBuzz()
    Surface(Modifier.fillMaxWidth(), shape, roles.surfaceContainer) {
        Column(Modifier.padding(16.dp), Arrangement.spacedBy(12.dp)) {
            if (keys.about != null) Text(text(keys.about), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            FlowRow(Modifier.selectableGroup(), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
                for (vk in keys.vks) {
                    val on = vk == chosen
                    Box(
                        Modifier.clip(MaterialTheme.shapes.small).background(if (on) roles.primary else roles.surfaceContainerHighest)
                            .selectable(on, role = Role.RadioButton) { buzz(Buzz.Tap); choose(vk) }.defaultMinSize(48.dp, 48.dp).padding(12.dp, 8.dp),
                        Alignment.Center,
                    ) { Text(text.key(vk), color = if (on) roles.onPrimary else roles.onSurface, style = MaterialTheme.typography.labelLarge) }
                }
            }
        }
    }
}
