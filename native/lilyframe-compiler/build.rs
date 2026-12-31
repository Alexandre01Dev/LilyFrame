// Brotli's dictionary (src/brotli_dictionary.bin), packed: 123 KB that only a WOFF 2.0 font or a Brotli answer opens
// (src/brotli.rs, `dictionary`).
#[allow(dead_code)]
#[path = "../lilyframe-jsbridge/src/image/deflate.rs"]
mod deflate;

fn main() {
    println!("cargo:rerun-if-changed=src/brotli_dictionary.bin");
    println!("cargo:rerun-if-changed=../lilyframe-jsbridge/src/image/deflate.rs");
    let words = std::fs::read("src/brotli_dictionary.bin").expect("src/brotli_dictionary.bin");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("brotli_dictionary.deflate"), deflate::deflate(&words)).expect("write Brotli's dictionary");
}
