//! A page from the web built before its pictures have come (`site::LatePictures`): nothing waits for them, what needs
//! one is noted, and once they come the elements they are in are built again in place, the page then the one it would
//! have been with all of them there from the start.

use std::collections::HashSet;
use std::sync::Mutex;

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, DOCUMENT};
use lilyframe_compiler::site::{
    desktop_options, full_path, image_asked, set_scheme_files, set_scheme_pictures, set_scheme_site, site_options, PictureAnswer,
};

#[path = "support/in_place.rs"]
#[allow(dead_code)]
mod in_place;
use in_place::{element, id, records};

/// The pictures' answers come so far, and the folder their files are in.
static COME: Mutex<Option<(HashSet<String>, String)>> = Mutex::new(None);
/// The names pictures were asked by.
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Whether what is asked by this name has come: its address, however it is asked for.
fn has_come(name: &str) -> bool {
    COME.lock().unwrap().as_ref().is_some_and(|c| c.0.contains(image_asked(name).1))
}
/// One test at a time: what the authority answers is the process's.
static ONE: Mutex<()> = Mutex::new(());

fn file_of(address: &str) -> Option<String> {
    let name = address.rsplit('/').next()?.split('?').next()?.to_string();
    let folder = COME.lock().unwrap().as_ref()?.1.clone();
    (!name.starts_with("missing")).then(|| format!("{folder}/{name}"))
}

fn pictures(address: &str) -> PictureAnswer {
    NAMES.lock().unwrap().push(address.to_owned());
    if has_come(address) { PictureAnswer::Known(file_of(address)) } else { PictureAnswer::Coming }
}

/// A GIF of `w` by `h` pixels (its header is what a size is read from).
fn gif(w: u16, h: u16) -> Vec<u8> {
    let mut data = b"GIF89a".to_vec();
    data.extend(w.to_le_bytes());
    data.extend(h.to_le_bytes());
    data.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255, 0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 1, 0, 0x3B]);
    data
}

const PICTURES: [(&str, u16, u16); 10] = [
    ("plain.gif", 120, 80),
    ("sized.gif", 300, 200),
    ("wide.gif", 640, 100),
    ("back.gif", 40, 40),
    ("mask.gif", 20, 20),
    ("before.gif", 16, 12),
    ("mark.gif", 9, 9),
    ("inside.gif", 33, 44),
    ("far.gif", 50, 60),
    ("face.gif", 80, 80),
];

const PAGE: &str = "<!doctype html><html><head><style>
    p:hover { color: red }
    #back { width: 200px; height: 50px; background: url(back.gif) }
    #mask { width: 20px; height: 20px; background: #000; -webkit-mask-image: url(/i/mask.gif) }
    #gen::before { content: url(before.gif) ' text' }
    #list { list-style-image: url(mark.gif) }
    #wide { width: 100% } #hidden { display: none }
    </style></head><body id=body>
    <p id=first>one <img id=plain src=plain.gif alt='a frog'> two</p>
    <img id=sized src=sized.gif width=150 height=100 alt=x>
    <div><img id=wide src=wide.gif></div>
    <div id=back></div><div id=mask></div><p id=gen>x</p>
    <ul id=list><li>a</li><li>b</li></ul>
    <svg width=40 height=40><image href=inside.gif width=33 height=44 /></svg>
    <svg id=face width=40 height=40><foreignObject width=32 height=32><div><img id=held src=face.gif></div></foreignObject></svg>
    <div id=hidden><img src=far.gif></div>
    <p><img id=missing src=missing.gif alt='not found'> end</p>
    <img id=cdn src='https://cdn.test/p/far.gif?x=1'>
    </body></html>";

struct Site(std::path::PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn site(name: &str) -> (Site, CompileOptions) {
    set_scheme_files(file_of);
    set_scheme_pictures(pictures);
    let folder = std::env::temp_dir().join(format!("lilyframe-late-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let root = folder.join("https").join("app.test");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(folder.join("answers")).unwrap();
    for (name, w, h) in PICTURES {
        std::fs::write(folder.join("answers").join(name), gif(w, h)).unwrap();
    }
    std::fs::write(root.join("index.html"), PAGE).unwrap();
    set_scheme_site(&full_path(&root.to_string_lossy()), "https://app.test");
    *COME.lock().unwrap() = Some((HashSet::new(), folder.join("answers").to_string_lossy().into_owned()));
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, ..desktop_options(800.0, 600.0) };
    let (options, _) = site_options(&root.to_string_lossy(), "index.html", options);
    (Site(folder), options)
}

fn compiled(options: &CompileOptions) -> CompiledPage {
    compile_dom(html::parse_with(PAGE, false, true), options.clone())
}

fn answer(address: &str) {
    COME.lock().unwrap().as_mut().unwrap().0.insert(address.to_string());
}

fn addresses() -> Vec<String> {
    let mut all: Vec<String> = ["plain", "sized", "wide", "back", "before", "mark", "inside", "far", "face", "missing"]
        .iter()
        .map(|n| format!("https://app.test/{n}.gif"))
        .collect();
    all.push("https://app.test/i/mask.gif".into());
    all.push("https://cdn.test/p/far.gif?x=1".into());
    all
}

fn bring_in(page: &mut CompiledPage) -> usize {
    let changes = page.pictures_come(&|a: &str| has_come(a));
    let count = changes.attributes.len() + changes.struts.len();
    if count > 0 {
        page.restructure(&changes).expect("in place");
    }
    count
}

fn same_as_whole(page: &CompiledPage, options: &CompileOptions, what: &str) {
    let fresh = compiled(options);
    if records(page) != records(&fresh) {
        let x = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let y = lilyframe_compiler::record::node_section(&fresh.tree, fresh.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&x, &y, 12) {
            eprintln!("differs ({what}): {line}");
        }
        panic!("{what}: in place differs from compiled whole");
    }
}

/// A style sheet a script adds is not waited for: the page stays as it was, then has its rules once it came, as if it had
/// been there from the start; one that is not there is asked once and holds nothing.
#[test]
fn a_sheet_a_script_adds_is_taken_once_it_has_come() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (folder, options) = site("sheet");
    std::fs::write(folder.0.join("answers/late.css"), "#first { color: teal; margin-left: 40px } #hidden { display: block }").unwrap();
    std::fs::write(folder.0.join("answers/there.css"), "#gen { font-size: 30px }").unwrap();
    let mut page = compiled(&options);
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let link = |page: &mut CompiledPage, href: &str| {
        let link = element(&mut page.dom, "link", &[("rel", "stylesheet"), ("href", href)], None);
        page.dom.add(head, link);
        page.restructure(&DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() }).expect("in place");
    };
    let come = |address: &str| has_come(address);
    let whole = |page: &CompiledPage| records(&compile_dom(page.dom.clone(), options.clone()));
    // As the page whose links are to something else than sheets. (Hidden elements have nodes here, the links theirs.)
    let without = |page: &CompiledPage| {
        let mut dom = page.dom.clone();
        for link in dom.descendants_and_self(DOCUMENT) {
            if dom[link].tag == "link" {
                dom[link].attributes.iter_mut().filter(|(n, _)| n == "rel").for_each(|(_, v)| *v = "next".into());
            }
        }
        records(&compile_dom(dom, options.clone()))
    };
    for address in ["late.css", "https://cdn.test/missing.css"] {
        link(&mut page, address);
        assert!(records(&page) == without(&page), "without {address} meanwhile");
    }
    assert!(page.awaits_sheet(Some("https://app.test/late.css")) && page.awaits_sheet(Some("https://cdn.test/missing.css")));
    assert!(!page.awaits_sheet(Some("https://app.test/other.css")) && !page.sheet_come(&come));
    // One that is there is taken at once.
    answer("https://app.test/there.css");
    link(&mut page, "there.css");
    assert!(records(&page) != without(&page) && !page.sheet_come(&come));
    answer("https://cdn.test/missing.css");
    assert!(page.sheet_come(&come));
    page.restructure(&DomChanges { sheets: true, ..Default::default() }).expect("in place");
    assert!(!page.awaits_sheet(Some("https://cdn.test/missing.css")) && page.awaits_sheet(None));
    answer("https://app.test/late.css");
    assert!(page.sheet_come(&come));
    page.restructure(&DomChanges { sheets: true, ..Default::default() }).expect("in place");
    assert!(!page.awaits_sheet(None));
    assert_eq!(records(&page), whole(&page), "as if it had been there");
}

#[test]
fn a_page_is_built_before_its_pictures_and_then_with_them() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("each");
    let mut page = compiled(&options);
    assert!(page.awaits_pictures());
    // One after the other, in an order of their own: after each, the page is the one compiled with what has come.
    let mut order = addresses();
    order.sort_by_key(|a| a.bytes().map(u32::from).sum::<u32>() % 17);
    for address in &order {
        answer(address);
        assert!(bring_in(&mut page) >= 1, "{address} is in no element");
        assert_eq!(bring_in(&mut page), 0, "{address} brought in twice");
        same_as_whole(&page, &options, address);
    }
    assert!(!page.awaits_pictures(), "none is waited for any more");
}

/// The elements whose pictures came keep the rules they matched. (Before, each was matched against all of them again.)
#[test]
fn what_has_come_is_brought_in_without_matching_the_rules_again() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("rules");
    let rules: String = (0..200).map(|i| format!("div.r{i} > img {{ margin-left: {i}px }}")).collect();
    let cards: String = (0..60).map(|i| format!("<div class=r{i}><img src='plain.gif?{i}'></div>")).collect();
    let page = format!("<!doctype html><html><head><style>p:hover {{ color: red }} {rules}</style></head><body>{cards}</body></html>");
    let compiled = || compile_dom(html::parse_with(&page, false, true), options.clone());
    let mut page = compiled();
    for i in 0..60 {
        answer(&format!("https://app.test/plain.gif?{i}"));
    }
    let before = page.match_steps_this_minute();
    assert_eq!(bring_in(&mut page), 60);
    let steps = page.match_steps_this_minute() - before;
    assert!(steps <= 4 * 60, "{steps} steps");
    assert!(records(&page) == records(&compiled()), "in place differs from compiled whole");
}

#[test]
fn a_picture_to_come_shows_nothing_broken_and_only_its_own_size() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("shown");
    let mut page = compiled(&options);
    let node = |page: &CompiledPage, name: &str| page.element_nodes().unwrap().of(id(&page.dom, name));
    let natural = |page: &CompiledPage, name: &str| page.tree[node(page, name)].natural.as_ref().map(|n| (n.0 as f64, n.1 as f64));
    let text = |page: &CompiledPage, name: &str| {
        let n = node(page, name);
        page.tree.descendants_and_self(n).into_iter().filter_map(|x| page.tree[x].text.clone()).collect::<Vec<_>>()
    };
    assert_eq!(natural(&page, "sized"), Some((150.0, 100.0)), "the size its attributes give");
    assert_eq!(natural(&page, "plain"), Some((0.0, 0.0)));
    assert!(text(&page, "plain").is_empty() && text(&page, "missing").is_empty(), "no alternative text while it is to come");
    assert_eq!(page.tree[node(&page, "plain")].style.rgba & 0xFF, 0, "nor a grey box");
    for address in addresses() {
        answer(&address);
    }
    bring_in(&mut page);
    assert_eq!(natural(&page, "plain"), Some((120.0, 80.0)));
    assert!(!text(&page, "missing").is_empty(), "the alternative text of the one that is not there");
    same_as_whole(&page, &options, "all at once");
}

/// An article's sounds and videos are not read before it is shown: the host asks for each when it is to show or play it.
#[test]
fn a_pages_media_are_the_hosts_to_ask_for() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("media");
    let html = "<!doctype html><html><head><style>p:hover { color: red }</style></head><body>
        <audio id=a controls preload=none><source src='//cdn.test/a.mp3' type=audio/mpeg></audio>
        <video id=v src=v.webm controls></video>
        <video id=p src=p.webm preload=NONE></video>
        <video id=q src=q.webm preload=none autoplay muted></video></body></html>";
    let page = compile_dom(html::parse_with(html, false, true), options.clone());
    let media = |page: &CompiledPage, name: &str| {
        let m = page.tree[page.element_nodes().unwrap().of(id(&page.dom, name))].media.clone().unwrap();
        (m.address, m.on_play)
    };
    assert_eq!(media(&page, "a"), (Some("https://cdn.test/a.mp3".into()), true));
    assert_eq!(media(&page, "v"), (Some("https://app.test/v.webm".into()), false));
    assert_eq!(media(&page, "p"), (Some("https://app.test/p.webm".into()), true));
    assert_eq!(media(&page, "q"), (Some("https://app.test/q.webm".into()), false));
    assert!(!page.awaits_pictures());
    // One that is not shown before its files: read as before.
    let page = compile_dom(html::parse_with(html, false, true), CompileOptions { keep_compilation: false, ..options });
    let (address, on_play) = media(&page, "a");
    assert!(address.unwrap().ends_with("a.mp3") && !on_play);
}

#[test]
fn a_page_whose_compilation_is_not_kept_waits_for_its_pictures() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("waits");
    let page = compiled(&CompileOptions { keep_compilation: false, ..options });
    assert!(!page.awaits_pictures());
    let natural: Vec<_> = page.tree.nodes.iter().filter_map(|n| n.natural.as_ref().map(|n| (n.0 as f64, n.1 as f64))).collect();
    assert!(natural.contains(&(120.0, 80.0)), "read as before: {natural:?}");
}

/// A picture in a svg's foreignObject, as Discord shows its accounts: made by a script (its name keeps its capitals), it
/// is in the svg's picture once it has come, and so is the one its img names afterwards.
#[test]
fn a_picture_a_script_puts_in_a_foreign_object_shows_once_it_has_come() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("foreign");
    let mut dom = html::parse_with(PAGE, false, true);
    let foreign = dom[id(&dom, "face")].children[0];
    dom[foreign].tag = "foreignObject".into();
    let mut page = compile_dom(dom, options.clone());
    let shown = |page: &CompiledPage, name: &str| {
        let node = &page.tree[page.element_nodes().unwrap().of(id(&page.dom, "face"))];
        node.image.as_ref().or(node.background.as_ref()).is_some_and(|i| i.address.contains(name))
    };
    assert!(!shown(&page, "face.gif"));
    answer("https://app.test/face.gif");
    assert_eq!(bring_in(&mut page), 1);
    assert!(shown(&page, "face.gif"));
    // Its img names another, not come yet.
    let held = id(&page.dom, "held");
    let mut changes = DomChanges::default();
    changes.note_previous(held, "src", page.dom[held].attr("src"));
    changes.attributes.insert(held);
    page.dom[held].set_attr("src", "plain.gif".into());
    page.restructure(&changes).expect("in place");
    assert!(!shown(&page, "gif"));
    answer("https://app.test/plain.gif");
    assert!(bring_in(&mut page) >= 1);
    assert!(shown(&page, "plain.gif"));
}

const LETTERS: &str = "<!doctype html><html><head><style>
    @font-face { font-family: Late; src: url(late.ttf) }
    @font-face { font-family: Swapped; src: url(swapped.ttf); font-display: swap }
    @font-face { font-family: Gone; src: url(missing.ttf) }
    p:hover { color: red }
    #late { font-family: Late, monospace } #swapped { font-family: Swapped, monospace } #gone { font-family: Gone, monospace }
    </style></head><body>
    <p id=late>In a font <b>of the page</b></p><p id=swapped>In another</p><p id=gone>In none</p><p id=plain>In the reader's</p>
    </body></html>";

/// Texts before a child element, whose font their own element's strut does not ask for: of other characters than its
/// family's first file has; in an element that is not shown.
const PARTS: [&str; 2] = ["<p>za\u{17c}\u{f3}\u{142}\u{107} <b>after</b></p><p><b>before</b> \u{17c}</p>", "<div style='display: none'>ab <b>cd</b></div>"];

/// A font that comes is brought in to the texts that asked for it, not only to the element after them. (The child built
/// after a text took what the text had noted: the text stayed in the next font of its list for good.)
#[test]
fn a_text_before_an_element_has_its_font_once_it_comes() {
    use lilyframe_compiler::site::fonts_came;
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let font = |name: &str| std::path::PathBuf::from(format!("/System/Library/Fonts/Supplemental/{name}.ttf"));
    if !font("Arial").exists() || !font("Georgia").exists() {
        return;
    }
    let (folder, options) = site("parts");
    std::fs::copy(font("Arial"), folder.0.join("answers").join("latin.ttf")).unwrap();
    std::fs::copy(font("Georgia"), folder.0.join("answers").join("more.ttf")).unwrap();
    let come = |a: &str| COME.lock().unwrap().as_ref().unwrap().0.contains(a);
    let mut stayed = Vec::new();
    for body in PARTS {
        let page = format!(
            "<!doctype html><html><head><style>
            @font-face {{ font-family: Parts; src: url(latin.ttf); unicode-range: U+0-FF }}
            @font-face {{ font-family: Parts; src: url(more.ttf); unicode-range: U+100-17F }}
            body {{ font-family: Parts, monospace }}</style></head><body>{body}</body></html>"
        );
        let whole = || compile_dom(html::parse_with(&page, false, true), options.clone());
        COME.lock().unwrap().as_mut().unwrap().0.clear();
        let mut page = whole();
        // (The second file is asked for once the family's first is there.)
        for name in ["latin.ttf", "more.ttf"] {
            answer(&format!("https://app.test/{name}"));
            fonts_came(&come);
            bring_in(&mut page);
            if records(&page) != records(&whole()) {
                stayed.push(format!("{name}: {body}"));
            }
        }
    }
    assert!(stayed.is_empty(), "in place differs from compiled whole: {stayed:#?}");
}

/// Containers of each kind around texts in fonts to come: what is not a box with nothing but elements in it is built
/// again whole (an anonymous box, a marker, a pseudo-element, a line, a length in the font's own unit).
const BOXES: &str = "<!doctype html><html><head><style>
    @font-face { font-family: Late; src: url(late.ttf) }
    @font-face { font-family: Late; font-weight: 700; src: url(bold.ttf) }
    @font-face { font-family: Swapped; src: url(swapped.ttf); font-display: swap }
    @font-face { font-family: Gone; src: url(missing.ttf) }
    body { font-family: Late, Swapped, serif; line-height: normal }
    .flex { display: flex } .grid { display: grid; grid-template-columns: 1fr 1fr } .bold { font-weight: 700 }
    .other { font-family: Swapped, Late, monospace } .gone { font-family: Gone, Late } .none { font-family: serif }
    .ch { width: 20ch; height: 3ex } .adjust { font-size-adjust: .4 } .before::before { content: 'b' } .empty::before { content: '' }
    .first::first-line { color: red } .cell { display: table-cell } .item { display: list-item; margin-left: 30px }
    .contents { display: contents } .inline { display: inline-block } .marks { text-emphasis: dot } .up { writing-mode: vertical-rl }
    .columns { columns: 2 } .hide { display: none } .weight { font-weight: 550 } .pre { white-space: pre }
    </style></head><body>
    <div class=flex><div id=in-flex><p>one <b>two</b></p></div><section class=bold><p>three</p></section></div>
    <div class='grid other'><div><p>four</p></div><div class=gone><div><p>five</p></div></div></div>
    <div class=none><div><p>six</p></div></div><div class=ch><p>seven</p></div><div class=adjust><p>eight</p></div>
    <div class=before><p>nine</p></div><div class=empty><p>ten</p></div><div class=first><p>eleven</p></div>
    <div><div class=cell><p>twelve</p></div><span>thirteen</span></div><div class=item><p>fourteen</p></div>
    <div class=contents><p>fifteen</p></div><div class=inline><p>sixteen</p></div><div class=marks><p>seventeen</p></div>
    <div class=up><p>eighteen</p></div><div class=columns><p>nineteen</p><p>twenty</p></div><div class=hide><p>none</p></div>
    <div class=weight><p>twenty-one</p></div><fieldset><legend>l</legend><p>twenty-two</p></fieldset><div></div>
    <table><tr><td><p>cell</p></td></tr></table><details open><summary>s</summary><p>held</p></details>
    <div class=flex> <div> <p>spaced</p> </div> <section class=bold> <p>out</p> </section> </div> <div> <span>in</span> <span>line</span> </div>
    <div class='grid pre'> <div> <p>kept</p> </div> </div> <ul> <li> <p>marked</p> </li> </ul> <div class='ch other'> <div> <p>font's own</p> </div> </div>
    <ruby><rb>base</rb><rt>text</rt></ruby><button><div><p>pressed</p></div></button><img src=plain.gif>
    </body></html>";

/// A container's font comes: its strut alone is made again, and the page is the one compiled with what has come.
#[test]
fn a_box_without_text_has_its_strut_made_again_alone() {
    use lilyframe_compiler::site::{fonts_came, late_fonts};
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let font = |name: &str| std::path::PathBuf::from(format!("/System/Library/Fonts/Supplemental/{name}.ttf"));
    if ["Arial", "Georgia", "Georgia Bold"].iter().any(|name| !font(name).exists()) {
        return;
    }
    let (folder, options) = site("boxes");
    for (from, to) in [("Georgia", "late.ttf"), ("Georgia Bold", "bold.ttf"), ("Arial", "swapped.ttf")] {
        std::fs::copy(font(from), folder.0.join("answers").join(to)).unwrap();
    }
    let whole = || compile_dom(html::parse_with(BOXES, false, true), options.clone());
    let come = |a: &str| COME.lock().unwrap().as_ref().unwrap().0.contains(a);
    let fonts = ["late.ttf", "bold.ttf", "swapped.ttf", "missing.ttf"];
    for first in 0..fonts.len() {
        COME.lock().unwrap().as_mut().unwrap().0.clear();
        let mut page = whole();
        let strut = |page: &CompiledPage| page.tree[page.element_nodes().unwrap().of(id(&page.dom, "in-flex"))].strut.as_ref().unwrap().face.clone().unwrap();
        assert!(!strut(&page).contains("late"));
        let mut alone = 0;
        for n in 0..fonts.len() {
            let name = fonts[(first + n) % fonts.len()];
            answer(&format!("https://app.test/{name}"));
            fonts_came(&come);
            let changes = page.pictures_come(&come);
            alone += changes.struts.len();
            assert!(changes.struts.iter().all(|e| !changes.attributes.contains(e)));
            page.restructure(&changes).expect("in place");
            assert_eq!(bring_in(&mut page), 0, "{name} brought in twice");
            let mut fresh = whole();
            // (A list's later font, there already but asked for by an element further on, is taken as here once looked at.)
            if n + 1 < fonts.len() {
                bring_in(&mut fresh);
            }
            if records(&page) != records(&fresh) {
                let x = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
                let y = lilyframe_compiler::record::node_section(&fresh.tree, fresh.root.unwrap());
                panic!("{name}, {n} before it: {:?}", lilyframe_compiler::record::describe_differences(&x, &y, 6));
            }
        }
        assert!(alone >= 8 && strut(&page).contains("late"), "{alone} alone");
        answer("https://app.test/plain.gif");
        bring_in(&mut page);
        assert!(!page.awaits_pictures() && late_fonts().is_none());
    }
}

/// The files of a family a text needs are asked for together, and no other of its files.
#[test]
fn the_files_a_text_needs_are_asked_for_together() {
    use lilyframe_compiler::site::{fonts_came, late_fonts};
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_site, options) = site("together");
    let mut asked = Vec::new();
    for body in ["<p>latin</p>", "<p>latin <b>\u{43f}\u{440}\u{438}</b></p>", "<p>\u{3b1}\u{3b2}</p><p>\u{437}\u{3b3}</p>"] {
        let page = format!(
            "<!doctype html><html><head><style>
            @font-face {{ font-family: Set; src: url(greek.ttf); unicode-range: U+370-3FF }}
            @font-face {{ font-family: Set; src: url(cyrillic.ttf); unicode-range: U+400-4FF }}
            @font-face {{ font-family: Set; src: url(latin.ttf); unicode-range: U+0-FF }}
            body {{ font-family: Set, monospace }}</style></head><body>{body}</body></html>"
        );
        compile_dom(html::parse_with(&page, false, true), options.clone());
        let mut late: Vec<String> = late_fonts().unwrap().0.iter().map(|a| a.rsplit('/').next().unwrap().trim_end_matches(".ttf").to_string()).collect();
        late.sort();
        asked.push(late.join(" "));
        fonts_came(&|_| true);
    }
    assert_eq!(asked, ["latin", "cyrillic latin", "cyrillic greek latin"]);
}

/// The fonts of a list are asked for one after the other, each once those before it have failed; another's file is for the
/// characters the first is not declared to have, and one that is there already is used meanwhile.
#[test]
fn a_font_is_not_asked_for_while_one_before_it_in_the_list_is_to_come() {
    use lilyframe_compiler::site::{fonts_came, late_fonts};
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let arial = "/System/Library/Fonts/Supplemental/Arial.ttf";
    if !std::path::Path::new(arial).exists() {
        return;
    }
    let (folder, options) = site("lists");
    std::fs::copy(arial, folder.0.join("answers").join("second.ttf")).unwrap();
    let late = || late_fonts().map_or(String::new(), |l| l.0.iter().map(|a| a.rsplit('/').next().unwrap().trim_end_matches(".ttf")).collect::<Vec<_>>().join(" "));
    let page = |body: &str, range: &str| {
        let html = format!(
            "<!doctype html><html><head><style>
            @font-face {{ font-family: First; src: url(first.ttf); {range} }}
            @font-face {{ font-family: Second; src: url(second.ttf) }}
            p {{ font-family: First, Second, monospace }} b {{ font-family: Second, monospace }}</style></head><body>{body}</body></html>"
        );
        compile_dom(html::parse_with(&html, false, true), options.clone())
    };
    let come = |a: &str| COME.lock().unwrap().as_ref().unwrap().0.contains(a);
    let face = |page: &CompiledPage| page.tree[page.element_nodes().unwrap().of(id(&page.dom, "text"))].strut.as_ref().unwrap().face.clone().unwrap_or_default();

    // (The first is missing: the second is asked for then, and drawn in once it is there.)
    let mut built = page("<p id=text>latin</p>", "");
    assert_eq!(late(), "first");
    for (name, then) in [("first", "second"), ("second", "")] {
        answer(&format!("https://app.test/{name}.ttf"));
        fonts_came(&come);
        assert!(bring_in(&mut built) >= 1);
        assert_eq!(late(), then);
    }
    assert!(face(&built).contains("second"), "{}", face(&built));

    COME.lock().unwrap().as_mut().unwrap().0.clear();
    page("<p id=text>latin \u{43f}</p>", "unicode-range: U+0-FF");
    assert_eq!(late(), "first second");
    fonts_came(&|_| true);

    // (Another element asks for the second: it is drawn in it, the first still to come.)
    let mut built = page("<p id=text>latin</p><b>latin</b>", "");
    assert_eq!(late(), "first second");
    answer("https://app.test/second.ttf");
    fonts_came(&come);
    assert!(bring_in(&mut built) >= 2);
    assert_eq!(late(), "first");
    assert!(face(&built).contains("second"), "{}", face(&built));
    fonts_came(&|_| true);
}

/// A page's fonts to come are not waited for either: its texts are laid out in the next of their list, those of a font
/// that does not say `swap` not seen, and set in theirs once it is there.
#[test]
fn a_page_is_built_before_its_fonts_and_then_with_them() {
    use lilyframe_compiler::site::{fonts_came, late_fonts, show_late_texts};
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let font = |mac: &str, windows: &str| [mac, windows].into_iter().find(|p| std::path::Path::new(p).exists()).map(std::path::PathBuf::from);
    let (Some(arial), Some(georgia)) = (
        font("/System/Library/Fonts/Supplemental/Arial.ttf", r"C:\Windows\Fonts\arial.ttf"),
        font("/System/Library/Fonts/Supplemental/Georgia.ttf", r"C:\Windows\Fonts\georgia.ttf"),
    ) else {
        return;
    };
    let (folder, options) = site("letters");
    std::fs::copy(georgia, folder.0.join("answers").join("late.ttf")).unwrap();
    std::fs::copy(arial, folder.0.join("answers").join("swapped.ttf")).unwrap();
    let compiled = || compile_dom(html::parse_with(LETTERS, false, true), options.clone());
    let texts = |page: &CompiledPage, name: &str| {
        let node = page.element_nodes().unwrap().of(id(&page.dom, name));
        let all = page.tree.descendants_and_self(node).into_iter().filter(|&n| page.tree[n].text.is_some());
        all.map(|n| (page.tree[n].text_style.face.clone().unwrap_or_default(), page.tree[n].text_style.rgba & 0xFF)).collect::<Vec<_>>()
    };
    let come = |a: &str| has_come(a);
    let mut page = compiled();
    assert_eq!(late_fonts().unwrap().0.len(), 3);
    assert!(page.awaits_pictures());
    let first = texts(&page, "late");
    assert!(first.len() >= 2 && first.iter().all(|(face, seen)| !face.contains("late") && *seen == 0), "not seen: {first:?}");
    assert!(texts(&page, "swapped").iter().all(|(face, seen)| !face.contains("swapped") && *seen == 255), "seen in another");
    assert!(texts(&page, "plain").iter().all(|(_, seen)| *seen == 255));
    for (n, name) in ["late", "swapped", "missing"].into_iter().enumerate() {
        answer(&format!("https://app.test/{name}.ttf"));
        fonts_came(&come);
        assert!(bring_in(&mut page) >= 1, "{name} is in no element");
        assert_eq!(bring_in(&mut page), 0, "{name} brought in twice");
        assert_eq!(late_fonts().map_or(0, |l| l.0.len()), 2 - n);
        let fresh = compiled();
        assert!(records(&page) == records(&fresh), "{name}: in place differs from compiled whole");
        fonts_came(&come);
    }
    assert!(!page.awaits_pictures(), "none is waited for any more");
    assert!(texts(&page, "late").iter().all(|(face, seen)| face.contains("late") && *seen == 255));
    assert!(texts(&page, "swapped").iter().all(|(face, _)| face.contains("swapped")));
    assert!(texts(&page, "gone").iter().all(|(face, seen)| !face.contains("gone") && *seen == 255), "the next of its list");
    // One that takes too long: its texts are seen in the next of their list.
    COME.lock().unwrap().as_mut().unwrap().0.clear();
    assert!(show_late_texts());
    let page = compiled();
    assert!(texts(&page, "late").iter().all(|(face, seen)| !face.contains("late") && *seen == 255));
    fonts_came(&|_| true);
}

/// A lazy image that comes near the window has its picture asked for at once, its page as it was until it has come; one
/// whose picture is there already is given back, to be shown. What came is told by the element it is for.
#[test]
fn a_lazy_image_is_asked_for_as_it_comes_near() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_folder, options) = site("near");
    let options = CompileOptions { lazy_images: Some(Default::default()), ..options };
    let page = "<!doctype html><html><head><style>p:hover { color: red }</style></head><body id=body><p><img id=plain loading=lazy src=plain.gif></p>\
        <p><img id=sized loading=lazy src=sized.gif></p><p><img id=face src=face.gif></p></body></html>";
    let mut page = compile_dom(html::parse_with(page, false, true), options);
    let near = ["plain", "sized", "face"].map(|n| id(&page.dom, n));
    let as_it_was = records(&page);
    answer("https://app.test/sized.gif");
    assert_eq!(page.ask_near_images(&near), (vec![near[0]], vec![near[1]]), "the last one waited for nothing");
    assert_eq!(page.ask_near_images(&near[..1]), (vec![], vec![]), "asked for once");
    assert!(records(&page) == as_it_was);
    // Its answer, among those awaited.
    let come = |a: &str| has_come(a);
    assert!(!page.picture_came_for(&come, &mut |_| true));
    answer("https://app.test/plain.gif");
    let plain = page.element_nodes().unwrap().of(near[0]);
    let mut came = Vec::new();
    assert!(!page.picture_came_for(&come, &mut |n| {
        came.push(n);
        false
    }));
    assert_eq!(came, [plain]);
    assert!(page.picture_came_for(&come, &mut |n| n == plain));
    assert_eq!(bring_in(&mut page), 1);
    assert_eq!(page.tree[page.element_nodes().unwrap().of(near[0])].natural.as_deref().map(|n| (n.0 as f64, n.1 as f64)), Some((120.0, 80.0)));
}

/// Forty thousand lazy images that come near together, the pictures of half of them there already: each goes in its list,
/// in their order.
#[test]
fn many_lazy_images_are_asked_for_together() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_folder, options) = site("together");
    let options = CompileOptions { lazy_images: Some(Default::default()), ..options };
    let images: String = (0..40_000).map(|i| format!("<img loading=lazy src={}.gif>", if i % 2 == 0 { "plain" } else { "sized" })).collect();
    let mut page = compile_dom(html::parse_with(&format!("<!doctype html><html><body>{images}</body></html>"), false, true), options);
    let near: Vec<_> = page.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == "img").collect();
    assert_eq!(near.len(), 40_000);
    answer("https://app.test/sized.gif");
    let (asked, had) = page.ask_near_images(&near);
    let of = |half: usize| near.iter().skip(half).step_by(2).copied().collect::<Vec<_>>();
    assert!(asked == of(0) && had == of(1), "{} asked for, {} had", asked.len(), had.len());
}

/// A picture is asked for as one, whatever its address ends with; an img's `crossorigin` attribute asks in its own way, a
/// picture never the same as without it. Changed by a script, it asks again.
#[test]
fn a_picture_is_asked_for_by_what_its_img_says_of_cors() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (_folder, options) = site("cors");
    NAMES.lock().unwrap().clear();
    let page = "<!doctype html><html><head><style>p { background: url(/plain) }</style></head><body id=body><p><img id=a src=/plain><img crossorigin src=/plain>\
        <img crossorigin=use-credentials src=/plain><img crossorigin=Use-Credentials srcset='/sized 1x'><img crossorigin=anything src=/sized>\
        <img crossorigin src=''><img crossorigin src='data:image/gif;base64,AA'></p></body></html>";
    let mut page = compile_dom(html::parse_with(page, false, true), options);
    let asked = || {
        let names: std::collections::BTreeSet<String> = NAMES.lock().unwrap().drain(..).map(|n| n.replace("https://app.test/", "").replace('\n', ": ")).collect();
        names.into_iter().collect::<Vec<_>>()
    };
    assert_eq!(asked(), ["image cors+: plain", "image cors+: sized", "image cors: plain", "image cors: sized", "image: plain"]);
    let img = id(&page.dom, "a");
    page.dom[img].set_attr("crossorigin", "".into());
    let mut changes = DomChanges::default();
    changes.attributes.insert(img);
    changes.note_previous(img, "crossorigin", None);
    page.restructure(&changes).unwrap();
    assert_eq!(asked(), ["image cors: plain"]);
}
