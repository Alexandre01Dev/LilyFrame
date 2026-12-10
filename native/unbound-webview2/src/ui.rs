//! Work for the app's UI thread. WebView2 raises its events on the thread that made the controller, and the app's
//! COM objects (its handlers) belong to that thread: what the windows' links bring is posted to a message-only
//! window of that thread, which the app's own message loop runs.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, PostMessageW, RegisterClassW, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WNDCLASSW,
};

pub type Task = Box<dyn FnOnce() + Send>;

const WM_RUN: u32 = WM_APP + 0x2f1;
const CLASS: PCWSTR = w!("unbound-webview2 dispatcher");

/// A thread's dispatcher: its message-only window, as a number (an HWND is not Send).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Dispatcher(pub isize);

fn queues() -> &'static Mutex<HashMap<isize, VecDeque<Task>>> {
    static Q: OnceLock<Mutex<HashMap<isize, VecDeque<Task>>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(HashMap::new()))
}

thread_local! {
    static MINE: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// This thread's dispatcher, made the first time.
pub fn current() -> windows::core::Result<Dispatcher> {
    let have = MINE.with(|m| m.get());
    if have != 0 {
        return Ok(Dispatcher(have));
    }
    static CLASS_DONE: OnceLock<()> = OnceLock::new();
    unsafe {
        let module = GetModuleHandleW(None)?;
        CLASS_DONE.get_or_init(|| {
            let class = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&class);
        });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None)?;
        MINE.with(|m| m.set(hwnd.0 as isize));
        queues().lock().unwrap_or_else(|e| e.into_inner()).entry(hwnd.0 as isize).or_default();
        Ok(Dispatcher(hwnd.0 as isize))
    }
}

/// Runs `task` on the dispatcher's thread, from its message loop. False when the thread's window is gone.
pub fn post(to: Dispatcher, task: Task) -> bool {
    {
        let mut q = queues().lock().unwrap_or_else(|e| e.into_inner());
        let Some(queue) = q.get_mut(&to.0) else { return false };
        queue.push_back(task);
    }
    unsafe { PostMessageW(Some(HWND(to.0 as *mut _)), WM_RUN, WPARAM(0), LPARAM(0)).is_ok() }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_RUN {
        loop {
            let task = queues().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&(hwnd.0 as isize)).and_then(VecDeque::pop_front);
            match task {
                Some(task) => task(),
                None => break,
            }
        }
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
