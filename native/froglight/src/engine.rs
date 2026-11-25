//! FrogEngine's C ABI (`engine.h`, `engine_font.h`), loaded from `Engine.dll` (`Engine.dylib` on macOS) at run time: no
//! import library, no .NET. Only what FrogLight calls; every signature is the header's.
#![allow(dead_code)]

use std::ffi::{CString, c_char, c_void};

pub type GlfwWindow = c_void;
pub type KeyFn = unsafe extern "C" fn(*mut GlfwWindow, i32, i32, i32, i32);
pub type MouseButtonFn = unsafe extern "C" fn(*mut GlfwWindow, i32, i32, i32);
pub type CursorPosFn = unsafe extern "C" fn(*mut GlfwWindow, f64, f64);
pub type ScrollFn = unsafe extern "C" fn(*mut GlfwWindow, f64, f64);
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
mod os {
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
            let p = unsafe { dlsym(self.0, name.as_ptr() as *const c_char) };
            (!p.is_null()).then_some(p)
        }
    }
}

/// Exports an engine may lack.
pub struct Optional {
    pub engine_request_backend: Option<unsafe extern "C" fn(i32)>,
    pub engine_set_ui_memory_profile: Option<unsafe extern "C" fn(i32)>,
    /// The graphics backend made ahead on a thread of the engine's, the first window taking it (FrogEngine-CPP
    /// lf-engine-parallel on): 1 when started.
    pub engine_prepare_context: Option<unsafe extern "C" fn() -> i32>,
    pub engine_backend_kind: Option<unsafe extern "C" fn() -> i32>,
    pub engine_trim_working_set: Option<unsafe extern "C" fn()>,
    /// A face at a fractional pixel size (FrogEngine-CPP lf-ui-d3d 142c1a8 on).
    pub font_load_px: Option<unsafe extern "C" fn(*const c_char, f32, i32) -> i32>,
    /// Whether the engine draws a font corrected (FROG_TEXT_RENDERING=edge): 1, 0, -1 for no such font.
    pub font_is_corrected: Option<unsafe extern "C" fn(i32) -> i32>,
    /// A glyph at a quarter-pixel offset of its pen (0..3), as font_get_glyph_info_uv.
    pub font_get_glyph_info_subpixel: Option<GlyphInfoSubpixelFn>,
    pub font_get_glyph_info_variant: Option<GlyphInfoVariantFn>,
    /// Whether a glyph's texture is a colour page (an emoji face's COLR glyph composed in its palette's colours, straight
    /// RGBA drawn as an image): 1 yes, 0 no (FrogEngine-CPP lf-color-emoji on).
    pub font_texture_is_color: Option<unsafe extern "C" fn(u32) -> i32>,
    /// A face given back (its FreeType face, its glyphs).
    pub font_unload: Option<unsafe extern "C" fn(i32, i32)>,
    /// The text options of every font made from now on, as FROG_TEXT_RENDERING spells them ("edge": DirectWrite ClearType
    /// with Skia's gamma tables, as Edge draws text): 0 when taken.
    pub font_set_render_preset: Option<unsafe extern "C" fn(*const c_char) -> i32>,
    /// The scroll event being delivered, as the platform gives it (macOS: precise deltas in points, the gesture's
    /// phases): window_scroll_event(dx, dy, flags) -> 1, or 0 where only wheel notches are known.
    pub window_scroll_event: Option<ScrollEventFn>,
    /// Tests: a scroll event put in the window's queue as the system gives it (engine_debug_post_scroll).
    pub engine_debug_post_scroll: Option<unsafe extern "C" fn(i32, f64, f64, i32, i32, i32) -> i32>,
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
    /// The window without the system's decoration, for an app drawing its own title bar.
    pub window_set_decorated: Option<unsafe extern "C" fn(i32, i32)>,
    pub window_is_maximized: Option<unsafe extern "C" fn(i32) -> i32>,
    /// The title bar an app draws, hit-tested by the system: its regions (x, y, width, height each, client pixels) and
    /// their kinds (0 no drag, 1 drag, 2-4 minimise, maximise, close), and the buttons' hover and pressed states
    /// (FrogEngine-CPP lf-window-controls on).
    pub window_set_title_regions: Option<unsafe extern "C" fn(i32, *const f32, *const i32, i32) -> i32>,
    pub window_title_button_state: Option<unsafe extern "C" fn(i32) -> i32>,
    /// The screen the window is on: the monitor's and its work area's x, y, width, height in desktop pixels.
    pub window_get_screen: Option<unsafe extern "C" fn(i32, *mut i32, *mut i32) -> i32>,
    /// The event pump that sleeps until an event or a timeout, and its wake from any thread (FrogEngine-CPP
    /// lf-wait-events on): what the loop waits on between frames outside Windows, where a worker's message or a pipe's
    /// output then wakes it at once.
    pub window_wait_events_timeout: Option<unsafe extern "C" fn(f64)>,
    pub window_post_empty_event: Option<unsafe extern "C" fn()>,
}

/// A trackpad's pinch: (window, magnification, x, y, phase), the zoom growing by 1 + magnification.
pub type MagnifyFn = unsafe extern "C" fn(i32, f64, f64, f64, i32);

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

macro_rules! engine {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// The engine's exports, resolved once.
        pub struct Engine {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Exports only some engines have (Direct3D 11 and the memory options, FrogEngine-CPP lf-ui-d3d).
            pub optional: Optional,
        }

        impl Engine {
            /// Loads the engine (`Engine.dll`, `Engine.dylib`) from `path` and resolves every export FrogLight needs.
            pub fn load(path: &std::path::Path) -> Result<Engine, String> {
                let library = os::Library::open(path)?;
                unsafe {
                    let find = |name: &[u8]| library.symbol(name);
                    let optional = Optional {
                        engine_request_backend: find(b"engine_request_backend\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_set_ui_memory_profile: find(b"engine_set_ui_memory_profile\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_prepare_context: find(b"engine_prepare_context\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_backend_kind: find(b"engine_backend_kind\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(p)),
                        engine_trim_working_set: find(b"engine_trim_working_set\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                        font_load_px: find(b"font_load_px\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char, f32, i32) -> i32>(p)),
                        font_is_corrected: find(b"font_is_corrected\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(p)),
                        font_get_glyph_info_subpixel: find(b"font_get_glyph_info_subpixel\0")
                            .map(|p| std::mem::transmute::<*mut c_void, GlyphInfoSubpixelFn>(p)),
                        font_get_glyph_info_variant: find(b"font_get_glyph_info_variant\0")
                            .map(|p| std::mem::transmute::<*mut c_void, GlyphInfoVariantFn>(p)),
                        font_texture_is_color: find(b"font_texture_is_color\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32) -> i32>(p)),
                        font_unload: find(b"font_unload\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32)>(p)),
                        font_set_render_preset: find(b"font_set_render_preset\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char) -> i32>(p)),
                        window_scroll_event: find(b"window_scroll_event\0")
                            .map(|p| std::mem::transmute::<*mut c_void, ScrollEventFn>(p)),
                        engine_debug_post_scroll: find(b"engine_debug_post_scroll\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, f64, f64, i32, i32, i32) -> i32>(p)),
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

/// The engine library's file name on this platform.
pub const LIBRARY: &str = if cfg!(windows) { "Engine.dll" } else if cfg!(target_os = "macos") { "Engine.dylib" } else { "libEngine.so" };

/// Where the engine is: `FROG_ENGINE`, beside the executable, then the C# host's runtimes folders.
pub fn find() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Ok(p) = std::env::var("FROG_ENGINE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join(LIBRARY));
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        // The engine with the Metal backend (FrogEngine-CPP lf-ui-metal), then the C# hosts' runtimes folders.
        candidates.push(home.join("CLionProjects/frogcpp-wt/lf-ui-metal/cmake-build-release/Engine.dylib"));
        candidates.push(home.join("RiderProjects/lf-wt/lily-metal/Core/runtimes/osx-arm64/native/Engine.dylib"));
        candidates.push(home.join("RiderProjects/lf-wt/integration/Core/runtimes/osx-arm64/native/Engine.dylib"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        // The engine with Direct3D 11 and the interface memory profile (FrogEngine-CPP lf-ui-d3d), until Core/runtimes has it.
        candidates.push(home.join(r"CLionProjects\FrogEngine-CPP-lf-d3d\cmake-build-release\Engine.dll"));
        candidates.push(home.join(r"RiderProjects\lf-wt\lily-host\Core\runtimes\win-x64\native\Engine.dll"));
        candidates.push(home.join(r"RiderProjects\lf-wt\integration\Core\runtimes\win-x64\native\Engine.dll"));
    }
    candidates.into_iter().find(|p| p.exists())
}
