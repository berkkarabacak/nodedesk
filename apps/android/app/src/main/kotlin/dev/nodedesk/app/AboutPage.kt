package dev.nodedesk.app

import android.content.Intent
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.annotation.RawRes
import androidx.annotation.StringRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The long texts. */
private enum class Paper(@param:StringRes val title: Int, @param:RawRes val file: Int) {
    Licence(R.string.about_licence, R.raw.licence),
    Included(R.string.about_included, R.raw.included),
}

@Composable
fun AboutPage(close: () -> Unit) {
    val context = LocalContext.current
    var paper by remember { mutableStateOf<Paper?>(null) }
    val back = { if (paper == null) close() else paper = null }
    BackHandler(onBack = back)
    paper?.let { return PaperPage(it, back) }
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    val source = stringResource(R.string.source)
    val privacy = stringResource(R.string.privacy)
    val resources = LocalResources.current
    // A phone without a browser cannot open it.
    val visit = { page: String ->
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, page.toUri())) }
            .onFailure { Toast.makeText(context, resources.getString(R.string.about_no_browser, page), Toast.LENGTH_LONG).show() }
        Unit
    }
    val edge = LocalRoom.current.edge
    Sheet(stringResource(R.string.about), back) { bottom ->
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(edge, 8.dp, edge, 24.dp + bottom),
            Arrangement.spacedBy(20.dp),
        ) {
            Row(Modifier.padding(horizontal = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Image(painterResource(R.drawable.mark), null, Modifier.size(64.dp))
                Column {
                    Text(stringResource(R.string.app_name), color = roles.onSurface, style = MaterialTheme.typography.headlineSmall)
                    Text(stringResource(R.string.about_version, version), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                }
            }
            Text(stringResource(R.string.about_text), Modifier.padding(horizontal = 4.dp), roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            val licence = stringResource(R.string.about_licence)
            val licenceText = stringResource(R.string.about_licence_text)
            val included = stringResource(R.string.about_included)
            val includedText = stringResource(R.string.about_included_text)
            val secret = stringResource(R.string.about_privacy)
            val code = stringResource(R.string.about_source)
            val outside = stringResource(R.string.about_outside)
            Group {
                link(licence, licenceText) { paper = Paper.Licence }
                link(included, includedText) { paper = Paper.Included }
                link(secret, outside, R.drawable.ic_outside) { visit(privacy) }
                link(code, outside, R.drawable.ic_outside) { visit(source) }
            }
        }
    }
}

@Composable
private fun PaperPage(paper: Paper, back: () -> Unit) {
    val resources = LocalResources.current
    // In one piece the text would take seconds to appear, and reading the longest one takes a moment too.
    val all by produceState<List<String>?>(null, paper) {
        value = withContext(Dispatchers.IO) {
            resources.openRawResource(paper.file).bufferedReader().use { it.readText() }.trim().split(Regex("\n\\s*\n"))
        }
    }
    Sheet(stringResource(paper.title), back, large = false) { bottom ->
        val paragraphs = all
        if (paragraphs == null) Column(Modifier.fillMaxWidth().padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally) { Wheel(32.dp) }
        else SelectionContainer {
            LazyColumn(contentPadding = PaddingValues(20.dp, 8.dp, 20.dp, 24.dp + bottom), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                items(paragraphs) {
                    Text(it.trimIndent(), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium.copy(lineBreak = LineBreak.Simple))
                }
            }
        }
    }
}
