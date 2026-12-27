package dev.nodedesk.app

import android.view.Surface
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

enum class Page { Home, Remote, About }

/** How long the time to the PC and back may be, in milliseconds. */
enum class Speed(val below: Int) { Good(150), Slow(400), VerySlow(Int.MAX_VALUE) }

/** The largest picture this phone can use, and how many a second. */
class Glass(val edge: Int, val fps: Int)

/** Whether the PC hears the microphone of this phone. */
enum class Mic { Off, Starting, On }

/** So many lines of the conversation with the helper are kept, as on the PC. */
private const val LINES = 300

/** The connection to one PC. */
class Remote(val id: String, val name: String) {
    var link by mutableStateOf(LinkState.Connecting)
    var why by mutableStateOf<Why?>(null)
    var screen by mutableStateOf(ScreenState.Shown)
    var displays by mutableStateOf(emptyList<Display>())
    var display by mutableLongStateOf(0)
    var speed by mutableStateOf(Speed.Good)
    var picture by mutableStateOf<Event.Picture?>(null)

    /** The PC knows what to do with files. */
    var files by mutableStateOf(false)
    var offer by mutableStateOf<Event.Offer?>(null)

    /** Programs on the PC can hear the microphone of this phone. */
    var microphone by mutableStateOf(false)
    var mic by mutableStateOf(Mic.Off)

    /** The files of the offer are on their way, so there is nothing to ask. */
    var taken by mutableStateOf(false)
    var jobs by mutableStateOf(emptyMap<Job, Event.Files>())

    /** One that this phone could not even open. */
    var unread by mutableStateOf<String?>(null)

    /** `null` if the PC has no helper. */
    var helper by mutableStateOf<HelperState?>(null)
    var said by mutableStateOf(emptyList<Event.HelperLine>())

    /** What the person sees of the helper: everything, or only what it does at the moment. */
    var helperOpen by mutableStateOf(false)

    /** What the person has written for it and not sent yet. */
    var draft by mutableStateOf("")

    /** The helper waits for a yes or a no. */
    val asked get() = helper == HelperState.Ready && asks(said)

    /** The person sees the PC and can use it. */
    val usable get() = link == LinkState.Connected && screen == ScreenState.Shown && picture != null

    // These change too often for the pages. The view that shows them asks to be told.
    var cursor = Event.Cursor(0, 0, false)
    var shape: Shape? = null
    var changed = {}

    /** The first event of this connection has come. What comes before belongs to the one before. */
    var begun = false

    /** Counts the measurements. */
    var heard by mutableIntStateOf(0)
        private set
    private val times = ArrayDeque<Int>()

    fun measured(ms: Int) {
        heard++
        times.addLast(ms)
        if (times.size > 5) times.removeFirst()
        // One slow answer does not make a slow connection.
        val usual = times.sorted()[times.size / 2]
        speed = if (times.size < 3) Speed.Good else Speed.entries.find { usual < it.below } ?: Speed.VerySlow
    }

    fun forgetTimes() {
        times.clear()
        speed = Speed.Good
    }
}

/** What the person wants to change about another device: its name, or that it is there at all. */
class Wish(val device: Device, val remove: Boolean) {
    /** There is no answer yet. */
    var busy by mutableStateOf(false)
    var problem by mutableStateOf<Problem?>(null)
}

/** What the pages show and what the person can do there. Everything happens on the main thread. */
class Model(
    private val engine: Engine,
    private val google: SignIn,
    val choices: Choices,
    private val glass: () -> Glass,
    /** Puts text on the phone's clipboard. */
    private val copy: (String) -> Unit,
    /** Files from the PC can get into Downloads. */
    private val saves: Boolean,
) {
    var page by mutableStateOf(Page.Home)
        private set
    var account by mutableStateOf(
        event(engine.account()) as? Event.Account ?: Event.Account(AccountState.Out, null, null, "", emptyList()),
    )
        private set
    var remote by mutableStateOf<Remote?>(null)
        private set

    /** The question about another device that is open. */
    var wish by mutableStateOf<Wish?>(null)

    /** The sheet of Google that waits to be opened. */
    var sheet by mutableStateOf<IntentSenderRequest?>(null)
        private set

    /** Counts how often the person signed in or did not want to any more. Only the last time counts. */
    private var turn = 0

    /** Somebody sees the app. */
    private var seen = false
    private var looking = false

    /** This phone has a network. The engine only notices after some seconds that a connection is gone. */
    var online by mutableStateOf(true)
        private set

    /** A short sentence that disappears by itself. */
    @get:StringRes
    var notice by mutableStateOf<Int?>(null)

    fun open(page: Page) {
        this.page = page
        look()
    }

    /** Google reads the list more often while somebody looks at it. */
    private fun look() {
        val yes = seen && page == Page.Home && account.state == AccountState.In
        if (yes != looking) engine.look(yes)
        looking = yes
    }

    fun signIn() {
        val mine = ++turn
        account = account.copy(state = AccountState.Opening, problem = null)
        if (online) google.ask { if (mine == turn) answer(it) } else answer(Answer.Refused(Problem.NoInternet))
    }

    /** The person does not want to wait any more. */
    fun stopSigningIn() {
        turn++
        account = account.copy(state = AccountState.Out)
        engine.signOut()
    }

    fun sheetOpens() {
        sheet = null
    }

    /** The sheet of Google is closed. In the meantime Android may have stopped the app and started it again. */
    fun sheetClosed(result: ActivityResult) = answer(google.read(result))

    private fun answer(answer: Answer) {
        when (answer) {
            Answer.Allowed -> engine.signIn()
            is Answer.Ask -> sheet = answer.sheet
            is Answer.Refused -> {
                // Without a network nothing else can be said for sure.
                val why = if (online || answer.problem == Problem.Cancelled) answer.problem else Problem.NoInternet
                account = account.copy(state = AccountState.Out, problem = why)
            }
        }
    }

    fun signOut() = engine.signOut()

    fun rename(name: String) = wish { engine.rename(it, name.trim()) }

    fun remove() = wish(engine::remove)

    /** The person does not want it after all. What Google has not heard yet does not happen any more. */
    fun dropWish() {
        if (wish?.busy == true) engine.cancelChange()
        wish = null
    }

    private fun wish(tell: (String) -> Unit) {
        val wish = wish ?: return
        wish.busy = true
        wish.problem = null
        tell(wish.device.id)
    }

    fun connect(id: String) {
        // The one that is on the screen may be gone from the list.
        val name = account.devices.find { it.id == id }?.name ?: remote?.takeIf { it.id == id }?.name ?: return
        val glass = glass()
        val before = remote?.takeIf { it.id == id && it.displays.size > 1 }
        mute()
        remote = Remote(id, name)
        notice = null
        open(Page.Remote)
        engine.connect(id, glass.edge, glass.edge, glass.fps, choices.sound)
        if (choices.quality != Quality.Auto) engine.send(Say.quality(choices.quality))
        if (before != null) engine.send(Say.display(before.display))
    }

    fun leave() {
        if (remote == null) return
        mute()
        remote = null
        notice = null
        engine.disconnect()
        open(Page.Home)
    }

    fun send(input: Input) = engine.send(input.json())

    fun quality(level: Quality) {
        choices.quality(level)
        engine.send(Say.quality(level))
    }

    fun sound(on: Boolean) {
        choices.sound(on)
        engine.send(Say.sound(on))
    }

    /** The programs on the PC hear this phone in place of the PC's own microphone, or not any more. */
    fun microphone(on: Boolean) {
        val remote = remote ?: return
        if (!on) {
            if (mute()) notice = R.string.notice_microphone_off
        } else if (remote.microphone && remote.usable && remote.mic == Mic.Off) {
            remote.mic = Mic.Starting
            engine.microphone(true)
        }
    }

    /** The person did not let NodeDesk use the microphone. */
    fun microphoneRefused() {
        notice = R.string.notice_microphone_refused
    }

    /** False if the microphone was off already. */
    private fun mute(): Boolean {
        val remote = remote?.takeIf { it.mic != Mic.Off } ?: return false
        remote.mic = Mic.Off
        engine.microphone(false)
        return true
    }

    /** The headphones are gone. Nobody else should hear the PC before the person has turned the sound on again. */
    fun unplugged() {
        if (remote == null || !choices.sound) return
        choices.silence()
        engine.send(Say.sound(false))
        notice = R.string.notice_unplugged
    }

    fun show(display: Display) = engine.send(Say.display(display.id))

    /** Returns false if the text is too long for the PC. */
    fun giveClipboard(text: String): Boolean {
        return (text.toByteArray().size <= MAX_CLIPBOARD).also { fits -> if (fits) engine.send(Say.clipboard(whole(text))) }
    }

    /** Half characters cannot be sent. Writing the text as bytes replaces them. */
    private fun whole(text: String) = String(text.toByteArray())

    /** `unread` is the name of one that could not be opened. */
    fun sendFiles(files: List<Opened>, unread: String?) {
        remote?.unread = unread
        if (files.isEmpty()) return
        engine.sendFiles(
            files.map { it.name }.toTypedArray(), files.map { it.size }.toLongArray(), files.map { it.file }.toIntArray(),
        )
    }

    fun saveFiles() {
        val remote = remote ?: return
        val offer = remote.offer ?: return
        if (remote.taken) return
        remote.taken = true
        engine.saveFiles(offer.id)
    }

    fun cancelFiles(job: Job) = engine.cancelFiles(job.name.lowercase())

    /** Tells the helper on the PC what to do, or answers it. */
    fun tell(text: String) = engine.send(Say.tell(whole(text.trim())))

    fun helperGoesOn() = engine.send(Say.goOn())

    fun stopHelper() = engine.send(Say.stop())

    /** The person speaks to the phone. The sound of the PC would get in between, and the PC should not hear it. */
    fun listen() {
        mute()
        engine.send(Say.sound(false))
    }

    /** What the phone has understood, or `null`. The person can still change it. */
    fun heard(text: String?) {
        val remote = remote ?: return
        engine.send(Say.sound(choices.sound))
        if (text != null) remote.draft = "${remote.draft} $text".trim()
    }

    /** Nobody sees the app any more. */
    fun away() {
        seen = false
        look()
        if (mute()) notice = R.string.notice_microphone_off
        if (remote != null) engine.send(Say.pause(true))
    }

    /** The person is there. In the meantime Android may have stopped the app, which costs the connection. */
    fun back() {
        seen = true
        look()
        val remote = remote ?: return
        when {
            remote.link == LinkState.Connected -> engine.send(Say.pause(false))
            remote.why in listOf(null, Why.Unreachable, Why.NoInternet) -> connect(remote.id)
        }
    }

    fun surface(surface: Surface?) = engine.surface(surface)

    fun network(there: Boolean) {
        online = there
        if (there && account.state == AccountState.Out && account.problem == Problem.NoInternet) account = account.copy(problem = null)
    }

    fun on(event: Event) {
        when (event) {
            is Event.Account -> {
                val ended = event.state == AccountState.Out && account.state != AccountState.Out
                account = event
                if (ended) {
                    wish = null
                    leave()
                    open(Page.Home)
                } else look()
            }
            // Whoever cancelled it knows, and may have begun something else.
            is Event.Changed -> wish?.takeIf { it.busy && it.device.id == event.id && event.problem != Problem.Cancelled }?.let {
                it.busy = false
                it.problem = event.problem
                if (event.problem == null) wish = null
            }
            else -> remote?.let { on(it, event) }
        }
    }

    private fun on(remote: Remote, event: Event) {
        if (event is Event.Link && event.state == LinkState.Connecting) remote.begun = true
        if (!remote.begun) return
        when (event) {
            is Event.Link -> {
                remote.link = event.state
                // A phone without a network cannot know whether the PC would answer.
                remote.why = if (event.why == Why.Unreachable && !online) Why.NoInternet else event.why
                remote.forgetTimes()
                // What the PC offered is over with the connection.
                if (event.state != LinkState.Connected) {
                    remote.offer = null
                    mute()
                } else remote.said = emptyList() // The helper tells again what was said.
                if (event.why == Why.Closed) leave()
            }
            is Event.Stats -> remote.measured(event.ms)
            is Event.Displays -> {
                remote.displays = event.displays
                remote.display = event.display
                event.files?.let { remote.files = it }
                event.microphone?.let { remote.microphone = it }
                remote.changed()
            }
            is Event.Picture -> {
                remote.picture = event
                remote.changed()
            }
            is Event.Screen -> remote.screen = event.state
            is Event.Microphone ->
                if (!event.on) {
                    if (mute()) notice = R.string.notice_microphone_failed
                } else if (remote.mic == Mic.Starting) {
                    remote.mic = Mic.On
                    notice = R.string.notice_microphone_on
                }
            is Event.Admin -> notice = if (event.all) R.string.notice_admin_all else R.string.notice_admin
            is Event.Cursor -> {
                remote.cursor = event
                remote.changed()
            }
            is Event.CursorShape -> {
                remote.shape = event.shape
                remote.changed()
            }
            is Event.Clipboard -> {
                copy(event.text)
                if (choices.firstTime("clipboard")) notice = R.string.notice_copied
            }
            is Event.Offer -> {
                remote.taken = false
                remote.offer = event.takeIf { saves && (it.files.isNotEmpty() || it.folders) }
            }
            is Event.Files -> on(remote, event)
            is Event.Helper -> {
                // Whoever has closed it still wants to know how it ended.
                if (remote.helper == HelperState.Working && event.state == HelperState.Ready) remote.helperOpen = true
                remote.helper = event.state
            }
            is Event.HelperLine -> remote.said = ((if (event.first) emptyList() else remote.said) + event).takeLast(LINES)
            else -> {}
        }
    }

    private fun on(remote: Remote, files: Event.Files) {
        remote.jobs = if (files.why == Trouble.Cancelled) remote.jobs - files.job else remote.jobs + (files.job to files)
        if (files.job == Job.Send || files.state == Going.Moving) return
        // What was not saved can be saved again, unless it is not the same any more.
        val over = files.state == Going.Done || files.why == Trouble.Gone || files.why == Trouble.Changed
        if (remote.taken && over) remote.offer = null
        remote.taken = false
    }
}
