//! Windows window polish: Win11 DWM rounded borders + active/inactive Froglet accent (with Win10 rounded-region +
//! border fallback) and complete Win32 `LoadCursorW` mapping for CSS/MOSS `cursor:` keywords.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::{CursorShape, WindowBorder};

/// What a window gets when its page says nothing (`--lf-window-border`...): a thin neutral gray, no brand colour. An app
/// that wants its accent asks for it in its style (the project window sets Froglet's green).
pub const DEFAULT_LIGHT_ACTIVE_BORDER: u32 = 0xA9AF_B6FF;
pub const DEFAULT_LIGHT_INACTIVE_BORDER: u32 = 0xD3D7_DBFF;
pub const DEFAULT_DARK_ACTIVE_BORDER: u32 = 0x5E64_6BFF;
pub const DEFAULT_DARK_INACTIVE_BORDER: u32 = 0x3A3F_45FF;
pub const DEFAULT_RADIUS_CSS: f32 = 10.0;

/// Converts `0xRRGGBBAA` to Win32 `COLORREF` (`0x00BBGGRR`).
pub fn rgba_to_colorref(rgba: u32) -> u32 {
    let r = (rgba >> 24) & 0xFF;
    let g = (rgba >> 16) & 0xFF;
    let b = (rgba >> 8) & 0xFF;
    (b << 16) | (g << 8) | r
}

/// Resolves `(active_rgba, inactive_rgba, radius_css)` combining MOSS/CSS `WindowBorder` hints with Froglet defaults.
pub fn resolve_border_style(border: WindowBorder, dark: bool) -> (u32, u32, f32) {
    let active = border.active.unwrap_or(if dark {
        DEFAULT_DARK_ACTIVE_BORDER
    } else {
        DEFAULT_LIGHT_ACTIVE_BORDER
    });
    let inactive = border.inactive.unwrap_or(if dark {
        DEFAULT_DARK_INACTIVE_BORDER
    } else {
        DEFAULT_LIGHT_INACTIVE_BORDER
    });
    let radius = border.radius.unwrap_or(DEFAULT_RADIUS_CSS).max(0.0);
    (active, inactive, radius)
}

/// Border `(rgba, radius_css)` to draw in `DrawList` when Win10 fallback is active and the window is not maximized.
pub fn fallback_border(
    border: WindowBorder,
    dark: bool,
    active: bool,
    win10_fallback: bool,
    maximized: bool,
) -> Option<(u32, f32)> {
    if !win10_fallback || maximized {
        return None;
    }
    let (active_rgba, inactive_rgba, radius) = resolve_border_style(border, dark);
    Some((if active { active_rgba } else { inactive_rgba }, radius))
}

/// Appends a 1px crisp rounded border inside the frame when Win10 fallback applies.
pub fn draw_fallback_border(
    list: &mut DrawList,
    width_css: f32,
    height_css: f32,
    scale: f32,
    border: WindowBorder,
    dark: bool,
    active: bool,
    maximized: bool,
) {
    if !is_win10_fallback() {
        return;
    }
    let Some((rgba, radius)) = fallback_border(border, dark, active, true, maximized) else {
        return;
    };
    if (rgba & 0xFF) == 0 || width_css <= 2.0 || height_css <= 2.0 {
        return;
    }
    let thickness = (1.0 / scale.max(1.0)).max(0.5);
    list.ring(Rect::new(0.0, 0.0, width_css, height_css), rgba, thickness, radius);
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
    pub dark: bool,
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
        fn IsZoomed(h_wnd: Hwnd) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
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
        rgn_size: Option<(i32, i32, i32, bool)>,
    }

    thread_local! {
        static HOOK: RefCell<HookState> = const {
            RefCell::new(HookState {
                hwnd: 0,
                orig_proc: 0,
                fallback_cursor: None,
                last_chrome: None,
                shadow_extended: false,
                rgn_size: None,
            })
        };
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
        for h in thread_windows() {
            if !before.contains(&h) {
                return h as Hwnd;
            }
        }
        std::ptr::null_mut()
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
        if orig != 0 {
            let proc: WndProc = unsafe { std::mem::transmute(orig) };
            unsafe { CallWindowProcW(proc, hwnd, msg, w, l) }
        } else {
            0
        }
    }

    fn apply_frame_inner(hwnd: Hwnd, state: FrameChromeState) {
        if hwnd.is_null() {
            return;
        }
        let dark_val: u32 = u32::from(state.dark);
        unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_val as *const u32 as *const c_void, 4);
        }

        let (active_rgba, inactive_rgba, radius) = super::resolve_border_style(state.border, state.dark);
        let border_rgba = if state.active { active_rgba } else { inactive_rgba };

        if is_win11() {
            let corner_pref: u32 = if state.maximized || radius <= 0.0 {
                1 // DWMWCP_DONOTROUND
            } else if radius <= 5.0 {
                3 // DWMWCP_ROUNDSMALL
            } else {
                2 // DWMWCP_ROUND
            };
            // Note: DWMWA_BORDER_COLOR takes COLORREF; 0xFFFF_FFFE disables custom border when transparent.
            let colorref: u32 = if (border_rgba & 0xFF) == 0 {
                0xFFFF_FFFE
            } else {
                super::rgba_to_colorref(border_rgba)
            };
            unsafe {
                DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner_pref as *const u32 as *const c_void, 4);
                DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &colorref as *const u32 as *const c_void, 4);
            }
            if state.titled {
                let need_shadow = HOOK.with(|cell| {
                    let mut st = cell.borrow_mut();
                    let need = !st.shadow_extended;
                    st.shadow_extended = true;
                    need
                });
                if need_shadow {
                    let margins = Margins {
                        cx_left_width: 1,
                        cx_right_width: 1,
                        cy_top_height: 1,
                        cy_bottom_height: 1,
                    };
                    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
                }
            }
        } else {
            // Windows 10 fallback: rounded SetWindowRgn + DrawList 1px border (drawn by draw_fallback_border).
            let mut rc = [0i32; 4];
            let (rw, rh) = if state.titled && state.fb_w > 0 && state.fb_h > 0 {
                (state.fb_w, state.fb_h)
            } else if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 {
                ((rc[2] - rc[0]).max(0), (rc[3] - rc[1]).max(0))
            } else {
                (state.fb_w, state.fb_h)
            };
            let diameter = if state.maximized || radius <= 0.0 {
                0
            } else {
                ((radius * state.scale.max(1.0) * 2.0).round() as i32).max(2)
            };
            let key = (rw, rh, diameter, state.maximized);
            let changed = HOOK.with(|cell| {
                let mut st = cell.borrow_mut();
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

#[cfg(windows)]
pub use imp::{
    apply_cursor_keyword_now, apply_cursor_shape, apply_frame, find_new_thread_window, install_hook,
    is_win10_fallback, is_window_active, is_window_maximized, set_hook_cursor, thread_windows,
};

#[cfg(not(windows))]
pub fn is_win10_fallback() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgba_to_win32_colorref() {
        assert_eq!(rgba_to_colorref(0x1D6B_43FF), 0x0043_6B1D);
        assert_eq!(rgba_to_colorref(0x8FD3_A8FF), 0x00A8_D38F);
        assert_eq!(rgba_to_colorref(0xFF00_80FF), 0x0080_00FF);
    }

    #[test]
    fn resolves_froglet_default_and_moss_override_borders() {
        let (la, li, lr) = resolve_border_style(WindowBorder::default(), false);
        assert_eq!((la, li, lr), (DEFAULT_LIGHT_ACTIVE_BORDER, DEFAULT_LIGHT_INACTIVE_BORDER, 10.0));

        let (da, di, dr) = resolve_border_style(WindowBorder::default(), true);
        assert_eq!((da, di, dr), (DEFAULT_DARK_ACTIVE_BORDER, DEFAULT_DARK_INACTIVE_BORDER, 10.0));

        // A page that asks for Froglet's green has it, active and inactive, light and dark.
        let green = WindowBorder { active: Some(0x1D6B_43FF), inactive: Some(0xC3CC_C0FF), radius: None };
        assert_eq!(resolve_border_style(green, false), (0x1D6B_43FF, 0xC3CC_C0FF, 10.0));
        let custom = WindowBorder {
            active: Some(0x1122_33FF),
            inactive: Some(0x4455_66FF),
            radius: Some(12.0),
        };
        assert_eq!(resolve_border_style(custom, false), (0x1122_33FF, 0x4455_66FF, 12.0));
    }

    #[test]
    fn fallback_border_applies_only_when_win10_and_unmaximized() {
        let custom = WindowBorder::default();
        assert_eq!(fallback_border(custom, false, true, false, false), None);
        assert_eq!(fallback_border(custom, false, true, true, true), None);
        assert_eq!(fallback_border(custom, false, true, true, false), Some((DEFAULT_LIGHT_ACTIVE_BORDER, 10.0)));
        assert_eq!(fallback_border(custom, true, false, true, false), Some((DEFAULT_DARK_INACTIVE_BORDER, 10.0)));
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
