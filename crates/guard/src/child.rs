//! This program once more, at the desktop that the monitor shows. A service has none of its own.

use nodedesk_night::eye::{self, Rule};
use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::OnceLock;
use windows::core::{w, Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

/// What the child does. The way to NodeDesk is where other programs have their keyboard.
pub fn look(rule: Rule) -> io::Result<()> {
    // SAFETY: nothing else uses this handle. It belongs to the file from now on.
    let mut way = unsafe {
        // All positions are those of the real screen.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).ok();
        File::from_raw_handle(GetStdHandle(STD_INPUT_HANDLE)?.0)
    };
    eye::serve(&mut way, rule)
}

/// Starts it in this session, and gives it the way to NodeDesk and nothing else. `all`: permission questions too.
pub fn start(way: File, session: u32, all: bool) -> io::Result<()> {
    let program = HSTRING::from(std::env::current_exe()?.as_path());
    let mut words: Vec<u16> = format!("\"{program}\" eye{}\0", if all { " all" } else { "" }).encode_utf16().collect();
    let mut desktop: Vec<u16> = "winsta0\\winlogon\0".encode_utf16().collect();
    let pipe = HANDLE(way.as_raw_handle());
    // SAFETY: everything that Windows reads lives until the child has started, and every handle is closed once.
    unsafe {
        let mut own = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own)?;
        let own = Owned::new(own);
        let mut rights = HANDLE::default();
        DuplicateTokenEx(*own, TOKEN_ALL_ACCESS, None, SecurityIdentification, TokenPrimary, &mut rights)?;
        let rights = Owned::new(rights);
        SetTokenInformation(*rights, TokenSessionId, (&raw const session).cast(), size_of::<u32>() as u32)?;

        // Only this one handle goes to the child.
        SetHandleInformation(pipe, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        let mut size = 0;
        InitializeProcThreadAttributeList(None, 1, None, &mut size).ok();
        let mut room = vec![0u64; size.div_ceil(8)];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
        let handles = [pipe];
        let what = PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize;
        let given = Some(handles.as_ptr().cast());
        UpdateProcThreadAttribute(list, 0, what, given, size_of_val(&handles), None, None)?;

        let begin = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                lpDesktop: PWSTR(desktop.as_mut_ptr()),
                dwFlags: STARTF_USESTDHANDLES,
                hStdInput: pipe,
                ..Default::default()
            },
            lpAttributeList: list,
        };
        let mut child = PROCESS_INFORMATION::default();
        let how = EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW;
        let words = Some(PWSTR(words.as_mut_ptr()));
        let begun = CreateProcessAsUserW(
            Some(*rights), &program, words, None, None, true, how, None, w!("C:\\"), &begin.StartupInfo, &mut child,
        );
        DeleteProcThreadAttributeList(list);
        begun?;
        let (process, thread) = (Owned::new(child.hProcess), Owned::new(child.hThread));
        // It must not stay behind without this program.
        if let Err(error) = AssignProcessToJobObject(together()?, *process) {
            TerminateProcess(*process, 1).ok();
            return Err(error.into());
        }
        ResumeThread(*thread);
        // From now on the child alone holds the way. So NodeDesk notices when it is gone.
        drop(way);
        WaitForSingleObject(*process, INFINITE);
    }
    Ok(())
}

/// Every child is in it. Windows ends them all with this program.
fn together() -> io::Result<HANDLE> {
    static ALL: OnceLock<usize> = OnceLock::new();
    if let Some(all) = ALL.get() {
        return Ok(HANDLE(*all as _));
    }
    // SAFETY: the size is that of the structure. The handle stays open until the program ends, which is the point.
    let all = unsafe {
        let all = CreateJobObjectW(None, None)?;
        let mut rules = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        rules.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of_val(&rules) as u32;
        SetInformationJobObject(all, JobObjectExtendedLimitInformation, (&raw const rules).cast(), size)?;
        all
    };
    Ok(HANDLE(*ALL.get_or_init(|| all.0 as usize) as _))
}
