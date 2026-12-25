package dev.nodedesk.app

import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import com.google.android.gms.common.api.CommonStatusCodes

/** Gets the permission of the person to use their Google account. The class `Google` does it. */
interface SignIn : Tokens {
    /** The answer comes on the main thread. */
    fun ask(answer: (Answer) -> Unit)

    /** What the person did on the sheet of [Answer.Ask]. */
    fun read(result: ActivityResult): Answer
}

sealed interface Answer {
    data object Allowed : Answer

    /** Google wants to ask the person on this sheet. */
    class Ask(val sheet: IntentSenderRequest) : Answer

    data class Refused(val problem: Problem) : Answer
}

/**
 * What the engine hears if there is no token and the person cannot help. `number` is the error of Google's services if
 * they said one, `internet` whether Android has found the internet behind the phone's network.
 */
fun noToken(number: Int?, internet: Boolean) =
    if (!internet || number == CommonStatusCodes.NETWORK_ERROR || number == CommonStatusCodes.TIMEOUT) NO_INTERNET else null

/** What an error number of Google's services means for the person. */
fun refused(number: Int) = Answer.Refused(when (number) {
    CommonStatusCodes.CANCELED -> Problem.Cancelled
    CommonStatusCodes.NETWORK_ERROR -> Problem.NoInternet
    // They are missing, too old or turned off.
    CommonStatusCodes.API_NOT_CONNECTED -> Problem.NoServices
    // Google does not know an app with this name and this key.
    CommonStatusCodes.DEVELOPER_ERROR -> Problem.Unavailable
    else -> Problem.Failed
})
