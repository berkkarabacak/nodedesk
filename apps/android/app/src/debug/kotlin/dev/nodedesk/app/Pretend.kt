package dev.nodedesk.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.util.Log
import android.view.Surface
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Base64
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.roundToInt

/** The real engine, unless it is missing or a file asks for the pretended one. See README.md. */
fun engine(context: Context): Engine? {
    val pretend = File(context.filesDir, "pretend")
    if (Core.ready && !pretend.exists()) return Core
    Pretend.listens = File(context.filesDir, "ears").exists()
    return Pretend.also { it.begin(if (pretend.exists()) pretend.readText().trim() else "") }
}

/** With the pretended engine Android never gets a file, but it is asked for its permission. */
fun installs(real: Installs, reply: (Reply) -> Unit): Installs = if (!Pretend.on) real else object : Installs by real {
    override val copy = Copy(BuildConfig.VERSION_NAME, Build.VERSION.SDK_INT, "")
    override fun room(bytes: Long, answer: (Boolean) -> Unit) = answer(Pretend.newer != "noRoom")
    override fun begin(file: String, version: String) = Pretend.install(reply)
    override fun clean() {}
}

/** With the pretended engine nobody has to speak, unless a file asks for the real speech service. */
fun ears(context: Context): Ears {
    if (Pretend.on && !Pretend.listens) return PretendEars
    return PhoneEars(context, sound(context))
}

/** The microphone, or a file in its place. */
fun sound(context: Context): () -> Sound? {
    val voice = File(context.filesDir, "voice")
    return if (voice.exists()) ({ FileSound(voice) }) else PhoneSound::open
}

/** A voice out of a file, as fast as somebody would speak, and silence after it. */
private class FileSound(file: File) : Sound {
    private val all = file.inputStream().buffered()
    private var next = System.nanoTime()
    override fun read(piece: ByteArray): Boolean {
        next += PIECE * 1_000_000L
        Thread.sleep(((next - System.nanoTime()) / 1_000_000).coerceAtLeast(0))
        piece.fill(0)
        all.read(piece)
        return true
    }

    override fun close() = all.close()
}

/** Understands what [Orders] say, first the beginning and then all of it. */
object PretendEars : Ears {
    private val main = Handler(Looper.getMainLooper())
    private var hearing: Hearing? = null
    override val there = true

    override fun begin(language: String?, hearing: Hearing) {
        Log.i("Pretend", "ears $language")
        this.hearing = hearing
        main.postDelayed({ this.hearing?.ready() }, 300)
        loud()
    }

    private fun loud() {
        main.removeCallbacksAndMessages(this)
        hearing?.loud((30..90).random() / 100f) ?: return
        main.postDelayed(::loud, this, 100)
    }

    /** `!Network` ends it with that reason. A text that ends in `…` never becomes certain. */
    fun say(text: String) = main.post {
        val now = hearing ?: return@post
        if (text.startsWith("!")) return@post now.over(Deaf.valueOf(text.drop(1)))
        now.partly(text.removeSuffix("…"))
        if (!text.endsWith("…")) main.postDelayed({
            now.certain(text)
            now.over(null)
        }, 700)
    }

    override fun finish() {
        Log.i("Pretend", "ears finish")
        main.postDelayed({ hearing?.over(null) }, 300)
    }

    override fun drop() {
        hearing = null
    }
}

/**
 * An account and PCs that are not there, for trying the pages without the
 * engine. A PC shows a window with a text field and a pointer that follow the
 * fingers. Every message goes to the log, and [Orders] decides what happens.
 */
object Pretend : Engine {
    private const val WIDTH = 2880
    private const val HEIGHT = 1800
    private const val NEWER = "2.9.0"
    private const val MANY_BYTES = 23_200_000L
    private const val DISPLAYS = """[{"id":1,"name":"Built-in screen","width":2880,"height":1800,"primary":true},""" +
        """{"id":2,"name":"Second screen","width":1920,"height":1080,"primary":false}]"""

    private val SEARCH = Box(420f, HEIGHT - 70f, 1020f, HEIGHT - 16f)

    private val thread = Handler(HandlerThread("pretend").apply { start() }.looper)
    private var listener: Listener? = null
    private var board: Board? = null
    private var shares = false

    // Only the thread touches these, except for the first answer to account().
    private var state = "out"
    private var problem: String? = null
    private var called = ""
    private var devices = listOf<Device>()
    private var asking = false

    /** How the next request for another name or for removing a device ends: ok, failed, noInternet or never. */
    var next = "ok"

    /** What there is about newer versions, or how a loading or an installation ends. See README.md. */
    @Volatile var newer = "none"

    /** What the person says goes to the real speech service of the phone. */
    var listens = false

    /** The app uses this engine and not the real one. */
    var on = false
        private set

    private val surfaces = mutableMapOf<String, Surface>()

    /** The PCs that are open and connected, and the one that the person looks at. */
    private val open = mutableSetOf<String>()
    @Volatile private var front: String? = null
    private val connected get() = front in open

    /** The time to the PC and back. */
    var ms = 24

    private var x = WIDTH / 2f
    private var y = HEIGHT / 2f
    private var down = false

    /** The phone wants to know when a click goes into a field for text. */
    private var fields = false
    private var window = Point(700f, 420f)
    private var scrolled = Point(0f, 0f)
    private var text = StringBuilder()
    private var frame = 0
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)

    /** With the name of a scene the account is there from the first moment, as after a restart. [newer] may follow. */
    fun begin(orders: String) {
        on = true
        val (scene, news) = orders.split(' ', limit = 2) + ""
        if (news.isNotEmpty()) newer = news
        if (scene.isNotEmpty()) scene(scene)
        thread.post(::draw)
    }

    override fun start(
        context: Context, folder: String, deviceName: String, machine: String, downloads: String?, tokens: Tokens, shelf: Shelf, board: Board,
        google: String?,
    ) {
        log("start $deviceName $machine $downloads $google")
        called = deviceName
        this.board = board
    }
    /** What is known about files comes again for a new page, as from the real engine. */
    override fun listen(listener: Listener?) {
        this.listener = listener
        thread.post(::post)
    }
    /** What the other phones have chosen, and whether this one takes part. */
    private val shared = mutableMapOf<String, Any>()
    private var together = true
    override fun settings() = JSONObject().put("on", together).put("all", if (together && state == "in") JSONObject(shared.toMap()) else JSONObject.NULL).toString()
    override fun keepSettings(changes: String) {
        log("keepSettings $changes")
        if (together && state == "in") share(JSONObject(changes))
    }
    override fun shareSettings(on: Boolean) {
        log("shareSettings $on")
        together = on
        raw("""{"e":"settings"}""")
    }

    /** Another phone has changed these. */
    fun share(changes: JSONObject) {
        for (name in changes.keys()) shared[name] = changes[name]
        raw("""{"e":"settings"}""")
    }
    override fun look(yes: Boolean) = log("look $yes")
    override fun refresh() {
        log("refresh")
        // Everybody answers what they answered before, one after the other.
        thread.post {
            val before = devices
            if (state != "in" || before.none { it.pc }) return@post
            devices = before.map { it.copy(here = null) }
            enter(devices, problem, true)
            answer(before.filter { it.pc && it.here != null })
        }
    }

    /** One more PC answers every second. */
    private fun answer(left: List<Device>): Unit = after(1000) {
        val next = left.firstOrNull() ?: return@after enter(devices, problem)
        enter(devices.map { if (it.id == next.id) next else it }, problem, left.size > 1)
        if (left.size > 1) answer(left.drop(1))
    }

    override fun networkChanged(other: Boolean) = log("networkChanged $other")

    override fun account(): String {
        val list = devices.map {
            JSONObject().put("id", it.id).put("name", it.name).put("platform", if (it.pc) "windows" else "android")
                .put("used", it.used ?: JSONObject.NULL).put("here", it.here?.name?.lowercase() ?: JSONObject.NULL)
                .put("seen", it.seen ?: JSONObject.NULL)
                .put("last", it.last?.let { last -> JSONObject().put("here", last.here.name.lowercase()).put("at", last.at) } ?: JSONObject.NULL)
        }
        return JSONObject().put("e", "account").put("state", state).put("email", if (state == "in") "ann@example.com" else JSONObject.NULL)
            .put("problem", problem ?: JSONObject.NULL).put("name", called).put("devices", JSONArray(list)).put("asking", asking).toString()
    }

    /** One of the scenes in README.md. */
    fun play(scene: String) = thread.post { scene(scene) }

    private fun scene(scene: String) {
        val now = System.currentTimeMillis() / 1000
        fun pc(id: Int, name: String, here: Here?, ago: Long?, seen: Long? = null): Device {
            val reached = if (here == Here.Yes || here == Here.Off) 0 else seen
            return Device("$id", name, true, ago?.let { now - it }, here, here?.let { Last(it, now) }, reached?.let { now - it })
        }
        /** Nobody has asked it since the start, but this phone still knows what it said. */
        fun Device.old(here: Here, ago: Long, reached: Long? = ago) = copy(here = null, last = Last(here, now - ago), seen = reached?.let { now - it })
        val phones = listOf(Device("8", "Ann's old phone", false, null, null), Device("9", "Tablet in the kitchen", false, null, null))
        val office = pc(1, "Office", Here.Yes, 240)
        val many = listOf(
            office, pc(2, "Laptop", Here.Off, 7_300), pc(3, "Living room", Here.No, 95_000), pc(4, "Workshop", Here.Yes, null),
            pc(5, "Kids", null, 2_000_000), pc(6, "Old laptop", Here.No, 40_000_000, 40_000_000),
        )
        val remembered = listOf(
            office.old(Here.Yes, 300), many[1].old(Here.Off, 7_300), many[2].old(Here.No, 600, 95_000), many[3].copy(here = null, last = null, seen = null),
        )
        when (scene) {
            "none" -> enter(listOf())
            "later" -> enter(listOf()).also { after(4000) { enter(listOf(office.copy(used = null))) } }
            "phones" -> enter(phones)
            "one" -> enter(listOf(office))
            "some" -> enter(many.take(3) + phones.take(1))
            "many" -> enter(many + phones)
            "long" -> enter(listOf(
                pc(1, "The very old computer of grandmother in the living room next to the window", Here.Off, 7_300),
                pc(2, "DESKTOP-9F3K2LQ7ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", Here.Yes, null),
                Device("8", "The phone of grandmother that nobody has found again since the last summer", false, null, null),
            ))
            "nine" -> enter(many + listOf(pc(7, "Studio", Here.Yes, 50_000_000), pc(10, "Music room", Here.No, null, 200_000), pc(11, "Office at home", Here.Off, null)))
            "checking" -> enter(many.map { it.copy(here = null, last = null, seen = null) }, asking = true)
            "remembered" -> enter(remembered)
            "asking" -> enter(remembered, asking = true)
            // Two are there at once. The third one needs the time that a silent PC takes.
            "silent" -> {
                enter(remembered.take(3), asking = true)
                after(700) { enter(listOf(office) + remembered.subList(1, 3), asking = true) }
                after(1500) { enter(many.take(2) + remembered[2], asking = true) }
                after(12_000) { enter(many.take(2) + many[2].copy(seen = now - 95_000)) }
            }
            "files" -> enter(many.take(4)).also { files() }
            // The office sends some to this phone.
            "comes" -> enter(many.take(4)).also { batch("1", "Boarding pass.pdf", 1, 210_000).also { giving[it]!!.put("out", false); after(1000) { bring(it) } } }
            "offline" -> enter(remembered, "noInternet")
            "fresh" -> enter(listOf(office) + remembered.drop(1), "noInternet")
            "out", "opening" -> leave(scene, null)
            else -> leave("out", scene)
        }
    }

    private fun enter(devices: List<Device>, problem: String? = null, asking: Boolean = false) {
        this.devices = devices
        this.asking = asking
        leave("in", problem)
    }

    private fun leave(state: String, problem: String?) {
        this.state = state
        this.problem = problem
        if (state != "in") {
            devices = listOf()
            asking = false
        }
        raw(account())
    }

    override fun signIn() {
        log("signIn")
        thread.post { leave("opening", null) }
        after(1500) { if (state == "opening") play("some") }
    }

    override fun signOut() {
        log("signOut")
        play("out")
    }

    override fun rename(id: String, name: String) = change(id) { all ->
        all.map { if (it.id == id) it.copy(name = name.ifEmpty { "Its own name" }) else it }
    }

    override fun remove(id: String) = change(id) { all -> all.filter { it.id != id } }

    /** The one that has no answer yet. */
    private var changing: String? = null

    override fun cancelChange() {
        log("cancelChange")
        thread.post {
            changing?.let { say("changed", "id" to it, "problem" to "cancelled") }
            changing = null
        }
    }

    private fun change(id: String, how: (List<Device>) -> List<Device>) {
        log("change $id")
        thread.post { changing = id }
        after(1200) {
            if (changing != id || next == "never") return@after
            changing = null
            if (next == "ok") enter(how(devices))
            say("changed", "id" to id, "problem" to if (next == "ok") JSONObject.NULL else next)
        }
    }

    override fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean) {
        fields = false
        log("connect $width $height $fps $sound")
        disconnect(id)
        about(id, "link", "state" to "connecting")
        thread.postDelayed({
            open += id
            about(id, "link", "state" to "connected")
            fun message(json: String) = raw("""{"e":"message","message":$json,"pc":"$id"}""")
            message("""{"t":"welcome","version":1,"name":"Office","displays":$DISPLAYS,"display":1,"files":true,"microphone":true,"door":true,"copied":true,"dark":true,"check":true,"fit":true}""")
            message("""{"t":"picture","width":1920,"height":1200}""")
            message("""{"t":"screen","state":"shown"}""")
            message(pointer())
            said = false
            message("""{"t":"helper","state":"ready"}""")
            message("""{"t":"cursor","x":${(x * EDGE / WIDTH).roundToInt()},"y":${(y * EDGE / HEIGHT).roundToInt()},"shown":true}""")
            stats(id)
        }, id.intern(), 1200) // The handler only finds the same object again.
    }

    override fun front(pc: String?) {
        log("front $pc")
        front = pc
    }

    override fun disconnect(pc: String) {
        log("disconnect $pc")
        thread.removeCallbacksAndMessages(pc.intern())
        if (open.remove(pc)) about(pc, "link", "state" to "ended", "why" to "closed")
    }

    /** Which of the PCs this is, for its colour. */
    private fun number(pc: String?) = (pc?.toIntOrNull() ?: 1) - 1

    override fun news(mine: String, sdk: Int, address: String?, key: String?) {
        log("news $mine $sdk")
        after(600) {
            when (newer) {
                "none" -> say("news", "state" to "none")
                "tooNew" -> say("news", "state" to "tooNew", "version" to NEWER)
                "offline" -> say("news", "state" to "failed", "why" to "noInternet", "loading" to false)
                else -> say("news", "state" to "there", "version" to NEWER, "size" to MANY_BYTES)
            }
        }
    }

    /** How far the present loading is, in fiftieths. */
    private var part = 0
    private var fetching = 0

    override fun fetchNews(folder: String) {
        log("fetchNews")
        thread.post { fetch(++fetching) }
    }

    /** Five seconds, or it stops on its way. */
    private fun fetch(mine: Int) {
        if (mine != fetching) return
        fun fails(why: String) = say("news", "state" to "failed", "why" to why, "loading" to true)
        fun now(state: String, vararg more: Pair<String, Any>) = say("news", "state" to state, "version" to NEWER, "bytes" to MANY_BYTES * part / 50, "size" to MANY_BYTES, *more)
        if (part == 20 && newer == "break") return fails("noInternet")
        if (part == 20 && newer == "gone") return fails("gone")
        if (part < 50) {
            now("moving")
            if (part == 20 && newer == "half") return
            part++
            return after(100) { fetch(mine) }
        }
        now("checking")
        after(1500) {
            if (mine != fetching || newer == "checking") return@after
            part = 0
            if (newer == "wrong") fails("wrong") else now("ready", "file" to "pretended")
        }
    }

    override fun stopNews(forget: Boolean) {
        log("stopNews $forget")
        thread.post {
            fetching++
            if (forget) part = 0
        }
    }

    /** What Android answers, or nothing, as if it still worked. */
    fun install(reply: (Reply) -> Unit) {
        log("install")
        val answer = when (newer) {
            "no" -> Reply.No
            "blocked" -> Reply.Failed(Fault.Blocked)
            "otherCopy" -> Reply.Failed(Fault.OtherCopy)
            "unfit" -> Reply.Failed(Fault.Unfit)
            "android" -> Reply.Failed(Fault.Android)
            else -> return
        }
        Handler(Looper.getMainLooper()).postDelayed({ reply(answer) }, 1500)
    }

    override fun microphone(pc: String, on: Boolean) {
        log("microphone $on")
        if (on) after(200) { message("""{"t":"microphone","on":true}""") }
    }

    /** Somebody speaks here all the time, once the microphone is on. */
    override fun level(microphone: Boolean) = if (microphone) (55..75).random() else if (rings > 0) (60..80).random() else 0

    /** The PC says how loud its devices are. */
    private var checking = false

    /** The test sound goes on for so many tenths of a second. */
    @Volatile private var rings = 0

    /** Whoever speaks into the phone is heard on the PC, or not. */
    @Volatile var arrives = true

    private fun check(on: Boolean) {
        val was = checking
        checking = on
        if (!on) return
        message("""{"t":"devices","speakers":[{"id":"a","name":"Speakers (Pretended)","used":true}],"microphones":[{"id":"b","name":"Cable (Pretended)","used":true}]}""")
        if (!was) measure()
    }

    private fun measure() {
        if (!checking || !connected) {
            checking = false
            return
        }
        val voice = if (arrives) (45..65).random() else 0
        message("""{"t":"levels","speaker":${if (rings > 0) (60..80).random() else 0},"microphone":$voice}""")
        if (rings > 0) rings--
        after(100, ::measure)
    }

    /** Office turns speech into text. 0 while it does not. */
    @Volatile private var turn = 0
    private var pieces = 0

    override fun dictate(pc: String, turn: Int, language: String) {
        log("dictate $pc $language")
        pieces = 0
        this.turn = turn
    }

    override fun say(turn: Int, piece: ByteArray): Boolean {
        if (++pieces == 10) log("dictate hears")
        return turn == this.turn
    }

    override fun said(turn: Int) {
        log("dictate said")
        after(300) { if (turn == this.turn) heard("!") }
    }

    /** What the PC understands, as [PretendEars.say]. Nobody dictates to it if this returns `false`. */
    fun heard(text: String): Boolean {
        val turn = turn
        if (turn == 0) return false
        fun tells(text: String, sure: Boolean, end: Boolean) =
            message(JSONObject().put("t", "speech").put("turn", turn).put("text", text).put("sure", sure).put("end", end).toString())
        if (text.startsWith("!")) {
            this.turn = 0
            tells("", sure = false, end = true)
        } else {
            tells(text.removeSuffix("…"), sure = false, end = false)
            if (!text.endsWith("…")) after(700) { tells(text, sure = true, end = false) }
        }
        return true
    }

    override fun metered(on: Boolean) = log("metered $on")

    override fun share(on: Boolean) {
        log("share $on")
        shares = on
    }

    /** The PC needs a second for a picture. */
    override fun copied(pc: String, png: ByteArray?) {
        val size = png?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }?.let { "${it.width} x ${it.height}" }
        log("copied $size")
        if (png != null) after(1000) { say("copied", "there" to (size != null)) }
    }

    /** Somebody copies a picture on the PC that is so wide and so high. */
    fun copy(size: String) = thread.post {
        val (width, height) = size.split(' ').map { it.toInt() }
        val picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.rgb(110, 231, 183)) }
        val png = ByteArrayOutputStream().also { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        log("a picture on the phone: ${shares && board?.put(png) == true}")
    }

    override fun surface(pc: String, surface: Surface?) {
        synchronized(paint) { if (surface == null) surfaces -= pc else surfaces[pc] = surface }
    }

    /** What moves, and how far it is. Only the thread touches it. */
    private val moving = mutableMapOf<String, Int>()

    override fun sendFiles(pc: String, names: Array<String>, sizes: LongArray, files: IntArray) {
        log("sendFiles ${names.size} ${sizes.sum()}")
        files.forEach { ParcelFileDescriptor.adoptFd(it).close() }
        thread.post { move("send", names.last(), names.size, sizes.sum()) }
    }

    override fun saveFiles(pc: String, offer: Int) {
        log("saveFiles $offer")
        thread.post { move("save", "report.pdf", 1, 2_100_000) }
    }

    override fun cancelFiles(pc: String, job: String) {
        log("cancelFiles $job")
        thread.post { if (moving.remove(job) != null) files(job, "report.pdf", 1, 0, 1, "failed", "cancelled") }
    }

    /** Batches for PCs that do not have to be shown, and those that are over, newest first. */
    private val giving = linkedMapOf<String, JSONObject>()
    private var given = listOf<JSONObject>()
    private var older = listOf<String>()
    private var batches = 0

    override fun giveFiles(to: String, names: Array<String>, sizes: LongArray, files: IntArray) {
        log("giveFiles $to ${names.size} ${sizes.sum()}")
        files.forEach { ParcelFileDescriptor.adoptFd(it).close() }
        thread.post { batch(to, names.singleOrNull(), names.size, sizes.sum()).also { post(); after(1000) { bring(it) } } }
    }

    override fun cancelGiving(id: String) {
        log("cancelGiving $id")
        thread.post { over(id, "cancelled") }
    }

    override fun pauseGiving(id: String, on: Boolean) {
        log("pauseGiving $id $on")
        thread.post {
            val it = giving[id] ?: return@post
            it.put("state", "waiting").put("why", if (on) "paused" else JSONObject.NULL).put("left", JSONObject.NULL)
            post()
            if (!on) after(1000) { bring(id, (it.getLong("bytes") * 25 / it.getLong("size").coerceAtLeast(1)).toInt()) }
        }
    }

    override fun giveAnyway(id: String) {
        log("giveAnyway $id")
        thread.post {
            (giving[id] ?: return@post).put("why", JSONObject.NULL)
            post()
            after(1000) { bring(id) }
        }
    }

    override fun giveAgain(id: String) {
        log("giveAgain $id")
        thread.post {
            val one = given.find { it.getString("id") == id } ?: return@post
            given -= one
            val to = one.getJSONObject("with").getString("id")
            batch(to, one.optString("name").takeIf { !one.isNull("name") }, one.getInt("files"), one.getLong("size")).also { post(); after(1000) { bring(it) } }
        }
    }

    override fun clearFiles() {
        log("clearFiles")
        thread.post {
            given = listOf()
            post()
        }
    }

    /** One that waits. */
    private fun batch(to: String, name: String?, count: Int, size: Long, why: String? = null): String {
        val id = "batch ${++batches}"
        giving[id] = JSONObject().put("id", id).put("out", true).put("with", goal(to)).put("state", "waiting").put("why", why ?: JSONObject.NULL)
            .put("name", name ?: JSONObject.NULL).put("files", count).put("nth", 0).put("bytes", 0).put("size", size)
            .put("left", JSONObject.NULL).put("direct", JSONObject.NULL)
        return id
    }

    private fun goal(to: String) = JSONObject().put("id", to).put("name", devices.find { it.id == to }?.name ?: "Office")

    /** Every batch needs five seconds. */
    private fun bring(id: String, step: Int = 0) {
        val it = giving[id]?.takeIf { it.optString("why") != "paused" } ?: return
        if (step == 25) return over(id, "done")
        val count = it.getInt("files")
        it.put("state", "moving").put("nth", 1 + count * step / 25).put("bytes", it.getLong("size") * step / 25).put("left", 5 - step / 5).put("direct", true)
        post()
        after(200) { bring(id, step + 1) }
    }

    private fun over(id: String, end: String) {
        val it = giving.remove(id) ?: return
        val past = past(id, it.getJSONObject("with").getString("id"), end, it.optString("name").takeIf { _ -> !it.isNull("name") }, it.getInt("files"), it.getLong("size"))
        given = listOf(past.put("out", it.getBoolean("out"))) + given
        post()
    }

    private fun past(id: String, to: String, end: String, name: String?, count: Int, size: Long, why: String? = null, ago: Long = 0, failed: Int = 0, first: String? = null, again: Boolean = false) =
        JSONObject().put("id", id).put("out", true).put("with", goal(to)).put("at", System.currentTimeMillis() / 1000 - ago).put("state", end).put("why", why ?: JSONObject.NULL)
            .put("name", name ?: JSONObject.NULL).put("files", count).put("size", size).put("failed", failed)
            .put("first", if (first == null) JSONObject.NULL else JSONObject().put("name", first).put("why", "changed"))
            .put("left", 0).put("again", again).put("open", false)

    private fun post() = raw(JSONObject().put("e", "post").put("jobs", JSONArray(giving.values.toList())).put("past", JSONArray(given)).put("older", JSONArray(older)).toString())

    /** Every kind of line about files. */
    private fun files() {
        giving.clear()
        given = listOf()
        older = listOf("4")
        post() // What is there at the beginning is no news.
        giving[batch("1", null, 12, 840_000_000)]!!.put("state", "moving").put("nth", 3).put("bytes", 210_000_000).put("left", 250).put("direct", true)
        batch("1", "report.pdf", 1, 2_100_000)
        batch("2", "holiday.mp4", 1, 4_300_000_000, "off")
        batch("4", null, 3, 9_000_000, "older")
        batch("3", "Backup of the studio", 4210, 400_000_000_000, "far")
        giving[batch("3", "Garden film.mp4", 1, 52_000_000_000, "paused")]!!.put("nth", 1).put("bytes", 21_000_000_000)
        giving[batch("2", null, 4210, 400_000_000_000)]!!.put("state", "reading").put("nth", 4210).put("bytes", 250_000_000_000).put("left", 1500).put("direct", true)
        given = listOf(
            past("p1", "1", "failed", "The letter to the landlord about the heating in the kitchen.docx", 1, 5_000_000, "full", again = true),
            past("p2", "1", "done", null, 12, 48_000_000, ago = 300, failed = 2, first = "budget.xlsx"),
            past("p3", "2", "done", "photo.jpg", 1, 3_400_000, ago = 4_000), past("p4", "2", "cancelled", null, 40, 90_000_000, "cancelled", 9_000),
            past("p7", "2", "done", "Boarding pass.pdf", 1, 210_000, ago = 5_000).put("out", false),
            past("p5", "1", "failed", "notes.txt", 1, 900, "closed", 90_000), past("p6", "3", "done", null, 500, 7_000_000_000, ago = 200_000),
        )
        post()
    }

    /** Files need five seconds. */
    private fun move(job: String, name: String, count: Int, size: Long, step: Int = 0) {
        if (step > 0 && job !in moving) return
        moving[job] = step
        files(job, name, count, size * step / 25, size, if (step == 25) "done" else "moving")
        if (step == 25) moving -= job else after(200) { move(job, name, count, size, step + 1) }
    }

    private fun files(job: String, name: String, count: Int, bytes: Long, size: Long, state: String, why: String? = null) = say(
        "files", "job" to job, "state" to state, "name" to name, "nth" to count, "count" to count, "bytes" to bytes,
        "size" to size, "why" to (why ?: JSONObject.NULL),
    )

    override fun send(pc: String, message: String) {
        log(message)
        if (number(pc) > 0) log("to $pc $message")
        val said = JSONObject(message)
        thread.post {
            when (said.getString("t")) {
                "display" -> {
                    val one = said.getInt("id") == 1
                    message("""{"t":"displays","displays":$DISPLAYS,"display":${if (one) 1 else 2}}""")
                    message(if (one) """{"t":"picture","width":1920,"height":1200}""" else """{"t":"picture","width":1920,"height":1080}""")
                }
                "helper" -> order(said.getJSONObject("order"))
                "input" -> input(said.getJSONObject("event"))
                "fields" -> fields = said.getBoolean("on")
                "check" -> check(said.getBoolean("on"))
                "chime" -> rings = 15
                "cable" -> after(15000) { message("""{"t":"cable","state":"ready"}""") }
                "fit" -> fit(said)
                "dark" -> message("""{"t":"dark","on":${said.getBoolean("on")}}""")
            }
        }
    }

    /** Like a PC with a usual monitor. */
    private fun fit(said: JSONObject) {
        // Somebody can see this one.
        if (said.optBoolean("unseen")) return
        if (!said.getBoolean("on")) {
            message("""{"t":"fit","on":false}""")
            return message("""{"t":"picture","width":1920,"height":1200}""")
        }
        val upright = said.getInt("width") < said.getInt("height")
        val room = said.getInt("width").toFloat() / said.getInt("height")
        val all = listOf(1920 to 1440, 1920 to 1080, 1600 to 1200, 1280 to 1024, 1280 to 720).map { (w, h) -> if (upright) h to w else w to h }
        val best = said.optJSONArray("size")?.let { it.getInt(0) to it.getInt(1) } ?: all.minBy { (w, h) -> abs(ln(w.toFloat() / h / room)) }
        val sizes = all.joinToString(",") { (w, h) -> "[$w,$h]" }
        message("""{"t":"fit","on":true,"size":[${best.first},${best.second}],"scale":${said.optInt("scale", 175)},"sizes":[$sizes],"scales":[100,125,150,175,200]}""")
        message("""{"t":"picture","width":${best.first},"height":${best.second}}""")
    }

    private val steps = listOf(
        "step" to "Clicks", "step" to "Types “Letter.txt”", "step" to "Presses Enter",
        "helper" to "The letter is open now. Shall I send it to Ada?", "step" to "This cost about 4 US cents.",
    )
    private var step = 0
    private var working = false

    /** Somebody has said something to the helper. */
    private var said = false

    private fun helper(state: String) {
        working = state == "working"
        message("""{"t":"helper","state":"$state"}""")
    }

    private fun line(who: String, text: String) {
        message(JSONObject().put("t", "helperLine").put("who", who).put("text", text).put("first", !said).toString())
        said = true
    }

    private fun order(it: JSONObject) {
        val kind = it.getString("k")
        if (kind == "say") line("person", it.getString("text"))
        if (kind == "stop") step = 0
        helper(if (kind == "stop") "ready" else "working")
        if (kind != "stop") after(1500, ::work)
    }

    /** The helper needs some time for a step, and it always does the same. */
    private fun work() {
        if (!working) return
        steps[step].let { (who, text) -> line(who, text) }
        step = (step + 1) % steps.size
        if (step == 0) helper("ready") else after(1500, ::work)
    }

    private fun input(it: JSONObject) {
        val before = Point(x, y)
        if (working && it.getString("k") in listOf("button", "key", "wheel", "text")) helper("paused")
        when (it.getString("k")) {
            "move" -> {
                x = it.getInt("x") * WIDTH / EDGE.toFloat()
                y = it.getInt("y") * HEIGHT / EDGE.toFloat()
            }
            "nudge" -> {
                x = (x + it.getInt("dx")).coerceIn(0f, WIDTH - 1f)
                y = (y + it.getInt("dy")).coerceIn(0f, HEIGHT - 1f)
            }
            "button" -> {
                down = it.getBoolean("down")
                if (down && it.getString("button") == "left") field()
            }
            "wheel" -> scrolled += Point(it.getInt("dx").toFloat(), it.getInt("dy").toFloat())
            "text" -> text.append(it.getString("text"))
            "key" -> if (it.getBoolean("down")) when (it.getInt("vk")) {
                Vk.BACKSPACE -> if (text.isNotEmpty()) text.setLength(text.offsetByCodePoints(text.length, -1))
                Vk.ENTER -> text.append('\n')
                Vk.SPACE -> text.append(' ')
            }
            "release" -> down = false
        }
        if (down && Point(x, y) != before) window += Point(x, y) - before
        if (Point(x, y) != before) follow()
    }

    /** The window has a page of text, and the bar at the bottom a line for searching. A real PC needs a moment to find out. */
    private fun field() {
        val page = Box(window.x, window.y + 70, window.x + 1400, window.y + 900)
        val hit = listOf(page, SEARCH).find { x in it.left..it.right && y in it.top..it.bottom } ?: return
        if (!fields) return
        fun part(at: Float, size: Int) = (at * EDGE / size).roundToInt().coerceIn(0, EDGE)
        val area = """{"left":${part(hit.left, WIDTH)},"top":${part(hit.top, HEIGHT)},"right":${part(hit.right, WIDTH)},"bottom":${part(hit.bottom, HEIGHT)}}"""
        after(90) { message("""{"t":"field","at":0,"area":$area}""") }
    }

    private fun follow() = message("""{"t":"cursor","x":${(x * EDGE / WIDTH).roundToInt()},"y":${(y * EDGE / HEIGHT).roundToInt()},"shown":true}""")

    private fun stats(pc: String) {
        about(pc, "stats", "fps" to 30, "ms" to ms, "direct" to true, "kbps" to 6000)
        thread.postDelayed({ stats(pc) }, pc.intern(), 1000)
    }

    /** A white arrow with a black edge. */
    private fun pointer(): String {
        val side = 48
        val rgba = ByteArray(side * side * 4)
        for (row in 0 until 40) for (column in 0..row * 2 / 3) {
            if (row > 30 && column > 40 - row) continue
            val edge = column < 3 || column > row * 2 / 3 - 3 || row > 27 && column > 36 - row
            val at = (row * side + column) * 4
            val light = (if (edge) 0 else 255).toByte()
            rgba[at] = light
            rgba[at + 1] = light
            rgba[at + 2] = light
            rgba[at + 3] = -1
        }
        return """{"t":"cursorShape","width":$side,"height":$side,"hotX":0,"hotY":0,"rgba":"${Base64.getEncoder().encodeToString(rgba)}"}"""
    }

    private fun draw() {
        thread.postDelayed(::draw, 40)
        if (!connected) return
        synchronized(paint) {
            // The faster way would still draw when the surface is already gone, and the virtual phone crashes then.
            val canvas = runCatching { surfaces[front]?.takeIf { it.isValid }?.lockCanvas(null) }.getOrNull() ?: return
            try {
                canvas.scale(canvas.width / WIDTH.toFloat(), canvas.height / HEIGHT.toFloat())
                desktop(canvas)
            } finally {
                runCatching { surfaces[front]?.unlockCanvasAndPost(canvas) }
            }
        }
    }

    private fun desktop(canvas: Canvas) {
        frame++
        val pc = number(front)
        canvas.drawColor(listOf(Color.rgb(24, 58, 96), Color.rgb(96, 40, 40), Color.rgb(30, 84, 50), Color.rgb(80, 50, 110))[pc.mod(4)])
        paint.textSize = 40f
        for (column in 0 until WIDTH step 240) for (line in 0 until HEIGHT step 240) {
            box(canvas, column + 8f, line + 8f, 224f, 224f, Color.argb(30, 255, 255, 255))
            paint.color = Color.rgb(140, 170, 205)
            canvas.drawText("${'A' + column / 240}${line / 240 + 1}", column + 24f, line + 60f, paint)
        }
        box(canvas, 0f, HEIGHT - 80f, WIDTH.toFloat(), 80f, Color.rgb(20, 24, 32))
        box(canvas, SEARCH.left, SEARCH.top, SEARCH.width, SEARCH.height, Color.rgb(70, 78, 92))
        box(canvas, (frame * 12 % WIDTH).toFloat(), HEIGHT - 12f, 160f, 12f, Color.rgb(110, 231, 183))
        box(canvas, window.x, window.y, 1400f, 900f, Color.rgb(250, 250, 250))
        box(canvas, window.x, window.y, 1400f, 70f, if (down) Color.rgb(90, 130, 220) else Color.rgb(215, 220, 230))
        paint.color = Color.BLACK
        canvas.drawText("Untitled  ${scrolled.x.toInt()} ${scrolled.y.toInt()}", window.x + 24f, window.y + 48f, paint)
        paint.textSize = 52f
        text.lines().takeLast(11).forEachIndexed { n, line -> canvas.drawText(line, window.x + 40f, window.y + 150f + n * 70, paint) }
    }

    private fun box(canvas: Canvas, left: Float, top: Float, width: Float, height: Float, color: Int) {
        paint.color = color
        canvas.drawRect(left, top, left + width, top + height, paint)
    }

    private fun after(milliseconds: Long, work: () -> Unit) = thread.postDelayed({ work() }, this, milliseconds).let {}

    private fun say(event: String, vararg fields: Pair<String, Any>) =
        raw(JSONObject().put("e", event).apply { fields.forEach { (name, value) -> put(name, value) } }.toString())

    /** The same for one of the PCs that are open. */
    private fun about(pc: String, event: String, vararg fields: Pair<String, Any>) = say(event, *fields, "pc" to pc)

    private fun message(json: String) = raw("""{"e":"message","message":$json}""")

    /** What does not say which PC it is about comes from the one in front. */
    fun raw(json: String) {
        val all = JSONObject(json)
        if (!all.has("pc")) front?.let { all.put("pc", it) }
        listener?.onEvent("$all")
    }

    private fun log(what: String) {
        Log.i("Pretend", what)
    }
}

/** Only for `adb shell`, see README.md. */
class Orders : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        intent.getStringExtra("scene")?.let(Pretend::play)
        intent.getStringExtra("next")?.let { Pretend.next = it }
        intent.getStringExtra("newer")?.let { Pretend.newer = it }
        intent.getStringExtra("person")?.let { File(context.filesDir, "person").writeText(it) }
        intent.getStringExtra("event")?.let(Pretend::raw)
        intent.getStringExtra("copy")?.let(Pretend::copy)
        intent.getStringExtra("settings")?.let { Pretend.share(JSONObject(it)) }
        intent.getStringExtra("speak")?.let { if (!Pretend.heard(it)) PretendEars.say(it) }
        intent.getStringExtra("arrives")?.let { Pretend.arrives = it == "yes" }
        intent.getStringExtra("ms")?.let { Pretend.ms = it.toInt() }
        intent.getStringExtra("type")?.let(PretendKeyboard::write)
    }
}
