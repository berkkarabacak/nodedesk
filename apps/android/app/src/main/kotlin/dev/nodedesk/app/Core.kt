package dev.nodedesk.app

import android.content.Context
import android.view.Surface

/** The other half of the app, see "Contract: phone app" in docs/one-app.md. */
interface Engine {
    fun start(context: Context, folder: String, deviceName: String, machine: String, tokens: Tokens, google: String?)
    fun listen(listener: Listener?)
    fun account(): String
    fun signIn()
    fun signOut()
    fun look(yes: Boolean)
    fun rename(id: String, name: String)
    fun remove(id: String)
    fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean)
    fun surface(surface: Surface?)
    fun send(message: String)
    fun disconnect()
    /** The phone is on another network or has one again. If `other` is false, something about the one it had is different. */
    fun networkChanged(other: Boolean)
}

/** Called on other threads. */
fun interface Listener {
    fun onEvent(json: String)
}

/** Lets the engine into the Google account of the person. Called on a thread that may wait. */
fun interface Tokens {
    /**
     * A token for the account with this address, or for the one that was chosen last while the address is not known.
     * `refused` is one that Google does not accept any more. Returns "" if only the person can help, by signing in
     * again, and `null` if there is none at the moment.
     */
    fun token(email: String?, refused: String?): String?
}

/** apps/android/core, the library nodedesk. */
object Core : Engine {
    /** False if the library is not there or not for this kind of phone. */
    val ready = runCatching { System.loadLibrary("nodedesk") }.isSuccess

    external override fun start(
        context: Context, folder: String, deviceName: String, machine: String, tokens: Tokens, google: String?,
    )
    external override fun listen(listener: Listener?)
    external override fun account(): String
    external override fun signIn()
    external override fun signOut()
    external override fun look(yes: Boolean)
    external override fun rename(id: String, name: String)
    external override fun remove(id: String)
    external override fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean)
    external override fun surface(surface: Surface?)
    external override fun send(message: String)
    external override fun disconnect()
    external override fun networkChanged(other: Boolean)
}
