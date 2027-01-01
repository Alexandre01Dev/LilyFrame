//! FrogEngine's C ABI (`engine.h`, `engine_font.h`), loaded from `Engine.dll` (`Engine.dylib` on macOS) at run time: no
//! import library, no .NET. Only what FrogLight calls; every signature is the header's.
#![allow(dead_code)]

use std::ffi::{CString, c_char, c_void};

pub type GlfwWindow = c_void;
pub type KeyFn = unsafe extern "C" fn(*mut GlfwWindow, i32, i32, i32, i32);
pub type MouseButtonFn = unsafe extern "C" fn(*mut GlfwWindow, i32, i32, i32);
pub type CursorPosFn = unsafe extern "C" fn(*mut GlfwWindow, f64, f64);
pub type ScrollFn = unsafe extern "C" fn(*mut GlfwWindow, f64, f64);
/// The cursor entering the window's content area (1) or leaving it (0).
pub type CursorEnterFn = unsafe extern "C" fn(*mut GlfwWindow, i32);
pub type CharFn = unsafe extern "C" fn(*mut GlfwWindow, u32);
pub type ResizeFn = unsafe extern "C" fn(i32, i32, i32);

#[repr(C)]
pub struct VertexAttribute {
    pub location: u32,
    pub component_count: u32,
    pub stride_floats: i32,
    pub offset_floats: i32,
    pub divisor: u32,
}

/// The engine's library, opened once and kept for the process.
#[cfg(windows)]
pub(crate) mod os {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn SetDllDirectoryW(path: *const u16) -> i32;
    }

    pub struct Library(*mut c_void);

    impl Library {
        pub fn open(path: &std::path::Path) -> Result<Library, String> {
            use std::os::windows::ffi::OsStrExt;
            let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
            unsafe {
                // Its own dependencies (libwinpthread-1.dll) sit beside it.
                if let Some(dir) = path.parent() {
                    SetDllDirectoryW(wide(dir.as_os_str()).as_ptr());
                }
                let module = LoadLibraryW(wide(path.as_os_str()).as_ptr());
                if module.is_null() {
                    return Err(format!("cannot load {}", path.display()));
                }
                Ok(Library(module))
            }
        }

        /// An export, by its NUL-terminated name.
        pub fn symbol(&self, name: &[u8]) -> Option<*mut c_void> {
            let p = unsafe { GetProcAddress(self.0, name.as_ptr()) };
            (!p.is_null()).then_some(p)
        }
    }
}

/// The engine's library on macOS and Linux, through dlopen (libSystem / libc: nothing to link). The JS bridge is opened
/// the same way there (js.rs).
#[cfg(unix)]
pub(crate) mod os {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    #[cfg(target_os = "macos")]
    const RTLD_NOW: c_int = 0x2;
    #[cfg(target_os = "macos")]
    const RTLD_LOCAL: c_int = 0x4;
    #[cfg(not(target_os = "macos"))]
    const RTLD_NOW: c_int = 0x2;
    #[cfg(not(target_os = "macos"))]
    const RTLD_LOCAL: c_int = 0;

    pub struct Library(*mut c_void);

    impl Library {
        pub fn open(path: &std::path::Path) -> Result<Library, String> {
            use std::os::unix::ffi::OsStrExt;
            #[cfg(feature = "static-engine")]
            if path.as_os_str() == super::LINKED {
                return Ok(Library(std::ptr::null_mut()));
            }
            #[cfg(target_os = "ios")]
            if path.as_os_str() == "self" {
                let handle = unsafe { dlopen(std::ptr::null(), RTLD_NOW | RTLD_LOCAL) };
                if handle.is_null() {
                    return Err("cannot dlopen main executable on iOS".to_owned());
                }
                return Ok(Library(handle));
            }
            let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| format!("bad path {}", path.display()))?;
            unsafe {
                let handle = dlopen(c.as_ptr(), RTLD_NOW | RTLD_LOCAL);
                if handle.is_null() {
                    let why = dlerror();
                    let why = if why.is_null() { String::new() } else { CStr::from_ptr(why).to_string_lossy().into_owned() };
                    return Err(format!("cannot load {}: {why}", path.display()));
                }
                Ok(Library(handle))
            }
        }

        /// An export, by its NUL-terminated name.
        pub fn symbol(&self, name: &[u8]) -> Option<*mut c_void> {
            // (The linked engine's: `open` refuses a null handle of any other.)
            #[cfg(feature = "static-engine")]
            if self.0.is_null() {
                return crate::engine_linked::symbol(name);
            }
            let p = unsafe { dlsym(self.0, name.as_ptr() as *const c_char) };
            (!p.is_null()).then_some(p)
        }
    }
}

/// Exports an engine may lack.
#[cfg_attr(test, derive(Default))]
pub struct Optional {
    pub window_set_transparency_hint: Option<unsafe extern "C" fn(i32)>,
    pub glfw_get_window_attrib: Option<unsafe extern "C" fn(*mut GlfwWindow, i32) -> i32>,
    pub engine_request_backend: Option<unsafe extern "C" fn(i32)>,
    pub engine_set_ui_memory_profile: Option<unsafe extern "C" fn(i32)>,
    /// The graphics backend made ahead on a thread of the engine's, the first window taking it (FrogEngine-CPP
    /// lf-engine-parallel on): 1 when started.
    pub engine_prepare_context: Option<unsafe extern "C" fn() -> i32>,
    engine_cancel_prepared_context: Option<unsafe extern "C" fn()>,
    pub engine_backend_kind: Option<unsafe extern "C" fn() -> i32>,
    pub engine_trim_working_set: Option<unsafe extern "C" fn()>,
    /// The GPU memory the driver and the backend keep for the process handed back (FrogEngine-CPP engine.h,
    /// engine_trim_gpu_memory): 1 given back, 0 nothing to do on this backend, -1 no such window.
    pub engine_trim_gpu_memory: Option<unsafe extern "C" fn(i32) -> i32>,
    /// A face at a fractional pixel size (FrogEngine-CPP lf-ui-d3d 142c1a8 on).
    pub font_load_px: Option<unsafe extern "C" fn(*const c_char, f32, i32) -> i32>,
    /// Whether the engine draws a font corrected (FROG_TEXT_RENDERING=edge): 1, 0, -1 for no such font.
    pub font_is_corrected: Option<unsafe extern "C" fn(i32) -> i32>,
    /// A glyph at a quarter-pixel offset of its pen (0..3), as font_get_glyph_info_uv.
    pub font_get_glyph_info_subpixel: Option<GlyphInfoSubpixelFn>,
    pub font_get_glyph_info_variant: Option<GlyphInfoVariantFn>,
    /// Glyphs about to be asked for, drawn several at a time: fonts, codepoints, quarters and flags as
    /// font_get_glyph_info_variant takes them, one of each a glyph; how many were drawn.
    pub font_draw_glyphs_ahead: Option<unsafe extern "C" fn(*const i32, *const u32, *const i32, *const i32, i32) -> i32>,
    /// Whether a glyph's texture is a colour page (an emoji face's COLR glyph composed in its palette's colours, straight
    /// RGBA drawn as an image): 1 yes, 0 no (FrogEngine-CPP lf-color-emoji on).
    pub font_texture_is_color: Option<unsafe extern "C" fn(u32) -> i32>,
    /// A texture made outside the engine (its name, width, height, slot, whether the engine deletes it): drawn from then
    /// on as one of its own.
    pub texture_register_external: Option<unsafe extern "C" fn(u32, i32, i32, i32, i32)>,
    /// A face given back (its FreeType face, its glyphs).
    pub font_unload: Option<unsafe extern "C" fn(i32, i32)>,
    /// The text options of every font made from now on, as FROG_TEXT_RENDERING spells them ("edge": DirectWrite ClearType
    /// with Skia's gamma tables, as Edge draws text): 0 when taken.
    pub font_set_render_preset: Option<unsafe extern "C" fn(*const c_char) -> i32>,
    /// The cursor entering the window and leaving it (FrogEngine-CPP's glfw_set_cursor_enter_callback): without it
    /// nothing says the pointer has gone, and the page keeps hovering what it was last over.
    pub glfw_set_cursor_enter_callback: Option<unsafe extern "C" fn(i32, Option<CursorEnterFn>) -> Option<CursorEnterFn>>,
    /// The system's pointer hidden and held still (1), its moves then given by the same callback as places without bounds,
    /// or given back where it was (0): GLFW_CURSOR_DISABLED (pointer_hold.rs).
    pub glfw_set_cursor_captured: Option<unsafe extern "C" fn(i32, i32)>,
    /// The scroll event being delivered, as the platform gives it (macOS: precise deltas in points, the gesture's
    /// phases): window_scroll_event(dx, dy, flags) -> 1, or 0 where only wheel notches are known.
    pub window_scroll_event: Option<ScrollEventFn>,
    /// Tests: a scroll event put in the window's queue as the system gives it (engine_debug_post_scroll).
    pub engine_debug_post_scroll: Option<unsafe extern "C" fn(i32, f64, f64, i32, i32, i32) -> i32>,
    /// What the input method does in a window before a character is final (macOS; 0 elsewhere): window_text_input(window,
    /// fn), null to turn it off, again to drop what is being composed.
    pub window_text_input: Option<unsafe extern "C" fn(i32, Option<TextInputFn>) -> i32>,
    /// The window's trackpad pinch callback (macOS): window_set_magnify_callback(window, fn).
    pub window_set_magnify_callback: Option<unsafe extern "C" fn(i32, Option<MagnifyFn>)>,
    /// Tests: a pinch delivered to the window's pinch callback (engine_debug_post_magnify).
    pub engine_debug_post_magnify: Option<unsafe extern "C" fn(i32, f64, f64, f64, i32) -> i32>,
    /// A target whose attachments are chosen (colour 1 = RGBA8, depth 0 = none, samples): 0 on success.
    pub engine_create_render_target_ex: Option<CreateTargetExFn>,
    pub engine_destroy_render_target_ex: Option<unsafe extern "C" fn(u32, u32, u32)>,
    /// Draws into a target until it is popped (its size, what it is cleared to), on the render thread's order.
    pub render_target_push_rt: Option<unsafe extern "C" fn(u32, i32, i32, u32, f32, f32, f32, f32, f32)>,
    pub render_target_pop_rt: Option<unsafe extern "C" fn()>,
    /// Present when the engine's UI shader composes a layer's target through a colour matrix (mode 7): only its being
    /// there is read.
    pub engine_ui_shader_modes: Option<unsafe extern "C" fn() -> u32>,
    /// Present (and 1) when the UI shader cuts a run's rounded clip, sent after the Frame block's matrices (160 bytes).
    pub engine_ui_shader_rounded_clip: Option<unsafe extern "C" fn() -> i32>,
    /// The window without the system's decoration, for an app drawing its own title bar.
    pub window_set_decorated: Option<unsafe extern "C" fn(i32, i32)>,
    pub window_is_maximized: Option<unsafe extern "C" fn(i32) -> i32>,
    /// The title bar an app draws, hit-tested by the system: its regions (x, y, width, height each, client pixels) and
    /// their kinds (0 no drag, 1 drag, 2-4 minimise, maximise, close), and the buttons' hover and pressed states
    /// (FrogEngine-CPP lf-window-controls on).
    pub window_set_title_regions: Option<unsafe extern "C" fn(i32, *const f32, *const i32, i32) -> i32>,
    pub window_title_button_state: Option<unsafe extern "C" fn(i32) -> i32>,
    /// The screen the window is on: the monitor's and its work area's x, y, width, height, in the unit of the window's
    /// size (`window_get_size`): desktop pixels on Windows (the window's monitor), GLFW's screen coordinates elsewhere
    /// (the primary monitor; points on macOS). screen.rs makes them CSS pixels.
    pub window_get_screen: Option<unsafe extern "C" fn(i32, *mut i32, *mut i32) -> i32>,
    /// The event pump that sleeps until an event or a timeout, and its wake from any thread (FrogEngine-CPP
    /// lf-wait-events on): what the loop waits on between frames outside Windows, where a worker's message or a pipe's
    /// output then wakes it at once.
    pub window_wait_events_timeout: Option<unsafe extern "C" fn(f64)>,
    pub window_post_empty_event: Option<unsafe extern "C" fn()>,
    /// macOS's own title bar gestures and buttons for a window the page decorates (FrogEngine-CPP's window chrome): a
    /// title bar press handed to the window server as a drag (the press being handled, right after the event pump), the
    /// system's close, minimise and zoom buttons in a bar that tall, the window's corners as the system rounds them,
    /// and zoom (a double click on the title bar).
    pub window_begin_drag: Option<unsafe extern "C" fn(i32) -> i32>,
    pub window_install_system_buttons: Option<unsafe extern "C" fn(i32, i32, f32) -> i32>,
    pub window_set_corner_radius: Option<unsafe extern "C" fn(i32, f32) -> i32>,
    pub window_default_corner_radius: Option<unsafe extern "C" fn(i32) -> f32>,
    pub window_maximize: Option<unsafe extern "C" fn(i32)>,
    pub window_restore: Option<unsafe extern "C" fn(i32)>,
    pub window_iconify: Option<unsafe extern "C" fn(i32)>,
    /// The app's name and id, and its icon (FrogEngine-CPP's engine_window_identity.cpp, 09f6e1e on): identity.rs.
    pub engine_set_app_identity: Option<crate::identity::SetIdentityFn>,
    pub window_set_icon_rgba: Option<crate::identity::SetIconFn>,
    /// A cursor from straight RGBA pixels (engine_cursors.cpp): `cursor: none`'s, a transparent one, where the engine's
    /// `frog_cursor_css` has no cursor for the keyword (`cursor_for_keyword`).
    pub frog_cursor_from_rgba: Option<CursorFromRgbaFn>,
    /// The bound framebuffer read into memory (RGBA, the bottom row first, as glReadPixels; 0 when read): frames handed
    /// to another process (frames_out.rs) without a file.
    pub engine_read_framebuffer: Option<unsafe extern "C" fn(*mut u8, i32, i32) -> i32>,
    /// The bound framebuffer copied on the GPU into a texture shared under a name (FrogEngine-CPP
    /// engine_frame_share.cpp, Direct3D 11: a named NT handle with a keyed mutex): 0 copied, 1 skipped (the reader
    /// still holds the last copy), -1 where the backend cannot share.
    pub engine_share_framebuffer: Option<unsafe extern "C" fn(*const c_char, i32, i32) -> i32>,
    /// The last copy another process shared under a name (above) taken into a texture of this one's, made when it is 0: 0
    /// taken, 1 none new, -1 where there is none.
    pub engine_take_shared_texture: Option<unsafe extern "C" fn(*const c_char, i32, i32, *mut u32) -> i32>,
    /// A texture another device of this process shares by a handle (Direct3D 11's; an IOSurfaceRef on Metal), drawn from as
    /// it is: 0 opened.
    pub engine_open_shared_texture: Option<unsafe extern "C" fn(u64, i32, i32, *mut u32) -> i32>,
    /// What is drawn from now on, the frame begun included, waits on the graphics card for an event (Metal: an
    /// `id<MTLSharedEvent>`) to reach a value: 0 asked.
    pub engine_wait_shared_event: Option<unsafe extern "C" fn(*mut c_void, u64) -> i32>,
    /// How far the graphics card is: the number of the last work sent, and of the last it is done with. 0 said (Metal).
    pub engine_frame_progress: Option<unsafe extern "C" fn(*mut u64, *mut u64) -> i32>,
    /// Other pixels (RGBA) in a texture made of that size: 0 written, -1 where the backend cannot (all but Direct3D 11).
    pub engine_rewrite_texture: Option<unsafe extern "C" fn(u32, i32, i32, *const u8) -> i32>,
    /// As `engine_rewrite_texture`, a part of it alone: its left, top, width and height, its first pixel, and the bytes from
    /// one of its rows to the next.
    pub engine_rewrite_texture_part: Option<unsafe extern "C" fn(u32, i32, i32, i32, i32, *const u8, i32) -> i32>,
    /// The graphics device let go of while nothing is drawn, and made again: 1 when done. All that was made on it, the
    /// fonts too, is to be made again after.
    pub engine_suspend_graphics: Option<unsafe extern "C" fn() -> i32>,
    pub engine_resume_graphics: Option<unsafe extern "C" fn() -> i32>,
    /// The graphics device lent to another library of the process (the pages' WebGL): the device, then who has it.
    pub engine_lend_graphics: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub engine_guest_enter: Option<unsafe extern "C" fn(i32)>,
    pub engine_guest_leave: Option<unsafe extern "C" fn(i32)>,
    pub engine_graphics_back: Option<unsafe extern "C" fn()>,
    /// The handle that says when the screen takes a window's next picture (Windows): the engine's own, the loop's to wait
    /// for once before each from then on (screen_room.rs). Null: the engine waits as it presents.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub engine_window_room: Option<unsafe extern "C" fn(i32) -> *mut c_void>,
}

/// frog_cursor_from_rgba(rgba, width, height, hot x, hot y): the pixels top row first (copied), the hotspot from the top left.
pub type CursorFromRgbaFn = unsafe extern "C" fn(*const u8, i32, i32, i32, i32) -> *mut c_void;

/// A trackpad's pinch: (window, magnification, x, y, phase), the zoom growing by 1 + magnification.
pub type MagnifyFn = unsafe extern "C" fn(i32, f64, f64, f64, i32);
/// FrogEngine's FrogTextInputFn: the window, what the input method did (`FrogTextInput`), its text (UTF-8), two places in
/// it, where the caret is (written for the question that asks it).
pub type TextInputFn = unsafe extern "C" fn(i32, i32, *const c_char, i32, i32, *mut f64) -> i32;

/// window_scroll_event(dx, dy, flags): flags bit 0 precise, bits 1-3 the fingers' phase, bits 4-6 the momentum's.
pub type ScrollEventFn = unsafe extern "C" fn(*mut f64, *mut f64, *mut i32) -> i32;

pub type CreateTargetExFn = unsafe extern "C" fn(i32, i32, i32, i32, i32, *mut u32, *mut u32, *mut u32) -> i32;

/// font_get_glyph_info_subpixel(font, codepoint, quarter, texture, width, height, bearing x, bearing y, advance, u0, v0,
/// u1, v1).
pub type GlyphInfoSubpixelFn = unsafe extern "C" fn(
    i32, u32, i32, *mut u32, *mut i32, *mut i32, *mut i32, *mut i32, *mut i32, *mut f32, *mut f32, *mut f32, *mut f32,
) -> i32;

/// font_get_glyph_info_variant(font, codepoint, quarter, flags, texture, width, height, bearing x, bearing y, advance, u0,
/// v0, u1, v1): a subpixel font's glyph in grayscale (flags FONT_GLYPH_GRAYSCALE), as Edge draws the text of a filtered
/// layer (FrogEngine-CPP lf-text-layers e1cb943 on).
pub type GlyphInfoVariantFn = unsafe extern "C" fn(
    i32, u32, i32, i32, *mut u32, *mut i32, *mut i32, *mut i32, *mut i32, *mut i32, *mut f32, *mut f32, *mut f32, *mut f32,
) -> i32;

/// font_get_glyph_info_variant's flag: the glyph in grayscale.
pub const FONT_GLYPH_GRAYSCALE: i32 = 1;
/// Its other flag: the glyph without the system's font smoothing (macOS), as Chromium draws `-webkit-font-smoothing:
/// antialiased`. An engine without it refuses it (-1).
pub const FONT_GLYPH_UNSMOOTHED: i32 = 2;

macro_rules! engine {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// The engine's exports, resolved once.
        pub struct Engine {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Exports only some engines have (Direct3D 11 and the memory options, FrogEngine-CPP lf-ui-d3d).
            pub optional: Optional,
        }

        impl Engine {
            /// An engine for a test that needs no graphics card: it gives the functions it lets its host call, any other ends the program.
            #[cfg(test)]
            pub fn without_a_card() -> Engine {
                unsafe extern "C" fn unexpected() {
                    eprintln!("an export of the engine this test does not stand in for was called");
                    std::process::abort();
                }
                Engine {
                    optional: Optional::default(),
                    // SAFETY: called with whatever arguments, it reads none and never comes back.
                    $($name: unsafe { std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn($($arg),*) $(-> $ret)?>(unexpected) },)*
                }
            }

            /// Loads the engine (`Engine.dll`, `Engine.dylib`) from `path` and resolves every export FrogLight needs.
            pub fn load(path: &std::path::Path) -> Result<Engine, String> {
                let library = os::Library::open(path)?;
                let _ = LOADED_FROM.set(path.to_path_buf());
                unsafe {
                    let find = |name: &[u8]| library.symbol(name);
                    let optional = Optional {
                        engine_request_backend: find(b"engine_request_backend\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_set_ui_memory_profile: find(b"engine_set_ui_memory_profile\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_prepare_context: find(b"engine_prepare_context\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_cancel_prepared_context: find(b"engine_cancel_prepared_context\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                        engine_backend_kind: find(b"engine_backend_kind\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_trim_working_set: find(b"engine_trim_working_set\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                        engine_trim_gpu_memory: find(b"engine_trim_gpu_memory\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        font_load_px: find(b"font_load_px\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, f32, i32) -> i32>(p)),
                        font_is_corrected: find(b"font_is_corrected\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        font_get_glyph_info_subpixel: find(b"font_get_glyph_info_subpixel\0")
                            .map(|p| std::mem::transmute::<*mut c_void, GlyphInfoSubpixelFn>(p)),
                        font_get_glyph_info_variant: find(b"font_get_glyph_info_variant\0")
                            .map(|p| std::mem::transmute::<*mut c_void, GlyphInfoVariantFn>(p)),
                        font_draw_glyphs_ahead: find(b"font_draw_glyphs_ahead\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const i32, *const u32, *const i32, *const i32, i32) -> i32>(p)),
                        font_texture_is_color: find(b"font_texture_is_color\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32) -> i32>(p)),
                        texture_register_external: find(b"texture_register_external\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, i32, i32)>(p)),
                        font_unload: find(b"font_unload\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32)>(p)),
                        font_set_render_preset: find(b"font_set_render_preset\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char) -> i32>(p)),
                        glfw_set_cursor_enter_callback: find(b"glfw_set_cursor_enter_callback\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, Option<CursorEnterFn>) -> Option<CursorEnterFn>>(p)),
                        glfw_set_cursor_captured: find(b"glfw_set_cursor_captured\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32)>(p)),
                        window_scroll_event: find(b"window_scroll_event\0")
                            .map(|p| std::mem::transmute::<*mut c_void, ScrollEventFn>(p)),
                        engine_debug_post_scroll: find(b"engine_debug_post_scroll\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, f64, f64, i32, i32, i32) -> i32>(p)),
                        window_text_input: find(b"window_text_input\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, Option<TextInputFn>) -> i32>(p)),
                        window_set_magnify_callback: find(b"window_set_magnify_callback\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, Option<MagnifyFn>)>(p)),
                        engine_debug_post_magnify: find(b"engine_debug_post_magnify\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, f64, f64, f64, i32) -> i32>(p)),
                        engine_create_render_target_ex: find(b"engine_create_render_target_ex\0")
                            .map(|p| std::mem::transmute::<*mut c_void, CreateTargetExFn>(p)),
                        engine_destroy_render_target_ex: find(b"engine_destroy_render_target_ex\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, u32, u32)>(p)),
                        render_target_push_rt: find(b"render_target_push_rt\0").map(|p| {
                            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, u32, f32, f32, f32, f32, f32)>(p)
                        }),
                        render_target_pop_rt: find(b"render_target_pop_rt\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                        engine_ui_shader_modes: find(b"engine_ui_shader_modes\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> u32>(p)),
                        engine_ui_shader_rounded_clip: find(b"engine_ui_shader_rounded_clip\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        window_set_transparency_hint: find(b"window_set_transparency_hint\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        glfw_get_window_attrib: find(b"glfwGetWindowAttrib\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut GlfwWindow, i32) -> i32>(p)),
                        window_set_decorated: find(b"window_set_decorated\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32)>(p)),
                        window_is_maximized: find(b"window_is_maximized\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        window_set_title_regions: find(b"window_set_title_regions\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, *const f32, *const i32, i32) -> i32>(p)),
                        window_title_button_state: find(b"window_title_button_state\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        window_get_screen: find(b"window_get_screen\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, *mut i32, *mut i32) -> i32>(p)),
                        window_wait_events_timeout: find(b"window_wait_events_timeout\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(f64)>(p)),
                        window_post_empty_event: find(b"window_post_empty_event\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                        window_begin_drag: find(b"window_begin_drag\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        window_install_system_buttons: find(b"window_install_system_buttons\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32, f32) -> i32>(p)),
                        window_set_corner_radius: find(b"window_set_corner_radius\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, f32) -> i32>(p)),
                        window_default_corner_radius: find(b"window_default_corner_radius\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> f32>(p)),
                        window_maximize: find(b"window_maximize\0").map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        window_restore: find(b"window_restore\0").map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        window_iconify: find(b"window_iconify\0").map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_set_app_identity: find(b"engine_set_app_identity\0")
                            .map(|p| std::mem::transmute::<*mut c_void, crate::identity::SetIdentityFn>(p)),
                        window_set_icon_rgba: find(b"window_set_icon_rgba\0")
                            .map(|p| std::mem::transmute::<*mut c_void, crate::identity::SetIconFn>(p)),
                        frog_cursor_from_rgba: find(b"frog_cursor_from_rgba\0")
                            .map(|p| std::mem::transmute::<*mut c_void, CursorFromRgbaFn>(p)),
                        engine_read_framebuffer: find(b"engine_read_framebuffer\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut u8, i32, i32) -> i32>(p)),
                        engine_share_framebuffer: find(b"engine_share_framebuffer\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, i32, i32) -> i32>(p)),
                        engine_take_shared_texture: find(b"engine_take_shared_texture\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, i32, i32, *mut u32) -> i32>(p)),
                        engine_open_shared_texture: find(b"engine_open_shared_texture\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u64, i32, i32, *mut u32) -> i32>(p)),
                        engine_wait_shared_event: find(b"engine_wait_shared_event\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, u64) -> i32>(p)),
                        engine_frame_progress: find(b"engine_frame_progress\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut u64, *mut u64) -> i32>(p)),
                        engine_rewrite_texture: find(b"engine_rewrite_texture\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, *const u8) -> i32>(p)),
                        engine_rewrite_texture_part: find(b"engine_rewrite_texture_part\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, i32, i32, *const u8, i32) -> i32>(p)),
                        engine_suspend_graphics: find(b"engine_suspend_graphics\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_resume_graphics: find(b"engine_resume_graphics\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_window_room: find(b"engine_window_room\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> *mut c_void>(p)),
                        engine_lend_graphics: find(b"engine_lend_graphics\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> *mut c_void>(p)),
                        engine_guest_enter: find(b"engine_guest_enter\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_guest_leave: find(b"engine_guest_leave\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_graphics_back: find(b"engine_graphics_back\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                    };
                    // Font fallback by character (FrogEngine-CPP lf-font-fallback on): the engine's choice, as Edge's on
                    // Windows, for the pages compiled in the process (the compiler's runs and "#text-runs" boxes).
                    lilyframe_host::font_fallback::install(
                        find(b"font_fallback_runs\0")
                            .map(|p| std::mem::transmute::<*mut c_void, lilyframe_host::font_fallback::RunsFn>(p)),
                    );
                    // Emoji sequences as their face shapes them (FrogEngine-CPP lf-emoji-sequences on): the hosts' texts given
                    // to the core with each sequence a stand-in the engine draws as the shaped cluster.
                    lilyframe_host::clusters::install(
                        find(b"font_shape_clusters\0")
                            .map(|p| std::mem::transmute::<*mut c_void, lilyframe_host::clusters::ShapeFn>(p)),
                        find(b"font_cluster_advance\0")
                            .map(|p| std::mem::transmute::<*mut c_void, lilyframe_host::clusters::AdvanceFn>(p)),
                    );
                    // Its ligatures and an icon font's words (`font_shape_sequence`), the same way.
                    lilyframe_host::clusters::install_sequence(
                        find(b"font_shape_sequence\0")
                            .map(|p| std::mem::transmute::<*mut c_void, lilyframe_host::clusters::ShapeFn>(p)),
                    );
                    // The black box (FrogEngine-CPP engine_trace.cpp, feat/boite-noire on): all its exports, or none.
                    {
                        use lilyframe_host::blackbox as bb;
                        macro_rules! sym {
                            ($n:literal, $t:ty) => {
                                find(concat!($n, "\0").as_bytes()).map(|p| std::mem::transmute::<*mut c_void, $t>(p))
                            };
                        }
                        if let (Some(enabled), Some(category), Some(begin), Some(end), Some(complete), Some(instant), Some(counter), Some(log), Some(set_meta), Some(set_thread_name), Some(report)) = (
                            sym!("frog_trace_enabled", bb::EnabledFn),
                            sym!("frog_trace_category", bb::CategoryFn),
                            sym!("frog_trace_begin", bb::BeginFn),
                            sym!("frog_trace_end", bb::EndFn),
                            sym!("frog_trace_complete", bb::CompleteFn),
                            sym!("frog_trace_instant", bb::InstantFn),
                            sym!("frog_trace_counter", bb::CounterFn),
                            sym!("frog_trace_log", bb::LogFn),
                            sym!("frog_trace_set_meta", bb::MetaFn),
                            sym!("frog_trace_set_thread_name", bb::ThreadNameFn),
                            sym!("frog_trace_report", bb::ReportFn),
                        ) {
                            bb::install(bb::Exports { enabled, category, begin, end, complete, instant, counter, log, set_meta, set_thread_name, report });
                        }
                        // The project's `blackbox` line (phase 2 engines; an older one has no frog_trace_configure).
                        if let Some(configure) = sym!("frog_trace_configure", bb::ConfigureFn) {
                            bb::install_configure(configure);
                        }
                    }
                    let engine = Engine {
                        optional,
                        $($name: {
                            let Some(symbol) = find(concat!(stringify!($name), "\0").as_bytes()) else {
                                return Err(format!("{} has no export {}", path.display(), stringify!($name)));
                            };
                            std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(symbol)
                        },)*
                    };
                    // Kept loaded for the process: every pointer above is into it.
                    std::mem::forget(library);
                    Ok(engine)
                }
            }
        }
    };
}

/// Own only a preparation started by this launch. If opening the app fails,
/// wait for that worker and release the unused device before returning.
pub struct PreparedContext(Option<unsafe extern "C" fn()>);

impl Optional {
    pub fn prepare_context(&self) -> PreparedContext {
        // SAFETY: the engine stays loaded for the process. The host set the
        // renderer and memory profile before asking for the first device.
        let started = self.engine_prepare_context.is_some_and(|prepare| unsafe { prepare() == 1 });
        PreparedContext(if started { self.engine_cancel_prepared_context } else { None })
    }
}

impl Drop for PreparedContext {
    fn drop(&mut self) {
        if let Some(cancel) = self.0 {
            // SAFETY: the engine makes this a no-op once a window took the device.
            unsafe { cancel() };
        }
    }
}

engine! {
    engine_init: fn() -> i32;
    engine_set_threading_mode: fn(i32);
    window_create: fn(i32, i32, *const c_char, i32) -> i32;
    window_poll_events: fn();
    window_should_close: fn(i32) -> i32;
    window_destroy: fn(i32);
    window_swap_buffers: fn(i32);
    // Presents as window_swap_buffers does, and lets the engine's interface memory profile trim the working set after
    // the load's tail and after bursts (engine_memory onPresent, FrogEngine-CPP lf-ui-d3d caa72b8).
    render_swap_buffers: fn(i32);
    window_set_vsync: fn(i32, i32);
    window_get_framebuffer_size: fn(i32, *mut i32, *mut i32);
    window_get_size: fn(i32, *mut i32, *mut i32);
    window_make_context_current: fn(i32);
    window_set_resize_callback: fn(Option<ResizeFn>);
    window_set_hidden_hint: fn(i32);
    window_show: fn(i32);
    window_set_title: fn(i32, *const c_char);
    window_get_glfw_handle: fn(i32) -> *mut GlfwWindow;
    window_is_focused: fn(i32) -> i32;
    glfw_set_key_callback: fn(i32, Option<KeyFn>) -> Option<KeyFn>;
    glfw_set_mouse_button_callback: fn(i32, Option<MouseButtonFn>) -> Option<MouseButtonFn>;
    glfw_set_cursor_pos_callback: fn(i32, Option<CursorPosFn>) -> Option<CursorPosFn>;
    glfw_set_scroll_callback: fn(i32, Option<ScrollFn>) -> Option<ScrollFn>;
    glfw_set_char_callback: fn(i32, Option<CharFn>) -> Option<CharFn>;
    glfw_get_cursor_pos: fn(i32, *mut f64, *mut f64);
    glfw_get_clipboard: fn(i32) -> *const c_char;
    glfw_set_clipboard: fn(i32, *const c_char);
    frog_cursor_css: fn(i32) -> *mut c_void;
    frog_cursor_set: fn(i32, *mut c_void);
    engine_get_builtin_shader: fn(*const c_char) -> *const c_char;
    create_shader: fn(*const c_char, *const c_char, i32) -> i32;
    use_shader: fn(i32, i32);
    shader_set_int: fn(i32, *const c_char, i32, i32);
    shader_bind_uniform_block: fn(i32, *const c_char, u32, i32);
    create_uniform_buffer: fn(u32, u32, i32) -> u32;
    create_pipeline: fn(i32, bool, i32, i32, i32) -> u32;
    buffer_create: fn(*mut f32, i32, i32) -> u32;
    buffer_create_dynamic: fn(i32, i32) -> u32;
    buffer_delete: fn(u32, i32);
    vertex_layout_create: fn(u32, *const VertexAttribute, i32, i32) -> u32;
    vertex_layout_add_attributes: fn(u32, u32, *const VertexAttribute, i32, i32);
    vertex_layout_delete: fn(u32, i32);
    index_buffer_create: fn(*mut u32, i32, i32) -> u32;
    index_buffer_delete: fn(u32, i32);
    vertex_layout_set_index_buffer: fn(u32, u32, i32);
    vertex_layout_bind_rt: fn(u32);
    draw_elements_rt: fn(i32, i32, u32, usize);
    draw_elements_instanced_base_rt: fn(i32, i32, u32, usize, i32, u32);
    texture_create_from_pixels: fn(*const u8, i32, i32, i32, i32, i32, i32) -> u32;
    texture_delete: fn(u32, i32);
    render_set_viewport: fn(i32);
    // Starts the window's frame: under Direct3D 11, 12 and Vulkan it reads the window's size and resizes the swap
    // chain to it (render_set_viewport and render_swap_buffers do not), then binds and clears the back buffer.
    window_clear: fn(i32);
    render_make_context_current: fn(i32) -> i32;
    bind_pipeline_rt: fn(u32);
    use_shader_rt: fn(i32);
    update_uniform_buffer_rt: fn(u32, *const c_void, u32);
    buffer_update_rt: fn(u32, i32, i32, *const f32);
    texture_bind_rt: fn(u32, i32);
    draw_arrays_rt: fn(u32, i32, i32, i32);
    set_clear_color_rt: fn(f32, f32, f32, f32);
    clear_rt: fn();
    engine_set_scissor_rt: fn(i32, i32, i32, i32);
    engine_scissor_enable_rt: fn(bool);
    engine_debug_capture_framebuffer: fn(*const c_char, i32, i32) -> i32;
    engine_bind_framebuffer_no_clear: fn(u32);
    engine_create_render_target: fn(i32, i32, *mut u32, *mut u32, *mut u32) -> i32;
    engine_bind_render_target: fn(u32, i32, i32);
    engine_bind_window_framebuffer: fn(i32);
    engine_set_render_target_clear_color: fn(f32, f32, f32, f32);
    render_api_version: fn() -> *const c_char;
    font_init: fn() -> i32;
    font_load: fn(*const c_char, i32, i32) -> i32;
    font_get_glyph_info_uv: fn(i32, u32, *mut u32, *mut i32, *mut i32, *mut i32, *mut i32, *mut i32, *mut f32, *mut f32, *mut f32, *mut f32) -> i32;
    font_cache_char_range: fn(i32, u32, u32, i32);
    font_get_metrics: fn(i32, *mut i32, *mut i32, *mut i32);
}

/// A C string for a call (interior NULs dropped).
pub fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// The place of an engine linked into this program: no file.
#[cfg(feature = "static-engine")]
const LINKED: &str = "(linked into FrogLight)";

/// Where the engine was loaded from (`Engine::load`).
static LOADED_FROM: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The same module, opened again once and kept for the process (`symbol`).
static OPENED: std::sync::OnceLock<Opened> = std::sync::OnceLock::new();

struct Opened(os::Library);

// SAFETY: a module's handle, never closed, only looked up in (dlsym and GetProcAddress may be called from any thread).
unsafe impl Send for Opened {}
// SAFETY: as above.
unsafe impl Sync for Opened {}

/// Another export of the engine already loaded, by its NUL-terminated name. For exports only one part of FrogLight uses,
/// such as GLFW's own functions the Electron windows call (`electron.rs`). The library is opened again once: opened at
/// each call, it was a third of what the window did for each picture of a film (its NSWindow asked at each frame).
pub fn symbol(name: &[u8]) -> Option<*mut c_void> {
    if OPENED.get().is_none() {
        let library = os::Library::open(LOADED_FROM.get()?).ok()?;
        // (Another thread may have been first: its handle is kept, this one left open.)
        if let Err(again) = OPENED.set(Opened(library)) {
            std::mem::forget(again);
        }
    }
    OPENED.get()?.0.symbol(name)
}

/// The engine's choice of a font for the characters a text's own lacks (emoji, another script), alone: for a page compiled
/// to be shown by a host that compiles nothing. Whether there is one.
pub fn install_font_fallback() -> bool {
    let library = find().and_then(|path| os::Library::open(&path).ok());
    if let Some(library) = library {
        if let Some(runs) = library.symbol(b"font_fallback_runs\0") {
            // SAFETY: the engine's export of that name (engine_font.h), in a library kept loaded for the process.
            let runs = unsafe { std::mem::transmute::<*mut c_void, lilyframe_host::font_fallback::RunsFn>(runs) };
            lilyframe_host::font_fallback::install(Some(runs));
        }
        std::mem::forget(library);
    }
    lilyframe_host::font_fallback::platform().is_some()
}

/// The engine library's file name on this platform.
pub const LIBRARY: &str = if cfg!(windows) { "Engine.dll" } else if cfg!(target_os = "macos") { "Engine.dylib" } else { "libEngine.so" };

/// The export that tells an engine FrogLight can use from one it cannot: `font_fallback_runs` came with the faces of font
/// collections (`file#index`, FrogEngine-CPP f276ccd, 24/11/2026). The engine declares no version of its own; an engine
/// without it takes `cambria.ttc#0`, the name the compiler gives a collection's face, for a file that does not exist:
/// its text is not drawn (all running text of the corpus page layout-multicol, in Cambria), and it has no font fallback
/// by character.
pub const CURRENT_EXPORT: &str = "font_fallback_runs";

/// Whether the library at `path` exports `name`, read from the file without loading it (a stale engine is never loaded
/// to be looked at): a Windows DLL's export table (PE); elsewhere the name as a NUL-terminated string in the file. False
/// for a file that cannot be read or is no library.
pub fn exports(path: &std::path::Path, name: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut magic = [0u8; 2];
    if file.read_exact(&mut magic).is_err() {
        return false;
    }
    if &magic == b"MZ" {
        // A DLL: its headers and its export directory read, not the whole image (Engine.dll is 16 MB, read at every
        // start for this one name).
        let mut read = |at: usize, len: usize| -> Option<Vec<u8>> {
            file.seek(SeekFrom::Start(at as u64)).ok()?;
            let mut bytes = Vec::new();
            (&mut file).take(len as u64).read_to_end(&mut bytes).ok()?;
            Some(bytes)
        };
        return pe_exports(&mut read).is_some_and(|names| names.iter().any(|n| n == name.as_bytes()));
    }
    // Scan ELF and Mach-O once for the same NUL-terminated name, checking its prefix
    // (NUL or NUL + underscore) only on a match. Keep just enough for a split name.
    let mut file = magic.as_slice().chain(file);
    let mut symbol = name.as_bytes().to_vec();
    symbol.push(0);
    let overlap = symbol.len() + 1;
    let mut buf = vec![0; 128 * 1024 + overlap];
    let mut kept = 0;
    loop {
        let n = match file.read(&mut buf[kept..]) {
            Ok(0) => return false,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        };
        let end = kept + n;
        if buf[..end].windows(symbol.len()).enumerate().any(|(i, s)| {
            s[0] == symbol[0] && s == symbol.as_slice() && (buf[..i].ends_with(b"\0") || buf[..i].ends_with(b"\0_"))
        }) {
            return true;
        }
        kept = end.min(overlap);
        buf.copy_within(end - kept..end, 0);
    }
}

/// The names a PE image (a DLL) exports, read through `read(at, len)` (at most `len` bytes of the file from `at`, fewer
/// at its end): its headers, then its export directory, where the names' table and the names are; a name elsewhere is
/// read on its own. None when its headers or its export table do not hold together.
fn pe_exports(read: &mut dyn FnMut(usize, usize) -> Option<Vec<u8>>) -> Option<Vec<Vec<u8>>> {
    fn u16_at(b: &[u8], at: usize) -> Option<u16> {
        b.get(at..at.checked_add(2)?).map(|s| u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32_at(b: &[u8], at: usize) -> Option<u32> {
        b.get(at..at.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    let mut head = read(0, 4096)?;
    let pe = u32_at(&head, 0x3C)? as usize;
    if pe > 1 << 20 {
        return None;
    }
    if head.len() < pe + 24 {
        head = read(0, pe + 24)?;
    }
    if head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let sections = (u16_at(&head, pe + 6)? as usize).min(96);
    let optional_size = u16_at(&head, pe + 20)? as usize;
    let optional = pe + 24;
    let table = optional + optional_size;
    if head.len() < table + 40 * sections {
        head = read(0, table + 40 * sections)?;
    }
    // The export directory: the first data directory (96 bytes into a PE32 optional header, 112 into a PE32+ one).
    let (count_at, directory_at) = match u16_at(&head, optional)? {
        0x10B => (optional + 92, optional + 96),
        0x20B => (optional + 108, optional + 112),
        _ => return None,
    };
    if u32_at(&head, count_at)? == 0 {
        return None;
    }
    let export_rva = u32_at(&head, directory_at)? as usize;
    let export_size = (u32_at(&head, directory_at + 4)? as usize).clamp(40, 16 << 20);
    let offset = |rva: usize| -> Option<usize> {
        (0..sections).find_map(|i| {
            let s = table + 40 * i;
            let (size, va, raw_size, raw) =
                (u32_at(&head, s + 8)? as usize, u32_at(&head, s + 12)? as usize, u32_at(&head, s + 16)? as usize, u32_at(&head, s + 20)? as usize);
            (rva >= va && rva < va + size.max(raw_size)).then(|| raw + (rva - va))
        })
    };
    let directory = read(offset(export_rva)?, export_size)?;
    // `len` bytes of the image at `rva` (fewer at the directory's end): from the directory when they start there.
    let mut piece = |rva: usize, len: usize| -> Option<Vec<u8>> {
        match rva.checked_sub(export_rva) {
            Some(at) if at < directory.len() => Some(directory[at..(at + len).min(directory.len())].to_vec()),
            _ => read(offset(rva)?, len),
        }
    };
    let count = (u32_at(&directory, 24)? as usize).min(1 << 16);
    let names = piece(u32_at(&directory, 32)? as usize, 4 * count)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let rest = piece(u32_at(&names, 4 * i)? as usize, 512)?;
        let end = rest.iter().position(|&c| c == 0)?;
        out.push(rest[..end].to_vec());
    }
    Some(out)
}

/// Why an engine is refused (it does not export `CURRENT_EXPORT`), to say on stderr.
fn stale(path: &std::path::Path) -> String {
    format!(
        "froglight: {} is an engine older than FrogEngine-CPP f276ccd (24/11/2026: no {CURRENT_EXPORT}): it does not read a font \
         collection's faces (\"file#index\") and their text would not be drawn",
        path.display()
    )
}

/// Whether the developers' own builds, in their home folder, are looked for: by a debug build, or when `LILYFRAME_DEVELOPER=1`
/// says so. A release build found an engine there that its package lacked, and passed its maker's trial.
pub fn developers_too() -> bool {
    cfg!(debug_assertions) || std::env::var_os("LILYFRAME_DEVELOPER").is_some_and(|v| v == "1")
}

/// Where the engine is: `FROG_ENGINE`, beside the executable, then the developers' builds (`developers_too`). An engine found there
/// that is older than the fonts' faces (`CURRENT_EXPORT`) is refused, said on stderr, and the next one taken: a default
/// run never takes a stale engine. `FROG_ENGINE` is taken whatever it is (the caller named it), with the same warning.
#[cfg_attr(feature = "static-engine", allow(unreachable_code))]
pub fn find() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    #[cfg(target_os = "ios")]
    return Some(PathBuf::from("self"));
    // (FROG_ENGINE names no other: an application's FrogLight opens no engine a variable names.)
    #[cfg(feature = "static-engine")]
    return Some(PathBuf::from(LINKED));
    if let Ok(p) = std::env::var("FROG_ENGINE")
        && !p.is_empty()
    {
        let p = PathBuf::from(p);
        if p.exists() && !exports(&p, CURRENT_EXPORT) {
            eprintln!("{}; taken all the same: FROG_ENGINE names it", stale(&p));
        }
        return Some(p);
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(LIBRARY));
    }
    if !developers_too() {
        return first_current(candidates);
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        candidates.extend(mac_candidates(&PathBuf::from(home)));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        // (FrogEngine-CPP-lf-d3d's build was first here, for Direct3D 11 before Core/runtimes had it: its last build, of
        // 23/11/2026, is older than the fonts' faces, and every default run took it.)
        candidates.push(home.join(r"RiderProjects\lf-wt\lily-host\Core\runtimes\win-x64\native\Engine.dll"));
        candidates.push(home.join(r"RiderProjects\lf-wt\integration\Core\runtimes\win-x64\native\Engine.dll"));
    }
    first_current(candidates)
}

/// Where a Mac's engine is looked for under `home`, in order: FrogEngine-CPP's own release build first (its main branch
/// has the Metal backend since lf-unified-metal was merged, and it is the build kept up to date), then the worktree that
/// had the Metal backend before (lf-ui-metal), then the C# hosts' runtimes folders. The worktree's build came first
/// until 30/11/2026: built on 24/11, it draws 11 of the UI shader's modes, without mode 11 (a rectangle with corners
/// of their own), so every default run drew a ring of mixed colours with rounded corners (a spinner's
/// `border-top-color` with `border-radius: 50%`) as a square.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mac_candidates(home: &std::path::Path) -> Vec<std::path::PathBuf> {
    [
        "CLionProjects/FrogEngine-CPP/cmake-build-release/Engine.dylib",
        "CLionProjects/frogcpp-wt/lf-ui-metal/cmake-build-release/Engine.dylib",
        "RiderProjects/lf-wt/lily-metal/Core/runtimes/osx-arm64/native/Engine.dylib",
        "RiderProjects/lf-wt/integration/Core/runtimes/osx-arm64/native/Engine.dylib",
    ]
    .iter()
    .map(|p| home.join(p))
    .collect()
}

/// The first of `candidates` that exists and is current (`CURRENT_EXPORT`); each existing one refused said on stderr.
fn first_current(candidates: Vec<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    candidates.into_iter().filter(|p| p.exists()).find(|p| {
        let current = exports(p, CURRENT_EXPORT);
        if !current {
            eprintln!("{}: refused, the next engine is looked for", stale(p));
        }
        current
    })
}

#[cfg(test)]
mod find_tests {
    use super::*;

    /// A library's exports are read whichever way its string table names a C symbol: bare, as an ELF's, and with the
    /// leading underscore of a Mach-O's (a Mac's engine, refused by every FrogLight until this was read).
    #[test]
    fn an_exported_name_is_read_bare_and_underscored() {
        let dir = std::env::temp_dir().join(format!("froglight-exports-forms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(LIBRARY);
        for name in ["font_fallback_runs", "_font_fallback_runs"] {
            std::fs::write(&file, [b"\x7fELF padding\0".as_slice(), name.as_bytes(), b"\0 more\0".as_slice()].concat()).unwrap();
            assert!(exports(&file, CURRENT_EXPORT), "{name} not read");
            // A name that only starts the same, or is not a string of its own, is not this export.
            assert!(!exports(&file, "font_fallback_run"));
            assert!(!exports(&file, "fallback_runs"));
            // Only the trailing NUL lands in the next block. Neither prefix may be lost.
            let mut large = vec![b'x'; 128 * 1024 + usize::from(!name.starts_with('_'))];
            large.push(0);
            large.extend_from_slice(name.as_bytes());
            large.push(0);
            std::fs::write(&file, large).unwrap();
            assert!(exports(&file, CURRENT_EXPORT), "split {name} not read");
        }
        std::fs::write(&file, b"\x7fELF padding\0xfont_fallback_runs\0").unwrap();
        assert!(!exports(&file, CURRENT_EXPORT));
        assert!(!exports(&dir.join("missing-engine"), CURRENT_EXPORT));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Mac takes FrogEngine-CPP's own build before the lf-ui-metal worktree's when both are there and current (the
    /// worktree's, older, drew mixed-colour rounded borders square), and the worktree's when it alone is.
    #[test]
    fn a_macs_engine_is_the_repositorys_build_first() {
        let home = std::env::temp_dir().join(format!("froglight-engine-order-{}", std::process::id()));
        let main = home.join("CLionProjects/FrogEngine-CPP/cmake-build-release/Engine.dylib");
        let worktree = home.join("CLionProjects/frogcpp-wt/lf-ui-metal/cmake-build-release/Engine.dylib");
        for p in [&main, &worktree] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"\xcf\xfa\xed\xfe padding\0_font_fallback_runs\0").unwrap();
        }
        assert_eq!(first_current(mac_candidates(&home)), Some(main.clone()));
        std::fs::remove_file(&main).unwrap();
        assert_eq!(first_current(mac_candidates(&home)), Some(worktree));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The engines this machine has, when it has them: one current, one from before the fonts' faces.
    fn engines() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
        let home = std::path::PathBuf::from(std::env::var("USERPROFILE").ok()?);
        let current = std::env::var("FROG_ENGINE").ok().filter(|p| !p.is_empty()).map(std::path::PathBuf::from)?;
        let stale = home.join(r"CLionProjects\FrogEngine-CPP-lf-d3d\cmake-build-release\Engine.dll");
        (current.exists() && stale.exists()).then_some((current, stale))
    }

    #[test]
    fn a_dlls_exports_are_read_from_its_file() {
        let Some((current, stale)) = engines() else {
            eprintln!("(no current and stale engine on this machine: skipped)");
            return;
        };
        assert!(exports(&current, CURRENT_EXPORT), "{}", current.display());
        assert!(exports(&current, "font_load") && exports(&current, "engine_ui_shader_modes"));
        assert!(!exports(&current, "font_fallback_run") && !exports(&current, "no_such_export"));
        // The engine of 23/11, before the fonts' faces: it exports the rest, not this.
        assert!(exports(&stale, "font_load"), "{}", stale.display());
        assert!(!exports(&stale, CURRENT_EXPORT));
        // Never loaded to be read: a library that cannot be loaded at all is read the same.
        let dir = std::env::temp_dir().join(format!("froglight-exports-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("Engine.dll");
        std::fs::copy(&current, &copy).unwrap();
        assert!(exports(&copy, CURRENT_EXPORT));
        // Cut short, or no library: nothing, and no panic.
        let bytes = std::fs::read(&current).unwrap();
        for len in [0, 2, 0x40, 0x200, 4096, bytes.len() / 2] {
            std::fs::write(&copy, &bytes[..len]).unwrap();
            let _ = exports(&copy, CURRENT_EXPORT);
        }
        std::fs::write(&copy, b"MZ not a library").unwrap();
        assert!(!exports(&copy, CURRENT_EXPORT));
        assert!(!exports(&dir.join("missing.dll"), CURRENT_EXPORT));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stale_engine_is_passed_over_for_the_next() {
        let Some((current, stale)) = engines() else {
            eprintln!("(no current and stale engine on this machine: skipped)");
            return;
        };
        let missing = std::env::temp_dir().join("froglight-no-engine-here").join(LIBRARY);
        assert_eq!(first_current(vec![missing.clone(), stale.clone(), current.clone()]), Some(current.clone()));
        assert_eq!(first_current(vec![stale.clone()]), None);
        assert_eq!(first_current(vec![current.clone(), stale]), Some(current));
        assert_eq!(first_current(vec![missing]), None);
    }
}
