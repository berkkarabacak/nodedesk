package dev.nodedesk.app

import android.content.Context
import android.view.Surface

/** The other half of the app, see "Contract: phone app" in docs/one-app.md. */
interface Engine {
    /** `downloads`: the folder for files from other devices. `null` if this Android does not let NodeDesk write there. */
    fun start(
        context: Context, folder: String, deviceName: String, machine: String, downloads: String?, tokens: Tokens, shelf: Shelf, board: Board,
        google: String?,
    )
    fun listen(listener: Listener?)
    fun account(): String

    /**
     * The settings that are the same on all devices of the person, at this very moment: `on` says whether this phone takes
     * part, and `all` is `null` until those of the account are known. An event settings says that they are different.
     */
    fun settings(): String = "{}"

    /** The person has changed these, as a JSON object. `null` in it is one that was put back. Takes a few milliseconds. */
    fun keepSettings(changes: String) {}
    fun shareSettings(on: Boolean) {}
    fun signIn()
    fun signOut()
    fun look(yes: Boolean)

    /** Reads the list at once and asks every PC again. `asking` in the event account says how long that takes. */
    fun refresh()
    fun rename(id: String, name: String)
    fun remove(id: String)

    /** Ends a `rename` or `remove` that has no answer yet. */
    fun cancelChange()

    /** Opens this PC beside those that are open. Every event about one of them says which one it is, in `pc`. */
    fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean)

    /** The person looks at this PC now, or at none. Only this one is heard, hears the phone and has the same clipboard. */
    fun front(pc: String?)

    /** Every PC has a picture of its own. */
    fun surface(pc: String, surface: Surface?)
    fun send(pc: String, message: String)

    /** `files` are open files that nobody here uses any more. The engine closes them. */
    fun sendFiles(pc: String, names: Array<String>, sizes: LongArray, files: IntArray)
    fun saveFiles(pc: String, offer: Int)
    fun cancelFiles(pc: String, job: String)

    /** `files` are open files that nobody here uses any more. The engine closes them. The PC does not have to be shown. */
    fun giveFiles(to: String, names: Array<String>, sizes: LongArray, files: IntArray)
    fun cancelGiving(id: String)
    fun giveAgain(id: String)

    /** It waits until the person wants it to go on. */
    fun pauseGiving(id: String, on: Boolean)

    /** Also without a direct way, however much it is. */
    fun giveAnyway(id: String)

    /** Empties the list of what was sent. */
    fun clearFiles()

    /** The PC hears the microphone of this phone, or not. If that ends for another reason, a message says so. */
    fun microphone(pc: String, on: Boolean)

    /**
     * The PC turns what [say] says from now on into text and answers with [Event.Speech]. [turn]: a new number each time.
     * [language]: with two letters, one of those that the PC knows. The time before ends at once.
     */
    fun dictate(pc: String, turn: Int, language: String) {}

    /** The next samples as in [Tape]. Never waits. `false` if nobody gets them any more. Called on another thread. */
    fun say(turn: Int, piece: ByteArray): Boolean = false

    /** The person has stopped, and the last words may come. */
    fun said(turn: Int) {}

    /** How loud the microphone of this phone was at most since the last time somebody asked, or what it plays: 0 to 100. */
    fun level(microphone: Boolean): Int

    /** The network costs by the amount, so nothing is sent while nobody speaks. It counts until it is said again. */
    fun metered(on: Boolean)

    /** Pictures that are copied on the PC may come to [Board] now, or not. Not at the beginning. It counts until it is said again. */
    fun share(on: Boolean)

    /**
     * The PC gets this picture on its clipboard, as PNG. An event copied says whether that worked. Only the newest one
     * counts: `null` stops one that is still on its way.
     */
    fun copied(pc: String, png: ByteArray?)
    fun disconnect(pc: String)

    /** The phone is on another network or has one again. If `other` is false, something about the one it had is different. */
    fun networkChanged(other: Boolean)

    /**
     * Looks for a newer version than [mine] for a phone with the level [sdk] of Android. An event news always follows.
     * [address] and [key] are `null` in every published copy, and then only the list and the key of this project count.
     */
    fun news(mine: String, sdk: Int, address: String?, key: String?) {}

    /** Reads the list again, loads the newest version into this folder and checks it. Needs a [news] before. */
    fun fetchNews(folder: String) {}

    /** Ends a loading. After this no event of that loading comes any more. [forget] also deletes what is loaded. */
    fun stopNews(forget: Boolean) {}
}

/** Called on other threads. */
fun interface Listener {
    fun onEvent(json: String)
}

/** What [Tokens] says in place of a token if Google cannot be reached. */
const val NO_INTERNET = "-"

/** Lets the engine into the Google account of the person. Called on a thread that may wait. */
fun interface Tokens {
    /**
     * A token for the account with this address, or for the one that was chosen last while the address is not known.
     * `refused` is one that Google does not accept any more. Returns "" if only the person can help, by signing in
     * again, [NO_INTERNET] if Google cannot be reached, and `null` if there is none for another reason.
     */
    fun token(email: String?, refused: String?): String?
}

/** Puts files into Downloads. Called on threads that may wait. */
interface Shelf {
    /** Makes a new file and returns its address, or `null` if that does not work. Nobody else sees the file yet. */
    fun create(name: String, size: Long): String?

    /** An open file to write to that nobody here uses any more, or -1. */
    fun open(address: String): Int

    /** The file is complete and can be seen now. Returns the name that it got, or `null` if that does not work. */
    fun finish(address: String): String?
    fun delete(address: String)
}

/** The clipboard of the phone, for pictures of the PC. Called on a thread that may wait. */
fun interface Board {
    /** Somebody has copied this picture on the PC, as PNG. Returns whether it can be pasted here now. */
    fun put(png: ByteArray): Boolean
}

/** apps/android/core, the library nodedesk. */
object Core : Engine {
    /** False if the library is not there or not for this kind of phone. */
    val ready = runCatching { System.loadLibrary("nodedesk") }.isSuccess

    external override fun start(
        context: Context, folder: String, deviceName: String, machine: String, downloads: String?, tokens: Tokens, shelf: Shelf, board: Board,
        google: String?,
    )
    external override fun listen(listener: Listener?)
    external override fun account(): String
    external override fun settings(): String
    external override fun keepSettings(changes: String)
    external override fun shareSettings(on: Boolean)
    external override fun signIn()
    external override fun signOut()
    external override fun look(yes: Boolean)
    external override fun refresh()
    external override fun rename(id: String, name: String)
    external override fun remove(id: String)
    external override fun cancelChange()
    external override fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean)
    external override fun front(pc: String?)
    external override fun surface(pc: String, surface: Surface?)
    external override fun send(pc: String, message: String)
    external override fun sendFiles(pc: String, names: Array<String>, sizes: LongArray, files: IntArray)
    external override fun saveFiles(pc: String, offer: Int)
    external override fun cancelFiles(pc: String, job: String)
    external override fun giveFiles(to: String, names: Array<String>, sizes: LongArray, files: IntArray)
    external override fun cancelGiving(id: String)
    external override fun giveAgain(id: String)
    external override fun pauseGiving(id: String, on: Boolean)
    external override fun giveAnyway(id: String)
    external override fun clearFiles()
    external override fun microphone(pc: String, on: Boolean)
    external override fun dictate(pc: String, turn: Int, language: String)
    external override fun say(turn: Int, piece: ByteArray): Boolean
    external override fun said(turn: Int)
    external override fun level(microphone: Boolean): Int
    external override fun metered(on: Boolean)
    external override fun share(on: Boolean)
    external override fun copied(pc: String, png: ByteArray?)
    external override fun disconnect(pc: String)
    external override fun networkChanged(other: Boolean)
    external override fun news(mine: String, sdk: Int, address: String?, key: String?)
    external override fun fetchNews(folder: String)
    external override fun stopNews(forget: Boolean)
}
