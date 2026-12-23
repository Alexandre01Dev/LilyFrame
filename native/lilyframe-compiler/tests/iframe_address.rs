//! An iframe of a page from the web (an Electron app's window, its main process the network: `site::asks_ahead`): its
//! document's address as its `src` writes it, never the file a copy of it was kept in, and what its request may say of the
//! page it is in (`Iframe::referrer_policy`). In a process of its own: the authority on addresses is installed once.

use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::node::{Iframe, REFERRER_POLICIES, referrer_policy};
use lilyframe_compiler::record::{node_section, prop, read_nodes};
use lilyframe_compiler::site;
use std::sync::atomic::{AtomicUsize, Ordering};

static ASKED: AtomicUsize = AtomicUsize::new(0);

fn iframe(head: &str, attributes: &str) -> (Iframe, Vec<u8>) {
    site::set_scheme_files(|_| {
        ASKED.fetch_add(1, Ordering::Relaxed);
        None
    });
    site::set_scheme_files_ahead(|_| {});
    let folder = std::env::temp_dir().join(format!("lf-iframe-address-{}", std::process::id())).join("https").join("page.test");
    std::fs::create_dir_all(&folder).expect("the folder that stands for the site");
    let root = site::full_path(&folder.to_string_lossy());
    site::set_scheme_site(&root, "https://page.test");
    let page = compile(
        &format!("<!DOCTYPE html><head>{head}</head><body><iframe {attributes}></iframe>"),
        CompileOptions { viewport_width: 800.0, viewport_height: 600.0, site: Some((root.clone(), format!("{root}\\games"))), ..CompileOptions::default() },
    );
    let iframe = page.tree.nodes.iter().find_map(|n| n.iframe.as_deref()).expect("an iframe").clone();
    let record = read_nodes(&node_section(&page.tree, page.root.expect("compiled")))
        .into_iter()
        .find_map(|(_, props)| props.into_iter().find(|(tag, _)| *tag == prop::IFRAME))
        .expect("an IFRAME prop")
        .1;
    (iframe, record.to_vec())
}

#[test]
fn an_iframes_document_is_named_by_its_address_and_not_fetched_by_the_compiler() {
    let address = |src: &str| {
        let (iframe, _) = iframe("", &format!("src='{src}'"));
        assert_eq!(iframe.file, None, "{src}");
        iframe.url
    };
    assert_eq!(address("/embed?v=1&amp;a=b#top").as_deref(), Some("https://page.test/embed?v=1&a=b#top"));
    assert_eq!(address("level.html#two").as_deref(), Some("https://page.test/games/level.html#two"));
    assert_eq!(address("//other.test/x?y=1").as_deref(), Some("https://other.test/x?y=1"));
    assert_eq!(address("https://other.test/x").as_deref(), Some("https://other.test/x"));
    assert_eq!(ASKED.load(Ordering::Relaxed), 0, "the compiler asked for a frame's document");
}

#[test]
fn an_iframe_says_what_its_request_may_say_of_its_page() {
    let policy = |head: &str, attributes: &str| {
        let (iframe, record) = iframe(head, &format!("src=/a {attributes}"));
        // (The record's flag 128, and its last byte.)
        assert_eq!(record[1] & 128 != 0, iframe.referrer_policy != 0);
        if iframe.referrer_policy != 0 {
            assert_eq!(record.last(), Some(&iframe.referrer_policy));
        }
        REFERRER_POLICIES.get(usize::from(iframe.referrer_policy).wrapping_sub(1)).copied()
    };
    let meta = |content: &str| format!("<meta name=Referrer content='{content}'>");
    assert_eq!(policy("", ""), None);
    assert_eq!(policy("", "referrerpolicy=No-Referrer"), Some("no-referrer"));
    assert_eq!(policy("", "referrerpolicy=whatever"), None);
    assert_eq!(policy(&meta("origin"), ""), Some("origin"));
    // The iframe's own goes before its page's; of the page's, the last that says one.
    assert_eq!(policy(&meta("origin"), "referrerpolicy=unsafe-url"), Some("unsafe-url"));
    assert_eq!(policy(&(meta("origin") + &meta("same-origin") + &meta("nothing")), ""), Some("same-origin"));
    // The words of older pages.
    assert_eq!(policy(&meta("never"), ""), Some("no-referrer"));
    assert_eq!(policy(&meta("always"), ""), Some("unsafe-url"));
    assert_eq!(policy(&meta("default"), ""), Some("strict-origin-when-cross-origin"));
    assert_eq!(referrer_policy(""), 0);
}
