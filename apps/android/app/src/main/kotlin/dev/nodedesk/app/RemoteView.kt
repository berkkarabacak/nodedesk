package dev.nodedesk.app

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.Build
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.max
import kotlin.math.roundToInt

/** The place of a click stays this far away from the edges, in dp. */
private const val MARGIN = 56

/** The longer side of the pointer, in dp. */
private const val POINTER = 24

/** The screen of the PC. It shows the picture and the pointer and takes fingers, mouse, keys and text. */
@SuppressLint("ViewConstructor") // It is only made in code.
class RemoteView(context: Context, private val model: Model, private val remote: Remote) :
    ViewGroup(context), SurfaceHolder.Callback {
    private val dp = resources.displayMetrics.density
    private val viewport = Viewport()
    private val out = Outbox(model::send)
    private val gestures = Gestures(viewport, out, dp, ViewConfiguration.getLongPressTimeout().toLong(), ::buzz, ::place)
    private val real = RealKeys()
    private val picture = SurfaceView(context)
    val keys = ExtraKeys(out)
    val writer = Writer(this, keys)

    /** The phone's keyboard and the extra keys are open. */
    var typing by mutableStateOf(false)
        private set

    /** Where the round button is, in pixels. */
    var button = Box(0f, 0f, 0f, 0f)
        set(place) {
            field = place
            look()
        }

    /** The pointer that a finger moves is below the round button. */
    var hidden by mutableStateOf(false)
        private set

    /** The next tap is a right click. */
    var rightNext by mutableStateOf(false)
        private set

    private var insets = Box(0f, 0f, 0f, 0f)
    private var covered = 0f
    private var buttons = 0
    private var ticking = false
    private val tick = Runnable {
        ticking = false
        if (gestures.tick(SystemClock.uptimeMillis())) keepTicking()
    }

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
        remote.changed = ::changed
        changed()
    }

    // The picture

    override fun surfaceCreated(holder: SurfaceHolder) = model.surface(holder.surface)
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
    override fun surfaceDestroyed(holder: SurfaceHolder) = model.surface(null)

    /** The camera takes `insets` from the edges, the keyboard covers the lowest `covered` pixels. */
    fun room(insets: Box, covered: Float) {
        val smaller = covered > this.covered
        this.insets = insets
        this.covered = covered
        fit()
        if (smaller && viewport.reveal(gestures.clickX, gestures.clickY, MARGIN * dp)) place()
    }

    private fun fit() {
        val whole = Box(insets.left, insets.top, width - insets.right, height - insets.bottom)
        viewport.room(whole, whole.copy(bottom = minOf(whole.bottom, height - covered)))
        place()
    }

    private fun changed() {
        remote.displays.find { it.id == remote.display }?.let { viewport.screen(it.width, it.height) }
        remote.picture?.let { viewport.picture(it.width, it.height) }
        val cursor = remote.cursor
        val moves = cursor.x != gestures.pointerX || cursor.y != gestures.pointerY
        gestures.pointer(cursor.x, cursor.y)
        if (moves && gestures.touchpad) viewport.reveal(cursor.x, cursor.y, MARGIN * dp)
        place()
    }

    /** Moves the picture to where the viewport has it. */
    private fun place() {
        if (picture.width != wide || picture.height != high) requestLayout()
        picture.scaleX = viewport.zoom
        picture.scaleY = viewport.zoom
        picture.translationX = viewport.left
        picture.translationY = viewport.top
        look()
        invalidate()
    }

    private fun look() {
        hidden = gestures.touchpad && pointer()?.meets(button) == true
    }

    /** Where the pointer of the PC is on the phone. */
    private fun pointer(): Box? {
        val shape = remote.shape?.takeIf { remote.cursor.shown } ?: return null
        // With the touchpad it must be easy to see. Otherwise the finger shows the place.
        val size = viewport.pointer(max(shape.width, shape.height), POINTER * dp, gestures.touchpad)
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

    /** These came down on something that is above or below the picture. */
    private val elsewhere = mutableSetOf<Int>()

    /**
     * The finger that comes down in the present event does so on the picture itself. Android tells the picture about
     * all fingers once one of them is on it, also about one on the round button.
     */
    var lands = false

    fun touchpad(on: Boolean) {
        gestures.touchpad = on
        cancel()
        changed()
    }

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
        val action = event.actionMasked
        // Movements must not wait for the next picture of the phone.
        if (action == MotionEvent.ACTION_DOWN) requestUnbufferedDispatch(event)
        if (action == MotionEvent.ACTION_DOWN) elsewhere.clear()
        if (action == MotionEvent.ACTION_CANCEL) cancel()
        if (action == MotionEvent.ACTION_POINTER_DOWN && (!lands || event.getY(event.actionIndex) > height - covered))
            elsewhere += event.getPointerId(event.actionIndex)
        val lifted = when (action) {
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> event.actionIndex..event.actionIndex
            MotionEvent.ACTION_CANCEL -> 0 until event.pointerCount
            else -> IntRange.EMPTY
        }
        val fingers = (0 until event.pointerCount).filter { it !in lifted && event.getPointerId(it) !in elsewhere }
        elsewhere -= lifted.map(event::getPointerId).toSet()
        // Android collects the movements between two pictures of the phone.
        for (n in 0 until event.historySize) gestures.touch(
            event.getHistoricalEventTime(n),
            fingers.associate { event.getPointerId(it) to Point(event.getHistoricalX(it, n), event.getHistoricalY(it, n)) },
        )
        gestures.touch(event.eventTime, fingers.associate { event.getPointerId(it) to Point(event.getX(it), event.getY(it)) })
        keepTicking()
        return true
    }

    private fun keepTicking() {
        if (ticking) return
        ticking = true
        postOnAnimation(tick)
    }

    private fun buzz() {
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    }

    /** Something came in between. Nothing stays pressed on the PC. */
    private fun letGo() {
        gestures.cancel()
        keys.held.clear()
        buttons = 0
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
        ticking = false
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
        val inside = viewport.contains(Point(event.x, event.y))
        // Beside the picture the PC's pointer waits at the edge.
        if (viewport.width > 0) out.move(event.eventTime, viewport.pcX(event.x), viewport.pcY(event.y))
        val down = if (event.actionMasked == MotionEvent.ACTION_CANCEL) 0 else event.buttonState
        for ((bit, button) in BUTTONS) {
            val pressed = down and bit != 0
            // Beside the picture nothing may be clicked by accident.
            if (pressed != (buttons and bit != 0) && (inside || !pressed)) {
                buttons = buttons xor bit
                out.press(button, pressed)
            }
        }
        keepTicking()
        return true
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (!isMouse(event)) return super.onGenericMotionEvent(event)
        // Android reports these also for clicks on what lies above the picture. A click on the picture came as a touch already.
        val click = event.actionMasked == MotionEvent.ACTION_BUTTON_PRESS || event.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE
        if (click && buttons == 0) return false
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
        if (typing == on) return
        typing = on
        writer.forget()
        requestFocus()
        val keyboard = context.getSystemService(InputMethodManager::class.java)
        keyboard.restartInput(this)
        if (on) keyboard.showSoftInput(this, 0) else {
            keyboard.hideSoftInputFromWindow(windowToken, 0)
            keys.free()
        }
    }

    /** The person has written something for the phone itself. From now on the keys are for the PC again. */
    fun takeKeys() {
        requestFocus()
        context.getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(windowToken, 0)
    }

    override fun onCheckIsTextEditor() = typing
    override fun onCreateInputConnection(info: EditorInfo): InputConnection? = if (typing) writer.connect(info) else null

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val shortcut = event.isCtrlPressed || event.isMetaPressed || event.metaState and KeyEvent.META_ALT_LEFT_ON != 0
        val steps = real.press(keyCode, event.unicodeChar, shortcut) ?: return super.onKeyDown(keyCode, event)
        writer.forget()
        keys.write(steps)
        return true
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        keys.write(real.lift(keyCode) ?: return super.onKeyUp(keyCode, event))
        return true
    }

    private companion object {
        val BUTTONS = listOf(
            MotionEvent.BUTTON_PRIMARY to Button.Left,
            MotionEvent.BUTTON_SECONDARY to Button.Right,
            MotionEvent.BUTTON_TERTIARY to Button.Middle,
        )
    }
}
