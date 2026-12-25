package dev.nodedesk.app

import android.accounts.Account
import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities.NET_CAPABILITY_VALIDATED
import android.os.SystemClock
import android.util.Log
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.ClearTokenRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Scope
import com.google.android.gms.common.api.UnsupportedApiCallException
import com.google.android.gms.tasks.Task
import com.google.android.gms.tasks.Tasks
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit

/** The only thing NodeDesk asks for: a folder of its own that nobody else sees. */
private const val PERMISSION = "https://www.googleapis.com/auth/drive.appdata"

/** The engine never waits longer for a token, in milliseconds. */
private const val PATIENCE = 20_000L

private val ONLY_THE_PERSON_CAN_HELP =
    setOf(CommonStatusCodes.SIGN_IN_REQUIRED, CommonStatusCodes.INVALID_ACCOUNT, CommonStatusCodes.RESOLUTION_REQUIRED)

/** The services of Google on this phone. They ask the person once and give out tokens from then on. */
class Google(context: Context) : SignIn {
    private val services = Identity.getAuthorizationClient(context)
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)

    /** The token that came with the permission. Nobody knows yet whose it is. */
    @Volatile
    private var first: String? = null

    override fun ask(answer: (Answer) -> Unit) {
        // Whoever signs in again may want another account.
        services.authorize(request().setPrompt(AuthorizationRequest.Prompt.SELECT_ACCOUNT).build())
            .addOnCompleteListener { answer(if (it.isSuccessful) read(it.result) else refused(it.exception)) }
    }

    override fun read(result: ActivityResult): Answer {
        val data = result.data ?: return Answer.Refused(Problem.Cancelled)
        return try {
            read(services.getAuthorizationResultFromIntent(data))
        } catch (error: ApiException) {
            refused(error)
        }
    }

    private fun read(result: AuthorizationResult): Answer {
        val sheet = result.pendingIntent
        if (sheet != null) return Answer.Ask(IntentSenderRequest.Builder(sheet).build())
        // The person can also go on without allowing it.
        if (PERMISSION !in result.grantedScopes) return Answer.Refused(Problem.Cancelled)
        first = result.accessToken
        return Answer.Allowed
    }

    private fun refused(error: Exception?): Answer {
        // Nothing in it is private, and the sentence for the person does not say everything.
        Log.w("NodeDesk", "Google did not sign in: $error")
        return when (error) {
            is ApiException -> refused(error.statusCode)
            is UnsupportedApiCallException -> Answer.Refused(Problem.NoServices) // They are too old.
            else -> Answer.Refused(Problem.Failed)
        }
    }

    override fun token(email: String?, refused: String?): String? {
        if (refused == first) first = null
        if (email == null) first?.let { return it }
        val end = SystemClock.elapsedRealtime() + PATIENCE
        return try {
            if (refused != null) wait(services.clearToken(ClearTokenRequest.builder().setToken(refused).build()), end)
            // The phone may write the address in another way, for example with capital letters.
            quietly(email, end) ?: email?.let { quietly(null, end) } ?: ""
        } catch (error: Exception) {
            noToken((error.cause as? ApiException)?.statusCode, internet())
        }
    }

    /** False also on a Wi-Fi that leads nowhere or wants a login first. */
    private fun internet() =
        connectivity.getNetworkCapabilities(connectivity.activeNetwork)?.hasCapability(NET_CAPABILITY_VALIDATED) == true

    /** Without an address it is about the account that was chosen last. Returns `null` if only the person can help. */
    private fun quietly(email: String?, end: Long): String? {
        val request = request()
        if (email != null) request.setAccount(Account(email, "com.google"))
        return try {
            wait(services.authorize(request.build()), end).accessToken
        } catch (error: ExecutionException) {
            val number = (error.cause as? ApiException)?.statusCode
            // Nobody can cancel this. It is what Google says about an address that is not on this phone.
            if (number in ONLY_THE_PERSON_CAN_HELP || (email != null && number == CommonStatusCodes.CANCELED)) null else throw error
        }
    }

    private fun request() = AuthorizationRequest.builder().setRequestedScopes(listOf(Scope(PERMISSION)))

    private fun <T> wait(task: Task<T>, end: Long) = Tasks.await(task, end - SystemClock.elapsedRealtime(), TimeUnit.MILLISECONDS)
}
