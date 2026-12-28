// The smallest Tauri application: one window on the page built into it. Its size is the page's, as in every host here.
// PROBE names the page's stopwatch, added before the page's own scripts; without it nothing is added.
use tauri::webview::{PageLoadEvent, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let size = std::env::var("SIZE").unwrap_or("480x360".into());
            let (width, height) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((480.0, 360.0));
            let mut window = WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("index.html".into()))
                .title("Chat")
                // (Tauri's page goes under macOS's title bar, 32 points high: without them the page would be that much
                // shorter than in the other engines. The page itself says its size, and bench.mjs checks it.)
                .inner_size(width, if cfg!(target_os = "macos") { height + 32.0 } else { height })
                .visible(std::env::var("HIDDEN").as_deref() != Ok("1"))
                .on_document_title_changed(|_, title| {
                    if title.starts_with("BENCH") || title.starts_with("Lantern: used") {
                        println!("{title}")
                    }
                })
                .on_page_load(|_, load| {
                    if load.event() == PageLoadEvent::Finished {
                        println!("READY Tauri {}, WebKit {}", tauri::VERSION, tauri::webview_version().unwrap_or_default())
                    }
                });
            if let Ok(probe) = std::env::var("PROBE") {
                window = window.initialization_script(std::fs::read_to_string(probe)?);
            }
            window.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap()
}
