package dev.nodedesk.app

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.PointerIcon
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.max
import kotlin.math.roundToInt

/** So much of what is around a field for text can be seen too, in dp. */
private const val AROUND = 12f

/** So long, in milliseconds, the buttons on the picture are hard to see after the pointer has moved below them. */
private const val LOOKS = 2_000L

/** The small picture of a PC is so wide, and so many milliseconds are enough for it. */
private const val SMALL = 480
private const val PATIENCE = 100L

/** The screen of the PC. It shows the picture and the pointer and takes fingers, mouse, keys and text. */
@SuppressLint("ViewConstructor") // It is only made in code.
class RemoteView(context: Context, private val model: Model, private val remote: Remote) :
    ViewGroup(context), SurfaceHolder.Callback {
    private val dp = resources.displayMetrics.density
    private val viewport = Viewport().also { it.fills = model.choices.fills }
    private val out = Outbox { model.send(it, remote) }
    private val gestures = Gestures(viewport, out, dp, ::buzz, ::place)
    private val fields = Fields()
    private val real = RealKeys()
    private val picture = SurfaceView(context)
    val keys = ExtraKeys(out)
    val writer = Writer(this, keys, real)

    /** A keyboard and the extra keys are open: that of the phone, or the see-through one. */
    var typing by mutableStateOf(false)
        private set

    /** The see-through keyboard is open. It belongs to the page, so Android has no part in it. */
    var own by mutableStateOf(false)
        private set

    /** The keyboard opened by itself, and Android may have refused it. */
    var byItself = false
        private set

    /** How often the keyboard was asked for. */
    var asks by mutableIntStateOf(0)
        private set

    /** Nothing else is open that the keyboard would get in the way of. */
    var free = true

    /** Does what the person has chosen for a gesture and what the picture itself cannot do. */
    var others: (Action) -> Unit = {}

    /** There is room for the bar below the picture. */
    var bar by mutableStateOf(false)
        private set

    /** There is also room for the name of the PC above it. */
    var named by mutableStateOf(false)
        private set

    /** The person has zoomed in, so that "Whole picture" makes sense. */
    var enlarged by mutableStateOf(false)
        private set

    /** Where the whole picture is, in pixels. Zoomed in, much of it is outside of the phone. */
    var area by mutableStateOf(Box(0f, 0f, 0f, 0f))
        private set

    private var pointerSize = PointerSize.Medium.dp

    /** Where the person types, in pixels, see [Viewport.typed]. The buttons on the picture leave it free. */
    var typed by mutableStateOf(emptyList<Box>())
        private set

    /** Where the round button is, with its shortcuts, in pixels. */
    var button = Box(0f, 0f, 0f, 0f)
        set(place) {
            field = place
            look()
        }

    /** The pointer that a finger moves is below the round button or its shortcuts, and has just moved. */
    var hidden by mutableStateOf(false)
        private set
    private var under: Box? = null
    private val seen = Runnable { hidden = false }

    /** The next tap is a right click. */
    var rightNext by mutableStateOf(false)
        private set

    /** The phone is half open and stands like a small laptop. So much of the lower edge is for the keys and the touchpad, in pixels. */
    var lap by mutableIntStateOf(0)
        private set

    /** What the person has chosen for the picture. Below the fold every finger moves the pointer. */
    private var pad = false
    private var choices = model.choices

    private var insets = Box(0f, 0f, 0f, 0f)
    private var covered = 0f

    /** How much of the lower edge the see-through keyboard lies on. */
    private var over = 0f
    private val buttons = MouseButtons()
    private var ticking = false
    private val tick = Runnable {
        ticking = false
        if (gestures.tick(SystemClock.uptimeMillis())) keepTicking()
    }

    private val noticed = ::changed
    private var shape: Shape? = null
    private var arrow: Bitmap? = null
    private val smooth = Paint(Paint.FILTER_BITMAP_FLAG)

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        defaultFocusHighlightEnabled = false
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        contentDescription = context.getString(R.string.screen_of, remote.name)
        addView(picture)
        picture.holder.addCallback(this)
        out.clicked = {
            keys.free()
            writer.forget()
            rightNext = gestures.rightNext
        }
        gestures.act = ::act
        gestures.tapped = fields::tapped
        gestures.noticed = { if (it == Did.Move || it == Did.Zoom) fields.moved() }
        remote.changed = noticed
        remote.field = ::field
        changed()
    }

    /** How the person wants everything. It counts at once. */
    fun choose(choices: Choices) {
        gestures.feel = choices.feel
        this.choices = choices
        gestures.actions = choices.actions(gestures.touchpad)
        pointerSize = choices.pointerSize.dp
        if (viewport.fills != choices.fills) {
            viewport.fills = choices.fills
            fill(choices.fills)
        }
        place()
    }

    // The picture

    override fun surfaceCreated(holder: SurfaceHolder) = model.surface(remote, holder.surface)
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
    override fun surfaceDestroyed(holder: SurfaceHolder) = model.surface(remote, null)

    /**
     * The camera takes `insets` from the edges, the keyboard covers the lowest `covered` pixels. The see-through one lies
     * `over` the picture, and only the bar makes room for it.
     */
    fun room(insets: Box, covered: Float, over: Float) {
        val smaller = covered > this.covered
        this.insets = insets
        this.covered = covered
        this.over = over
        fit()
        // The keyboard rises in many steps. Nothing else that covers the picture may pull it away.
        if (smaller && typing && fields.follows) showField()
    }

    /** The place that the person types into stays above the keyboard. Through the see-through one it can be seen anyway. */
    private fun showField() {
        if (own) return arrange()
        val area = fields.area
        val (x, y) = gestures.clickX to gestures.clickY
        val moves = if (area == null) viewport.reveal(x, y, MARGIN * dp) else viewport.reveal(area, x, y, AROUND * dp, MARGIN * dp)
        if (moves) place()
        arrange()
    }

    /** The picture fills the phone's screen, or all of it can be seen. */
    fun fill(on: Boolean) {
        // On the touchpad the person looks at the pointer.
        if (!on) viewport.whole()
        else if (gestures.touchpad) viewport.fill(viewport.xOf(gestures.pointerX), viewport.yOf(gestures.pointerY))
        else viewport.fill()
        place()
        arrange()
    }

    /** Decides about the bar and what stays free. Never while fingers are down: nothing may appear or disappear below them. */
    private fun arrange() {
        val free = (viewport.below - over) / dp
        bar = height > width && standing(bar, free)
        named = bar && both(named, free)
        enlarged = viewport.enlarged
        mark()
    }

    private fun mark() {
        typed = if (typing) viewport.typed(fields.area, gestures.clickX, gestures.clickY, AROUND * dp, dp) else emptyList()
    }

    private fun fit() {
        val whole = Box(insets.left, insets.top, width - insets.right, height - insets.bottom)
        viewport.room(whole, whole.copy(bottom = minOf(whole.bottom, height - covered)))
        lookAgain()
        place()
        arrange()
    }

    private fun changed() {
        remote.displays.find { it.id == remote.display }?.let { viewport.screen(it.width, it.height) }
        val another = remote.picture?.let { viewport.picture(it.width, it.height) } == true
        gestures.pointer(remote.cursor.x, remote.cursor.y)
        lookAgain()
        place()
        // Another picture or another screen.
        val shown = remote.picture to remote.display
        if (shown != this.shown) {
            // With another quality the field is still where it was.
            if (another || shown.second != this.shown?.second) fields.forget()
            this.shown = shown
            arrange()
        }
    }

    private var shown: Pair<Event.Picture?, Long>? = null

    /** Where the person looked before going to another PC. */
    private var before = remote.place

    private fun lookAgain() {
        if (before?.let(viewport::back) == true) before = null
    }

    /**
     * Keeps a small picture of the PC for its card and then goes on. The screen of the phone waits for it only for a
     * moment, because it is not worth more.
     */
    fun keep(then: () -> Unit) {
        remote.place = viewport.place ?: remote.place
        var gone = false
        val go = Runnable {
            if (!gone) then()
            gone = true
        }
        val shape = remote.picture?.takeIf { remote.usable && picture.holder.surface.isValid } ?: return go.run()
        val small = Bitmap.createBitmap(SMALL, (SMALL * shape.height / shape.width).coerceIn(1, 2 * SMALL), Bitmap.Config.ARGB_8888)
        val main = Handler(Looper.getMainLooper())
        runCatching {
            PixelCopy.request(picture, small, { if (it == PixelCopy.SUCCESS) remote.small = small; go.run() }, main)
        }.onFailure { return go.run() }
        main.postDelayed(go, PATIENCE)
    }

    /** Moves the picture to where the viewport has it. */
    private fun place() {
        if (picture.width != wide || picture.height != high) requestLayout()
        picture.scaleX = viewport.zoom
        picture.scaleY = viewport.zoom
        picture.translationX = viewport.left
        picture.translationY = viewport.top
        area = viewport.run { Box(left, top, left + width * zoom, top + height * zoom) }
        look()
        invalidate()
    }

    private fun look() {
        val now = pointer()?.takeIf { gestures.touchpad && it.meets(button) }
        if (now == under) return
        under = now
        hidden = now != null
        removeCallbacks(seen)
        if (now != null) postDelayed(seen, LOOKS)
    }

    /** Where the pointer of the PC is on the phone. */
    private fun pointer(): Box? {
        val shape = remote.shape?.takeIf { remote.cursor.shown } ?: return null
        // With the touchpad it must be easy to see. Otherwise the finger shows the place.
        val size = viewport.pointer(max(shape.width, shape.height), pointerSize * dp, gestures.touchpad)
        val left = viewport.xOf(remote.cursor.x) - shape.hotX * size
        val top = viewport.yOf(remote.cursor.y) - shape.hotY * size
        return Box(left, top, left + shape.width * size, top + shape.height * size)
    }

    // Before the first picture the size is not known, but the engine can already use the surface.
    private val wide get() = if (viewport.width > 0) viewport.width.roundToInt() else width
    private val high get() = if (viewport.height > 0) viewport.height.roundToInt() else height

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), MeasureSpec.getSize(heightMeasureSpec))
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        if (changed) fit()
        picture.measure(
            MeasureSpec.makeMeasureSpec(wide, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(high, MeasureSpec.EXACTLY),
        )
        picture.pivotX = 0f
        picture.pivotY = 0f
        picture.layout(0, 0, wide, high)
    }

    override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        val shape = remote.shape ?: return
        val place = pointer() ?: return
        if (shape !== this.shape) {
            this.shape = shape
            arrow = Bitmap.createBitmap(shape.colors, shape.width, shape.height, Bitmap.Config.ARGB_8888)
        }
        arrow?.let { canvas.drawBitmap(it, null, RectF(place.left, place.top, place.right, place.bottom), smooth) }
    }

    // Fingers

    private val landed = Landed()

    /** The finger that comes down in the present event does so on the picture itself. */
    var lands = false

    /** The page brings the events itself, see [besides]. */
    private var direct = false

    /**
     * A finger is on a button already when another one comes down on the picture. Android then gives the picture nothing at
     * all, because it wants the first finger. So the page asks here before every event, and the picture takes what it lacks.
     */
    fun besides(event: MotionEvent) {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> direct = false
            MotionEvent.ACTION_POINTER_DOWN -> if (landed.none) direct = true
            MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {}
            else -> return
        }
        if (direct) onTouchEvent(event)
    }

    override fun dispatchTouchEvent(event: MotionEvent) = direct || super.dispatchTouchEvent(event)

    fun touchpad(on: Boolean) {
        pad = on
        mode(on)
    }

    fun lap(high: Int) {
        if (lap == high) return
        lap = high
        mode(pad)
        // The phone's keyboard would lie on the touchpad, and NodeDesk's own one is only solid there.
        if (typing) type(false)
    }

    private fun mode(on: Boolean) {
        if (gestures.touchpad == on) return
        gestures.touchpad = on
        gestures.actions = choices.actions(on)
        cancel()
        changed()
    }

    /** A touch of anything on this page. Whoever does something else already does not want the keyboard any more. */
    fun touched() = fields.touched()

    fun rightNext(on: Boolean) {
        rightNext = on
        gestures.rightNext = on
    }

    /** The PC lets go of the buttons, but not of the held keys. The key row still shows them. */
    private fun cancel() {
        gestures.cancel()
        keys.again()
    }

    @SuppressLint("ClickableViewAccessibility") // A click needs a place on the PC.
    override fun onTouchEvent(event: MotionEvent): Boolean {
        requestFocus()
        if (isMouse(event)) return mouse(event)
        val at = event.actionIndex
        val finger = event.getPointerId(at)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                // Movements must not wait for the next picture of the phone.
                requestUnbufferedDispatch(event)
                lost()
                if (lap > 0) mode(pad || event.y > height - lap)
                landed.down(finger, true)
                touched()
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                landed.down(finger, lands && (lap > 0 || event.getY(at) <= height - covered))
                touched()
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> landed.up(finger)
            MotionEvent.ACTION_CANCEL -> {
                // This can be about the mouse too, but Android does not say so.
                buttons.clear()
                cancel()
                lost()
                return true
            }
        }
        val fingers = (0 until event.pointerCount).filter { event.getPointerId(it) in landed }
        // Android collects the movements between two pictures of the phone.
        for (n in 0 until event.historySize) gestures.touch(
            event.getHistoricalEventTime(n),
            fingers.associate { event.getPointerId(it) to Point(event.getHistoricalX(it, n), event.getHistoricalY(it, n)) },
        )
        gestures.touch(event.eventTime, fingers.associate { event.getPointerId(it) to Point(event.getX(it), event.getY(it)) })
        // A finger that rests on a button may be the last one to leave.
        if (landed.none) arrange()
        keepTicking()
        return true
    }

    /** The system has taken the fingers away. It does not always say so to a view, and nothing may stay pressed. */
    fun lost() {
        if (landed.none) return
        landed.clear()
        cancel()
        gestures.touch(SystemClock.uptimeMillis(), emptyMap())
        arrange()
        keepTicking()
    }

    private fun keepTicking() {
        if (ticking) return
        ticking = true
        postOnAnimation(tick)
    }

    private fun buzz() {
        if (model.choices.vibration) performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    }

    /** What the person has chosen for a gesture, or a shortcut that has a button. */
    fun act(deed: Deed) {
        if (deed == Action.Fill) return fill(!viewport.enlarged)
        writer.forget()
        if (!keys.act(deed) && deed is Action) others(deed)
    }

    /** Types what the person has said. */
    fun say(text: String) {
        writer.forget()
        out.text(text)
    }

    /** The PC says that the last tap went into a field for text. */
    private fun field(area: Area?) {
        val wait = fields.answer(SystemClock.uptimeMillis(), area) ?: return
        postDelayed(::openForField, wait)
    }

    private fun openForField() {
        if (!fields.due(SystemClock.uptimeMillis())) return
        if (typing && !fields.closing) {
            fields.follow()
            return showField()
        }
        val real = resources.configuration.run {
            keyboard == Configuration.KEYBOARD_QWERTY && hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
        }
        if (real || !free || !hasWindowFocus() || !remote.usable || !model.choices.opens) return
        type(true)
        byItself = !own
    }

    /** Something lies over the whole picture and gets the keys and the fingers. */
    var behind = false
        private set

    fun behind(on: Boolean) {
        behind = on
        if (on) {
            type(false)
            letGo()
            clearFocus()
        }
        isFocusable = !on
        isFocusableInTouchMode = !on
        covered(on)
        if (!on) requestFocus()
    }

    /** A card lies over the picture and everything on it. Screen readers only find the card. */
    fun covered(on: Boolean) {
        importantForAccessibility = if (on) IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS else IMPORTANT_FOR_ACCESSIBILITY_AUTO
    }

    /** Something came in between. Nothing stays pressed on the PC. */
    private fun letGo() {
        gestures.cancel()
        keys.held.clear()
        real.leave()
        writer.settle()
        buttons.clear()
    }

    /** The helper's field has the keys now, for example. */
    override fun onFocusChanged(gainFocus: Boolean, direction: Int, previouslyFocusedRect: Rect?) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        if (gainFocus) return
        keys.write(real.leave())
        writer.settle()
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (!hasWindowFocus) letGo()
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        super.onSizeChanged(width, height, oldWidth, oldHeight)
        if (oldWidth > 0) letGo()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        requestFocus()
    }

    override fun onDetachedFromWindow() {
        letGo()
        removeCallbacks(tick)
        removeCallbacks(seen)
        ticking = false
        remote.place = viewport.place ?: remote.place
        if (remote.changed === noticed) remote.changed = {}
        super.onDetachedFromWindow()
    }

    // A mouse

    /** Two fingers on a real touchpad arrive as fingers. */
    private fun isMouse(event: MotionEvent) = event.isFromSource(InputDevice.SOURCE_MOUSE) &&
        (Build.VERSION.SDK_INT < 34 || event.classification < MotionEvent.CLASSIFICATION_TWO_FINGER_SWIPE)

    /** When the mouse was last on the picture itself. */
    private var mouseAt = 0L

    private fun mouse(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_HOVER_EXIT) mouseAt = event.eventTime
        val (x, y) = viewport.pcX(event.x) to viewport.pcY(event.y)
        // Beside the picture the PC's pointer waits at the edge.
        if (viewport.width > 0) out.move(event.eventTime, x, y)
        val down = if (event.actionMasked == MotionEvent.ACTION_CANCEL) 0 else event.buttonState
        for ((bit, pressed) in buttons.change(down, viewport.contains(Point(event.x, event.y)), BUTTONS.keys)) {
            val button = BUTTONS.getValue(bit)
            if (pressed && button == Button.Left) {
                // The person types there, and no longer where a finger tapped before.
                gestures.clickedAt(x, y)
                fields.forget()
            }
            out.press(button, pressed)
        }
        keepTicking()
        return true
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (!isMouse(event)) return super.onGenericMotionEvent(event)
        // Android reports these also for clicks on what lies above the picture. A click on the picture came as a touch already.
        val click = event.actionMasked == MotionEvent.ACTION_BUTTON_PRESS || event.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE
        if (click && buttons.held == 0) return false
        if (event.actionMasked != MotionEvent.ACTION_SCROLL) return mouse(event)
        val turn = Point(event.getAxisValue(MotionEvent.AXIS_HSCROLL), event.getAxisValue(MotionEvent.AXIS_VSCROLL))
        out.wheel(event.eventTime, turn * 120f)
        keepTicking()
        return true
    }

    override fun onResolvePointerIcon(event: MotionEvent, pointerIndex: Int): PointerIcon? =
        // Android asks right after the same event, also if the mouse is on something above the picture.
        if (remote.shape != null && event.eventTime == mouseAt && viewport.contains(Point(event.x, event.y)))
            PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL) // The one of the PC is there.
        else super.onResolvePointerIcon(event, pointerIndex)

    // Keyboards

    fun type(on: Boolean) {
        byItself = false
        // Android has closed it, but the page still waits whether it stays closed.
        val back = on && fields.closing
        if (!on) fields.closed()
        if (typing == on && !back) return
        if (on) fields.asked(SystemClock.uptimeMillis())
        typing = on
        own = on && (model.choices.keyboard == KeyboardKind.SeeThrough || lap > 0 && resources.configuration.locales[0].latin())
        mark()
        writer.forget()
        requestFocus()
        val keyboard = context.getSystemService(InputMethodManager::class.java)
        keyboard.restartInput(this)
        if (on && !own) {
            asks++
            ask()
        } else keyboard.hideSoftInputFromWindow(windowToken, 0)
        if (own) fields.opened(SystemClock.uptimeMillis()) // It is there at once.
        if (!on) keys.drop()
    }

    fun turnKeyboard() = type(!typing || fields.closing)

    /** The log has no word of what is typed. It explains a keyboard that did not come. */
    private fun ask() {
        val taken = context.getSystemService(InputMethodManager::class.java).showSoftInput(this, 0)
        Log.i("NodeDesk", if (taken) "The keyboard was asked for." else "Android does not show the keyboard now.")
    }

    /** It is not there yet. Nobody else would ask a second time. */
    fun askAgain() {
        if (typing && !fields.closing) ask()
    }

    /** It never came. */
    fun giveUp() {
        Log.i("NodeDesk", "The keyboard did not come.")
        type(false)
    }

    /** The phone's keyboard can be seen now, or not any more. Returns how long to wait for [closed] then. */
    fun keyboard(there: Boolean): Long {
        val now = SystemClock.uptimeMillis()
        if (there) fields.opened(now)?.let { Log.i("NodeDesk", "The keyboard came after $it ms.") }
        return if (!there && typing && !own) fields.closes(now) else 0
    }

    /** It did not come back. Whoever has asked for it since then still gets it, and so does whoever changes to another one. */
    fun closed() {
        if (typing && fields.closing && !writer.changing) type(false)
    }

    /** The person has written something for the phone itself. From now on the keys are for the PC again. */
    fun takeKeys() {
        requestFocus()
        context.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(windowToken, 0)
    }

    override fun onCheckIsTextEditor() = typing && !own
    override fun onCreateInputConnection(info: EditorInfo): InputConnection? {
        writer.letGo()
        return if (typing && !own) writer.connect(info) else null
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        keys.write(real.press(keyCode, event.unicodeChar, event.shortcut) ?: return super.onKeyDown(keyCode, event))
        if (!KeyEvent.isModifierKey(keyCode)) writer.pressed()
        return true
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        keys.write(real.lift(keyCode) ?: return super.onKeyUp(keyCode, event))
        writer.settle()
        return true
    }

    private companion object {
        val BUTTONS = mapOf(
            MotionEvent.BUTTON_PRIMARY to Button.Left,
            MotionEvent.BUTTON_SECONDARY to Button.Right,
            MotionEvent.BUTTON_TERTIARY to Button.Middle,
        )
    }
}
