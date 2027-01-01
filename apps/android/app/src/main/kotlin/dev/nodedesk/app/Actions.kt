package dev.nodedesk.app

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes

// What a person can put on the fingers, into the toolbar and into the key row. The names of all of these are saved on
// phones, so an old one keeps its name.

/** What a gesture can do: an [Action], a shortcut that the person has made, or going to a PC. */
sealed interface Deed {
    /** The name that is saved. */
    val saved: String

    /** The name that people read. */
    val called: Words
}

/** What can stand beside the round button: a [Tool], a shortcut that the person has made, or a PC to go to. */
sealed interface Knob {
    val saved: String
    val called: Words
}

/** Shows the open PCs. It is there by itself as soon as there are several, so nobody has to choose it. */
data object Others : Knob {
    override val saved = ""
    override val called = Words(R.string.open_pcs)
}

/** Goes to a certain PC of the person, and connects to it if it is not open. */
data class ToPc(val id: String, val name: String) : Deed, Knob {
    /** The name may change, the id does not. */
    override val saved get() = "Pc:$id"
    override val called get() = Words(R.string.to_pc, name)
}

/** What everybody can put on a gesture. */
enum class Action(@param:StringRes val title: Int) : Deed {
    RightClick(R.string.right_click),
    MiddleClick(R.string.act_middle),
    DoubleClick(R.string.act_double),
    Keyboard(R.string.act_keyboard),
    Menu(R.string.act_menu),
    LastWindow(R.string.act_last),
    AllWindows(R.string.act_all),
    NextDesktop(R.string.act_next),
    PreviousDesktop(R.string.act_previous),
    Desktop(R.string.act_desktop),
    Start(R.string.act_start),
    TaskManager(R.string.act_tasks),
    Copy(R.string.act_copy),
    Paste(R.string.act_paste),
    Undo(R.string.act_undo),
    Esc(R.string.act_esc),
    Enter(R.string.act_enter),
    Back(R.string.act_back),
    Fill(R.string.act_fill),
    Microphone(R.string.act_microphone),
    Talk(R.string.talk),
    NextPc(R.string.act_next_pc),
    PreviousPc(R.string.act_previous_pc),
    OpenPcs(R.string.act_open_pcs),

    /** Only for two fingers that move to the side. */
    Sideways(R.string.act_sideways),
    Nothing(R.string.act_nothing),
    ;

    override val saved get() = name
    override val called get() = Words(title)
}

/** The gestures that can get another action. A tap and the movement of one finger are always the same. */
enum class Gesture(@param:StringRes val title: Int, val first: Action) {
    Hold(R.string.gesture_hold, Action.RightClick),
    TwoTap(R.string.gesture_two, Action.RightClick),
    TwoLeft(R.string.gesture_two_left, Action.Sideways),
    TwoRight(R.string.gesture_two_right, Action.Sideways),
    ThreeTap(R.string.gesture_three, Action.MiddleClick),

    /** What is on the PC follows the fingers, as on a laptop: the next desktop comes from the right. */
    Left(R.string.gesture_left, Action.NextDesktop),
    Right(R.string.gesture_right, Action.PreviousDesktop),
    Up(R.string.gesture_up, Action.AllWindows),

    /** Some phones take a picture of their screen then. */
    Down(R.string.gesture_down, Action.Nothing),
    ;

    fun takes(deed: Deed) = deed != Action.Sideways || first == Action.Sideways
}

/** What every gesture does at first, on the picture and on the touchpad. */
val FIRST = Gesture.entries.associateWith { it.first }

/** What can stand in the bar below the picture. The button for the menu is always its last one. */
enum class Tool(@param:DrawableRes val symbol: Int, @param:StringRes val title: Int) : Knob {
    Keyboard(R.drawable.ic_keyboard, R.string.keyboard),
    RightClick(R.drawable.ic_right_click, R.string.right_click),
    Mode(R.drawable.ic_touch, R.string.tool_mode),

    /** Without a helper on the PC this is the button for pasting. */
    Helper(R.drawable.ic_helper, R.string.tool_helper),
    Paste(R.drawable.ic_paste, R.string.paste),
    Files(R.drawable.ic_files, R.string.files),
    Fill(R.drawable.ic_fill, R.string.fill),
    Sound(R.drawable.ic_sound_on, R.string.sound),

    /** If the programs on the PC cannot hear the phone, this is the button for [Talk]. */
    Microphone(R.drawable.ic_speak, R.string.microphone),
    Talk(R.drawable.ic_talk, R.string.talk),
    Settings(R.drawable.ic_settings, R.string.settings),
    ;

    override val saved get() = name
    override val called get() = Words(title)
}

val FIRST_TOOLS = listOf(Tool.Keyboard, Tool.RightClick, Tool.Mode, Tool.Helper)

/**
 * What can stand beside the round button, besides the shortcuts that the person has made. The bar has these too, so they
 * are one tap away in both positions of the phone.
 */
val SHORTCUTS = listOf(Tool.Keyboard, Tool.Talk, Tool.Microphone, Tool.RightClick, Tool.Settings, Tool.Fill, Tool.Paste)
val FIRST_SHORTCUTS = listOf(Tool.Keyboard, Tool.Talk, Tool.Microphone)

/** More of them would cover too much of the picture. */
const val MOST_SHORTCUTS = 4

/** Puts one of them so many places further to the end, or to the start. */
fun <T> List<T>.moved(one: T, by: Int): List<T> {
    val from = indexOf(one)
    val to = from + by
    if (from < 0 || to !in indices) return this
    return toMutableList().apply { add(to, removeAt(from)) }
}

/** Extra keys of the row above the phone's keyboard, in the order in which they stand there. */
enum class Extra(@param:StringRes val short: Int, @param:StringRes val long: Int, vararg val vks: Int) {
    Esc(R.string.key_esc, R.string.key_esc_long, Vk.ESC),
    Tab(R.string.key_tab, R.string.key_tab, Vk.TAB),
    Ctrl(R.string.key_ctrl, R.string.key_ctrl_long, Vk.CTRL),
    Alt(R.string.key_alt, R.string.key_alt_long, Vk.ALT),
    Shift(R.string.key_shift, R.string.key_shift_long, Vk.SHIFT),
    Win(R.string.key_win, R.string.key_win_long, Vk.WIN),

    /** All four. */
    Arrows(R.string.keys_arrows, R.string.keys_arrows),
    Enter(R.string.key_enter, R.string.key_enter, Vk.ENTER),
    Copy(R.string.key_copy, R.string.key_copy_long, Vk.CTRL, 'C'.code),
    Cut(R.string.key_cut, R.string.key_cut_long, Vk.CTRL, 'X'.code),
    Paste(R.string.key_paste, R.string.key_paste_long, Vk.CTRL, 'V'.code),
    Undo(R.string.key_undo, R.string.key_undo_long, Vk.CTRL, 'Z'.code),
    All(R.string.key_all, R.string.key_all_long, Vk.CTRL, 'A'.code),
    Save(R.string.key_save, R.string.key_save_long, Vk.CTRL, 'S'.code),
    LastWindow(R.string.key_switch, R.string.key_switch_long, Vk.ALT, Vk.TAB),
    Desktop(R.string.key_desktop, R.string.key_desktop_long, Vk.WIN, 'D'.code),
    Delete(R.string.key_delete, R.string.key_delete_long, Vk.DELETE),
    Insert(R.string.key_insert, R.string.key_insert_long, Vk.INSERT),
    Home(R.string.key_home, R.string.key_home, Vk.HOME),
    End(R.string.key_end, R.string.key_end, Vk.END),
    PageUp(R.string.key_page_up, R.string.key_page_up_long, Vk.PAGE_UP),
    PageDown(R.string.key_page_down, R.string.key_page_down_long, Vk.PAGE_DOWN),
    Print(R.string.key_print, R.string.key_print_long, Vk.PRINT),
    Menu(R.string.key_menu, R.string.key_menu_long, Vk.MENU),

    /** All twelve. */
    F(R.string.keys_f, R.string.keys_f),
    ;

    /** It stays down until the next key. */
    val held get() = this in setOf(Ctrl, Alt, Shift, Win)
}

/** The others can be added in the settings. */
val FIRST_EXTRAS = Extra.entries.toSet() - setOf(Extra.Enter, Extra.Cut, Extra.All, Extra.Save, Extra.Insert, Extra.Print, Extra.Menu)
