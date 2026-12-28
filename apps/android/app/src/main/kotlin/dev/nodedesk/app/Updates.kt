package dev.nodedesk.app

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** This copy of NodeDesk, as far as it matters for a newer one. [address] and [key] are `null` in every published copy. */
class Copy(val version: String, val sdk: Int, val folder: String, val address: String? = null, val key: String? = null)

/** A version that is newer than this one. [size] is in bytes. */
data class Newer(val version: String, val size: Long)

/** The list says nearly always how large the file is. */
private fun newer(event: Event.News) = Newer(event.version, if (event.size > 0) event.size else USUAL)

/** Why there is no newer version yet. */
enum class Fault {
    NoInternet, NoRoom,

    /** It was taken back. */
    Gone,

    /** The file is not the one that this project has signed. */
    Wrong,

    /** Android could not do it, or never answered. */
    Android,

    /** The phone does not allow it. */
    Blocked,

    /** This copy was signed by somebody else. */
    OtherCopy,
    Unfit, Failed,
}

/** What a loading waits for: that the person leaves the PC, the internet, or that the person comes back. */
enum class Until { Pc, Net, Back }

sealed interface Update {
    /** Nobody has looked yet, or it did not work. */
    data object Unknown : Update
    data object Newest : Update

    /** There is a newer one, but not for this Android. */
    data class TooNew(val version: String) : Update

    /** [refused]: Android does not let NodeDesk install anything yet. */
    data class There(val refused: Boolean = false) : Update

    /** The sentence that comes before Android's page is open. */
    data object Asks : Update
    data class Loading(val bytes: Long = 0, val checking: Boolean = false) : Update

    /** It goes on by itself. What was loaded stays. */
    data class Waits(val until: Until) : Update

    /** The file is complete and right. */
    data object Ready : Update

    /** Android has it. [again]: it has asked something and got no answer, so the person can open that page once more. */
    data class Installing(val again: Boolean = false) : Update

    /** [last]: it has failed too often, so only the website is left. */
    data class Failed(val fault: Fault, val last: Boolean = false) : Update
}

/** A page of Android that has to be opened: the one for the permission, or its question about the new version. */
enum class AndroidPage { Permission, Question }

/** What Android says about a new version that it has got. If it takes it, it ends this app and says nothing. */
sealed interface Reply {
    /** It wants to ask the person first. */
    data object Asks : Reply

    /** The person did not want to. */
    data object No : Reply
    data class Failed(val fault: Fault) : Reply
}

/** The half of the updates that needs Android. The class [Installer] does it. */
interface Installs {
    /** `null` if this copy was not made by this project. Android would refuse the published one over it. */
    val copy: Copy?

    /** The person has let NodeDesk install its new versions. */
    fun allowed(): Boolean

    /** Finds out whether there is so much space. Answers later, on the main thread. */
    fun room(bytes: Long, answer: (Boolean) -> Unit)

    /** Gives the file to Android, which answers with [Updates.reply]. Whatever it had before ends. */
    fun begin(file: String, version: String)

    /** Deletes what is left of earlier versions. */
    fun clean()
}

/** For copies that have no updates. */
object NoInstalls : Installs {
    override val copy: Copy? = null
    override fun allowed() = false
    override fun room(bytes: Long, answer: (Boolean) -> Unit) = answer(false)
    override fun begin(file: String, version: String) {}
    override fun clean() {}
}

/** In milliseconds. */
interface Clock {
    /** Never goes back, whatever somebody does to the phone's clock. */
    val now: Long

    /** Since 1970. */
    val today: Long

    /** Does something later, on the main thread. The answer takes it back. */
    fun later(time: Long, what: () -> Unit): () -> Unit
}

/** For tests in which nothing happens later. */
object NoClock : Clock {
    override val now = 0L
    override val today = 0L
    override fun later(time: Long, what: () -> Unit) = {}
}

private const val SECOND = 1000L
private const val MINUTE = 60 * SECOND

/** The list of the PCs comes first. */
private const val MOMENT = SECOND

/** So long nobody looks again by themselves, after it worked and after it did not. */
private const val WELL = 60 * MINUTE
private const val BADLY = 15 * MINUTE

/** Between two tries without internet. The last one stays. */
private val PAUSES = longArrayOf(2 * SECOND, 5 * SECOND, 15 * SECOND, 30 * SECOND)

/** Whoever was away for longer does something else now, so NodeDesk must not close by itself. */
private const val AWAY = MINUTE

/** Android can need a moment between its question and its answer. The phone may look through the file. */
private const val ANSWER = 10 * SECOND
private const val SILENCE = 3 * MINUTE

private const val QUIET = 3 * 24 * 60 * MINUTE
private const val MOST_MISSES = 3

/** The file, Android's copy of it, what Android makes of it, and a little for everybody else. */
private const val TIMES = 3
private const val SPARE = 50L shl 20

/** For a file whose size nobody has said. */
private const val USUAL = 30L shl 20

/** So much space the phone needs for a moment. */
fun needs(offer: Newer) = offer.size * TIMES + SPARE

/**
 * Newer versions of this app: when it looks, loads and installs. Nothing is loaded before the person has touched
 * something for it, and nothing happens while a PC is on the screen. Everything happens on the main thread.
 */
class Updates(
    private val engine: Engine, private val choices: Choices, private val installs: Installs = NoInstalls,
    private val clock: Clock = NoClock,
) {
    /** `null` if this copy has no updates. */
    val copy = installs.copy

    var state by mutableStateOf<Update>(Update.Unknown)
        private set
    var offer by mutableStateOf<Newer?>(null)
        private set
    var looking by mutableStateOf(false)
        private set

    /** Why the last look did not work. */
    var fault by mutableStateOf<Fault?>(null)
        private set

    /** Android's page that has to be opened now. */
    var page by mutableStateOf<AndroidPage?>(null)
        private set

    /** This is the first start of a new version. */
    var fresh by mutableStateOf(false)
        private set

    /** A PC is on the screen. */
    var busy by mutableStateOf(false)
        private set

    /** The network costs by the amount. */
    var costs by mutableStateOf(false)
        private set
    private var online = true

    /** Somebody sees the app, and nothing of Android lies over it. */
    private var seen = false
    private var front = false
    private var awaySince: Long? = null

    /** The last look that worked, and the last one that did not. */
    private var well: Long? = null
    private var badly: Long? = null

    /** The person has stayed in the app since the touch. */
    private var stayed = false

    /** The person has touched it although the network costs. */
    private var paid = false

    /** The person has touched it, and it only stopped because the network began to cost. */
    private var saves = false

    /** So many bytes of the newer version are on this phone. */
    var loaded by mutableLongStateOf(0)
        private set

    /** The person has read why Android's page opens. */
    private var told by mutableStateOf(false)

    /** The engine loads, or tries to. */
    private var loading = false
    private var tries = 0

    /** Counts what was begun, so that an answer to something older does no harm. */
    private var turn = 0

    /** Android has asked something for this installation, and whether the person has seen it. */
    private var asked = false
    private var shown = false

    /** How often this version did not work. */
    private var misses = 0
    private var missed = ""

    private var soon = {}
    private var again = {}
    private var patience = {}

    init {
        if (copy != null && choices.newsWas != copy.version) {
            fresh = choices.newsWas != null
            choices.newsWas = copy.version
            choices.newsQuiet = null
            installs.clean()
        }
    }

    /** The person has begun something with it that is not over. */
    private val begun get() = when (state) {
        Update.Unknown, Update.Newest, is Update.TooNew, is Update.There -> false
        else -> true
    }

    /** There is something new, so the settings have a dot. */
    val dot get() = offer != null && (choices.news || begun)

    /** The sentence that comes before Android's page has to be read now. */
    val explains get() = state == Update.Asks && !told

    /** The list of the PCs has a card about it. */
    val card get() = fresh || state is Update.Failed || offer != null && when {
        state == Update.Ready -> !quiet()
        begun -> true
        else -> choices.news && !quiet()
    }

    private fun quiet(): Boolean {
        val (version, until) = choices.newsQuiet?.split(' ')?.takeIf { it.size == 2 } ?: return false
        val end = until.toLongOrNull() ?: return false
        // Whoever turns the clock back must not wait for years.
        return version == offer?.version && clock.today in end - QUIET..<end
    }

    /** The card goes for some days. In the settings everything stays. */
    fun later() {
        if (fresh) {
            fresh = false
            return
        }
        offer?.let { choices.newsQuiet = "${it.version} ${clock.today + QUIET}" }
        saves = false
        if (state is Update.Failed) state = if (offer == null) Update.Unknown else Update.There()
    }

    // Looking

    private fun due(): Boolean {
        if (copy == null || !choices.news || !seen || busy || !online || looking || begun && state != Update.Failed(Fault.Gone)) return false
        val now = clock.now
        return well.let { it == null || now - it >= WELL } && badly.let { it == null || now - it >= BADLY }
    }

    private fun plan() {
        soon()
        soon = if (due()) clock.later(MOMENT) { if (due()) look() } else ({})
    }

    /** The person wants to know it now, or NodeDesk itself. */
    fun look() {
        if (copy == null || busy || looking || state is Update.Loading || state is Update.Waits || state is Update.Installing || state is Update.Asks) return
        soon()
        looking = true
        engine.news(copy.version, copy.sdk, copy.address, copy.key)
    }

    /** There is a reason to look before it is time: an old version has ended a connection, or somebody pulls the list down. */
    fun sooner() {
        if (choices.news) look()
    }

    /** The person has changed the switch for looking. */
    fun looks(on: Boolean) {
        choices.news = on
        plan()
    }

    private fun looked(worked: Boolean) {
        looking = false
        if (worked) well = clock.now else badly = clock.now
        if (worked) fault = null
    }

    fun on(event: Event.News) {
        if (loading) loads(event) else if (looking) looks(event)
    }

    private fun looks(event: Event.News) {
        when (event.state) {
            Tidings.None -> {
                looked(true)
                offer = null
                saves = false
                state = Update.Newest
            }
            Tidings.TooNew -> {
                looked(true)
                offer = null
                saves = false
                state = Update.TooNew(event.version)
            }
            Tidings.There -> {
                looked(true)
                val same = event.version == offer?.version
                if (!same) loaded = 0
                offer = newer(event)
                // What the person has already done counts. A loading finds an even newer version by itself.
                val keep = when (val state = state) {
                    Update.Asks, is Update.Waits -> true
                    Update.Ready -> same
                    is Update.Failed -> same && state.last
                    else -> false
                }
                if (!keep) state = Update.There()
            }
            Tidings.Failed -> {
                looked(false)
                fault = event.fault
            }
            // That was a loading that nobody wants any more.
            Tidings.Moving, Tidings.Checking, Tidings.Ready -> {}
        }
    }

    // Loading

    /** The person has touched Update, Try again or Install. */
    fun update() {
        if (copy == null || offer == null || busy) return
        when (val state = state) {
            is Update.Loading, is Update.Waits -> return
            Update.Asks -> {
                // Nobody came back from Android's page.
                told = false
                return
            }
            is Update.Installing -> {
                // Never a second one: the phone may be busy with it, and that would end it.
                if (state.again) {
                    this.state = Update.Installing()
                    question()
                }
                return
            }
            is Update.Failed -> if (state.last) return
            else -> {}
        }
        stayed = true
        paid = costs
        saves = false
        tries = 0
        told = false
        choices.newsQuiet = null
        if (installs.allowed()) load() else state = Update.Asks
    }

    /** The person has read the sentence before Android's page. */
    fun toldWhy(yes: Boolean) {
        if (state != Update.Asks) return
        told = yes
        if (yes) page = AndroidPage.Permission else state = Update.There()
    }

    /** NodeDesk has opened the page of Android, or could not. */
    fun opened(it: AndroidPage, worked: Boolean) {
        page = null
        if (it == AndroidPage.Question) shown = true
        if (!worked && it == AndroidPage.Permission) state = Update.There(refused = true)
        if (!worked && it == AndroidPage.Question) fails(Fault.Android)
    }

    /** The person is back from Android's page for the permission. */
    fun permitted() {
        if (state != Update.Asks) return
        // However long that took, it was for this.
        stayed = true
        if (installs.allowed()) load() else state = Update.There(refused = true)
    }

    private fun load() {
        // It may have become impossible while the person was on another page.
        if (wait()) return
        val offer = offer ?: return
        // As long as nothing comes, the sentence about the internet stays.
        if (state != Update.Waits(Until.Net)) state = Update.Loading(loaded)
        val mine = ++turn
        installs.room((needs(offer) - loaded).coerceAtLeast(0)) { enough ->
            if (mine != turn) return@room
            if (!enough) return@room fails(Fault.NoRoom)
            // The answer to a look that was on its way never comes after this.
            looking = false
            loading = true
            copy?.let { engine.fetchNews(it.folder) }
        }
    }

    /** Holds the loading if it has to wait for something. */
    private fun wait(): Boolean {
        val until = if (busy) Until.Pc else if (!seen) Until.Back else return false
        end(false)
        state = Update.Waits(until)
        return true
    }

    private fun end(forget: Boolean) {
        turn++
        loading = false
        again()
        engine.stopNews(forget)
        if (forget) loaded = 0
    }

    /** What waited can go on, unless it has to wait for something else now. */
    private fun goOn() {
        if (state !is Update.Waits) return
        // It was no question of money when the person touched it. Now it is.
        saves = costs && !paid
        state = if (saves) Update.There() else if (!installs.allowed()) Update.There(refused = true) else return load()
    }

    /** The person does not want to load it after all. */
    fun cancel() {
        if (state !is Update.Loading && state !is Update.Waits) return
        end(true)
        state = Update.There()
    }

    private fun loads(event: Event.News) {
        when (event.state) {
            // Meanwhile there is an even newer one.
            Tidings.There -> {
                if (event.version != offer?.version) loaded = 0
                offer = newer(event)
            }
            Tidings.TooNew -> {
                loading = false
                offer = null
                state = Update.TooNew(event.version)
            }
            Tidings.Moving -> {
                if (event.bytes > loaded) tries = 0
                loaded = event.bytes
                state = Update.Loading(loaded)
            }
            Tidings.Checking -> state = Update.Loading(loaded, checking = true)
            Tidings.Ready -> {
                loading = false
                looked(true)
                loaded = event.size
                if (stayed && seen && !busy) install(event.file, event.version) else state = Update.Ready
            }
            Tidings.Failed -> if (event.loading) stops(event.fault)
            // The answer to a look that was on its way when the person touched it.
            Tidings.None -> {}
        }
    }

    private fun stops(fault: Fault) {
        loading = false
        when (fault) {
            Fault.NoInternet -> {
                state = Update.Waits(Until.Net)
                again()
                again = clock.later(PAUSES[tries.coerceAtMost(PAUSES.size - 1)]) { goOn() }
                tries++
            }
            Fault.Gone -> {
                offer = null
                loaded = 0
                state = Update.Failed(Fault.Gone)
            }
            else -> fails(fault)
        }
    }

    private fun fails(fault: Fault) {
        patience()
        page = null
        if (fault == Fault.Wrong) loaded = 0
        // These are no accidents of the moment.
        if (fault == Fault.Wrong || fault == Fault.Android) {
            val version = offer?.version.orEmpty()
            misses = if (missed == version) misses + 1 else 1
            missed = version
        }
        state = Update.Failed(fault, last = missed == offer?.version && misses >= MOST_MISSES)
    }

    // Installing

    private fun install(file: String, version: String) {
        state = Update.Installing()
        asked = false
        shown = false
        silence()
        installs.begin(file, version)
    }

    /** If Android says nothing at all for so long, it will not say anything any more. */
    private fun silence() {
        patience()
        patience = clock.later(SILENCE) { if (state is Update.Installing && front) fails(Fault.Android) }
    }

    fun reply(reply: Reply) {
        // An answer may still come when nobody waited for it any more.
        if (state !is Update.Installing && state != Update.Failed(Fault.Android)) return
        when (reply) {
            Reply.Asks -> {
                state = Update.Installing()
                asked = true
                question()
            }
            Reply.No -> {
                patience()
                page = null
                state = Update.Ready
            }
            is Reply.Failed -> if (state is Update.Installing) fails(reply.fault)
        }
    }

    /** Not over the picture of a PC. */
    private fun question() {
        silence()
        if (front && !busy) page = AndroidPage.Question
    }

    /** What Android wanted to ask while nobody could see it. */
    private fun questionNow() {
        if (state is Update.Installing && asked && !shown) question()
    }

    // What happens around it

    /** A PC is on the screen, or not any more. */
    fun busy(on: Boolean) {
        if (on == busy) return
        busy = on
        if (on) {
            soon()
            stayed = false
            if (state is Update.Loading || state is Update.Waits) wait()
        } else {
            questionNow()
            goOn()
            plan()
        }
    }

    /** Somebody sees the app, or nobody any more. */
    fun seen(on: Boolean) {
        if (on == seen) return
        seen = on
        if (on) {
            if (awaySince?.let { clock.now - it >= AWAY } == true) stayed = false
            goOn()
            plan()
        } else {
            awaySince = clock.now
            soon()
            if (state is Update.Loading || state is Update.Waits) wait()
        }
    }

    /** Nothing of Android lies over the app, or something does. */
    fun front(on: Boolean) {
        if (on == front) return
        front = on
        if (!on || state !is Update.Installing) return
        if (asked && !shown) questionNow()
        else {
            silence()
            if (!asked) return
            val last = patience
            val soon = clock.later(ANSWER) { if (state is Update.Installing && front) state = Update.Installing(again = true) }
            patience = {
                last()
                soon()
            }
        }
    }

    fun costs(on: Boolean) {
        costs = on
        if (paid) return
        if (!on) {
            if (saves && state is Update.There && installs.allowed()) load()
            saves = false
        } else if (state is Update.Loading || state == Update.Waits(Until.Net)) {
            end(false)
            saves = true
            state = Update.There()
        }
    }

    fun network(there: Boolean) {
        online = there
        if (!there) return
        if (state == Update.Waits(Until.Net)) {
            again()
            goOn()
        }
        plan()
    }
}
