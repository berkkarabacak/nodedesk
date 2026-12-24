package dev.nodedesk.app

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.RawRes
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri

/** The long texts. */
private enum class Paper(@param:StringRes val title: Int, @param:RawRes val file: Int) {
    Licence(R.string.about_licence, R.raw.licence),
    Included(R.string.about_included, R.raw.included),
}

@Composable
fun AboutPage(model: Model, account: Event.Account) {
    val context = LocalContext.current
    var paper by remember { mutableStateOf<Paper?>(null) }
    var leaves by remember { mutableStateOf(false) }
    val back = { if (paper == null) model.open(Page.Home) else paper = null }
    BackHandler(onBack = back)
    paper?.let { return PaperPage(it, back) }
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    val source = stringResource(R.string.source)
    val privacy = stringResource(R.string.privacy)
    // A phone without a browser cannot open it.
    val visit = { page: String -> runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, page.toUri())) } }
    Sheet(stringResource(R.string.about), back) { bottom ->
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp, 8.dp, 16.dp, 24.dp + bottom),
            Arrangement.spacedBy(20.dp),
        ) {
            Row(Modifier.padding(horizontal = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Image(painterResource(R.drawable.mark), null, Modifier.size(64.dp))
                Column {
                    Text(stringResource(R.string.app_name), color = Ink, style = MaterialTheme.typography.headlineSmall)
                    Text(stringResource(R.string.about_version, version), color = Quiet, style = MaterialTheme.typography.bodyMedium)
                }
            }
            Text(stringResource(R.string.about_text), Modifier.padding(horizontal = 4.dp), Quiet, style = MaterialTheme.typography.bodyLarge)
            if (account.state == AccountState.In) Surface(shape = Corners, color = Card, border = Edge) {
                Column {
                    Row(Modifier.heightIn(min = 72.dp).padding(16.dp, 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                        Image(painterResource(R.drawable.google), null, Modifier.size(24.dp))
                        Column {
                            Text(account.email ?: stringResource(R.string.account), style = MaterialTheme.typography.titleMedium)
                            Text(stringResource(R.string.account_name, account.name), color = Quiet, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                    HorizontalDivider(color = Line)
                    AboutRow(R.string.sign_out, R.string.sign_out_text, R.drawable.ic_leave) { leaves = true }
                }
            }
            Surface(shape = Corners, color = Card, border = Edge) {
                Column {
                    AboutRow(R.string.about_licence, R.string.about_licence_text, R.drawable.ic_next) { paper = Paper.Licence }
                    HorizontalDivider(color = Line)
                    AboutRow(R.string.about_included, R.string.about_included_text, R.drawable.ic_next) { paper = Paper.Included }
                    HorizontalDivider(color = Line)
                    AboutRow(R.string.about_privacy, R.string.about_outside, R.drawable.ic_outside) { visit(privacy) }
                    HorizontalDivider(color = Line)
                    AboutRow(R.string.about_source, R.string.about_outside, R.drawable.ic_outside) { visit(source) }
                }
            }
        }
    }
    if (leaves) Question(stringResource(R.string.sign_out_title), R.string.sign_out, { leaves = false }, { leaves = false; model.signOut() }, Bad) {
        Text(stringResource(R.string.sign_out_question), style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun AboutRow(@StringRes title: Int, @StringRes text: Int, @DrawableRes symbol: Int, onClick: () -> Unit) =
    Surface(onClick, color = Card) {
        Row(Modifier.heightIn(min = 72.dp).padding(16.dp, 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(end = 12.dp)) {
                Text(stringResource(title), style = MaterialTheme.typography.titleMedium)
                Text(stringResource(text), color = Quiet, style = MaterialTheme.typography.bodyMedium)
            }
            Symbol(symbol, Quiet, 20.dp)
        }
    }

@Composable
private fun PaperPage(paper: Paper, back: () -> Unit) {
    val resources = LocalResources.current
    // In one piece the text would take seconds to appear.
    val paragraphs = remember(paper) {
        resources.openRawResource(paper.file).bufferedReader().use { it.readText() }.trim().split(Regex("\n\\s*\n"))
    }
    Sheet(stringResource(paper.title), back) { bottom ->
        SelectionContainer {
            LazyColumn(contentPadding = PaddingValues(20.dp, 8.dp, 20.dp, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                items(paragraphs) {
                    Text(it.trimIndent(), color = Quiet, style = MaterialTheme.typography.bodyMedium.copy(lineBreak = LineBreak.Simple))
                }
            }
        }
    }
}
