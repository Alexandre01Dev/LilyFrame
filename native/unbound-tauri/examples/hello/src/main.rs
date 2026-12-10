// unbound-tauri's minimal app. `cargo run` runs it on FrogLight (tauri-runtime-froglight); `cargo run
// --no-default-features --features wry` on the platform's web view, the same app otherwise. It prints when its page
// is usable (a command answered, an event received): `UNBOUND_TAURI_READY <ms since main>`; UNBOUND_TAURI_EXIT=1 ends
// it then, for the start-time measurement (tools/measure-start.cjs).

#![cfg_attr(not(debug_assertions), windows_subsystem = "console")]

use std::sync::OnceLock;
use std::time::Instant;
use tauri::{Emitter, Manager};

static START: OnceLock<Instant> = OnceLock::new();

fn ms() -> f64 {
    START.get().map_or(0.0, |s| s.elapsed().as_secs_f64() * 1000.0)
}

#[tauri::command]
fn greet(name: String) -> String {
    format!("Hello, {name}! (from Rust)")
}

#[tauri::command]
fn ping_event<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    app.emit("hello-event", serde_json::json!({ "n": 1 })).map_err(|e| e.to_string())
}

#[tauri::command]
fn ready<R: tauri::Runtime>(app: tauri::AppHandle<R>, greeting: String, event: String) {
    println!("UNBOUND_TAURI_READY {:.1} ms greeting={greeting:?} event={event}", ms());
    if std::env::var_os("UNBOUND_TAURI_EXIT").is_some() {
        app.exit(0);
    }
}

#[cfg(feature = "unbound")]
type AppRuntime = tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>;
#[cfg(not(feature = "unbound"))]
type AppRuntime = tauri::Wry;

fn main() {
    let _ = START.set(Instant::now());
    tauri::Builder::<AppRuntime>::new()
        .invoke_handler(tauri::generate_handler![greet, ping_event, ready])
        .on_page_load(|webview, payload| {
            println!("UNBOUND_TAURI_PAGE {:?} {} {:.1} ms", payload.event(), webview.label(), ms());
        })
        .setup(|app| {
            println!("UNBOUND_TAURI_SETUP {} window(s) {:.1} ms", app.webview_windows().len(), ms());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("unbound-tauri-hello");
}
