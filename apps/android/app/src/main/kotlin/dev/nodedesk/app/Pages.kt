package dev.nodedesk.app

import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import kotlinx.coroutines.delay

@Composable
fun Pages(model: Model?, choose: (String?) -> Unit, listen: () -> Unit, speak: () -> Unit) =
    CompositionLocalProvider(LocalRoom provides currentRoom()) { Page(model, choose, listen, speak) }

@Composable
private fun Page(model: Model?, choose: (String?) -> Unit, listen: () -> Unit, speak: () -> Unit) = Box(Modifier.fillMaxSize().background(roles.background)) {
    if (model == null) {
        return@Box Text(
            stringResource(R.string.incomplete),
            Modifier.align(Alignment.Center).windowInsetsPadding(WindowInsets.safeDrawing).padding(32.dp),
            roles.onSurface, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge,
        )
    }
    AnimatedContent(
        // A page that disappears still shows the account that it was for.
        model.page to model.account,
        transitionSpec = {
            // The picture of the PC cannot fade.
            if (Page.Remote in setOf(initialState.first, targetState.first)) EnterTransition.None togetherWith ExitTransition.None
            else fadeIn(tween(200, 60)) togetherWith fadeOut(tween(90))
        },
        label = "page",
        contentKey = { (page, account) -> page to (account.state == AccountState.In) },
    ) { (page, account) ->
        when (page) {
            Page.Home -> if (account.state == AccountState.In) DevicesPage(model, account, choose) else SignInPage(model, account)
            Page.Settings -> SettingsPage(model, account, speak, close = { model.open(Page.Home) })
            // Around the picture of the PC the colours are always the same.
            Page.Remote -> model.remote?.let {
                key(it) {
                    Look(vibration = model.choices.vibration) {
                        Box(Modifier.fillMaxSize().background(roles.background)) {
                            CompositionLocalProvider(LocalLap provides currentLap()) { RemotePage(model, it, { choose(it.id.takeIf { _ -> it.door }) }, listen, speak) }
                        }
                    }
                }
            }
        }
    }
    NewsQuestion(model.updates)
    // If Android does not let files go on alone, the person is asked to keep NodeDesk open, and the phone must not close it by going to sleep.
    val view = LocalView.current
    val gives = !model.carrying.on && model.post.jobs.any { it.step != Phase.Waiting }
    DisposableEffect(gives) {
        view.keepScreenOn = gives
        onDispose { view.keepScreenOn = false }
    }
    val remote = model.remote
    DoubleTaps(listOf(model.page, model.account.state == AccountState.In, remote, remote?.why, remote?.usable, remote?.helperOpen, remote?.asked), opening = true)
}

/**
 * On a PC people click twice. The second tap must not hit what the first one has just put there. `opening`: at first the
 * app itself has just opened, no tap in it came before, and whoever knows where the button is should not have to wait.
 */
@Composable
fun DoubleTaps(shown: Any?, opening: Boolean = false) {
    var first by remember { mutableStateOf(opening) }
    var new by remember(shown) { mutableStateOf(!first) }
    LaunchedEffect(shown) {
        first = false
        delay(400)
        new = false
    }
    if (new) Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures {} })
}

/** A dot says that there is something new in the settings. */
@Composable
fun SettingsButton(model: Model) = Box {
    val new = model.updates.dot
    SymbolButton(R.drawable.ic_settings, stringResource(if (new) R.string.news_dot else R.string.settings)) { model.open(Page.Settings) }
    if (new) Box(Modifier.align(Alignment.TopEnd).padding(10.dp).size(8.dp).background(roles.primary, CircleShape))
}

/** Opens a page of the website. A phone without a browser cannot do that, so it gets the address. */
fun visit(context: Context, page: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, page.toUri())) }
        .onFailure { Toast.makeText(context, context.getString(R.string.about_no_browser, page), Toast.LENGTH_LONG).show() }
}

/** Opens the page of Android for sending something, so that the address gets to the PC somehow. */
fun sendLink(context: Context) {
    val link = context.getString(R.string.link_text, context.getString(R.string.website))
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link)
    runCatching { context.startActivity(Intent.createChooser(send, null)) }
}
