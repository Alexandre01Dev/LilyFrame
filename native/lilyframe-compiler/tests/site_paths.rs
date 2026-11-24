//! A site's paths are built in Windows' form (`site::full_path`, as the C# host's addresses are) and opened as the
//! platform opens them (`site::os_path`): as they are on Windows, their separators as `/` elsewhere (macOS).
use lilyframe_compiler::site::{full_path, os_path};

#[test]
fn a_site_path_is_opened_in_the_platforms_form() {
    let path = full_path("/Users/a/site/files/w/../w/skins/link.svg_52cf36489b.svg");
    assert_eq!(path, r"\Users\a\site\files\w\skins\link.svg_52cf36489b.svg");
    if cfg!(windows) {
        assert_eq!(os_path(&path), path);
        // A Windows path with its drive: as it is.
        assert_eq!(os_path(r"C:\site\index.html"), r"C:\site\index.html");
    } else {
        assert_eq!(os_path(&path), "/Users/a/site/files/w/skins/link.svg_52cf36489b.svg");
    }
}
