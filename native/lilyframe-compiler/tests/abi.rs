//! The C ABI on a small site written for the test.
use lilyframe_compiler::ffi::*;
use std::ffi::CString;

#[test]
fn compiles_a_site_through_the_c_abi() {
    let dir = std::env::temp_dir().join(format!("lfc-abi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><link rel=stylesheet href=a.css><p class=x>Hello</p>").unwrap();
    std::fs::write(dir.join("a.css"), ".x { color: red; margin: 0 }").unwrap();
    let folder = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
    assert_eq!(lfc_abi_version(), 1);
    unsafe {
        let page = lfc_compile_site(folder.as_ptr(), std::ptr::null(), 800.0, 600.0);
        assert!(!page.is_null());
        assert!(lfc_page_compiled(page));
        let mut length = 0usize;
        let nodes = lfc_page_bytes(page, LFC_NODES, &mut length);
        assert!(!nodes.is_null() && length > 4);
        let count = i32::from_le_bytes(std::slice::from_raw_parts(nodes, 4).try_into().unwrap());
        // #viewport, html, head, body, p, its text (and head's link).
        assert!(count >= 6, "{count} nodes");
        lfc_page_free(page);
    }
    std::fs::remove_dir_all(&dir).ok();
}
