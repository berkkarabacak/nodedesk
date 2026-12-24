package dev.nodedesk.app

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/** The first page of a phone that is not signed in. */
@Composable
fun SignInPage(model: Model, account: Event.Account) = Sheet("", corner = { AboutButton(model) }, width = 760.dp) { bottom ->
    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
        val whole = Modifier.verticalScroll(rememberScrollState()).heightIn(min = maxHeight).padding(24.dp, 0.dp, 24.dp, 16.dp + bottom)
        if (maxWidth > maxHeight) Row(whole, Arrangement.spacedBy(40.dp), Alignment.CenterVertically) {
            Greeting(Modifier.weight(1f))
            Entrance(model, account, Modifier.weight(1f))
        } else Column(whole.fillMaxWidth(), Arrangement.SpaceBetween) {
            // With nothing at the top the greeting is in the middle of what the button leaves.
            Spacer(Modifier)
            Greeting(Modifier.fillMaxWidth())
            Entrance(model, account, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun Greeting(modifier: Modifier) = Column(modifier.padding(vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
    Image(painterResource(R.drawable.mark), null, Modifier.size(80.dp))
    Text(
        stringResource(R.string.welcome),
        Modifier.padding(top = 28.dp, bottom = 12.dp).semantics { heading() },
        Ink, textAlign = TextAlign.Center, style = MaterialTheme.typography.headlineMedium,
    )
    Text(stringResource(R.string.sign_in_text), color = Quiet, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
}

/** The button, or what happens after it. */
@Composable
private fun Entrance(model: Model, account: Event.Account, modifier: Modifier) = Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
    val opening = account.state == AccountState.Opening
    account.problem?.let {
        Text(
            stringResource(words(it)),
            Modifier.padding(bottom = 20.dp).semantics { liveRegion = LiveRegionMode.Polite },
            when (it) {
                Problem.Cancelled -> Quiet
                Problem.Ended, Problem.Removed, Problem.Full -> Warning
                else -> Bad
            },
            textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge,
        )
    }
    if (opening) Row(Modifier.heightIn(min = 56.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.5.dp)
        Text(
            stringResource(R.string.signing_in), Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            Ink, style = MaterialTheme.typography.bodyLarge,
        )
    } else GoogleButton(model::signIn)
    Box(Modifier.heightIn(min = 64.dp), Alignment.Center) {
        if (opening) TextButton(model::stopSigningIn, Modifier.heightIn(min = 48.dp)) { Text(stringResource(R.string.cancel)) }
        else Text(
            stringResource(R.string.sign_in_sees), Modifier.padding(top = 12.dp),
            Quiet, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyMedium,
        )
    }
}

/** Its look is a rule of Google: these colours and the coloured letter in front of the text. */
@Composable
private fun GoogleButton(onClick: () -> Unit) = Surface(
    onClick, Modifier.fillMaxWidth().semantics { role = Role.Button },
    shape = Corners, color = Color.White, border = BorderStroke(1.dp, Color(0xFF747775)),
) {
    Row(Modifier.heightIn(min = 56.dp).padding(16.dp, 8.dp), Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Image(painterResource(R.drawable.google), null, Modifier.size(22.dp))
        Text(stringResource(R.string.sign_in), color = Color(0xFF1F1F1F), style = MaterialTheme.typography.labelLarge)
    }
}
