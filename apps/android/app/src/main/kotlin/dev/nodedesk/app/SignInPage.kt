package dev.nodedesk.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The first page of a phone that is not signed in. */
@Composable
fun SignInPage(model: Model, account: Event.Account) {
    val room = LocalRoom.current
    val beside = room.width == Width.Expanded || room.low && room.width != Width.Compact
    Sheet("", corner = { SettingsButton(model) }, width = if (beside) 960.dp else 480.dp, large = false) { bottom ->
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val around = Modifier.fillMaxWidth().padding(24.dp, 0.dp, 24.dp, 16.dp + bottom)
            val whole = Modifier.heightIn(min = maxHeight).then(around)
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (beside) Row(whole, Arrangement.spacedBy(40.dp), Alignment.CenterVertically) {
                    Greeting(Modifier.weight(1f))
                    Column(Modifier.weight(1f), Arrangement.spacedBy(20.dp)) {
                        OnThePc()
                        Entrance(model, account)
                    }
                } else Column(whole, Arrangement.SpaceBetween) {
                    Greeting(Modifier.fillMaxWidth())
                    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(24.dp)) {
                        // With large letters the button must not be somewhere below the page.
                        if (room.large) Entrance(model, account)
                        OnThePc()
                        if (!room.large) Entrance(model, account)
                    }
                }
                // It comes a moment after the page, so it is where it moves nothing. The dot of the settings says it too.
                if (model.updates.card) NewsCard(model.updates, around)
            }
        }
    }
}

@Composable
private fun Greeting(modifier: Modifier) = Column(modifier.padding(4.dp, 8.dp, 4.dp, 32.dp)) {
    if (!LocalRoom.current.huge) Image(painterResource(R.drawable.mark), null, Modifier.padding(bottom = 28.dp).size(72.dp))
    Text(
        stringResource(R.string.welcome), Modifier.padding(bottom = 12.dp).semantics { heading() },
        roles.onSurface, style = MaterialTheme.typography.displaySmall,
    )
    Text(stringResource(R.string.sign_in_text), color = roles.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
}

/** Without it nobody would know that the PC needs NodeDesk too. */
@Composable
private fun OnThePc() {
    val context = LocalContext.current
    val title = stringResource(R.string.step_pc)
    val text = stringResource(R.string.step_pc_text)
    val link = stringResource(R.string.link)
    Group {
        said(title, text) { Symbol(R.drawable.ic_pc, roles.primary) }
        link(link, symbol = R.drawable.ic_send) { sendLink(context) }
    }
}

/** The button, or what happens after it. */
@Composable
private fun Entrance(model: Model, account: Event.Account) = Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
    val opening = account.state == AccountState.Opening
    account.problem?.let { Reason(it) }
    if (opening) Row(
        Modifier.widthIn(max = 400.dp).fillMaxWidth().background(roles.surfaceContainer, CircleShape).heightIn(min = 48.dp).padding(16.dp, 8.dp),
        Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        Wheel(20.dp, 2.dp)
        Text(
            stringResource(R.string.signing_in), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            roles.onSurface, style = MaterialTheme.typography.labelLarge,
        )
    } else GoogleButton(model::signIn)
    Box(Modifier.heightIn(min = 72.dp), Alignment.Center) {
        if (opening) TextButton(model::stopSigningIn, Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
        else Text(
            stringResource(R.string.sign_in_sees), Modifier.padding(top = 12.dp),
            roles.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium,
        )
    }
}

/** Why the person is not signed in. */
@Composable
private fun Reason(problem: Problem) {
    val (color, back) = when (problem) {
        Problem.Cancelled -> roles.onSurface to roles.surfaceContainerHigh
        Problem.Ended, Problem.Removed, Problem.Full, Problem.Leaving -> States.warning.run { color to container }
        else -> roles.onErrorContainer to roles.errorContainer
    }
    Text(
        stringResource(words(problem)),
        Modifier.padding(bottom = 16.dp).fillMaxWidth().background(back, MaterialTheme.shapes.medium).padding(16.dp, 12.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        color, style = MaterialTheme.typography.bodyLarge,
    )
}

/**
 * Its look is a rule of Google: these colours, the coloured letter in front of the text, and nothing of the wallpaper.
 * The sizes are those of Google, all of them 1.2 times as large.
 */
@Composable
private fun GoogleButton(onClick: () -> Unit) = Surface(
    onClick, Modifier.widthIn(max = 400.dp).fillMaxWidth().semantics { role = Role.Button },
    shape = CircleShape, color = GOOGLE_BACK, border = BorderStroke(1.dp, Color(0xFF747775)),
) {
    Row(Modifier.heightIn(min = 48.dp).padding(14.4.dp, 8.dp), Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Image(painterResource(R.drawable.google), null, Modifier.size(24.dp))
        Text(stringResource(R.string.sign_in), color = GOOGLE_INK, fontSize = 16.8.sp, lineHeight = 24.sp, fontWeight = FontWeight.Medium)
    }
}

internal val GOOGLE_BACK = Color.White
internal val GOOGLE_INK = Color(0xFF1F1F1F)
