//! What each file a page's markup names is asked for with, of how much of the page's address may go with it
//! (`site::saying`): its element's `referrerpolicy`, else the page's `<meta name=referrer>` where the element is, as Chromium
//! 152 asks for them (unbound-electron's test/fixtures/referrer-policies, where real servers hear the requests).

use std::sync::Mutex;

use lilyframe_compiler::compiler::compile_dom;
use lilyframe_compiler::html;
use lilyframe_compiler::node::{ANSWERS_POLICY, REFERRER_POLICIES};
use lilyframe_compiler::site::{desktop_options, full_path, image_asked, said, set_page_says, set_scheme_files, set_scheme_files_ahead, set_scheme_site, site_options};

/// Each file asked for, once, by its name, and what its request says; `page`: what the page said of itself.
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// One test at a time: the authority is the process's.
static ONE: Mutex<()> = Mutex::new(());

fn word(policy: u8) -> &'static str {
    match policy {
        ANSWERS_POLICY => "its answer's",
        _ => REFERRER_POLICIES[policy as usize - 1],
    }
}

fn ask(address: &str) {
    let name = image_asked(address).1.rsplit(['/', '\n']).next().unwrap();
    let mut asked = ASKED.lock().unwrap();
    if !asked.iter().any(|a| a.split(": ").next() == Some(name)) {
        asked.push(format!("{name}: {}", said().map_or("the page's", word)));
    }
}

fn file(address: &str) -> Option<String> {
    ask(address);
    None
}

/// What `body` asks for and with what, by the files' names, and what the page said of itself first.
fn asked(markup: &str) -> Vec<String> {
    set_scheme_files(file);
    set_scheme_files_ahead(ask);
    set_page_says(|policy| ASKED.lock().unwrap().push(format!("the page: {}", word(policy))));
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    ASKED.lock().unwrap().clear();
    let site = std::env::temp_dir().join(format!("lilyframe-referrers-{}", std::process::id())).join("https").join("app.test");
    std::fs::create_dir_all(&site).unwrap();
    let root = full_path(&site.to_string_lossy());
    set_scheme_site(&root, "https://app.test");
    let (mut options, _) = site_options(&root, "index.html", desktop_options(800.0, 600.0));
    options.scripting = true;
    let page = compile_dom(html::parse_with(&format!("<!doctype html>{markup}"), false, true), options);
    let iframes = page.tree.nodes.iter().filter_map(|n| n.iframe.as_ref()).map(|f| {
        let says = if f.referrer_policy == 0 { "the page's" } else { word(f.referrer_policy) };
        format!("{}: {says}", f.source.as_deref().unwrap_or("srcdoc"))
    });
    let mut asked = std::mem::take(&mut *ASKED.lock().unwrap());
    let told = asked.iter().take_while(|a| a.starts_with("the page: ")).count();
    asked.extend(iframes);
    asked[told..].sort();
    asked
}

/// An element of each kind that asks for a file, its file's name ending with `n`.
fn each(n: &str, more: &str) -> String {
    format!(
        "<img src=/i{n}.png {more}><script src=/s{n}.js {more}></script><script type=module src=/m{n}.js {more}></script>\
         <link rel=stylesheet href=/c{n}.css {more}><link rel=preload as=font href=/f{n}.woff2 {more}><iframe src=https://other.test/{n} {more}></iframe>"
    )
}

/// `each(n)`'s, asked for with `says`.
fn all(n: &str, says: &str) -> Vec<String> {
    let mut all: Vec<String> = ["i.png", "s.js", "m.js", "c.css", "f.woff2"].iter().map(|f| format!("{}: {says}", f.replacen('.', &format!("{n}."), 1))).collect();
    all.push(format!("https://other.test/{n}: {says}"));
    all.sort();
    all
}

#[test]
fn a_page_that_says_nothing_leaves_it_to_its_answer() {
    assert_eq!(asked(&each("1", "")), all("1", "the page's"));
    // (What is no policy says nothing: by its name, its content, its place.)
    for meta in ["<meta name=referrer content=nonsense>", "<meta name=referrer>", "<meta name=referrer content=' origin '>", "<meta name=' referrer ' content=origin>", "<meta name=referrer content='origin, no-referrer'>",
        "<template><meta name=referrer content=origin></template>", "<div><template shadowrootmode=open><meta name=referrer content=origin></template></div>"] {
        assert_eq!(asked(&format!("{meta}{}", each("1", ""))), all("1", "the page's"), "{meta}");
    }
}

/// Each `<meta name=referrer>` holds for what comes after it. Before, one was heard for iframes alone, the last of the page
/// for all of them, and what a page that asks for no Referer named was asked for with one.
#[test]
fn a_meta_holds_from_where_it_is() {
    let page = format!("{}<meta name=REFERRER content=No-Referrer>{}<meta name=referrer content=nonsense><body>{}<meta name=referrer content=always>{}", each("1", ""), each("2", ""), each("3", ""), each("4", ""));
    let mut expected = [all("1", "its answer's"), all("2", "no-referrer"), all("3", "no-referrer"), all("4", "unsafe-url")].concat();
    expected.sort();
    expected.insert(0, "the page: unsafe-url".into());
    assert_eq!(asked(&page), expected);
}

/// The last is the last that was read, not the last of the tree: a table puts before itself what it does not take.
#[test]
fn a_meta_put_before_its_table_holds_after_those_in_it() {
    let page = |content: &str| {
        format!("<table><tr><td><meta name=referrer content=unsafe-url><img src=/within.png></td></tr><meta name=referrer content={content}></table><img src=/after.png>")
    };
    assert_eq!(asked(&page("no-referrer")), ["the page: no-referrer", "after.png: no-referrer", "within.png: unsafe-url"]);
    assert_eq!(asked(&page("nonsense")), ["the page: unsafe-url", "after.png: unsafe-url", "within.png: unsafe-url"]);
}

#[test]
fn an_element_has_the_last_word() {
    for page in ["", "<meta name=referrer content=no-referrer>", "<meta name=referrer content=unsafe-url>"] {
        let of_page = |all: Vec<String>| if page.is_empty() { all } else { [vec![page.replace("<meta name=referrer content=", "the page: ").replace('>', "")], all].concat() };
        assert_eq!(asked(&format!("{page}{}", each("1", "referrerpolicy=Origin"))), of_page(all("1", "origin")), "{page}");
        let left = match page {
            "" => "the page's",
            _ => page.trim_start_matches("<meta name=referrer content=").trim_end_matches('>'),
        };
        for word in ["nonsense", "''", "' origin '", "origin,no-referrer"] {
            assert_eq!(asked(&format!("{page}{}", each("1", &format!("referrerpolicy={word}")))), of_page(all("1", left)), "{page} {word}");
        }
    }
    // (The words of older pages: an img's and an iframe's alone.)
    let mut never = all("1", "the page's");
    for of in ["i1.png", "https://other.test/1"] {
        *never.iter_mut().find(|a| a.starts_with(of)).unwrap() = format!("{of}: no-referrer");
    }
    assert_eq!(asked(&each("1", "referrerpolicy=never")), never);
}

/// A `<picture>`'s is its img's; a style's file goes by the page's.
#[test]
fn a_pictures_and_a_styles_files() {
    let page = "<meta name=referrer content=origin><picture><source srcset=/p.png referrerpolicy=unsafe-url><img src=/q.png referrerpolicy=no-referrer></picture>\
                <style>div { height: 9px; background: url(/b.png) }</style><div></div>";
    assert_eq!(asked(page), ["the page: origin", "b.png: the page's", "p.png: no-referrer"]);
}
