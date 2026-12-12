//! Written by tools/vtables.py from CEF 127's headers (include/capi, commit 2b7d20b8): do not edit.
//! Each list is a structure's members after its base, in order; `*_FLOAT` names those returning a double.

pub const BROWSER: &[&str] = &["is_valid", "get_host", "can_go_back", "go_back", "can_go_forward", "go_forward", "is_loading", "reload", "reload_ignore_cache", "stop_load", "get_identifier", "is_same", "is_popup", "has_document", "get_main_frame", "get_focused_frame", "get_frame_by_identifier", "get_frame_by_name", "get_frame_count", "get_frame_identifiers", "get_frame_names"];
pub const BROWSER_FLOAT: &[&str] = &[];

pub const BROWSER_HOST: &[&str] = &["get_browser", "close_browser", "try_close_browser", "set_focus", "get_window_handle", "get_opener_window_handle", "has_view", "get_client", "get_request_context", "can_zoom", "zoom", "get_default_zoom_level", "get_zoom_level", "set_zoom_level", "run_file_dialog", "start_download", "download_image", "print", "print_to_pdf", "find", "stop_finding", "show_dev_tools", "close_dev_tools", "has_dev_tools", "send_dev_tools_message", "execute_dev_tools_method", "add_dev_tools_message_observer", "get_navigation_entries", "replace_misspelling", "add_word_to_dictionary", "is_window_rendering_disabled", "was_resized", "was_hidden", "notify_screen_info_changed", "invalidate", "send_external_begin_frame", "send_key_event", "send_mouse_click_event", "send_mouse_move_event", "send_mouse_wheel_event", "send_touch_event", "send_capture_lost_event", "notify_move_or_resize_started", "get_windowless_frame_rate", "set_windowless_frame_rate", "ime_set_composition", "ime_commit_text", "ime_finish_composing_text", "ime_cancel_composition", "drag_target_drag_enter", "drag_target_drag_over", "drag_target_drag_leave", "drag_target_drop", "drag_source_ended_at", "drag_source_system_drag_ended", "get_visible_navigation_entry", "set_accessibility_state", "set_auto_resize_enabled", "get_extension", "is_background_host", "set_audio_muted", "is_audio_muted", "is_fullscreen", "exit_fullscreen", "can_execute_chrome_command", "execute_chrome_command", "is_render_process_unresponsive", "get_runtime_style"];
pub const BROWSER_HOST_FLOAT: &[&str] = &["get_default_zoom_level", "get_zoom_level"];

pub const FRAME: &[&str] = &["is_valid", "undo", "redo", "cut", "copy", "paste", "del", "select_all", "view_source", "get_source", "get_text", "load_request", "load_url", "execute_java_script", "is_main", "is_focused", "get_name", "get_identifier", "get_parent", "get_url", "get_browser", "get_v8context", "visit_dom", "create_urlrequest", "send_process_message"];
pub const FRAME_FLOAT: &[&str] = &[];

pub const CLIENT: &[&str] = &["get_audio_handler", "get_command_handler", "get_context_menu_handler", "get_dialog_handler", "get_display_handler", "get_download_handler", "get_drag_handler", "get_find_handler", "get_focus_handler", "get_frame_handler", "get_permission_handler", "get_jsdialog_handler", "get_keyboard_handler", "get_life_span_handler", "get_load_handler", "get_print_handler", "get_render_handler", "get_request_handler", "on_process_message_received"];
pub const CLIENT_FLOAT: &[&str] = &[];

pub const LIFE_SPAN_HANDLER: &[&str] = &["on_before_popup", "on_before_dev_tools_popup", "on_after_created", "do_close", "on_before_close"];
pub const LIFE_SPAN_HANDLER_FLOAT: &[&str] = &[];

pub const LOAD_HANDLER: &[&str] = &["on_loading_state_change", "on_load_start", "on_load_end", "on_load_error"];
pub const LOAD_HANDLER_FLOAT: &[&str] = &[];

pub const RENDER_HANDLER: &[&str] = &["get_accessibility_handler", "get_root_screen_rect", "get_view_rect", "get_screen_point", "get_screen_info", "on_popup_show", "on_popup_size", "on_paint", "on_accelerated_paint", "get_touch_handle_size", "on_touch_handle_state_changed", "start_dragging", "update_drag_cursor", "on_scroll_offset_changed", "on_ime_composition_range_changed", "on_text_selection_changed", "on_virtual_keyboard_requested"];
pub const RENDER_HANDLER_FLOAT: &[&str] = &[];

pub const DISPLAY_HANDLER: &[&str] = &["on_address_change", "on_title_change", "on_favicon_urlchange", "on_fullscreen_mode_change", "on_tooltip", "on_status_message", "on_console_message", "on_auto_resize", "on_loading_progress_change", "on_cursor_change", "on_media_access_change"];
pub const DISPLAY_HANDLER_FLOAT: &[&str] = &[];

pub const PROCESS_MESSAGE: &[&str] = &["is_valid", "is_read_only", "copy", "get_name", "get_argument_list", "get_shared_memory_region"];
pub const PROCESS_MESSAGE_FLOAT: &[&str] = &[];

pub const LIST_VALUE: &[&str] = &["is_valid", "is_owned", "is_read_only", "is_same", "is_equal", "copy", "set_size", "get_size", "clear", "remove", "get_type", "get_value", "get_bool", "get_int", "get_double", "get_string", "get_binary", "get_dictionary", "get_list", "set_value", "set_null", "set_bool", "set_int", "set_double", "set_string", "set_binary", "set_dictionary", "set_list"];
pub const LIST_VALUE_FLOAT: &[&str] = &["get_double"];

pub const SCHEME_HANDLER_FACTORY: &[&str] = &["create"];
pub const SCHEME_HANDLER_FACTORY_FLOAT: &[&str] = &[];

pub const RESOURCE_HANDLER: &[&str] = &["open", "process_request", "get_response_headers", "skip", "read", "read_response", "cancel"];
pub const RESOURCE_HANDLER_FLOAT: &[&str] = &[];

pub const RESOURCE_READ_CALLBACK: &[&str] = &["cont"];
pub const RESOURCE_READ_CALLBACK_FLOAT: &[&str] = &[];

pub const CALLBACK: &[&str] = &["cont", "cancel"];
pub const CALLBACK_FLOAT: &[&str] = &[];

pub const REQUEST: &[&str] = &["is_read_only", "get_url", "set_url", "get_method", "set_method", "set_referrer", "get_referrer_url", "get_referrer_policy", "get_post_data", "set_post_data", "get_header_map", "set_header_map", "get_header_by_name", "set_header_by_name", "set", "get_flags", "set_flags", "get_first_party_for_cookies", "set_first_party_for_cookies", "get_resource_type", "get_transition_type", "get_identifier"];
pub const REQUEST_FLOAT: &[&str] = &[];

pub const RESPONSE: &[&str] = &["is_read_only", "get_error", "set_error", "get_status", "set_status", "get_status_text", "set_status_text", "get_mime_type", "set_mime_type", "get_charset", "set_charset", "get_header_by_name", "set_header_by_name", "get_header_map", "set_header_map", "get_url", "set_url"];
pub const RESPONSE_FLOAT: &[&str] = &[];

pub const STREAM_READER: &[&str] = &["read", "seek", "tell", "eof", "may_block"];
pub const STREAM_READER_FLOAT: &[&str] = &[];
