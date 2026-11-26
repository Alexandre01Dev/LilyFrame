//! The C ABI on a small site written for the test.
use lilyframe_compiler::ffi::*;
use std::ffi::CString;

#[test]
fn compiles_a_site_through_the_c_abi() {
    let dir = std::env::temp_dir().join(format!("lfc-abi-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><link rel=stylesheet href=a.css><p class=x>Hello</p>").unwrap();
    std::fs::write(dir.join("a.css"), ".x { color: red; margin: 0 } .x:hover { color: blue } @media (max-width: 500px) { .x { margin: 4px } }").unwrap();
    let folder = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
    assert_eq!(lfc_abi_version(), 2);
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
        // Hovering the paragraph (or its text) makes it blue: one delta, the paragraph's record.
        let stat = lfc_page_bytes(page, LFC_STATES, &mut length);
        let stat = std::slice::from_raw_parts(stat, length);
        assert_eq!(i32::from_le_bytes(stat[0..4].try_into().unwrap()), 1, "one delta");
        // A window 500 px wide or narrower: one width range, 200 to 501.
        let media = lfc_page_bytes(page, LFC_MEDIA, &mut length);
        let media = std::slice::from_raw_parts(media, length);
        assert_eq!(i32::from_le_bytes(media[0..4].try_into().unwrap()), 1, "one width range");
        assert_eq!(f64::from_le_bytes(media[4..12].try_into().unwrap()), 200.0);
        assert_eq!(f64::from_le_bytes(media[12..20].try_into().unwrap()), 501.0);
        lfc_page_free(page);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_width_the_core_cannot_show_past_its_depth_leaves_the_page_not_compiled() {
    // The audit of 2026-11-25, M-1-bis: a width reaching @media { opacity: 0 } on an element 150 deep came as empty
    // sections, the page then shown as at rest at every width (what flattening put beside it drawn). Not compiled now,
    // and why, as a tree refused at rest; display: none there is shown, hidden.
    for (effect, compiled) in [("opacity: 0", false), ("display: none", true)] {
        let dir = std::env::temp_dir().join(format!("lfc-abi-m1bis-{}-{}", std::process::id(), compiled));
        std::fs::create_dir_all(&dir).unwrap();
        let mut html = format!("<!doctype html><style>@media (max-width: 500px) {{ #x {{ {effect} }} }}</style><body>");
        for k in 1..=200 {
            html.push_str(if k == 150 { "<div id=x>" } else { "<div>" });
        }
        html.push_str("SECRET");
        html.push_str(&"</div>".repeat(200));
        std::fs::write(dir.join("index.html"), html).unwrap();
        let folder = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
        unsafe {
            let page = lfc_compile_site(folder.as_ptr(), std::ptr::null(), 800.0, 600.0);
            assert!(!page.is_null());
            assert_eq!(lfc_page_compiled(page), compiled, "{effect}");
            let mut length = 0usize;
            let report = lfc_page_bytes(page, LFC_UNSUPPORTED, &mut length);
            let report = String::from_utf8_lossy(std::slice::from_raw_parts(report, length)).into_owned();
            assert_eq!(report.contains("opacity"), !compiled, "{report}");
            lfc_page_free(page);
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
