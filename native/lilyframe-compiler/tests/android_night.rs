//! Own process: the system scheme and the host's explicit choice both apply to the entire app.
#![cfg(target_os = "android")]

use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::UiLength;
use lilyframe_compiler::{device, site};

fn dark_page() -> bool {
    let page = compile(
        "<!doctype html><style>@media (prefers-color-scheme: dark) { #a { width: 10px } }</style><body><div id=a>x</div>",
        CompileOptions { viewport_width: 360.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    );
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.width == UiLength::Points(10.0)
}

#[test]
fn follows_android_unless_the_host_chose_a_scheme() {
    device::set_android_night(true);
    assert!(dark_page(), "night at launch");
    site::set_color_scheme(Some(false));
    assert!(!site::platform_dark_now() && !dark_page(), "explicit light over night");
    site::set_color_scheme(None);
    assert!(site::platform_dark_now() && dark_page(), "system follows night again");
    device::set_android_night(false);
    assert!(!site::platform_dark_now() && !dark_page(), "day while running");
    site::set_color_scheme(Some(true));
    assert!(site::platform_dark_now() && dark_page(), "explicit dark over day");
}
