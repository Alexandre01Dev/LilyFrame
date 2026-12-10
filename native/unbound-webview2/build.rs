//! The WebView2 loader reads the ProductVersion of EmbeddedBrowserWebView.dll and refuses a runtime older than
//! its SDK: the DLL carries a version resource, compiled with llvm-rc (or rc) and linked as a .res file.
use std::path::PathBuf;
use std::process::Command;

/// The WebView2 API level this runtime answers for: the Chromium major of the runtime whose interfaces it implements.
const PRODUCT_VERSION: &str = "158.0.0.1";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let rc = out.join("version.rc");
    let res = out.join("version.res");
    let commas = PRODUCT_VERSION.replace('.', ",");
    std::fs::write(
        &rc,
        format!(
            r#"1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS 0x40004
FILETYPE 0x2
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "LilyFrame"
      VALUE "FileDescription", "unbound-webview2: WebView2 runtime on FrogLight"
      VALUE "FileVersion", "{PRODUCT_VERSION}"
      VALUE "ProductName", "unbound-webview2"
      VALUE "ProductVersion", "{PRODUCT_VERSION}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    let tool = std::env::var("RC").unwrap_or_else(|_| "llvm-rc".into());
    let status = Command::new(&tool)
        .arg("/fo")
        .arg(&res)
        .arg(&rc)
        .status()
        .unwrap_or_else(|e| panic!("{tool}: {e} (set RC to llvm-rc or rc)"));
    assert!(status.success(), "{tool} failed on {}", rc.display());
    println!("cargo:rustc-cdylib-link-arg={}", res.display());
}
