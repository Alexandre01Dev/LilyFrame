// The few structures of CEF 127's C interface this host uses (cef commit 2b7d20b8, Chromium 127.0.6533.120), written
// by hand from what LilyFrame's native/unbound-cef describes. Checked at the start against the library's own API hash.
#pragma once
#include <stddef.h>
#include <stdint.h>
typedef struct { uint16_t *str; size_t length; void (*dtor)(uint16_t *); } CefString;
typedef struct CefBase { size_t size; void (*add_ref)(void *); int (*release)(void *); int (*has_one_ref)(void *); int (*has_at_least_one_ref)(void *); } CefBase;
typedef struct { int argc; char **argv; } CefMainArgs;
typedef struct { int x, y, width, height; } CefRect;
typedef struct {
  size_t size; int no_sandbox; CefString browser_subprocess_path, framework_dir_path, main_bundle_path;
  int chrome_runtime, multi_threaded_message_loop, external_message_pump, windowless_rendering_enabled, command_line_args_disabled;
  CefString cache_path, root_cache_path; int persist_session_cookies, persist_user_preferences;
  CefString user_agent, user_agent_product, locale, log_file; int log_severity, log_items;
  CefString javascript_flags, resources_dir_path, locales_dir_path; int pack_loading_disabled, remote_debugging_port, uncaught_exception_stack_size;
  uint32_t background_color; CefString accept_language_list, cookieable_schemes_list; int cookieable_schemes_exclude_defaults;
  CefString chrome_policy_id; int chrome_app_icon_id;
} CefSettings;
_Static_assert(sizeof(CefSettings) == 448, "cef_settings_t of CEF 127");
typedef struct {
  CefString window_name; CefRect bounds; int hidden; void *parent_view;
  int windowless_rendering_enabled, shared_texture_enabled, external_begin_frame_enabled; void *view; int runtime_style;
} CefWindowInfo;
typedef struct {
  size_t size; int windowless_frame_rate; CefString fonts[6]; int sizes[4]; CefString default_encoding; int states[12];
  uint32_t background_color; int chrome_status_bubble, chrome_zoom_bubble;
} CefBrowserSettings;
typedef struct CefBrowserProcessHandler {
  CefBase base; void (*on_register_custom_preferences)(void *, int, void *); void (*on_context_initialized)(void *);
  void *on_before_child_process_launch, *on_already_running_app_relaunch, *on_schedule_message_pump_work, *get_default_client, *get_default_request_context_handler;
} CefBrowserProcessHandler;
typedef struct { CefBase base; void *on_before_command_line_processing, *on_register_custom_schemes, *get_resource_bundle_handler; CefBrowserProcessHandler *(*get_browser_process_handler)(void *); void *get_render_process_handler; } CefApp;
typedef struct { CefBase base; void *on_loading_state_change, *on_load_start; void (*on_load_end)(void *, CefBase *, CefBase *, int); void *on_load_error; } CefLoadHandler;
typedef struct { CefBase base; void *on_address_change; void (*on_title_change)(void *, CefBase *, const CefString *); void *others[9]; } CefDisplayHandler;
typedef struct {
  CefBase base; void *audio, *command, *context_menu, *dialog; CefDisplayHandler *(*get_display_handler)(void *);
  void *download, *drag, *find, *focus, *frame, *permission, *jsdialog, *keyboard, *life_span; CefLoadHandler *(*get_load_handler)(void *); void *print, *render, *request, *on_process_message_received;
} CefClient;
_Static_assert(sizeof(CefClient) == 40 + 19 * 8, "cef_client_t of CEF 127");
