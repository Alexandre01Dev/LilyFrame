// The inspector's UI (inspector/), packed as one DEFLATE block: 260 KB of text that nothing reads until the inspector
// opens (src/inspect.rs, `ui_files`).
#[allow(dead_code)]
#[path = "../lilyframe-jsbridge/src/image/deflate.rs"]
mod deflate;

const FILES: [&str; 14] = [
    "index.html",
    "inspector.css",
    "inspector.js",
    "device.html",
    "device.css",
    "device.js",
    "panels.css",
    "panels-kit.js",
    "network.js",
    "application.js",
    "sources.js",
    "performance.js",
    "plugins/contrast.js",
    "page-world/panels.js",
];

fn main() {
    println!("cargo:rerun-if-changed=inspector");
    println!("cargo:rerun-if-changed=../lilyframe-jsbridge/src/image/deflate.rs");
    if std::env::var_os("CARGO_FEATURE_INSPECTOR").is_none() {
        return;
    }
    let (mut text, mut names) = (String::new(), String::new());
    for name in FILES {
        let file = std::fs::read_to_string(format!("inspector/{name}")).unwrap_or_else(|e| panic!("inspector/{name}: {e}"));
        names.push_str(&format!("({name:?}, {}),", file.len()));
        text.push_str(&file);
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("inspector.deflate"), deflate::deflate(text.as_bytes())).expect("write the inspector's UI");
    std::fs::write(out.join("inspector.rs"), format!("&[{names}]")).expect("write the inspector's names");
}
