//! FrogEngine's C ABI (`engine.h`, `engine_font.h`), loaded from `Engine.dll` at run time: no import library, no .NET.
//! Only what FrogLight calls; every signature is the header's.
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

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn LoadLibraryW(name: *const u16) -> *mut c_void;
        pub fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        pub fn SetDllDirectoryW(path: *const u16) -> i32;
    }
}

/// Exports an engine may lack.
pub struct Optional {
    pub engine_request_backend: Option<unsafe extern "C" fn(i32)>,
    pub engine_set_ui_memory_profile: Option<unsafe extern "C" fn(i32)>,
    pub engine_backend_kind: Option<unsafe extern "C" fn() -> i32>,
    pub engine_trim_working_set: Option<unsafe extern "C" fn()>,
    /// A face at a fractional pixel size (FrogEngine-CPP lf-ui-d3d 142c1a8 on).
    pub font_load_px: Option<unsafe extern "C" fn(*const c_char, f32, i32) -> i32>,
    /// Whether the engine draws a font corrected (FROG_TEXT_RENDERING=edge): 1, 0, -1 for no such font.
    pub font_is_corrected: Option<unsafe extern "C" fn(i32) -> i32>,
    /// A glyph at a quarter-pixel offset of its pen (0..3), as font_get_glyph_info_uv.
    pub font_get_glyph_info_subpixel: Option<GlyphInfoSubpixelFn>,
    /// A face given back (its FreeType face, its glyphs).
    pub font_unload: Option<unsafe extern "C" fn(i32, i32)>,
    /// The text options of every font made from now on, as FROG_TEXT_RENDERING spells them ("edge": DirectWrite ClearType
    /// with Skia's gamma tables, as Edge draws text): 0 when taken.
    pub font_set_render_preset: Option<unsafe extern "C" fn(*const c_char) -> i32>,
    /// A target whose attachments are chosen (colour 1 = RGBA8, depth 0 = none, samples): 0 on success.
    pub engine_create_render_target_ex: Option<CreateTargetExFn>,
    pub engine_destroy_render_target_ex: Option<unsafe extern "C" fn(u32, u32, u32)>,
    /// Draws into a target until it is popped (its size, what it is cleared to), on the render thread's order.
    pub render_target_push_rt: Option<unsafe extern "C" fn(u32, i32, i32, u32, f32, f32, f32, f32, f32)>,
    pub render_target_pop_rt: Option<unsafe extern "C" fn()>,
}

pub type CreateTargetExFn = unsafe extern "C" fn(i32, i32, i32, i32, i32, *mut u32, *mut u32, *mut u32) -> i32;

/// font_get_glyph_info_subpixel(font, codepoint, quarter, texture, width, height, bearing x, bearing y, advance, u0, v0,
/// u1, v1).
pub type GlyphInfoSubpixelFn = unsafe extern "C" fn(
    i32, u32, i32, *mut u32, *mut i32, *mut i32, *mut i32, *mut i32, *mut i32, *mut f32, *mut f32, *mut f32, *mut f32,
) -> i32;

macro_rules! engine {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        /// The engine's exports, resolved once.
        pub struct Engine {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Exports only some engines have (Direct3D 11 and the memory options, FrogEngine-CPP lf-ui-d3d).
            pub optional: Optional,
        }

        impl Engine {
            /// Loads `Engine.dll` from `path` and resolves every export FrogLight needs.
            pub fn load(path: &std::path::Path) -> Result<Engine, String> {
                #[cfg(windows)]
                unsafe {
                    use std::os::windows::ffi::OsStrExt;
                    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
                    // Its own dependencies (libwinpthread-1.dll) sit beside it.
                    if let Some(dir) = path.parent() {
                        os::SetDllDirectoryW(wide(dir.as_os_str()).as_ptr());
                    }
                    let module = os::LoadLibraryW(wide(path.as_os_str()).as_ptr());
                    if module.is_null() {
                        return Err(format!("cannot load {}", path.display()));
                    }
                    let find = |name: &[u8]| {
                        let p = os::GetProcAddress(module, name.as_ptr());
                        (!p.is_null()).then_some(p)
                    };
                    let optional = Optional {
                        engine_request_backend: find(b"engine_request_backend\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
                        engine_set_ui_memory_profile: find(b"engine_set_ui_memory_profile\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32)>(p)),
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
                        font_unload: find(b"font_unload\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32)>(p)),
                        font_set_render_preset: find(b"font_set_render_preset\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_char) -> i32>(p)),
                        engine_create_render_target_ex: find(b"engine_create_render_target_ex\0")
                            .map(|p| std::mem::transmute::<*mut c_void, CreateTargetExFn>(p)),
                        engine_destroy_render_target_ex: find(b"engine_destroy_render_target_ex\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, u32, u32)>(p)),
                        render_target_push_rt: find(b"render_target_push_rt\0").map(|p| {
                            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, u32, f32, f32, f32, f32, f32)>(p)
                        }),
                        render_target_pop_rt: find(b"render_target_pop_rt\0")
                            .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(p)),
                    };
                    Ok(Engine {
                        optional,
                        $($name: {
                            let symbol = os::GetProcAddress(module, concat!(stringify!($name), "\0").as_ptr());
                            if symbol.is_null() {
                                return Err(format!("{} has no export {}", path.display(), stringify!($name)));
                            }
                            std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($arg),*) $(-> $ret)?>(symbol)
                        },)*
                    })
                }
                #[cfg(not(windows))]
                {
                    let _ = path;
                    Err("FrogLight loads Engine.dll on Windows only so far".into())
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

/// Where Engine.dll is: `FROG_ENGINE`, beside the executable, then the C# host's runtimes folders.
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
        candidates.push(dir.join("Engine.dll"));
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
