//! FrogEngine linked into FrogLight (the feature `static-engine`): what `Library::symbol` finds by its name in an engine
//! opened from a file, named here so that the linker keeps these functions and what they reach, and drops the rest.
//! A function FrogLight looks up and this list lacks would be missing in silence: `every_function_asked_is_linked` below.
use std::ffi::c_void;

macro_rules! linked {
    ($($name:ident)*) => {
        #[cfg(feature = "static-engine")]
        unsafe extern "C" {
            $(fn $name();)*
        }

        /// The engine's function of that name, NUL-terminated.
        #[cfg(feature = "static-engine")]
        pub fn symbol(name: &[u8]) -> Option<*mut c_void> {
            match name.strip_suffix(b"\0")? {
                $(n if n == stringify!($name).as_bytes() => Some($name as *const () as *mut c_void),)*
                _ => None,
            }
        }

        #[cfg(test)]
        const NAMES: &[&str] = &[$(stringify!($name)),*];
    };
}

linked! {
    bind_pipeline_rt
    buffer_create
    buffer_create_dynamic
    buffer_delete
    buffer_update_rt
    clear_rt
    create_pipeline
    create_shader
    create_uniform_buffer
    draw_arrays_rt
    draw_elements_instanced_base_rt
    draw_elements_rt
    engine_backend_kind
    engine_bind_framebuffer_no_clear
    engine_bind_render_target
    engine_bind_window_framebuffer
    engine_cancel_prepared_context
    engine_copy_target_part
    engine_create_render_target
    engine_create_render_target_ex
    engine_create_surface_target
    engine_debug_capture_framebuffer
    engine_debug_post_magnify
    engine_debug_post_scroll
    engine_destroy_render_target_ex
    engine_frame_progress
    engine_get_builtin_shader
    engine_graphics_back
    engine_guest_enter
    engine_guest_leave
    engine_init
    engine_init_headless
    engine_init_headless_metal
    engine_lend_graphics
    engine_open_shared_texture
    engine_prepare_context
    engine_read_framebuffer
    engine_request_backend
    engine_resume_graphics
    engine_rewrite_texture
    engine_rewrite_texture_part
    engine_scissor_enable_rt
    engine_set_app_identity
    engine_set_render_target_clear_color
    engine_set_scissor_rt
    engine_set_threading_mode
    engine_set_ui_memory_profile
    engine_share_framebuffer
    engine_submit_frame
    engine_suspend_graphics
    engine_take_shared_texture
    engine_trim_gpu_memory
    engine_trim_working_set
    engine_ui_shader_modes
    engine_ui_shader_rounded_clip
    engine_wait_frame
    engine_wait_shared_event
    engine_window_room
    font_cache_char_range
    font_cluster_advance
    font_draw_glyphs_ahead
    font_fallback_runs
    font_get_glyph_info_subpixel
    font_get_glyph_info_uv
    font_get_glyph_info_variant
    font_get_metrics
    font_init
    font_is_corrected
    font_load
    font_load_px
    font_set_render_preset
    font_shape_clusters
    font_shape_sequence
    font_texture_is_color
    font_unload
    frog_cursor_css
    frog_cursor_from_rgba
    frog_cursor_set
    frog_macos_set_borderless_resizable
    frog_trace_begin
    frog_trace_category
    frog_trace_complete
    frog_trace_configure
    frog_trace_counter
    frog_trace_enabled
    frog_trace_end
    frog_trace_instant
    frog_trace_log
    frog_trace_report
    frog_trace_set_meta
    frog_trace_set_thread_name
    glfwFocusWindow
    glfwGetCocoaWindow
    glfwGetWindowAttrib
    glfwHideWindow
    glfwInitHint
    glfwSetWindowAttrib
    glfwSetWindowShouldClose
    glfwSetWindowSizeLimits
    glfwShowWindow
    glfwWindowHint
    glfw_get_clipboard
    glfw_get_cursor_pos
    glfw_set_char_callback
    glfw_set_clipboard
    glfw_set_cursor_captured
    glfw_set_cursor_enter_callback
    glfw_set_cursor_pos_callback
    glfw_set_key_callback
    glfw_set_mouse_button_callback
    glfw_set_scroll_callback
    index_buffer_create
    index_buffer_delete
    render_api_version
    render_make_context_current
    render_set_viewport
    render_swap_buffers
    render_target_pop_rt
    render_target_push_rt
    set_clear_color_rt
    shader_bind_uniform_block
    shader_set_int
    texture_bind_rt
    texture_create_from_pixels
    texture_delete
    texture_register_external
    update_uniform_buffer_rt
    use_shader
    use_shader_rt
    vertex_layout_add_attributes
    vertex_layout_bind_rt
    vertex_layout_create
    vertex_layout_delete
    vertex_layout_set_index_buffer
    window_begin_drag
    window_clear
    window_create
    window_default_corner_radius
    window_destroy
    window_get_framebuffer_size
    window_get_glfw_handle
    window_get_position
    window_get_screen
    window_get_size
    window_iconify
    window_install_system_buttons
    window_is_focused
    window_is_maximized
    window_make_context_current
    window_maximize
    window_poll_events
    window_post_empty_event
    window_restore
    window_scroll_event
    window_set_corner_radius
    window_set_decorated
    window_set_fullscreen
    window_set_hidden_hint
    window_set_icon_rgba
    window_set_magnify_callback
    window_set_position
    window_set_resize_callback
    window_set_size
    window_set_title
    window_set_title_regions
    window_set_transparency_hint
    window_set_vsync
    window_set_windowed
    window_should_close
    window_show
    window_swap_buffers
    window_text_input
    window_title_button_state
    window_wait_events_timeout
}

#[cfg(test)]
mod tests {
    /// Every engine function this program looks up by its name on a Mac is linked.
    #[test]
    fn every_function_asked_is_linked() {
        let sources =
            [include_str!("engine.rs"), include_str!("electron.rs"), include_str!("window_motion.rs"), include_str!("no_window.rs"), include_str!("main.rs")];
        let word = |s: &str| s.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
        let mut asked = Vec::new();
        for source in sources {
            // `b"name\0"`, and `sym!("name", …)`.
            for (start, end) in [("b\"", "\\0\""), ("sym!(\"", "\"")] {
                asked.extend(source.split(start).skip(1).filter_map(|s| (word(s) > 0 && s[word(s)..].starts_with(end)).then(|| &s[..word(s)])));
            }
        }
        // The functions of the table `engine! { … }`, asked as it is loaded.
        let table = sources[0].split("\nengine! {\n").nth(1).unwrap().split("\n}").next().unwrap();
        asked.extend(table.lines().filter_map(|l| l.trim().split_once(": fn(")).map(|(name, _)| name));
        assert!(asked.len() > 150, "{} names read", asked.len());
        // (Two selectors of NSScreen's, and the end of a name alone.)
        let missing: Vec<_> = asked.into_iter().filter(|n| !super::NAMES.contains(n) && !["frame", "visibleFrame", ""].contains(n)).collect();
        assert!(missing.is_empty(), "looked up and not linked: {missing:?}");
    }
}
