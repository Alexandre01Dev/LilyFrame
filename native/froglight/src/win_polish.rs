//! Windows window polish, only for an app that asks for it: a window gets the system's own frame (title bar, border,
//! corner rounding, shadow, as any native or Tauri app's) unless its MOSS/CSS says otherwise (`window-border`,
//! `window-border-inactive`, `window-radius`, or a Window Controls Overlay for a frameless window). Nothing asked, nothing
//! set: no DWM attribute, no region, no drawn border. Also the complete Win32 `LoadCursorW` mapping for `cursor:` keywords.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::{CursorShape, WindowBorder};

/// `DWMWCP_DEFAULT`, `DWMWCP_DONOTROUND`, `DWMWCP_ROUND`, `DWMWCP_ROUNDSMALL`.
pub const CORNER_DEFAULT: u32 = 0;
pub const CORNER_DO_NOT_ROUND: u32 = 1;
pub const CORNER_ROUND: u32 = 2;
pub const CORNER_ROUND_SMALL: u32 = 3;
/// `DWMWA_COLOR_DEFAULT` (the system's border colour) and `DWMWA_COLOR_NONE` (no border).
pub const COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
pub const COLOR_NONE: u32 = 0xFFFF_FFFE;

/// Converts `0xRRGGBBAA` to Win32 `COLORREF` (`0x00BBGGRR`).
pub fn rgba_to_colorref(rgba: u32) -> u32 {
    let r = (rgba >> 24) & 0xFF;
    let g = (rgba >> 16) & 0xFF;
    let b = (rgba >> 8) & 0xFF;
    (b << 16) | (g << 8) | r
}

/// The border colour (`0xRRGGBBAA`) to show now: the one the app asked for, active or not (`None`: the system's).
pub fn border_color(border: WindowBorder, active: bool) -> Option<u32> {
    if active { border.active } else { border.inactive }
}

/// What the app asked for, window by window; the default is [`DwmPlan::default`], which sets nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DwmPlan {
    /// `DWMWA_WINDOW_CORNER_PREFERENCE`, only when the app gave a `window-radius`.
    pub corner: Option<u32>,
    /// `DWMWA_BORDER_COLOR` (a `COLORREF`, or [`COLOR_NONE`]), only when the app gave a colour for this state.
    pub border: Option<u32>,
    /// One pixel of the frame extended into the client area, which gives a frameless window the system's shadow.
    pub shadow: bool,
}

impl DwmPlan {
    pub fn is_noop(&self) -> bool {
        *self == Self::default()
    }
}

/// The Windows 11 attributes a window gets: none for a window whose app asked for nothing and kept the system's frame.
pub fn dwm_plan(state: &FrameChromeState) -> DwmPlan {
    let corner = state.border.radius.map(|radius| {
        if state.maximized || radius <= 0.0 {
            CORNER_DO_NOT_ROUND
        } else if radius <= 5.0 {
            CORNER_ROUND_SMALL
        } else {
            CORNER_ROUND
        }
    });
    let border = border_color(state.border, state.active).map(|rgba| {
        if (rgba & 0xFF) == 0 { COLOR_NONE } else { rgba_to_colorref(rgba) }
    });
    DwmPlan { corner, border, shadow: state.titled }
}

/// Windows 10: the diameter (device pixels) of the rounded region the window is cut to, `Some(0)` when it is square
/// (maximized, or a zero radius), `None` when the app did not ask for a radius.
pub fn region_diameter(state: &FrameChromeState) -> Option<i32> {
    let radius = state.border.radius?.max(0.0);
    Some(if state.maximized || radius <= 0.0 { 0 } else { ((radius * state.scale.max(1.0) * 2.0).round() as i32).max(2) })
}

/// Border `(rgba, radius_css)` to draw in `DrawList` when Win10 fallback is active, the window is not maximized and the
/// app asked for a colour (for this state; its radius is 0 when it gave none).
pub fn fallback_border(
    border: WindowBorder,
    active: bool,
    win10_fallback: bool,
    maximized: bool,
) -> Option<(u32, f32)> {
    if !win10_fallback || maximized {
        return None;
    }
    let rgba = border_color(border, active)?;
    Some((rgba, border.radius.unwrap_or(0.0).max(0.0)))
}

/// Appends a 1px crisp rounded border inside the frame when Win10 fallback applies and the app asked for a border.
pub fn draw_fallback_border(
    list: &mut DrawList,
    width_css: f32,
    height_css: f32,
    scale: f32,
    border: WindowBorder,
    active: bool,
    maximized: bool,
) {
    if !is_win10_fallback() {
        return;
    }
    let Some((rgba, radius)) = fallback_border(border, active, true, maximized) else {
        return;
    };
    if (rgba & 0xFF) == 0 || width_css <= 2.0 || height_css <= 2.0 {
        return;
    }
    let thickness = (1.0 / scale.max(1.0)).max(0.5);
    list.ring(Rect::new(0.0, 0.0, width_css, height_css), rgba, thickness, radius);
}
/// A window's size limits as the system's tracking sizes (WM_GETMINMAXINFO's ptMinTrackSize and ptMaxTrackSize, the
/// whole window's in pixels): `min` and `max` are its content's, in CSS pixels (an Electron app's minWidth / maxHeight;
/// 0 a side not limited), `dpi` the window's, `frame` what its frame adds across and down. The `system` sizes are kept
/// for a side not limited, and a maximum is never under the minimum.
pub fn track_limits(min: (i32, i32), max: (i32, i32), dpi: u32, frame: (i32, i32), system: [i32; 4]) -> [i32; 4] {
    let px = |points: i32, frame: i32| (f64::from(points) * f64::from(dpi.max(1)) / 96.0).round() as i32 + frame;
    let mut out = system;
    if min.0 > 0 {
        out[0] = out[0].max(px(min.0, frame.0));
    }
    if min.1 > 0 {
        out[1] = out[1].max(px(min.1, frame.1));
    }
    if max.0 > 0 {
        out[2] = px(max.0, frame.0).max(out[0]);
    }
    if max.1 > 0 {
        out[3] = px(max.1, frame.1).max(out[1]);
    }
    out
}

/// Maps `CursorShape` to a Win32 `IDC_*` standard cursor resource ID (`None` only for CSS `cursor: none`).
pub fn cursor_resource_id(shape: CursorShape) -> Option<u16> {
    let keyword = match shape {
        CursorShape::Default => return Some(32512), // IDC_ARROW
        CursorShape::Keyword(k) => k,
    };
    match keyword {
        2 => None,                              // none
        4 => Some(32651),                       // help -> IDC_HELP
        5 | 12 | 17 | 34 | 35 => Some(32649),   // pointer, alias, grab, zoom-in, zoom-out -> IDC_HAND
        6 => Some(32650),                       // progress -> IDC_APPSTARTING
        7 => Some(32514),                       // wait -> IDC_WAIT
        8 | 9 => Some(32515),                   // cell, crosshair -> IDC_CROSS
        10 | 11 => Some(32513),                 // text, vertical-text -> IDC_IBEAM
        14 | 18 | 19 => Some(32646),            // move, grabbing, all-scroll -> IDC_SIZEALL
        15 | 16 => Some(32648),                 // no-drop, not-allowed -> IDC_NO
        20 | 23 | 25 | 30 => Some(32644),       // col-resize, e-resize, w-resize, ew-resize -> IDC_SIZEWE
        21 | 22 | 24 | 31 => Some(32645),       // row-resize, n-resize, s-resize, ns-resize -> IDC_SIZENS
        26 | 29 | 32 => Some(32643),            // ne-resize, sw-resize, nesw-resize -> IDC_SIZENESW
        27 | 28 | 33 => Some(32642),            // nw-resize, se-resize, nwse-resize -> IDC_SIZENWSE
        _ => Some(32512),                       // auto, default, context-menu, copy -> IDC_ARROW
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameChromeState {
    pub active: bool,
    pub maximized: bool,
    pub titled: bool,
    pub fb_w: i32,
    pub fb_h: i32,
    pub scale: f32,
    pub border: WindowBorder,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    pub type Hwnd = *mut c_void;
    type Hcursor = *mut c_void;
    type Hrgn = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[repr(C)]
    struct Margins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(lp_version_information: *mut OsVersionInfoW) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: Hwnd, dw_attribute: u32, pv_attribute: *const c_void, cb_attribute: u32) -> i32;
        fn DwmFlush() -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: Hwnd, p_mar_inset: *const Margins) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> Hrgn;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    #[allow(clashing_extern_declarations)]
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumThreadWindows(dw_thread_id: u32, lpfn: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
        fn CallWindowProcW(lp_prev_wnd_func: WndProc, h_wnd: Hwnd, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn SetWindowLongPtrW(h_wnd: Hwnd, n_index: i32, dw_new_long: isize) -> isize;
        fn LoadCursorW(h_instance: *mut c_void, lp_cursor_name: *const u16) -> Hcursor;
        fn SetCursor(h_cursor: Hcursor) -> Hcursor;
        fn CreateCursor(h_inst: *mut c_void, x_hot: i32, y_hot: i32, w: i32, h: i32, and_plane: *const u8, xor_plane: *const u8) -> Hcursor;
        fn SetWindowRgn(h_wnd: Hwnd, h_rgn: Hrgn, b_redraw: i32) -> i32;
        fn GetWindowRect(h_wnd: Hwnd, lp_rect: *mut [i32; 4]) -> i32;
        fn GetClientRect(h_wnd: Hwnd, lp_rect: *mut [i32; 4]) -> i32;
        fn GetDpiForWindow(h_wnd: Hwnd) -> u32;
        fn IsZoomed(h_wnd: Hwnd) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const GWLP_WNDPROC: i32 = -4;

    pub fn is_win11() -> bool {
        static IS_WIN11: OnceLock<bool> = OnceLock::new();
        *IS_WIN11.get_or_init(|| {
            if std::env::var_os("FROGLIGHT_WIN10_FALLBACK").is_some() {
                return false;
            }
            let mut info = OsVersionInfoW {
                dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
                dw_major_version: 0,
                dw_minor_version: 0,
                dw_build_number: 0,
                dw_platform_id: 0,
                sz_csd_version: [0; 128],
            };
            // SAFETY: `info.dw_os_version_info_size` matches the struct size.
            let status = unsafe { RtlGetVersion(&mut info) };
            status == 0 && (info.dw_major_version > 10 || (info.dw_major_version == 10 && info.dw_build_number >= 22000))
        })
    }

    pub fn is_win10_fallback() -> bool {
        !is_win11()
    }

    pub fn is_window_maximized(hwnd: Hwnd) -> bool {
        if hwnd.is_null() {
            return false;
        }
        unsafe { IsZoomed(hwnd) != 0 }
    }

    pub fn is_window_active(hwnd: Hwnd) -> bool {
        if hwnd.is_null() {
            return false;
        }
        unsafe { GetForegroundWindow() == hwnd }
    }

    pub fn hcursor_for_shape(shape: CursorShape) -> Hcursor {
        if let Some(id) = super::cursor_resource_id(shape) {
            return unsafe { LoadCursorW(std::ptr::null_mut(), id as usize as *const u16) };
        }
        thread_local! {
            static TRANSPARENT_CURSOR: Cell<usize> = const { Cell::new(0) };
        }
        let raw = TRANSPARENT_CURSOR.with(|cell| {
            let existing = cell.get();
            if existing != 0 {
                return existing;
            }
            let and_mask = [0xFFu8; 4];
            let xor_mask = [0x00u8; 4];
            let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
            let cur = unsafe { CreateCursor(inst, 0, 0, 1, 1, and_mask.as_ptr(), xor_mask.as_ptr()) };
            cell.set(cur as usize);
            cur as usize
        });
        raw as Hcursor
    }

    pub fn apply_cursor_shape(shape: CursorShape) {
        let cur = hcursor_for_shape(shape);
        if !cur.is_null() {
            unsafe { SetCursor(cur) };
        }
    }

    struct HookState {
        hwnd: usize,
        orig_proc: isize,
        fallback_cursor: Option<u8>,
        last_chrome: Option<FrameChromeState>,
        shadow_extended: bool,
        applied: bool,
        rgn_size: Option<(i32, i32, i32, bool)>,
        /// The content's minimum and maximum size the app asked for (CSS pixels; 0 a side not limited).
        limits: [i32; 4],
    }

    thread_local! {
        static HOOK: RefCell<HookState> = const {
            RefCell::new(HookState {
                hwnd: 0,
                orig_proc: 0,
                fallback_cursor: None,
                last_chrome: None,
                shadow_extended: false,
                applied: false,
                rgn_size: None,
                limits: [0; 4],
            })
        };
    }

    /// The content's size limits an Electron app asks for (BrowserWindow's minWidth…, setMinimumSize, setMaximumSize),
    /// kept by the window's own procedure (WM_GETMINMAXINFO) when the engine has no glfwSetWindowSizeLimits: before, the
    /// window shrank past them, and a page laid out for no less (Lunar Client's main window, minWidth 1100) was cut.
    pub fn set_size_limits(min: Option<(i32, i32)>, max: Option<(i32, i32)>) -> bool {
        let (min, max) = (min.unwrap_or((0, 0)), max.unwrap_or((0, 0)));
        HOOK.with(|cell| {
            let mut st = cell.borrow_mut();
            st.limits = [min.0, min.1, max.0, max.1];
            st.orig_proc != 0
        })
    }

    #[repr(C)]
    struct MinMaxInfo {
        reserved: [i32; 2],
        max_size: [i32; 2],
        max_position: [i32; 2],
        min_track: [i32; 2],
        max_track: [i32; 2],
    }

    unsafe extern "system" fn enum_thread_cb(hwnd: Hwnd, lparam: isize) -> i32 {
        let out = unsafe { &mut *(lparam as *mut Vec<usize>) };
        out.push(hwnd as usize);
        1
    }

    pub fn thread_windows() -> Vec<usize> {
        let mut out = Vec::new();
        let tid = unsafe { GetCurrentThreadId() };
        unsafe { EnumThreadWindows(tid, enum_thread_cb, (&mut out as *mut Vec<usize>) as isize) };
        out
    }

    pub fn find_new_thread_window(before: &[usize]) -> Hwnd {
        // Graphics drivers can create additional top-level windows on the
        // rendering thread. The engine marks only its composition target.
        let mut first: Hwnd = std::ptr::null_mut();
        for h in thread_windows().into_iter().filter(|h| !before.contains(h)) {
            let hwnd = h as Hwnd;
            if glass_surface(hwnd) { return hwnd; }
            if first.is_null() { first = hwnd; }
        }
        first
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetPropW(hwnd: Hwnd, name: *const u16) -> *mut c_void;
    }

    fn glass_surface(hwnd: Hwnd) -> bool {
        !hwnd.is_null() && !unsafe { GetPropW(hwnd, "FrogGlass\0".encode_utf16().collect::<Vec<_>>().as_ptr()) }.is_null()
    }

    /// Whether a window shown is on the screen, or cloaked: shown to the system alone, the pictures it is given on the screen
    /// as soon as it no longer is. False when the system would not (the window is as it was).
    pub fn cloak(hwnd: Hwnd, on: bool) -> bool {
        const DWMWA_CLOAK: u32 = 13;
        let on = i32::from(on);
        // SAFETY: a window of ours, a BOOL and its size.
        !hwnd.is_null() && unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, (&raw const on).cast(), 4) } >= 0
    }

    /// Waits for the screen to have what was presented until now (its next beat, 16 ms at most at 60 Hz).
    pub fn until_composed() {
        // SAFETY: no argument; it fails, at once, where nothing is composed.
        unsafe { DwmFlush() };
    }

    pub fn install_hook(hwnd: Hwnd) {
        if hwnd.is_null() {
            return;
        }
        HOOK.with(|cell| {
            let mut st = cell.borrow_mut();
            if st.hwnd == hwnd as usize && st.orig_proc != 0 {
                return;
            }
            let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hook_wnd_proc as *const () as isize) };
            st.hwnd = hwnd as usize;
            st.orig_proc = prev;
        });
    }

    pub fn set_hook_cursor(keyword_from_one: Option<u8>) {
        HOOK.with(|cell| {
            cell.borrow_mut().fallback_cursor = keyword_from_one;
        });
    }

    pub fn apply_cursor_keyword_now(keyword_from_one: u8) {
        if keyword_from_one == 0 {
            apply_cursor_shape(CursorShape::Default);
        } else {
            apply_cursor_shape(CursorShape::Keyword(keyword_from_one - 1));
        }
    }

    unsafe extern "system" fn hook_wnd_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        if msg == 0x0020 && (l & 0xFFFF) == 1 {
            // WM_SETCURSOR on HTCLIENT: apply our Win32 fallback cursor if Engine left one unset.
            let kw = HOOK.with(|cell| cell.borrow().fallback_cursor);
            if let Some(k) = kw {
                apply_cursor_keyword_now(k);
                return 1;
            }
        }
        if msg == 0x0006 {
            // WM_ACTIVATE: immediately refresh DWM border accent on focus gain/loss.
            let active = (w & 0xFFFF) != 0;
            let state = HOOK.with(|cell| cell.borrow().last_chrome);
            if let Some(mut st) = state {
                st.active = active;
                apply_frame_inner(hwnd, st);
            }
        }
        let orig = HOOK.with(|cell| cell.borrow().orig_proc);
        let result = if orig != 0 {
            let proc: WndProc = unsafe { std::mem::transmute(orig) };
            unsafe { CallWindowProcW(proc, hwnd, msg, w, l) }
        } else {
            0
        };
        let limits = HOOK.with(|cell| cell.borrow().limits);
        if msg == 0x0024 && l != 0 && limits != [0; 4] {
            // WM_GETMINMAXINFO: the app's limits over what the engine's procedure gave.
            let (mut outer, mut inner) = ([0i32; 4], [0i32; 4]);
            let frame = if unsafe { GetWindowRect(hwnd, &mut outer) } != 0 && unsafe { GetClientRect(hwnd, &mut inner) } != 0 {
                (((outer[2] - outer[0]) - inner[2]).max(0), ((outer[3] - outer[1]) - inner[3]).max(0))
            } else {
                (0, 0)
            };
            let info = unsafe { &mut *(l as *mut MinMaxInfo) };
            let system = [info.min_track[0], info.min_track[1], info.max_track[0], info.max_track[1]];
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let t = super::track_limits((limits[0], limits[1]), (limits[2], limits[3]), if dpi == 0 { 96 } else { dpi }, frame, system);
            (info.min_track, info.max_track) = ([t[0], t[1]], [t[2], t[3]]);
            return 0;
        }
        result
    }

    thread_local! {
        static DWM_CALLS: Cell<u32> = const { Cell::new(0) };
    }

    /// How many DWM attributes this thread has set (tests: a plain window has none).
    #[cfg(test)]
    pub fn dwm_calls() -> u32 {
        DWM_CALLS.with(Cell::get)
    }

    fn set_attribute(hwnd: Hwnd, attribute: u32, value: u32) {
        DWM_CALLS.with(|c| c.set(c.get() + 1));
        unsafe { DwmSetWindowAttribute(hwnd, attribute, &value as *const u32 as *const c_void, 4) };
    }

    fn apply_frame_inner(hwnd: Hwnd, state: FrameChromeState) {
        if hwnd.is_null() {
            return;
        }
        // An app that asked for nothing keeps the system's frame: not one call is made. (Once something was applied, a page
        // that stops asking, a live reload, takes the system's values back.)
        let applied = HOOK.with(|cell| cell.borrow().applied);
        if is_win11() {
            let plan = super::dwm_plan(&state);
            if plan.is_noop() && !applied {
                return;
            }
            let corner = plan.corner.unwrap_or(super::CORNER_DEFAULT);
            let colorref = plan.border.unwrap_or(super::COLOR_DEFAULT);
            set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner);
            set_attribute(hwnd, DWMWA_BORDER_COLOR, colorref);
            if plan.shadow {
                let need_shadow = HOOK.with(|cell| {
                    let mut st = cell.borrow_mut();
                    let need = !st.shadow_extended;
                    st.shadow_extended = true;
                    need
                });
                if need_shadow && !glass_surface(hwnd) {
                    let margins = Margins {
                        cx_left_width: 1,
                        cx_right_width: 1,
                        cy_top_height: 1,
                        cy_bottom_height: 1,
                    };
                    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
                }
            }
            HOOK.with(|cell| cell.borrow_mut().applied = !plan.is_noop());
        } else {
            // Windows 10: a rounded SetWindowRgn when the app asked for a radius (its border is drawn by draw_fallback_border).
            let Some(diameter) = super::region_diameter(&state) else {
                if applied {
                    HOOK.with(|cell| {
                        let mut st = cell.borrow_mut();
                        st.applied = false;
                        st.rgn_size = None;
                    });
                    unsafe { SetWindowRgn(hwnd, std::ptr::null_mut(), 1) };
                }
                return;
            };
            let mut rc = [0i32; 4];
            let (rw, rh) = if state.titled && state.fb_w > 0 && state.fb_h > 0 {
                (state.fb_w, state.fb_h)
            } else if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                ((rc[2] - rc[0]).max(0), (rc[3] - rc[1]).max(0))
            } else {
                (state.fb_w, state.fb_h)
            };
            let key = (rw, rh, diameter, state.maximized);
            let changed = HOOK.with(|cell| {
                let mut st = cell.borrow_mut();
                st.applied = true;
                if st.rgn_size == Some(key) {
                    false
                } else {
                    st.rgn_size = Some(key);
                    true
                }
            });
            if changed && rw > 0 && rh > 0 {
                if diameter == 0 {
                    unsafe { SetWindowRgn(hwnd, std::ptr::null_mut(), 1) };
                } else {
                    let hrgn = unsafe { CreateRoundRectRgn(0, 0, rw + 1, rh + 1, diameter, diameter) };
                    if !hrgn.is_null() {
                        let ok = unsafe { SetWindowRgn(hwnd, hrgn, 1) };
                        if ok == 0 {
                            unsafe { DeleteObject(hrgn) };
                        }
                    }
                }
            }
        }
    }
    pub fn apply_frame(hwnd: Hwnd, state: FrameChromeState) {
        if hwnd.is_null() {
            return;
        }
        let changed = HOOK.with(|cell| {
            let mut st = cell.borrow_mut();
            if st.last_chrome == Some(state) {
                false
            } else {
                st.last_chrome = Some(state);
                true
            }
        });
        if changed {
            apply_frame_inner(hwnd, state);
        }
    }
}

#[cfg(all(windows, test))]
pub use imp::dwm_calls;
#[cfg(windows)]
pub use imp::{cloak, until_composed};
#[cfg(windows)]
pub use imp::{
    apply_cursor_keyword_now, apply_cursor_shape, apply_frame, find_new_thread_window, install_hook,
    is_win10_fallback, is_window_active, is_window_maximized, set_hook_cursor, set_size_limits, thread_windows,
};

#[cfg(not(windows))]
pub fn is_win10_fallback() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Electron app's minimum content size, kept by the window's procedure when the engine has none to set: the
    /// whole window's tracking size, at the window's DPI with its frame; a side not limited keeps the system's.
    #[test]
    fn size_limits_are_the_windows_tracking_sizes() {
        let system = [136, 39, 3000, 2000];
        assert_eq!(track_limits((1100, 0), (0, 0), 96, (16, 39), system), [1116, 39, 3000, 2000]);
        assert_eq!(track_limits((1100, 600), (0, 0), 144, (0, 0), system), [1650, 900, 3000, 2000]);
        assert_eq!(track_limits((0, 0), (800, 500), 96, (0, 0), system), [136, 39, 800, 500]);
        // A maximum under the minimum is the minimum.
        assert_eq!(track_limits((900, 0), (800, 0), 96, (0, 0), system), [900, 39, 900, 2000]);
    }

    #[test]
    fn converts_rgba_to_win32_colorref() {
        assert_eq!(rgba_to_colorref(0x1D6B_43FF), 0x0043_6B1D);
        assert_eq!(rgba_to_colorref(0x8FD3_A8FF), 0x00A8_D38F);
        assert_eq!(rgba_to_colorref(0xFF00_80FF), 0x0080_00FF);
    }

    const GREEN: u32 = 0x1D6B_43FF;
    const GRAY: u32 = 0xC3CC_C0FF;

    fn state(border: WindowBorder) -> FrameChromeState {
        FrameChromeState { active: true, fb_w: 800, fb_h: 600, scale: 1.0, border, ..FrameChromeState::default() }
    }

    #[test]
    fn an_app_that_asks_for_nothing_gets_no_polish() {
        let plain = WindowBorder::default();
        for active in [true, false] {
            for maximized in [true, false] {
                let st = FrameChromeState { active, maximized, ..state(plain) };
                // Windows 11: no corner preference, no border attribute, no shadow trick.
                assert_eq!(dwm_plan(&st), DwmPlan { corner: None, border: None, shadow: false });
                assert!(dwm_plan(&st).is_noop());
                // Windows 10: no region, no drawn border.
                assert_eq!(region_diameter(&st), None);
                assert_eq!(fallback_border(plain, active, true, maximized), None);
            }
        }
        let mut list = DrawList::default();
        draw_fallback_border(&mut list, 800.0, 600.0, 1.0, plain, true, false);
        assert!(list.items.is_empty(), "nothing is drawn around a plain window");
    }

    #[test]
    fn each_option_still_works_alone() {
        // window-border alone: the colour, active and inactive each as asked, the corners the system's.
        let green = state(WindowBorder { active: Some(GREEN), inactive: None, radius: None });
        assert_eq!(dwm_plan(&green), DwmPlan { corner: None, border: Some(0x0043_6B1D), shadow: false });
        let green_off = FrameChromeState { active: false, ..green };
        assert!(dwm_plan(&green_off).is_noop(), "no inactive colour asked: the system's");
        // window-border-inactive alone.
        let gray = WindowBorder { active: None, inactive: Some(GRAY), radius: None };
        assert_eq!(dwm_plan(&FrameChromeState { active: false, ..state(gray) }).border, Some(rgba_to_colorref(GRAY)));
        assert_eq!(dwm_plan(&state(gray)).border, None);
        // A transparent colour is no border.
        let clear = state(WindowBorder { active: Some(0x1D6B_4300), inactive: None, radius: None });
        assert_eq!(dwm_plan(&clear).border, Some(COLOR_NONE));
        // window-radius alone: round, round-small, square; the colour the system's. Win10: the region's diameter.
        let radius = |r: f32| state(WindowBorder { active: None, inactive: None, radius: Some(r) });
        assert_eq!(dwm_plan(&radius(10.0)), DwmPlan { corner: Some(CORNER_ROUND), border: None, shadow: false });
        assert_eq!(dwm_plan(&radius(4.0)).corner, Some(CORNER_ROUND_SMALL));
        assert_eq!(dwm_plan(&radius(0.0)).corner, Some(CORNER_DO_NOT_ROUND));
        assert_eq!(region_diameter(&radius(10.0)), Some(20));
        assert_eq!(region_diameter(&FrameChromeState { scale: 2.0, ..radius(10.0) }), Some(40));
        assert_eq!(region_diameter(&radius(0.0)), Some(0));
        // Maximized: square, whatever the radius.
        assert_eq!(dwm_plan(&FrameChromeState { maximized: true, ..radius(10.0) }).corner, Some(CORNER_DO_NOT_ROUND));
        assert_eq!(region_diameter(&FrameChromeState { maximized: true, ..radius(10.0) }), Some(0));
        // A frameless window (a Window Controls Overlay) has the system's shadow, with nothing else set.
        let frameless = FrameChromeState { titled: true, ..state(WindowBorder::default()) };
        assert_eq!(dwm_plan(&frameless), DwmPlan { corner: None, border: None, shadow: true });
    }

    #[test]
    fn the_project_window_s_options_together() {
        let border = WindowBorder { active: Some(GREEN), inactive: Some(GRAY), radius: Some(10.0) };
        let on = FrameChromeState { titled: true, ..state(border) };
        assert_eq!(dwm_plan(&on), DwmPlan { corner: Some(CORNER_ROUND), border: Some(0x0043_6B1D), shadow: true });
        let off = FrameChromeState { active: false, ..on };
        assert_eq!(dwm_plan(&off).border, Some(rgba_to_colorref(GRAY)));
        // Win10: the drawn 1px border, hidden when maximized.
        assert_eq!(fallback_border(border, true, true, false), Some((GREEN, 10.0)));
        assert_eq!(fallback_border(border, false, true, false), Some((GRAY, 10.0)));
        assert_eq!(fallback_border(border, true, true, true), None);
        assert_eq!(fallback_border(border, true, false, false), None);
        let mut list = DrawList::default();
        draw_fallback_border(&mut list, 800.0, 600.0, 1.0, border, true, false);
        // (the ring is drawn on Windows 10 only: is_win10_fallback)
        assert_eq!(list.items.is_empty(), !is_win10_fallback());
    }

    /// A real window: an app that asks for nothing has no DWM attribute set (its corner preference stays the system's),
    /// and one that asks for them has them set; asking for nothing again takes them back.
    #[cfg(windows)]
    #[test]
    fn a_real_window_gets_dwm_attributes_only_when_asked() {
        use std::ffi::c_void;
        type Hwnd = *mut c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Hwnd, menu: *mut c_void, inst: *mut c_void, param: *mut c_void) -> Hwnd;
            fn DestroyWindow(hwnd: Hwnd) -> i32;
        }
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmGetWindowAttribute(hwnd: Hwnd, attr: u32, value: *mut c_void, size: u32) -> i32;
        }
        let corner_of = |hwnd: Hwnd| {
            let mut v = u32::MAX;
            let hr = unsafe { DwmGetWindowAttribute(hwnd, 33, &mut v as *mut u32 as *mut c_void, 4) };
            assert_eq!(hr, 0, "DwmGetWindowAttribute(corner)");
            v
        };
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let hwnd = unsafe {
            CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0x00CF_0000, 0, 0, 300, 200, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        assert!(!hwnd.is_null());
        let before = corner_of(hwnd);
        assert_eq!(before, CORNER_DEFAULT, "a new window has the system's corner preference");

        for active in [true, false, true] {
            apply_frame(hwnd as _, FrameChromeState { active, ..state(WindowBorder::default()) });
        }
        assert_eq!(dwm_calls(), 0, "no ask: not one DWM attribute set");
        assert_eq!(corner_of(hwnd), CORNER_DEFAULT);
        if !is_win10_fallback() {
            let border = WindowBorder { active: Some(GREEN), inactive: Some(GRAY), radius: Some(10.0) };
            apply_frame(hwnd as _, state(border));
            assert_eq!(dwm_calls(), 2, "asked: the corner and the border colour set");
            assert_eq!(corner_of(hwnd), CORNER_ROUND);
            apply_frame(hwnd as _, FrameChromeState { active: false, ..state(border) });
            assert_eq!(dwm_calls(), 4, "inactive: the inactive colour");
            apply_frame(hwnd as _, state(WindowBorder::default()));
            assert_eq!(dwm_calls(), 6, "no more ask: the system's values given back");
            assert_eq!(corner_of(hwnd), CORNER_DEFAULT);
        }        unsafe { DestroyWindow(hwnd) };
    }
    #[test]
    fn maps_css_cursor_keywords_to_win32_resources() {
        assert_eq!(cursor_resource_id(CursorShape::Default), Some(32512));
        assert_eq!(cursor_resource_id(CursorShape::Keyword(2)), None); // cursor: none
        assert_eq!(cursor_resource_id(CursorShape::Keyword(5)), Some(32649)); // pointer
        assert_eq!(cursor_resource_id(CursorShape::Keyword(7)), Some(32514)); // wait
        assert_eq!(cursor_resource_id(CursorShape::Keyword(10)), Some(32513)); // text / I-beam
        assert_eq!(cursor_resource_id(CursorShape::Keyword(16)), Some(32648)); // not-allowed
        assert_eq!(cursor_resource_id(CursorShape::Keyword(30)), Some(32644)); // ew-resize
        assert_eq!(cursor_resource_id(CursorShape::Keyword(31)), Some(32645)); // ns-resize
        assert_eq!(cursor_resource_id(CursorShape::Keyword(32)), Some(32643)); // nesw-resize
        assert_eq!(cursor_resource_id(CursorShape::Keyword(33)), Some(32642)); // nwse-resize
    }
}

/// Match the engine's opt-in composition swap chain.
pub fn glass_requested() -> bool {
    cfg!(windows) && std::env::var("FROG_D3D11_GLASS").as_deref() == Ok("1")
}
