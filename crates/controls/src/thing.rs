//! What a program says about a thing on the screen: what kind of thing it is, and what people read on it. NodeDesk
//! wants to know that before an AI that never asks the person first presses something.
//!
//! [`crate::field`] never asks for a name, and this does. So it looks only at the one thing that such an AI is about to
//! use, and only while the person has such an AI at work. The name goes to the person. What is in a field stays here, and
//! nothing of it gets into the log.

use crate::field::{Eyes, TERMINALS};
use crate::front::class_is;
use crate::win::{RealPixels, Screen};
use crate::{Kind, Thing};
use std::thread::sleep;
use std::time::Duration;
use windows::core::{Interface, Result, BSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, POINT};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, WindowFromPoint, GA_ROOT};

/// How long a program may take for one answer.
const DEADLINE: Duration = Duration::from_millis(500);
/// A browser describes a page only after the first question, and needs a moment for it.
const AGAIN: [Duration; 3] = [Duration::from_millis(150), Duration::from_millis(300), Duration::from_millis(500)];
/// So many things further out the button around a word can be.
const OUT: usize = 4;
/// What is made with a browser, which is much more than the browsers.
const BROWSER: &str = "Chrome";
/// The browsers themselves. In the same kind of field, the menu of Windows and the folders take commands.
const BROWSERS: [&str; 6] = ["msedge.exe", "chrome.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"];
/// More windows for commands. These say what they are well enough for [`crate::field`].
const COMMANDS: [&str; 3] = ["CASCADIA_HOSTING_WINDOW_CLASS", "PuTTY", "org.wezfurlong.wezterm"];

const WHAT: [UIA_PROPERTY_ID; 13] = [
    UIA_ControlTypePropertyId,
    UIA_NamePropertyId,
    UIA_FrameworkIdPropertyId,
    UIA_IsPasswordPropertyId,
    UIA_IsExpandCollapsePatternAvailablePropertyId,
    UIA_ExpandCollapseExpandCollapseStatePropertyId,
    UIA_IsInvokePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId,
    UIA_ValueValuePropertyId,
    UIA_ValueIsReadOnlyPropertyId,
    UIA_IsTextEditPatternAvailablePropertyId,
    UIA_IsTextPatternAvailablePropertyId,
    UIA_ProcessIdPropertyId,
];

/// The answer of a program, as it is.
#[derive(Debug, Clone, Default)]
struct Said {
    control: i32,
    name: String,
    browser: bool,
    secret: bool,
    /// It can be opened and closed.
    opens: bool,
    /// A browser says so about everything that a script waits for.
    invokes: bool,
    /// What is in it, and for a link where it leads.
    value: String,
    /// `None` if it does not say.
    readonly: Option<bool>,
    text_edit: bool,
    text: bool,
    /// The number of the program.
    program: u32,
}

impl Said {
    /// `None` if this is only a part of something, such as the word on a button.
    // These are the names that Windows has for them.
    #[allow(non_upper_case_globals)]
    fn kind(&self) -> Option<Kind> {
        let opens = if self.opens { Kind::Opens } else { Kind::Button };
        Some(match UIA_CONTROLTYPE_ID(self.control) {
            UIA_ButtonControlTypeId | UIA_MenuItemControlTypeId => opens,
            UIA_SplitButtonControlTypeId | UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId | UIA_SliderControlTypeId
            | UIA_SpinnerControlTypeId => Kind::Button,
            UIA_HyperlinkControlTypeId => Kind::Link,
            // The name of a file in a folder is a field too, but one that only shows something.
            UIA_EditControlTypeId if self.readonly == Some(true) => return None,
            UIA_EditControlTypeId => Kind::Field,
            UIA_ComboBoxControlTypeId if self.text_edit || self.text => Kind::Field,
            UIA_ComboBoxControlTypeId => Kind::Opens,
            UIA_DocumentControlTypeId if self.text_edit && self.readonly != Some(true) => Kind::Field,
            // A line of a list on a page for which a script waits is a button in truth.
            UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId | UIA_TabItemControlTypeId
                if self.browser && self.invokes => Kind::Button,
            UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId | UIA_TabItemControlTypeId
            | UIA_ListControlTypeId | UIA_TreeControlTypeId | UIA_TabControlTypeId | UIA_DataGridControlTypeId
            | UIA_HeaderControlTypeId | UIA_HeaderItemControlTypeId => Kind::Item,
            UIA_ScrollBarControlTypeId => Kind::Bar,
            UIA_TextControlTypeId | UIA_ImageControlTypeId if self.invokes => Kind::Button,
            // The handle can belong to a bar for scrolling or to a slider.
            UIA_TextControlTypeId | UIA_ImageControlTypeId | UIA_ThumbControlTypeId => return None,
            _ => Kind::Other,
        })
    }

    /// `browses`: the program is a browser.
    fn thing(self, kind: Kind, browses: bool) -> Thing {
        // Some editors for programmers have a window for commands inside, and name it like this.
        let commands = kind == Kind::Field && self.browser && !browses && self.name.to_lowercase().starts_with("terminal");
        let tells = kind == Kind::Link || (kind == Kind::Field && browses && !self.secret);
        let address = if tells { self.value } else { String::new() };
        Thing { kind: if commands { Kind::Commands } else { kind }, name: self.name, address, secret: self.secret }
    }
}

struct Asker {
    automation: IUIAutomation,
    request: IUIAutomationCacheRequest,
    outwards: IUIAutomationTreeWalker,
}

impl Asker {
    fn new() -> Result<Self> {
        // SAFETY: the usual beginning. Without the deadlines nobody is ever asked.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let settings: IUIAutomation2 = automation.cast()?;
            settings.SetAutoSetFocus(false)?;
            settings.SetConnectionTimeout(DEADLINE.as_millis() as u32)?;
            settings.SetTransactionTimeout(DEADLINE.as_millis() as u32)?;
            let request = automation.CreateCacheRequest()?;
            request.SetAutomationElementMode(AutomationElementMode_Full)?;
            for id in WHAT {
                request.AddProperty(id)?;
            }
            let outwards = automation.ControlViewWalker()?;
            Ok(Self { automation, request, outwards })
        }
    }

    fn read(&self, element: &IUIAutomationElement) -> Said {
        let words = |id| read::<BSTR>(element, id).unwrap_or_default().to_string();
        let yes = |id| read::<bool>(element, id).unwrap_or(false);
        let state = read::<i32>(element, UIA_ExpandCollapseExpandCollapseStatePropertyId);
        Said {
            control: read(element, UIA_ControlTypePropertyId).unwrap_or_default(),
            name: words(UIA_NamePropertyId),
            browser: words(UIA_FrameworkIdPropertyId) == BROWSER,
            secret: yes(UIA_IsPasswordPropertyId),
            opens: yes(UIA_IsExpandCollapsePatternAvailablePropertyId) && state.is_some_and(|state| state != ExpandCollapseState_LeafNode.0),
            invokes: yes(UIA_IsInvokePatternAvailablePropertyId),
            value: words(UIA_ValueValuePropertyId),
            readonly: read(element, UIA_ValueIsReadOnlyPropertyId).filter(|_| yes(UIA_IsValuePatternAvailablePropertyId)),
            text_edit: yes(UIA_IsTextEditPatternAvailablePropertyId),
            text: yes(UIA_IsTextPatternAvailablePropertyId),
            program: read::<i32>(element, UIA_ProcessIdPropertyId).unwrap_or_default() as u32,
        }
    }

    /// The thing at this pixel, and whether a browser says so.
    fn at(&self, (x, y): (i32, i32)) -> Option<(Thing, bool)> {
        // SAFETY: the request is a valid one, here and below.
        let mut element = unsafe { self.automation.ElementFromPointBuildCache(POINT { x, y }, &self.request) }.ok()?;
        for _ in 0..OUT {
            let said = self.read(&element);
            let browser = said.browser;
            if let Some(kind) = said.kind() {
                let browses = browses(said.program);
                return Some((said.thing(kind, browses), browser));
            }
            element = unsafe { self.outwards.GetParentElementBuildCache(&element, &self.request) }.ok()?;
        }
        None
    }

    fn keyboard(&self) -> Option<Thing> {
        // SAFETY: as above.
        let said = self.read(&unsafe { self.automation.GetFocusedElementBuildCache(&self.request) }.ok()?);
        let secret = said.secret;
        // The other one knows many more programs, and its answer has been tried with them.
        let text = || Eyes::open().and_then(|eyes| eyes.focus().ok()).is_some_and(|look| look.takes_text());
        let kind = said.kind().unwrap_or(Kind::Other);
        let kind = if secret || kind == Kind::Field || text() { Kind::Field } else { kind };
        let browses = browses(said.program);
        Some(said.thing(kind, browses))
    }
}

/// `None` if the program does not say.
fn read<T: for<'a> TryFrom<&'a VARIANT>>(element: &IUIAutomationElement, id: UIA_PROPERTY_ID) -> Option<T> {
    // SAFETY: a plain call.
    T::try_from(&unsafe { element.GetCachedPropertyValueEx(id, true) }.ok()?).ok()
}

fn browses(program: u32) -> bool {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: writes at most as much as there is room for. The handle is closed again.
    let known = unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, program) else { return false };
        let known = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        known
    };
    known.is_ok() && is_browser(&String::from_utf16_lossy(&path[..length as usize]))
}

fn is_browser(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or_default();
    BROWSERS.iter().any(|browser| name.eq_ignore_ascii_case(browser))
}

/// People type commands in this window.
fn takes_commands(window: HWND) -> bool {
    TERMINALS.iter().chain(&COMMANDS).any(|name| class_is(window, name))
}

/// What is at this place of the screen, or what the keyboard belongs to. It takes up to two seconds, and the thread
/// must not have windows. `None` if nobody says, also for programs with more rights.
pub fn thing(display: u32, place: Option<(u16, u16)>) -> Option<Thing> {
    let _pixels = RealPixels::here();
    let commands = Thing { kind: Kind::Commands, name: String::new(), address: String::new(), secret: false };
    let Some((x, y)) = place else {
        // SAFETY: only asks for a number, here and below.
        let front = unsafe { GetForegroundWindow() };
        return if takes_commands(front) { Some(commands) } else { Asker::new().ok()?.keyboard() };
    };
    let pixel = Screen::new(display).area()?.pixel(x, y);
    let window = unsafe { GetAncestor(WindowFromPoint(POINT { x: pixel.0, y: pixel.1 }), GA_ROOT) };
    let asker = Asker::new().ok();
    if takes_commands(window) {
        // Its tabs and buttons are like all others.
        let found = asker.and_then(|asker| asker.at(pixel)).map(|(thing, _)| thing);
        return found.filter(|thing| matches!(thing.kind, Kind::Button | Kind::Opens | Kind::Item | Kind::Bar)).or(Some(commands));
    }
    let asker = asker?;
    let mut found = asker.at(pixel);
    for wait in AGAIN {
        if !matches!(&found, Some((Thing { kind: Kind::Other, .. }, true))) {
            break;
        }
        sleep(wait);
        found = asker.at(pixel);
    }
    found.map(|(thing, _)| thing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(control: UIA_CONTROLTYPE_ID) -> Said {
        Said { control: control.0, ..Said::default() }
    }

    #[test]
    fn what_programs_say_becomes_a_kind() {
        let web = |control| Said { browser: true, ..said(control) };
        for (what, said, wanted) in [
            ("a button", said(UIA_ButtonControlTypeId), Some(Kind::Button)),
            ("a button with a menu", Said { opens: true, ..said(UIA_ButtonControlTypeId) }, Some(Kind::Opens)),
            ("a command", said(UIA_MenuItemControlTypeId), Some(Kind::Button)),
            ("a menu in a menu", Said { opens: true, ..said(UIA_MenuItemControlTypeId) }, Some(Kind::Opens)),
            // Its larger half does something at once.
            ("half a button", Said { opens: true, ..said(UIA_SplitButtonControlTypeId) }, Some(Kind::Button)),
            ("a box to tick", said(UIA_CheckBoxControlTypeId), Some(Kind::Button)),
            ("a slider", said(UIA_SliderControlTypeId), Some(Kind::Button)),
            ("a link", web(UIA_HyperlinkControlTypeId), Some(Kind::Link)),
            ("a field", said(UIA_EditControlTypeId), Some(Kind::Field)),
            ("the name of a file", Said { readonly: Some(true), ..said(UIA_EditControlTypeId) }, None),
            ("a list with a field", Said { text: true, ..said(UIA_ComboBoxControlTypeId) }, Some(Kind::Field)),
            ("a list to choose from", said(UIA_ComboBoxControlTypeId), Some(Kind::Opens)),
            ("a text that can be changed", Said { text_edit: true, ..said(UIA_DocumentControlTypeId) }, Some(Kind::Field)),
            ("a page", Said { readonly: Some(true), text_edit: true, ..web(UIA_DocumentControlTypeId) }, Some(Kind::Other)),
            // In a folder this means a double-click.
            ("a file", Said { invokes: true, ..said(UIA_ListItemControlTypeId) }, Some(Kind::Item)),
            ("a line of a page", web(UIA_ListItemControlTypeId), Some(Kind::Item)),
            ("a line with a script", Said { invokes: true, ..web(UIA_ListItemControlTypeId) }, Some(Kind::Button)),
            ("a word", said(UIA_TextControlTypeId), None),
            ("a word with a script", Said { invokes: true, ..web(UIA_TextControlTypeId) }, Some(Kind::Button)),
            ("a handle", said(UIA_ThumbControlTypeId), None),
            ("a bar for scrolling", said(UIA_ScrollBarControlTypeId), Some(Kind::Bar)),
            ("a part of a page", Said { invokes: true, ..web(UIA_GroupControlTypeId) }, Some(Kind::Other)),
            ("a game", said(UIA_PaneControlTypeId), Some(Kind::Other)),
            ("nothing", Said::default(), Some(Kind::Other)),
        ] {
            assert_eq!(said.kind(), wanted, "{what}");
        }
    }

    #[test]
    fn only_a_link_and_a_browser_have_an_address() {
        let link = Said { name: "Help".into(), value: "https://example.com".into(), ..said(UIA_HyperlinkControlTypeId) };
        assert_eq!(link.clone().thing(Kind::Link, false).address, "https://example.com");
        // What somebody wrote into a field is nobody's business, but Enter can open what is in one of a browser.
        assert_eq!(link.clone().thing(Kind::Field, false).address, "");
        assert_eq!(link.clone().thing(Kind::Field, true).address, "https://example.com");
        assert_eq!(Said { secret: true, ..link }.thing(Kind::Field, true).address, "");
    }

    #[test]
    fn a_window_for_commands_can_be_inside_of_another_program() {
        let field = Said { browser: true, name: "Terminal 1, bash".into(), ..said(UIA_EditControlTypeId) };
        assert_eq!(field.clone().thing(Kind::Field, false).kind, Kind::Commands);
        // A page in a browser cannot be one.
        assert_eq!(field.thing(Kind::Field, true).kind, Kind::Field);
    }

    #[test]
    fn a_browser_is_known_by_its_file() {
        assert!(is_browser(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"));
        assert!(is_browser(r"C:\Program Files\Mozilla Firefox\Firefox.exe"));
        for other in [r"C:\Windows\explorer.exe", r"C:\msedge.exe\SearchHost.exe", r"C:\x\msedgewebview2.exe", ""] {
            assert!(!is_browser(other), "{other}");
        }
    }

    #[test]
    #[ignore = "needs a desktop: says what is under the pointer and what the keyboard belongs to"]
    fn what_is_here() {
        let screen = Screen::new(1).area().expect("a screen");
        let (x, y) = crate::controls::pointer().expect("a pointer");
        let place = screen.position((x, y)).expect("the pointer is on the first screen");
        println!("{:?}\n{:?}", thing(1, Some(place)), thing(1, None));
    }
}
