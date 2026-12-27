package dev.nodedesk.app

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
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

@Composable
fun Pages(model: Model?, choose: () -> Unit, listen: () -> Unit, speak: () -> Unit) = Box(Modifier.fillMaxSize().background(Background)) {
    if (model == null) {
        return@Box Text(
            stringResource(R.string.incomplete),
            Modifier.align(Alignment.Center).windowInsetsPadding(WindowInsets.safeDrawing).padding(32.dp),
            Ink, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge,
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
            Page.Home -> if (account.state == AccountState.In) DevicesPage(model, account) else SignInPage(model, account)
            Page.About -> AboutPage(model, account)
            Page.Remote -> model.remote?.let { key(it) { RemotePage(model, it, choose, listen, speak) } }
        }
    }
    val remote = model.remote
    DoubleTaps(listOf(model.page, model.account.state == AccountState.In, remote, remote?.why, remote?.usable, remote?.helperOpen, remote?.asked))
}

/** On a PC people click twice. The second tap must not hit what the first one has just put there. */
@Composable
private fun DoubleTaps(shown: Any) {
    var new by remember(shown) { mutableStateOf(true) }
    LaunchedEffect(shown) {
        delay(400)
        new = false
    }
    if (new) Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures {} })
}

@Composable
fun AboutButton(model: Model) = SymbolButton(R.drawable.ic_about, stringResource(R.string.about)) { model.open(Page.About) }
