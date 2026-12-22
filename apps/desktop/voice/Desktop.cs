// Local Windows accessibility actions. Speech is matched to fixed phrases.
// No dictation, keyboard injection, shell input, clipboard or remote transport.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Automation;
using System.Windows.Forms;

namespace NodeDeskVoice
{
    internal sealed class Desktop
    {
        internal static readonly string[] Commands = {
            "open browser", "open notepad", "open calculator", "open settings", "open files",
            "time", "battery", "volume up", "volume down", "play pause", "where am i",
            "list windows", "more windows", "switch one", "switch two", "switch three",
            "switch four", "switch five", "read selection", "list controls", "more controls",
            "choose one", "choose two", "choose three", "choose four", "choose five",
            "confirm", "cancel"
        };

        private static readonly string[] Numbers = { "one", "two", "three", "four", "five" };
        private static readonly int OwnId = Process.GetCurrentProcess().Id;
        private const string Changed = "The controls changed. Say computer list controls.";
        private const string Restricted = "Voice control is unavailable in this window.";
        private const string NoSelection = "I couldn't read a text selection here.";
        private const RegexOptions MatchOptions = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
        private static readonly Regex Sensitive = new Regex(
            @"password|passcode|credential|verification|two.factor|one.time|authenticat|security|sign.?in|log.?in|unlock|\bpin\b|private.key|wallet|credit.card|checkout|billing|payment|banking|transfer.money|purchase|authorize|delete|remove|reset|shutdown|shut.down|command.prompt|powershell|terminal|administrator|confirm|permission|allow.access|save.changes|task.manager|registry.editor|remote.desktop.connection|windows.defender|microphone|camera|screen.sharing", MatchOptions);

        // Only simple navigation targets are voice-activatable. Never interpret
        // a name from a website or application as an instruction or argument.
        private static readonly Regex Navigation = new Regex(
            @"\A(home|back|go back|forward|go forward|reload|refresh|refresh page|reload page|new tab|next tab|previous tab|next page|previous page|go to previous page|go to next page|scroll up|scroll down|zoom in|zoom out|zoom to fit|actual size|full screen|exit full screen|search|find|find on page|menu|main menu|navigation menu|open menu|more options|show more|show less|help|contents|table of contents|play|pause|play pause|volume up|volume down|expand|collapse|go up|up one level|inbox|favorites|bookmarks)( \((ctrl|alt)\+(left|right|t|f|r|tab)\))?\z", MatchOptions);

        private delegate bool EnumProc(IntPtr hwnd, IntPtr data);
        [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc proc, IntPtr data);
        [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] private static extern IntPtr GetShellWindow();
        [DllImport("user32.dll")] private static extern IntPtr GetWindow(IntPtr hwnd, uint command);
        [DllImport("user32.dll")] private static extern bool IsWindowEnabled(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern bool ShowWindowAsync(IntPtr hwnd, int command);
        [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int count);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr hwnd, StringBuilder text, int count);
        [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(IntPtr hwnd, uint attribute, out int value, uint size);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);

        private sealed class Window
        {
            internal IntPtr Handle;
            internal string Title;
            internal int Pid;

            internal bool Same(Window other)
            {
                return other != null && Handle == other.Handle && Pid == other.Pid && Title == other.Title;
            }
        }

        private sealed class Choice
        {
            internal AutomationElement Element;
            internal string Name;
            internal int[] Id;
        }

        private List<Window> windows = new List<Window>();
        private List<Choice> controls = new List<Choice>();
        private int windowOffset, controlOffset;
        private Window owner;
        private Choice pending;
        private readonly Stopwatch deadline = new Stopwatch();

        private static string Spoken(string text, int limit)
        {
            if (String.IsNullOrEmpty(text)) return "";
            text = Regex.Replace(text, @"[\s\p{C}]+", " ").Trim();
            if (text.Length <= limit) return text;
            if (Char.IsHighSurrogate(text[limit - 1])) limit--;
            return text.Substring(0, limit) + "...";
        }

        private static bool BlockedProcess(string process, string windowClass)
        {
            return windowClass == "#32770" || windowClass == "ConsoleWindowClass" ||
                windowClass == "CASCADIA_HOSTING_WINDOW_CLASS" || windowClass == "Credential Dialog Xaml Host" ||
                Regex.IsMatch(process, @"\A(cmd|conhost|powershell|pwsh|powershell_ise|WindowsTerminal|OpenConsole|mintty|wsl|regedit|Taskmgr|mmc|CredentialUIBroker|consent|LogonUI|SecurityHealthSystray|SecHealthUI|keepass.*|1password|bitwarden|mstsc|msrdc|moonlight)\z", MatchOptions);
        }

        private static Window Inspect(IntPtr hwnd)
        {
            int pid, cloaked;
            if (hwnd == IntPtr.Zero || !IsWindowVisible(hwnd) || !IsWindowEnabled(hwnd) ||
                GetWindowThreadProcessId(hwnd, out pid) == 0 || pid == OwnId ||
                (DwmGetWindowAttribute(hwnd, 14, out cloaked, 4) == 0 && cloaked != 0)) return null;
            IntPtr parent = GetWindow(hwnd, 4); // GW_OWNER. A disabled owner indicates a modal dialog.
            if (parent != IntPtr.Zero && !IsWindowEnabled(parent)) return null;
            var title = new StringBuilder(512);
            var kind = new StringBuilder(128);
            if (GetWindowText(hwnd, title, title.Capacity) <= 0 || title.Length >= title.Capacity - 1 ||
                GetClassName(hwnd, kind, kind.Capacity) == 0 || Sensitive.IsMatch(title.ToString())) return null;
            try
            {
                using (var process = Process.GetProcessById(pid))
                    if (BlockedProcess(process.ProcessName, kind.ToString())) return null;
            }
            catch (Exception) { return null; }
            return new Window { Handle = hwnd, Pid = pid, Title = title.ToString() };
        }

        private static Window Active()
        {
            return Inspect(GetForegroundWindow());
        }

        private static int Number(string phrase, string prefix)
        {
            if (phrase == null || !phrase.StartsWith(prefix, StringComparison.Ordinal)) return -1;
            return Array.IndexOf(Numbers, phrase.Substring(prefix.Length));
        }

        private static string Launch(string path, string label)
        {
            using (Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })) { }
            return "Opening " + label + ".";
        }

        private static string Media(int action, string response)
        {
            IntPtr shell = GetShellWindow(), ignored;
            // WM_APPCOMMAND directed to the Windows shell, with a fixed media action.
            if (shell == IntPtr.Zero || SendMessageTimeout(shell, 0x0319, shell,
                new IntPtr(action << 16), 2, 750, out ignored) == IntPtr.Zero)
                return "Media control is unavailable.";
            return response;
        }

        private static string Battery()
        {
            PowerStatus status = SystemInformation.PowerStatus;
            if (status.BatteryChargeStatus == BatteryChargeStatus.Unknown ||
                (status.BatteryChargeStatus & BatteryChargeStatus.NoSystemBattery) != 0 ||
                status.BatteryLifePercent < 0 || status.BatteryLifePercent > 1)
                return "Battery status is unavailable.";
            return "Battery " + Math.Round(status.BatteryLifePercent * 100) + " percent." +
                (status.PowerLineStatus == PowerLineStatus.Online ? " Plugged in." : "");
        }

        private string ListWindows(bool more)
        {
            if (!more) {
                windows.Clear();
                windowOffset = 0;
                EnumWindows(delegate(IntPtr hwnd, IntPtr data) {
                    Window item = Inspect(hwnd);
                    if (item != null && item.Title != "Program Manager") windows.Add(item);
                    return windows.Count < 50;
                }, IntPtr.Zero);
            }
            else if (windowOffset + 5 >= windows.Count) return "No more windows.";
            else windowOffset += 5;
            if (windows.Count == 0) return "No available windows.";
            var message = new StringBuilder();
            for (int i = 0; i < 5 && windowOffset + i < windows.Count; i++)
                message.Append(Numbers[i]).Append(", ").Append(Spoken(windows[windowOffset + i].Title, 52)).Append(". ");
            return message + "Say computer switch followed by a number." +
                (windowOffset + 5 < windows.Count ? " Or, computer more windows." : "");
        }

        private string SwitchWindow(int index)
        {
            if (index < 0 || windowOffset + index >= windows.Count) return "Say computer list windows first.";
            Window target = windows[windowOffset + index];
            if (!target.Same(Inspect(target.Handle))) return "That window changed. Say computer list windows.";
            if (IsIconic(target.Handle)) ShowWindowAsync(target.Handle, 9);
            if (!SetForegroundWindow(target.Handle) || GetForegroundWindow() != target.Handle)
                return "Windows did not allow me to switch.";
            owner = null;
            controls.Clear();
            return "Switched to " + Spoken(target.Title, 65);
        }

        // Check ancestry each time. A new modal, password control, permission
        // prompt, another app or a detached element invalidates the target.
        private static bool Within(Window window, AutomationElement element)
        {
            if (window == null || !window.Same(Active())) return false;
            for (int depth = 0; depth < 40 && element != null; depth++)
            {
                var info = element.Current;
                if (info.IsPassword || !info.IsEnabled || info.ProcessId != window.Pid) return false;
                if (info.ControlType == ControlType.Window) {
                    object modal;
                    if (element.TryGetCurrentPattern(WindowPattern.Pattern, out modal) && ((WindowPattern)modal).Current.IsModal)
                        return false;
                }
                if (new IntPtr(info.NativeWindowHandle) == window.Handle) return true;
                if (info.ControlType == ControlType.Pane || info.ControlType == ControlType.Group ||
                    info.ControlType == ControlType.Window || info.ControlType == ControlType.Document)
                {
                    string name = info.Name;
                    if (name != null && (name.Length > 1024 || Sensitive.IsMatch(name))) return false;
                }
                element = TreeWalker.RawViewWalker.GetParent(element);
            }
            return false;
        }

        private static string ReadSelection()
        {
            Window window = Active();
            if (window == null) return NoSelection;
            AutomationElement focused = AutomationElement.FocusedElement;
            if (focused == null || !Within(window, focused) || focused.Current.IsOffscreen) return NoSelection;
            object pattern;
            if (!focused.TryGetCurrentPattern(TextPattern.Pattern, out pattern)) return NoSelection;
            var ranges = ((TextPattern)pattern).GetSelection();
            if (ranges == null || ranges.Length == 0 || !focused.Current.HasKeyboardFocus) return NoSelection;
            string text = Spoken(ranges[0].GetText(241), 240);
            if (text.Length == 0 || Sensitive.IsMatch(text) || !Within(window, focused) ||
                !focused.Current.HasKeyboardFocus) return NoSelection;
            return "Selected text. " + text;
        }

        private static bool Actionable(string label)
        {
            return !String.IsNullOrWhiteSpace(label) && label.Length <= 72 &&
                Navigation.IsMatch(label) && !Sensitive.IsMatch(label);
        }

        private static InvokePattern Target(AutomationElement element, string label, Window window)
        {
            var info = element.Current;
            if (info.IsOffscreen || !info.IsEnabled || info.IsPassword ||
                (info.ControlType != ControlType.Button && info.ControlType != ControlType.Hyperlink) ||
                !Actionable(label) || info.Name != label || !Within(window, element)) return null;
            object pattern;
            return element.TryGetCurrentPattern(InvokePattern.Pattern, out pattern) ? (InvokePattern)pattern : null;
        }

        private string ListControls(bool more)
        {
            if (more)
            {
                if (owner == null || !owner.Same(Active())) return Changed;
                if (controlOffset + 5 >= controls.Count) return "No more navigation controls.";
                controlOffset += 5;
            }
            else
            {
                owner = Active();
                controls.Clear();
                controlOffset = 0;
                if (owner == null) return Restricted;
                var walk = TreeWalker.ControlViewWalker;
                var queue = new Queue<AutomationElement>();
                queue.Enqueue(AutomationElement.FromHandle(owner.Handle));
                var watch = Stopwatch.StartNew();
                // Bound work on large documents. Never walk the whole desktop.
                int budget = 220;
                while (queue.Count != 0 && controls.Count < 25 && watch.ElapsedMilliseconds < 1800)
                {
                    var current = queue.Dequeue();
                    var info = current.Current;
                    if (info.IsPassword || !info.IsEnabled || info.ProcessId != owner.Pid) continue;
                    if ((info.ControlType == ControlType.Button || info.ControlType == ControlType.Hyperlink) &&
                        !info.IsOffscreen)
                    {
                        string label = info.Name;
                        if (Actionable(label) && Target(current, label, owner) != null)
                            controls.Add(new Choice { Element = current, Name = label, Id = current.GetRuntimeId() });
                    }
                    if (budget <= 0) continue;
                    for (var child = walk.GetFirstChild(current); child != null && budget > 0 &&
                        watch.ElapsedMilliseconds < 1800; child = walk.GetNextSibling(child))
                    {
                        queue.Enqueue(child);
                        budget--;
                    }
                }
            }
            if (!owner.Same(Active())) return Changed;
            if (controls.Count == 0) return "No supported navigation controls found here.";
            var message = new StringBuilder();
            for (int i = 0; i < 5 && controlOffset + i < controls.Count; i++)
                message.Append(Numbers[i]).Append(", ").Append(controls[controlOffset + i].Name).Append(". ");
            return message + "Say computer choose followed by a number." +
                (controlOffset + 5 < controls.Count ? " Or, computer more controls." : "");
        }

        private string Choose(int index)
        {
            if (index < 0 || controlOffset + index >= controls.Count) return "Say computer list controls first.";
            Choice item = controls[controlOffset + index];
            if (owner == null || Target(item.Element, item.Name, owner) == null ||
                !Automation.Compare(item.Id, item.Element.GetRuntimeId()) || !owner.Same(Active())) return Changed;
            pending = item;
            deadline.Restart();
            return "Activate " + item.Name + "? Say computer confirm, or computer cancel.";
        }

        private string Confirm(Choice item)
        {
            if (item == null || owner == null || deadline.ElapsedMilliseconds >= 10000) return "Nothing to confirm.";
            InvokePattern action = Target(item.Element, item.Name, owner);
            if (action == null || !Automation.Compare(item.Id, item.Element.GetRuntimeId()) ||
                !owner.Same(Active()) || deadline.ElapsedMilliseconds >= 10000) return Changed;
            action.Invoke();
            controls.Clear();
            owner = null;
            return "Activated " + item.Name + ".";
        }

        internal string Execute(string cmd)
        {
            Choice previous = pending;
            pending = null;
            try
            {
                int index = Number(cmd, "switch ");
                if (index >= 0) return SwitchWindow(index);
                index = Number(cmd, "choose ");
                if (index >= 0) return Choose(index);
                switch (cmd)
                {
                    case "open browser": return Launch("https://www.google.com/", "your browser");
                    case "open settings": return Launch("ms-settings:", "settings");
                    case "open notepad": return Launch(Path.Combine(Environment.SystemDirectory, "notepad.exe"), "notepad");
                    case "open calculator": return Launch(Path.Combine(Environment.SystemDirectory, "calc.exe"), "calculator");
                    case "open files": return Launch(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), "explorer.exe"), "file explorer");
                    case "time": return "It is " + DateTime.Now.ToString("h:mm tt", CultureInfo.InvariantCulture) + ".";
                    case "battery": return Battery();
                    case "volume up": return Media(10, "Volume up.");
                    case "volume down": return Media(9, "Volume down.");
                    case "play pause": return Media(14, "Play or pause requested.");
                    case "where am i":
                        Window active = Active();
                        return active == null ? Restricted : "Current window. " + Spoken(active.Title, 72);
                    case "read selection": return ReadSelection();
                    case "list windows": return ListWindows(false);
                    case "more windows": return ListWindows(true);
                    case "list controls": return ListControls(false);
                    case "more controls": return ListControls(true);
                    case "confirm": return Confirm(previous);
                    case "cancel": return "Cancelled.";
                    default: return null;
                }
            }
            catch (Exception)
            {
                pending = null;
                controls.Clear();
                owner = null;
                return "That action is unavailable. Try again.";
            }
        }

        internal static void SelfTest()
        {
            var desktop = new Desktop();
            if (desktop.Execute("open browser extra") != null || desktop.Execute("open command prompt") != null ||
                desktop.Execute("switch six") != null || desktop.Execute("choose 1") != null ||
                desktop.Execute("confirm") != "Nothing to confirm." || Number("switch five", "switch ") != 4)
                throw new InvalidOperationException("Voice command boundary failed.");
            desktop.pending = new Choice();
            desktop.Execute("cancel");
            if (desktop.pending != null || desktop.Execute("confirm") != "Nothing to confirm.")
                throw new InvalidOperationException("Cancellation did not clear approval.");
            foreach (string name in new[] { "Delete", "Transfer", "Run", "Buy", "Transfer money", "Sign in", "Allow", "Unmute", "Home\nPay", "Home - delete" })
                if (Actionable(name)) throw new InvalidOperationException("Unsafe control label.");
            if (!Actionable("Back") || !Actionable("New tab (Ctrl+T)") || !BlockedProcess("powershell", "") ||
                !BlockedProcess("explorer", "#32770") || !Sensitive.IsMatch("Windows Security") ||
                Spoken("word\nword", 9) != "word word")
                throw new InvalidOperationException("Voice navigation safety check failed.");
        }
    }
}
