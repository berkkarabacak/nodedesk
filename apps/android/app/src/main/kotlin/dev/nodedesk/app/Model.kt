package dev.nodedesk.app

import android.graphics.Bitmap
import android.view.Surface
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

enum class Page { Home, Remote, Settings }

/** How long the time to the PC and back may be, in milliseconds. */
enum class Speed(val below: Int) { Good(150), Slow(400), VerySlow(Int.MAX_VALUE) }

/** The largest picture this phone can use, and how many a second. */
class Glass(val edge: Int, val fps: Int)

/** So many lines of the conversation with the helper are kept, as on the PC. */
private const val LINES = 300

/** So many batches of files can wait for one PC. The engine takes no more. */
const val MAX_WAITING = 50

/** So many PCs can be open at the same time. */
const val MOST_PCS = 4

/** A copied picture that the person wants to paste on the PC. [press] presses the keys for that. */
class Pasting(val press: () -> Unit) {
    /** The person has gone on, so the keys could land somewhere else. */
    var late = false
}

/** Whether the screens of the PC are black. [Asked]: it has not answered yet. */
enum class Dark { Off, Asked, On }

/** Whether the screen of the PC suits this phone. [Asked]: it has not answered yet. */
enum class Fitting { Off, Asked, On }

/** The connection to one PC. Several can be open, and the person looks at one of them. */
class Remote(val id: String, val name: String) {
    /** The connection ended because nobody saw the app. It is made anew as soon as the person goes there. */
    var asleep by mutableStateOf(false)

    /** What was last seen there, for its card. It is never saved. */
    var small by mutableStateOf<Bitmap?>(null)

    /** Which part of the picture the person looked at, and how large. */
    var place: Place? = null

    /** The higher, the later the person was there. */
    var turn = 0

    var link by mutableStateOf(LinkState.Connecting)
    var why by mutableStateOf<Why?>(null)
    var screen by mutableStateOf(ScreenState.Shown)
    var displays by mutableStateOf(emptyList<Display>())
    var display by mutableLongStateOf(0)
    var speed by mutableStateOf(Speed.Good)

    /** How what is sent gets to the PC. `null` while nobody knows yet. */
    var road by mutableStateOf<Road?>(null)
    var picture by mutableStateOf<Event.Picture?>(null)

    /** The PC knows what to do with files. */
    var files by mutableStateOf(false)

    /** Files get there also without the screen, so they do not end with it. */
    var door = false
    var offer by mutableStateOf<Event.Offer?>(null)

    /** The PC is probably asleep, and somebody is asked to wake it. Afterwards: that did not help. */
    var waking by mutableStateOf(false)

    /** The PC can make its screens black. */
    var dims by mutableStateOf(false)

    /** The person asks for it each time, so nothing remembers it. */
    var dark by mutableStateOf(Dark.Off)

    /** The screen of the PC can take the shape of this phone, and how it is now. */
    var fits by mutableStateOf(false)
    var fit by mutableStateOf(Fitting.Off)
    var fitted by mutableStateOf<Event.Fit?>(null)

    /** What the engine knows of it. */
    var suits = Suits.Never

    /** What the person has chosen of it. The PC chooses the rest. */
    var size by mutableStateOf<Size?>(null)
    var scale by mutableStateOf<Int?>(null)

    /** The PC shares its clipboard, and it takes pictures too. */
    var shares = true
    var takesPictures = false

    /** The picture that is on its way to the clipboard of the PC. */
    var pasting: Pasting? = null

    /** Programs on the PC can hear the microphone of this phone. */
    var microphone by mutableStateOf(false)

    /** They could, if the PC gets a virtual microphone, and how far that is. */
    var cable by mutableStateOf(false)
    var cabling by mutableStateOf<Cable?>(null)

    /** The languages that it can turn into text, with two letters each. */
    var speech = emptyList<String>()
    var mic by mutableStateOf(Mic.Off)

    /** The PC can say which loudspeaker and microphone it uses, and how loud they are. It does so while the sound check is open. */
    var checks by mutableStateOf(false)
    var checking by mutableStateOf(false)
    var used by mutableStateOf<Event.Devices?>(null)
    var levels by mutableStateOf(Event.Levels(0, 0))

    /** The person has turned it on for this connection. It only matters if it does not come on by itself. */
    var wanted = false

    /** The page has explained the fingers, so the microphone may begin or ask. */
    var ready = false

    /** How often it has failed, and whether that was just now. */
    var failures = 0
    var rests by mutableStateOf(false)

    /** Its sign has all its words, for a moment. */
    var words by mutableStateOf(false)

    /** It had them already. After a short break the person knows what the small sign means. */
    var told = false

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

    /** Nobody has ended the connection. If it is made anew, it is still the same one for the person. */
    val lost get() = why in listOf(null, Why.Unreachable, Why.NoInternet)

    /** The person can go there at once. */
    val there get() = !asleep && link == LinkState.Connected

    /** The person sees the PC and can use it. */
    val usable get() = link == LinkState.Connected && screen == ScreenState.Shown && picture != null

    // These change too often for the pages. The view that shows them asks to be told.
    var cursor = Event.Cursor(0, 0, false)
    var shape: Shape? = null
    var changed = {}

    /** The person has tapped a field for text on the PC, which is here if the PC knows it. */
    var field: (Area?) -> Unit = {}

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
        road = null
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
    /** Newer versions of this app. */
    val updates: Updates = Updates(engine, choices),
    /** This phone has a lock, such as a finger or a PIN. */
    private val hasLock: () -> Boolean = { false },
    /** The person speaks, and the text is typed on the PC. */
    val talk: Talk = Talk(NoEars, NoClock),
    /** Files go on while nobody sees the app. */
    val carrying: Carrying = Carrying(NoPorter, NoClock),
    clock: Clock = NoClock,
    /** Android lets NodeDesk use the microphone. */
    private val mayHear: () -> Boolean,
) {
    var page by mutableStateOf(Page.Home)
        private set
    var account by mutableStateOf(
        event(engine.account()) as? Event.Account ?: Event.Account(AccountState.Out, null, null, "", emptyList()),
    )
        private set

    /** The PC that the person looks at. It is one of [pcs]. */
    var remote by mutableStateOf<Remote?>(null)
        private set

    /** All that are open, in the order in which they were opened. */
    var pcs by mutableStateOf(emptyList<Remote>())
        private set

    /** The question about another device that is open. */
    var wish by mutableStateOf<Wish?>(null)

    /** The sheet of Google that waits to be opened. */
    var sheet by mutableStateOf<IntentSenderRequest?>(null)
        private set

    /** Counts how often the person signed in or did not want to any more. Only the last time counts. */
    private var turn = 0

    /** Somebody sees the app. */
    var seen = false
        private set

    /** Somebody has shared files from another app and chooses the PC. The pages are not there, so nothing of a connected PC goes on. */
    var sharing = false
        private set
    private var looking = false

    /** This phone has a network. The engine only notices after some seconds that a connection is gone. */
    var online by mutableStateOf(true)
        private set

    /** A short sentence that disappears by itself. */
    @get:StringRes
    var notice by mutableStateOf<Int?>(null)

    /** The person has pulled the list down and waits for the answers. */
    var refreshing by mutableStateOf(false)
        private set

    /** The files that go to other devices without a screen or come from them, and those that did. */
    var post by mutableStateOf(Event.Post())
        private set

    /** What was over before the app began is no news. */
    private var knowsPost = false

    /** Those of [Event.Post.past] that ended while the app was there and that nobody has put away yet. */
    var ends by mutableStateOf(emptySet<String>())
        private set

    /** What did not even begin with the files that were chosen last. */
    var unsent by mutableStateOf(emptyList<Words>())

    fun open(page: Page) {
        this.page = page
        refreshing = false
        look()
    }

    fun refresh() {
        refreshing = true
        engine.refresh()
        updates.sooner()
    }

    /** Every PC has answered, or it takes too long to go on showing that. */
    fun refreshed() {
        refreshing = false
    }

    /** Google reads the list more often while somebody looks at it. */
    private fun look() {
        val yes = (sharing || seen && page == Page.Home) && account.state == AccountState.In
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

    /** There is a lock that can be asked for. */
    var lockable by mutableStateOf(hasLock())
        private set

    /** The person may come from the settings of Android, which stop the app only after a moment. */
    fun looksForLock() {
        lockable = hasLock()
    }

    /** Android has to open its page for the lock. */
    var unlocking by mutableStateOf(false)
        private set

    /** What the person wants to do as soon as the lock is open. */
    private var behindLock: (() -> Unit)? = null

    /** The person has chosen this PC, from the list or from those that are open. The lock is only for a new connection. */
    fun choose(id: String) {
        val open = pcs.find { it.id == id }
        when {
            open != null && open === remote -> open(Page.Remote)
            // One that has ended for a reason says it, and what to do.
            open != null && !open.asleep && (open.link != LinkState.Ended || !open.lost) -> go(open)
            choices.locked -> unlock { connect(id) }
            else -> connect(id)
        }
    }

    fun isOpen(pc: Device) = pcs.any { it.id == pc.id }

    /** The open PC that comes so many places after the one in front. After the last one comes the first one. */
    fun beside(by: Int): Remote? = pcs.indexOf(remote).takeIf { it >= 0 && pcs.size > 1 }?.let { pcs[(it + by).mod(pcs.size)] }

    /** Shows a PC that is open and still connected. */
    private fun go(next: Remote) {
        behind()
        front(next)
        engine.send(next.id, Say.pause(false))
        tryAgain()
        settle()
    }

    private fun front(next: Remote) {
        next.turn = ++turns
        remote = next
        notice = null
        updates.busy(next.link != LinkState.Ended)
        open(Page.Remote)
        engine.front(next.id)
        talk.reaches(next.id, next.speech)
    }

    /** Counts how often the person went to a PC. */
    private var turns = 0

    /** The PC in front stays connected, but nobody sees or hears it any more, and it does not hear the person. */
    private fun behind() {
        val before = remote ?: return
        talk.drop()
        if (dictation) heard(null)
        check(false)
        mute()
        holding = false
        asking = false
        asksToHear = false
        notice = null
        before.field = {}
        engine.send(before.id, Say.pause(true))
        remote = null
    }

    /** Back to the list. Every PC stays open. */
    fun home() {
        if (remote == null) return
        behind()
        engine.front(null)
        updates.busy(false)
        open(Page.Home)
    }

    /** Turning it on asks as well, so that nobody finds out later that it does not open. */
    fun locked(on: Boolean) = unlock { choices.locked = on }

    private fun unlock(then: () -> Unit) {
        // Android takes a lock away only from somebody who can open it.
        if (!hasLock()) return then()
        behindLock = then
        unlocking = true
    }

    /** The page of Android is there now. */
    fun lockShown() {
        unlocking = false
    }

    fun lockClosed(opened: Boolean) {
        val then = behindLock
        behindLock = null
        if (opened) then?.invoke()
    }

    /** Also for a connection that is lost and that the person wants back. The lock was open for it before. */
    fun connect(id: String) {
        // The one that is on the screen may be gone from the list.
        val same = pcs.find { it.id == id }
        val name = account.devices.find { it.id == id }?.name ?: same?.name ?: return
        val glass = glass()
        val before = same?.takeIf { it.displays.size > 1 }
        if (same === remote) mute() else behind()
        val next = Remote(id, name).also {
            it.told = same?.lost == true && same.told
            it.wanted = same?.lost == true && same.wanted
            it.place = same?.place
            it.small = same?.small
            it.size = same?.size
            it.scale = same?.scale
        }
        pcs = if (same == null) pcs + next else pcs.map { if (it === same) next else it }
        begins[id] = (begins[id] ?: 0) + 1
        front(next)
        settle()
        engine.metered(metered)
        engine.connect(id, glass.edge, glass.edge, glass.fps, choices.sound)
        if (quality != Quality.Auto) engine.send(id, Say.quality(quality))
        if (choices.opens) engine.send(id, Say.fields(true))
        if (choices.silentPc) engine.send(id, Say.quiet(true))
        if (choices.suits == Suits.Unseen) remote?.let(::fit)
        if (before != null) engine.send(id, Say.display(before.display))
        // Every open one needs a decoder of this phone.
        if (pcs.size > MOST_PCS) {
            close(pcs.minBy { it.turn })
            notice = R.string.notice_most
        }
    }

    /** Ends the connection to the PC in front. */
    fun leave() {
        remote?.let(::close)
    }

    /** Ends the connection to one of the open PCs, wherever the person is. */
    fun close(one: Remote) {
        if (one !in pcs) return
        val shown = one === remote
        if (shown) {
            talk.drop()
            mute()
            remote = null
            asksToHear = false
            notice = null
            engine.front(null)
            talk.reaches("", emptyList())
        }
        pcs -= one
        engine.disconnect(one.id)
        if (!shown) return
        updates.busy(false)
        open(Page.Home)
    }

    fun leaveAll() = pcs.forEach(::close)

    /** The settings open with the page about new versions. */
    var toNews by mutableStateOf(false)

    /** An old version has ended the connection, and the person wants the newer one of this app now. */
    fun updateNow() {
        leave()
        updates.update()
        toNews = true
        open(Page.Settings)
    }

    /** What the person does goes to the PC whose picture is touched, also if the person has just gone to another one. */
    fun send(input: Input, to: Remote? = remote) {
        if (to == null) return
        if (input is Input.Press || input is Input.Key || input is Input.Text) to.pasting?.late = true
        engine.send(to.id, input.json())
    }

    /** Tells the PC in front something. */
    private fun say(message: String) {
        remote?.let { engine.send(it.id, message) }
    }

    /** What the person has chosen counts for every PC that is open. */
    private fun sayAll(message: String) = pcs.filter { !it.asleep }.forEach { engine.send(it.id, message) }

    /** The person has chosen a quality on a network that costs. It counts there until another network comes. */
    private var insists by mutableStateOf(false)

    /** What the PCs are asked for now. */
    val quality get() = if (metered && choices.thrifty && !insists) Quality.Saver else choices.quality

    fun quality(level: Quality) = anew {
        insists = metered
        choices.quality = level
    }

    fun thrifty(on: Boolean) = anew {
        insists = false
        choices.thrifty = on
    }

    /** The PCs only hear of the quality if [change] makes it another one. */
    private fun anew(change: () -> Unit) {
        val before = quality
        change()
        if (quality != before) sayAll(Say.quality(quality))
    }

    /** The settings that are the same on all phones of the person. */
    val together = Together(engine, choices, clock, ::taken)

    /** Another phone may have changed something that an open PC has to know. */
    private fun taken(change: () -> Unit) {
        val opens = choices.opens
        anew(change)
        if (choices.opens != opens) sayAll(Say.fields(choices.opens))
    }

    fun sound(on: Boolean) {
        choices.sound = on
        sayAll(Say.sound(on))
    }

    /** The PC itself plays nothing aloud. An older one does not know that and goes on. */
    fun silentPc(on: Boolean) {
        choices.silentPc = on
        sayAll(Say.quiet(on))
    }

    /** Nobody near the PC sees what the person does. */
    fun dark(on: Boolean) {
        remote?.dark = if (on) Dark.Asked else Dark.Off
        say(Say.dark(on))
    }

    /** How much place the picture has on this phone. `null` as long as no PC was shown. */
    private var room: Space? = null

    /** The phone was turned or folded. */
    fun room(now: Space) {
        val before = room
        if (now == before) return
        room = now
        for (one in pcs) {
            // What was right for the small screen is not for the large one.
            if (before?.like(now) == false) {
                one.size = null
                one.scale = null
            }
            fit(one)
        }
    }

    /** The screen of the PC suits this phone, now and at the next connections. */
    fun suits(wanted: Suits) {
        choices.suits = wanted
        for (one in pcs) {
            if (one.suits != Suits.Never && one.suits != wanted) {
                one.suits = Suits.Never
                one.fit = Fitting.Off
                one.size = null
                one.scale = null
                // The new wish takes the place of the old one. An answer to this would look like a no to the new one.
                if (wanted != Suits.Always) engine.send(one.id, Say.unfit())
            }
            fit(one)
        }
    }

    /** The person knows better. `null`: the PC chooses again. */
    fun size(size: Size?) = remote?.let {
        it.size = size
        fit(it)
    }

    fun scale(scale: Int?) = remote?.let {
        it.scale = scale
        fit(it)
    }

    private fun fit(one: Remote) {
        val room = room ?: return
        if (one.asleep) return
        when (choices.suits) {
            Suits.Never -> {}
            // The engine keeps it for PCs that know this, and says it in the greeting. Nobody has to hear of it.
            Suits.Unseen -> {
                one.suits = Suits.Unseen
                engine.send(one.id, Say.fit(room, one.size, one.scale, unseen = true))
            }
            Suits.Always -> if (one.fits) {
                one.suits = Suits.Always
                if (one.fit == Fitting.Off) one.fit = Fitting.Asked
                engine.send(one.id, Say.fit(room, one.size, one.scale))
            }
        }
    }

    /** The keyboard opens by itself for a field for text. Without that the PC does not look for any. */
    fun opens(on: Boolean) {
        choices.opens = on
        sayAll(Say.fields(on))
    }

    /** What is copied on one side can be pasted on the other one, or everything stays where it is. */
    fun shares(on: Boolean) {
        choices.clipboard = on
        share()
    }

    /** A picture may be large, so it only comes while the person is there. */
    private fun share() = engine.share(seen && choices.clipboard)

    /** All settings are as at the beginning, also for the PC that is shown. A microphone that was turned off stays off. */
    fun putBack() {
        choices.putBack()
        insists = false
        updates.looks(choices.news)
        share()
        holding = false
        remote?.wanted = false
        // If it goes on now, nobody has asked for that. So its sign says it in words.
        if (remote?.mic == Mic.Off) remote?.told = false
        settle()
        suits(choices.suits)
        sayAll(Say.quality(quality))
        sayAll(Say.sound(choices.sound))
        sayAll(Say.quiet(choices.silentPc))
        sayAll(Say.fields(choices.opens))
    }

    /** The sentence that comes before Android's question about the microphone is open. */
    var asksToHear by mutableStateOf(false)
        private set

    /** Android asks the person now. If the app ends meanwhile, there was no answer. */
    private var asking = false

    /** A finger is on the button of the microphone. It only matters if the person wants to hold it while speaking. */
    private var holding = false

    /** The person speaks to the phone itself. */
    private var dictation = false

    /** A permission that is gone was not always refused: "Only this time" ends by itself. Then the person is asked again. */
    private fun allowed(): Allowed {
        val yes = mayHear()
        if (yes && choices.refused) choices.refused = false
        return if (yes) Allowed.Yes else if (choices.refused) Allowed.No else Allowed.Open
    }

    /** Android asks because the person wants to speak to the phone, and not to the programs on the PC. */
    private var talksThen = false

    /** A gesture or a button can lead to each of them. */
    private fun ways() {
        choices.pcs = account.devices.filter { it.pc }.map { ToPc(it.id, it.name) }.sortedBy { it.name.lowercase() }
    }

    init {
        ways()
        talk.ended = {
            heard(null)
            if (it != null) notice = it
        }
    }

    /**
     * What the person says from now on is typed on the PC, or not any more. Every PC can do that, because the phone turns
     * the speech into text. True if Android has to say first that it is allowed.
     */
    fun switchTalk(language: String?): Boolean {
        val remote = remote ?: return false
        when {
            talk.on -> talk.stop()
            !remote.usable -> {}
            !talk.there -> notice = R.string.notice_no_speech
            !mayHear() -> {
                talksThen = true
                tongue = language
                return true
            }
            else -> {
                listen()
                talk.begin(language)
            }
        }
        return false
    }

    /** The language for [talksThen]. */
    private var tongue: String? = null

    /** Android has just said yes. */
    fun mayHearNow() {
        if (!talksThen) return microphone(true)
        talksThen = false
        asking = false
        settle()
        switchTalk(tongue)
    }

    /** Turns the microphone on or off as [next] says. Everything that it looks at ends here when it changes. */
    private fun settle() {
        val allowed = allowed()
        val remote = remote ?: return
        // Nobody would see that the phone listens, or the text could go nowhere.
        if (talk.on && !(remote.usable && seen && page == Page.Remote)) talk.drop()
        val hears = choices.hears
        val next = next(
            Ear(
                hears, if (hears == Hears.ByItself) choices.microphone else remote.wanted, holding, allowed, remote.microphone, remote.link == LinkState.Connected, remote.usable, seen && page == Page.Remote, remote.ready, dictation,
                remote.mic != Mic.Off, remote.failures, remote.rests,
            ),
        )
        asksToHear = next == Next.Ask && !asking
        // Whoever wants to be heard hears once of each PC that it cannot do that yet, with the button that changes it.
        if (hears == Hears.ByItself && choices.microphone && remote.cable && !remote.microphone && remote.cabling == null && remote.usable && remote.ready
            && seen && page == Page.Remote && notice == null && choices.firstTime("cable." + remote.id)) notice = R.string.notice_hear
        if (next != Next.On) mute()
        else if (remote.mic == Mic.Off) {
            remote.mic = Mic.Starting
            // Whoever holds the button knows, and needs the place to look at.
            if (!holding && !remote.told) {
                remote.told = true
                remote.words = true
            }
            engine.microphone(remote.id, true)
        }
    }

    /** The page of the PC is there and has nothing left to explain. */
    fun ready() {
        remote?.ready = true
        settle()
    }

    /** The person has read what the microphone is for. After a yes the page lets Android ask. */
    fun toldWhatHears(yes: Boolean) {
        if (yes) asking = true else choices.microphone = false
        settle()
    }

    /** Android asks now. Its answer comes as [microphone] or [microphoneRefused]. */
    fun androidAsks() {
        asking = true
        settle()
    }

    /** When the PC hears this phone from now on. True if that needs a yes to Android first, so it has to ask. */
    fun hears(hears: Hears): Boolean {
        choices.hears = hears
        choices.microphone = true
        remote?.wanted = false
        holding = false
        settle()
        return hears == Hears.ByItself && !mayHear()
    }

    /** The button was tapped or a gesture for it was made. True if Android has to say first that it is allowed. */
    fun switchMicrophone(): Boolean {
        val remote = remote ?: return false
        when {
            remote.mic != Mic.Off -> microphone(false)
            // There is no button then, but there can be a gesture. It is no word about the other PCs.
            !remote.microphone -> if (remote.link == LinkState.Connected) notice = if (remote.cable) R.string.notice_hear else R.string.notice_microphone_missing
            // A gesture cannot hold it, so this only says how it is meant.
            choices.hears == Hears.Held -> microphone(true)
            else -> return true
        }
        return false
    }

    /** The finger comes down on the button or is lifted. */
    fun hold(on: Boolean) {
        holding = on
        if (on) tryAgain()
        settle()
    }

    /** The programs on the PC hear this phone in place of the PC's own microphone, or not any more. The person wants it. */
    fun microphone(on: Boolean) {
        asking = false
        // The settings may have asked while no PC was there.
        allowed()
        val remote = remote ?: return
        if (!on) {
            val was = remote.mic != Mic.Off
            wants(false)
            holding = false
            settle()
            if (was) notice = R.string.notice_microphone_off
        } else if (choices.hears != Hears.Held) {
            wants(true)
            tryAgain()
            settle()
        } else if (holding) settle()
        // While Android asked for the permission, the finger was lifted. Or something else than the button was used.
        else notice = R.string.notice_microphone_hold
    }

    /** What the person says last stays: for this connection, and for the next ones too if it comes on by itself. */
    private fun wants(on: Boolean) {
        if (choices.hears == Hears.ByItself) choices.microphone = on else remote?.wanted = on
    }

    /**
     * What failed before does not count: the person tries it, comes back to it, or the connection is a new one. The PC
     * may still say that the voice before this one failed, so this one has all its tries.
     */
    private fun tryAgain(remote: Remote? = this.remote) {
        remote?.failures = 0
        remote?.rests = false
    }

    /** It has worked for a while. If it fails some time later, that is not the second time. */
    fun lasted() {
        remote?.failures = 0
    }

    /** It has rested long enough after it failed. */
    fun rested() {
        remote?.rests = false
        settle()
    }

    /** The person did not let NodeDesk use the microphone. */
    fun microphoneRefused() {
        talksThen = false
        asking = false
        choices.refused = true
        settle()
        notice = R.string.notice_microphone_refused
    }

    private fun mute() {
        val remote = remote?.takeIf { it.mic != Mic.Off } ?: return
        remote.mic = Mic.Off
        // Nobody has read them to the end, so they come again with it.
        if (remote.words) remote.told = false
        remote.words = false
        engine.microphone(remote.id, false)
    }

    /** The headphones are gone. Nobody else should hear the PC before the person has turned the sound on again. */
    fun unplugged() {
        if (remote == null || !choices.sound) return
        choices.silence()
        sayAll(Say.sound(false))
        notice = R.string.notice_unplugged
    }

    fun show(display: Display) = say(Say.display(display.id))

    /** Why nothing can be pasted on the PC, or `null` if it can. */
    @StringRes
    fun apart(picture: Boolean): Int? = when {
        !choices.clipboard -> R.string.notice_apart_here
        remote?.shares == false -> R.string.notice_apart
        picture && remote?.takesPictures == false -> R.string.notice_picture_old
        else -> null
    }

    /** Returns false if the text is too long for the PC. */
    fun giveClipboard(text: String): Boolean {
        if (text.toByteArray().size > MAX_CLIPBOARD) return false
        // A picture that is still on its way must not take its place.
        remote?.takeIf { it.pasting != null }?.let {
            it.pasting = null
            engine.copied(it.id, null)
        }
        say(Say.clipboard(whole(text)))
        return true
    }

    /** The person wants to paste a copied picture on the PC. It has to be read first, see [give]. */
    fun wantsToPaste(picture: Pasting) {
        remote?.pasting = picture
        notice = R.string.notice_picture
    }

    /** It has been read, as PNG. `null` if that did not work. */
    fun give(picture: Pasting, png: ByteArray?) {
        val remote = remote?.takeIf { it.pasting === picture } ?: return
        if (png != null) engine.copied(remote.id, png) else pasted(remote, false)
    }

    /** The picture is on the clipboard of the PC, or it did not get there. */
    private fun pasted(remote: Remote, there: Boolean) {
        val picture = remote.pasting ?: return
        remote.pasting = null
        if (remote !== this.remote) return
        notice = if (!there) R.string.notice_picture_failed else if (picture.late) R.string.notice_picture_there else null
        if (there && !picture.late) picture.press()
    }

    /** Something that was copied on the PC can be pasted here now. */
    fun arrived() {
        if (remote != null && choices.firstTime("clipboard")) notice = R.string.notice_copied
    }

    /** Half characters cannot be sent. Writing the text as bytes replaces them. */
    private fun whole(text: String) = String(text.toByteArray())

    /** `unread` is the name of one that could not be opened. False if the files stay with the caller, who has to close them. */
    fun sendFiles(files: List<Opened>, unread: String?): Boolean {
        val remote = remote ?: return false
        if (remote.door) return giveFiles(remote.id, files, unread, more = false)
        remote.unread = unread
        if (files.isNotEmpty()) engine.sendFiles(remote.id, names(files), sizes(files), numbers(files))
        return true
    }

    private fun names(files: List<Opened>) = files.map { it.name }.toTypedArray()
    private fun sizes(files: List<Opened>) = files.map { it.size }.toLongArray()
    private fun numbers(files: List<Opened>) = files.map { it.file }.toIntArray()

    /** The same for the PC [to], which does not have to be shown. [more]: there were too many, and these are the first. */
    fun giveFiles(to: String, files: List<Opened>, unread: String?, more: Boolean): Boolean {
        val pc = account.devices.find { it.id == to && it.pc }
        val busy = post.jobs.count { it.out && it.to.id == to } >= MAX_WAITING
        val takes = pc != null && files.isNotEmpty() && !busy
        unsent = when {
            pc == null -> listOf(Words(R.string.failed))
            busy -> listOf(Words(R.string.post_busy, pc.name))
            else -> listOfNotNull(unread?.let { Words(R.string.files_not_sent, it) }, if (more) Words(R.string.files_many) else null)
        }
        if (takes) engine.giveFiles(to, names(files), sizes(files), numbers(files))
        return takes
    }

    fun cancelGiving(id: String) = engine.cancelGiving(id)
    fun pauseGiving(id: String, on: Boolean) = engine.pauseGiving(id, on)
    fun giveAnyway(id: String) = engine.giveAnyway(id)

    fun giveAgain(id: String) {
        putAway(id)
        engine.giveAgain(id)
    }

    /** The person has read how it ended. The list still says it. */
    fun putAway(id: String) {
        ends -= id
    }

    fun clearFiles() = engine.clearFiles()

    private fun on(next: Event.Post) {
        val going = next.jobs.map { it.id }.toSet()
        // The same one can end again after another try.
        val old = post.past.map { it.id }.toSet() - post.jobs.map { it.id }.toSet()
        // Whoever cancels something here knows it.
        val fresh = next.past.filter { knowsPost && it.id !in old && (it.end != End.Cancelled || it.why != null) }.map { it.id }
        ends = (ends + fresh).intersect(next.past.map { it.id }.toSet()) - going
        post = next
        knowsPost = true
        carrying.on(next)
        // One that failed or was cancelled may have brought some.
        if (next.past.any { it.id in fresh && !it.out }) carrying.came()
        if (!seen && !sharing) next.past.filter { it.id in fresh }.forEach(carrying::tell)
    }

    fun saveFiles() {
        val remote = remote ?: return
        val offer = remote.offer ?: return
        if (remote.taken) return
        remote.taken = true
        engine.saveFiles(remote.id, offer.id)
    }

    fun cancelFiles(job: Job) {
        remote?.let { engine.cancelFiles(it.id, job.name.lowercase()) }
    }

    /** Tells the helper on the PC what to do, or answers it. */
    fun tell(text: String) = say(Say.tell(whole(text.trim())))

    fun helperGoesOn() = say(Say.goOn())

    fun stopHelper() = say(Say.stop())

    /** The card with the bars is open. Only then does the PC measure anything. */
    fun check(on: Boolean) {
        val remote = remote ?: return
        if (on == remote.checking) return
        // The phone cannot do both at once.
        if (on) talk.stop()
        remote.checking = on
        remote.levels = Event.Levels(0, 0)
        if (remote.checks && remote.link == LinkState.Connected) say(Say.check(on))
    }

    /** The PC plays a short test sound. */
    fun chime() = say(Say.chime())

    /** One tap: the PC gets a virtual microphone, and the card shows how far that is and whether the voice arrives. */
    fun letHear() {
        val remote = remote ?: return
        notice = null
        check(true)
        if (remote.cable && remote.cabling != Cable.Working) setUpCable()
    }

    /** The PC gets a virtual microphone. */
    fun setUpCable() {
        remote?.cabling = Cable.Working
        say(Say.cable())
    }

    /** See [Engine.level]. */
    fun level(microphone: Boolean) = engine.level(microphone)

    /** The person speaks to the phone. The sound of the PC would get in between, and the PC should not hear it. */
    fun listen() {
        talk.drop()
        dictation = true
        settle()
        say(Say.sound(false))
    }

    /** What the helper should do, as the phone has understood it, or `null`. The person can still change it. */
    fun heard(text: String?) {
        dictation = false
        val remote = remote ?: return
        say(Say.sound(choices.sound))
        settle()
        if (text != null) remote.draft = "${remote.draft} $text".trim()
    }

    fun sharing(on: Boolean) {
        sharing = on
        look()
        if (on) carrying.again()
    }

    /** Nobody sees the app any more. */
    fun away() {
        seen = false
        together.flush()
        look()
        share()
        settle()
        updates.seen(false)
        say(Say.pause(true))
        // The others cost the battery and the network. Files that need the connection still go on.
        for (one in pcs) if (one !== remote && !one.asleep && one.jobs.values.none { it.state == Going.Moving }) {
            one.asleep = true
            engine.disconnect(one.id)
        }
    }

    /** The person is there. In the meantime Android may have stopped the app, which costs the connection. */
    fun back() {
        seen = true
        look()
        share()
        carrying.again()
        updates.seen(true)
        // The person may come from the settings of Android.
        allowed()
        val remote = remote ?: return
        when {
            remote.link == LinkState.Connected -> {
                say(Say.pause(false))
                // It has stopped to measure meanwhile.
                if (remote.checking && remote.checks) say(Say.check(true))
                tryAgain()
                // The engine does not take the microphone before that.
                settle()
            }
            remote.lost -> connect(remote.id)
        }
    }

    fun surface(of: Remote, surface: Surface?) = engine.surface(of.id, surface)

    /** The network costs by the amount. The engine then sends nothing while it is quiet. */
    private var metered by mutableStateOf(false)

    fun metered(on: Boolean) {
        if (on == metered) return
        anew {
            metered = on
            insists = false
        }
        updates.costs(on)
        if (remote != null) engine.metered(on)
    }

    fun network(there: Boolean) {
        // Without a network no PC could answer, so those that were silent are not known to be away.
        if (there && !online) account = account.copy(devices = account.devices.map { if (it.here == Here.No) it.copy(here = null) else it })
        online = there
        updates.network(there)
        if (there && account.state == AccountState.Out && account.problem == Problem.NoInternet) account = account.copy(problem = null)
    }

    /**
     * So many connections to a PC were asked for and have not begun yet. If the person was quicker than the engine, the
     * end of one that was left comes after the next one was asked for. It must not close the page of that one.
     */
    private val begins = mutableMapOf<String, Int>()

    /** [pc] is the one that the event is about, if it is about one that is open. */
    fun on(event: Event, pc: String? = remote?.id) {
        if (event is Event.Link && event.state == LinkState.Connecting && pc != null) begins[pc] = ((begins[pc] ?: 0) - 1).coerceAtLeast(0)
        when (event) {
            is Event.Account -> {
                val ended = event.state == AccountState.Out && account.state != AccountState.Out
                account = event
                ways()
                if (!event.asking) refreshing = false
                if (ended) {
                    wish = null
                    unsent = emptyList()
                    leaveAll()
                    open(Page.Home)
                } else look()
            }
            // Whoever cancelled it knows, and may have begun something else.
            is Event.Changed -> wish?.takeIf { it.busy && it.device.id == event.id && event.problem != Problem.Cancelled }?.let {
                it.busy = false
                it.problem = event.problem
                if (event.problem == null) wish = null
            }
            is Event.Post -> on(event)
            is Event.News -> updates.on(event)
            is Event.Settings -> together.look()
            else -> pcs.find { it.id == pc && !it.asleep }?.let { on(it, event) }
        }
    }

    /** The PC may be one that nobody looks at. Then the person hears nothing about it, but its card and its page know it. */
    private fun on(remote: Remote, event: Event) {
        val shown = remote === this.remote
        if (event is Event.Link && event.state == LinkState.Connecting) remote.begun = true
        if (event is Event.Link && event.why == Why.Closed && (begins[remote.id] ?: 0) > 0) remote.begun = false
        if (!remote.begun) return
        when (event) {
            is Event.Link -> {
                remote.link = event.state
                remote.waking = remote.waking && event.state == LinkState.Ended
                // A phone without a network cannot know whether the PC would answer.
                remote.why = if (event.why == Why.Unreachable && !online) Why.NoInternet else event.why
                remote.forgetTimes()
                // What the PC offered is over with the connection.
                if (event.state != LinkState.Connected) {
                    remote.offer = null
                    remote.microphone = false
                    remote.shares = true
                    // It is black again when the connection is back, or the PC says why not.
                    if (remote.dark == Dark.On) remote.dark = Dark.Asked
                    pasted(remote, false)
                } else {
                    remote.said = emptyList() // The helper tells again what was said.
                    tryAgain(remote)
                }
                settle()
                // Nothing of the PC is on the screen any more, only the reason.
                if (shown) updates.busy(event.state != LinkState.Ended)
                if (event.why == Why.Closed) close(remote)
                if (event.why == Why.OldVersion) updates.sooner()
            }
            is Event.Waking -> remote.waking = remote.link == LinkState.Connecting
            is Event.Stats -> {
                remote.measured(event.ms)
                remote.road = event.road
            }
            is Event.Displays -> {
                remote.displays = event.displays
                remote.display = event.display
                event.files?.let { remote.files = it }
                event.microphone?.let { remote.microphone = it }
                event.cable?.let {
                    remote.cable = it
                    remote.cabling = null
                }
                event.speech?.let {
                    remote.speech = it
                    if (remote === this.remote) talk.reaches(remote.id, it)
                }
                event.door?.let { remote.door = it }
                event.copied?.let { remote.takesPictures = it }
                event.dark?.let { remote.dims = it }
                event.fit?.let {
                    remote.fits = it
                    // After a break the engine asks again by itself.
                    if (it && choices.suits == Suits.Always && remote.fit == Fitting.Off) fit(remote)
                }
                event.check?.let {
                    remote.checks = it
                    // The connection is a new one, and the card is still open.
                    if (it && remote.checking) engine.send(remote.id, Say.check(true))
                }
                remote.changed()
                settle()
            }
            is Event.Picture -> {
                remote.picture = event
                remote.changed()
                settle()
            }
            is Event.Screen -> {
                remote.screen = event.state
                settle()
            }
            is Event.Microphone ->
                if (event.on) {
                    if (remote.mic == Mic.Starting) remote.mic = Mic.On
                } else if (remote.mic != Mic.Off) {
                    remote.failures++
                    if (remote.failures < TRIES) remote.rests = true else if (shown) notice = R.string.notice_microphone_failed
                    settle()
                }
            is Event.Cabling -> {
                remote.cabling = event.state
                if (event.state == Cable.Ready) {
                    remote.cable = false
                    remote.microphone = true
                    settle()
                }
            }
            is Event.Speech -> if (remote === this.remote) talk.heard(event)
            is Event.Devices -> remote.used = event
            is Event.Levels -> remote.levels = event
            is Event.Dark -> if (remote.dark != Dark.Off) {
                if (shown) notice = if (event.on) R.string.notice_dark else if (remote.dark == Dark.On) R.string.notice_lit else R.string.notice_not_dark
                remote.dark = if (event.on) Dark.On else Dark.Off
            }
            is Event.Fit -> if (remote.fit != Fitting.Off || choices.suits == Suits.Unseen) {
                // Nobody asked for it just now, so nobody misses it.
                if (shown && !event.on && choices.suits == Suits.Always) notice = if (event.taken) R.string.notice_fit_taken else R.string.notice_not_fit
                remote.fit = if (event.on) Fitting.On else Fitting.Off
                remote.fitted = event.takeIf { it.on }
            }
            is Event.Admin -> if (shown) notice = if (event.all) R.string.notice_admin_all else R.string.notice_admin
            is Event.Cursor -> {
                remote.cursor = event
                remote.changed()
            }
            is Event.Field -> remote.field(event.area)
            is Event.CursorShape -> {
                remote.shape = event.shape
                remote.changed()
            }
            is Event.Clipboard -> if (choices.clipboard) {
                copy(event.text)
                arrived()
            }
            is Event.Share -> remote.shares = event.on
            is Event.Copied -> pasted(remote, event.there)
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
