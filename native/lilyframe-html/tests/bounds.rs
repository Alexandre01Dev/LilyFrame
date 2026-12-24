//! What a hostile page can ask of the parser: its depth, its time, its work, and any string at all.

mod support;
use lilyframe_html::parse_document;
use std::time::{Duration, Instant};
use support::{Case, Random, Tree, html5lib, parse, read, stream, stream_chunks, text_of};

fn corpora() -> Vec<Case> {
    let mut cases = read(include_str!("data/chromium.dat"), true);
    cases.extend(read(include_str!("data/random.dat"), true));
    cases
}

/// Past 512 open elements (html and body are two), Chromium 152.0.7977.30's trees: the depth (html at 0) and the name of
/// each of the last nodes, in document order.
#[test]
fn past_512_open_elements_nodes_go_where_chromium_puts_them() {
    for (open, times, then, expected) in [
        ("<div>", 508, "<p>a<p>b", "510 <p> 511 \"a\" 510 <p> 511 \"b\""),
        ("<div>", 510, "<p>a<p>b", "512 <p> 513 \"a\" 512 <p> 513 \"b\""),
        ("<div>", 511, "<p>a<p>b", "512 <p> 513 \"a\" 512 <p> 513 \"b\""),
        ("<div>", 600, "x<b>y</b><!--c-->z", "513 \"xz\" 512 <b> 513 \"y\" 512 <!-- c -->"),
        ("<b>", 600, "x", "512 <b> 512 <b> 513 \"x\""),
        ("<div>", 600, "<select><option>a<option>b</select>c", "513 \"c\" 512 <select> 512 <option> 513 \"a\" 512 <option> 513 \"b\""),
        ("<div>", 600, "<title>t</title>u", "513 \"u\" 512 <title> 513 \"t\""),
        ("<div>", 508, "<b><i><p>x</b>y</i>z", "510 <p> 511 <i> 512 <b> 513 \"x\" 512 \"y\" 511 \"z\""),
        ("<div>", 511, "<object><p>a</object>b", "513 \"b\" 512 <object> 512 <p> 513 \"a\""),
        // (A template is open before it is in the tree: it counts itself.)
        ("<div>", 509, "<template>x", "510 <div> 511 <template> 512 content 513 \"x\""),
        ("<div>", 510, "<template>x", "511 <div> 511 <template> 512 content 513 \"x\""),
    ] {
        let source = format!("<!DOCTYPE html>{}{then}", open.repeat(times));
        let (_, tree, _) = parse(&source, None, true);
        let lines: Vec<String> = tree
            .lines()
            .map(|line| line.strip_prefix("| ").unwrap_or(line))
            .map(|line| format!("{} {}", (line.len() - line.trim_start().len()) / 2, line.trim_start()))
            .collect();
        let count = expected.matches(" <").count() + expected.matches(" \"").count() + expected.matches(" content").count();
        assert_eq!(lines[lines.len() - count..].join(" "), expected, "{open} {times} times, {then}");
    }
}

/// Whatever is in what, no node is deeper than the text of an element at 512 (html at 0), or in an element made for that
/// text (a formatting element made again), where Chromium's own tree has no bound (a table in a table, `<a><div>`).
#[test]
fn no_tree_is_deeper_than_the_cap() {
    for unit in [
        "<div>", "<b>", "<table>", "<table><tr><td>", "<table><b>", "<svg>", "<svg><desc>", "<math><mi>", "<b><p>", "<a><div>", "<template>", "<template><tr>", "<select>", "<button><p>", "<ul><li>",
        "<object>", "<b><table><td><i>", "<nobr><div></nobr>", "<b><i><div></b>", "<dl><dd><dt>", "<ruby><rt>", "<p><b></p><div>", "<template shadowrootmode=open><div>",
    ] {
        let (tree, _, _) = parse(&unit.repeat(3000), None, true);
        assert!(tree.deepest() <= 515, "{unit}: {} deep", tree.deepest());
    }
}

/// Inputs whose cost would be the square of their size with a parser that walks the open elements, the active formatting
/// elements or its input again: a megabyte or more of each takes a debug build a second or so, where a square takes hours.
#[test]
fn hostile_pages_take_time_in_proportion_to_their_size() {
    const SIZE: usize = 1 << 20;
    let attributes: String = (0..60_000).map(|n| format!(" a{n}=1")).collect();
    let mut cases: Vec<(String, String)> = [
        "<", "</", "<!", "<a", "<a ", "&", "&#", "&a", "&notit", "<!--", "--", "<!-- -", "\"", "\0", "\r", "<b>", "</b>", "<b><p>", "<p><b>", "<b><i></b>", "<b><div></b>", "<b><i><u><div></b></i>", "<a>",
        "<a><div>", "<a><p>", "<nobr>", "<nobr><div>", "<font size=1><p>", "<div>", "</div>", "<div></p>", "<div></span>", "<x></y>", "<p>", "</p>", "</br>", "<li>", "<li><div>", "<dd><b>", "<h1>", "<h1><p></h2>",
        "<table>", "<table>x", "<table><b>x", "<table><tr><td>", "<table><td></table>x", "<table><a>", "<table><a>x</a>", "<tr>", "<td></tr>", "<select>", "<select><option>", "<option>", "<form>", "<form></form>", "<button>",
        "<button><p>", "<svg>", "<svg></g>", "<svg></p>", "<svg><desc></svg>", "<svg><desc><b>", "<math><mi>", "<math><annotation-xml><svg>", "<template>", "<template></template>", "<template><tr>", "<template></b>", "<object><b></object>",
        "<b><object>", "<object></b>", "<ruby><rb><rt>", "<html a=1>", "<body b=2>", "<frameset>", "<title>", "<title></title>", "<script>", "<script></script>", "<!--<script>", "<plaintext>", "<textarea>\n", "<![CDATA[", "<svg><![CDATA[]]",
        "<?x", "<?xml ", "<!DOCTYPE html>", "<!DOCTYPE a PUBLIC \"", "<input>", "<br>", "<b><i><u><s><tt><em><p></p>", "<a><b><i><u><font><big><code><em><p></a>", "<b><b><b><b><div></b></b>", "<i><b><a><table>",
    ]
    .iter()
    .map(|unit| (unit.to_string(), unit.repeat(SIZE / unit.len())))
    .collect();
    let ones: String = (0..40_000).map(|n| format!("<b a={n}>")).collect();
    cases.push(("different <b>".into(), format!("{ones}{}", "<p>x".repeat(100_000))));
    cases.push(("different <b> closed".into(), format!("{ones}{}", "<p>x</b>".repeat(100_000))));
    cases.push(("many attributes".into(), format!("<p{attributes}>").repeat(2)));
    cases.push(("html of many attributes".into(), format!("<html{attributes}><html{attributes}><body{attributes}><body{attributes}>")));
    cases.push(("deep then text".into(), format!("{}{}", "<div>".repeat(100_000), "x<!---->".repeat(100_000))));
    cases.push(("deep in columns".into(), format!("{}{}", "<table><tr><td>".repeat(50_000), "<b></table>".repeat(50_000))));
    cases.push(("a table, then rows".into(), format!("<table>{}", "x<tr><b>".repeat(100_000))));
    for (what, source) in &cases {
        let start = Instant::now();
        let (tree, parsed) = parse_document(Tree::default(), source, true);
        let taken = start.elapsed();
        assert!(taken < Duration::from_secs(20), "{what}: {taken:?}");
        // (Nor memory: what the budget lets be made again is in proportion too.)
        assert!(tree.nodes.len() < source.len() * 2 + (1 << 14), "{what}: {} nodes", tree.nodes.len());
        if std::env::var_os("SHOWN").is_some() {
            println!("{taken:?} {what} {} nodes, {} work left", tree.nodes.len(), parsed.work_left);
        }
    }
}

/// The budget for misnesting (`FREE_WORK` in builder.rs) is far from every page that is no attack: nothing is lost on them.
#[test]
fn no_misnested_page_comes_near_the_budget() {
    // (The 65,536 every page has, and 4 for each byte.)
    let given = |page: &str| (1 << 16) + 4 * page.len() as u64;
    let mut most = (0, String::new());
    let mut pages: Vec<String> = corpora().into_iter().map(|c| c.data).collect();
    let mut random = Random(5);
    pages.extend((0..500).map(|_| random.markup(200)));
    for file in html5lib() {
        pages.extend(read(&text_of(&file), false).into_iter().map(|c| c.data));
    }
    for page in pages {
        let taken = given(&page) - parse(&page, None, true).2.work_left;
        if taken > most.0 {
            most = (taken, page);
        }
    }
    println!("the most work a page took: {} of {}, {} characters", most.0, given(&most.1), most.1.len());
    assert!(most.0 < (1 << 16) / 4, "{} of {}: {:?}", most.0, given(&most.1), most.1);
    // And one that spends it is still read whole: its text is there.
    let attack = format!("<p>{}</p>{}end", "<b><i><u><s><tt><em>".repeat(20), "<p>x</p>".repeat(200_000));
    let (_, tree, parsed) = parse(&attack, None, true);
    assert_eq!(parsed.work_left, 0);
    assert!(tree.trim_end().ends_with("\"end\""));
    assert_eq!(tree.matches("\"x\"").count(), 200_000);
}

/// A source that comes in chunks, cut anywhere, makes the tree it makes at once.
#[test]
fn a_stream_makes_the_same_tree_whatever_its_chunks() {
    let mut sources: Vec<(String, String)> = corpora().into_iter().map(|c| (c.fragment.unwrap_or_else(|| "div".into()), c.data)).collect();
    let mut random = Random(9);
    sources.extend((0..1500).map(|_| ("body".into(), random.markup(20))));
    for (context, source) in sources {
        // (A NUL in the first token of a foreign element's fragment is left out, and U+FFFD after it: Chromium 152. A chunk's
        // end ends a token.)
        if context.contains(' ') && source.contains('\0') {
            continue;
        }
        let (_, whole, _) = parse(&source, Some(&context), true);
        for size in [1, 3, 7] {
            assert_eq!(stream(&source, &context, true, size), whole, "{source:?} in {context} by {size}");
        }
    }
}

/// A numeric reference of many zeros is read once, a character at a time, whatever came before it in its first chunk. (After
/// a first chunk with 1,000 of them, 300,000 more took 79 s in release.)
#[test]
fn a_long_reference_is_not_read_again_at_each_character() {
    for before in ["", "x", "a longer text"] {
        let start = Instant::now();
        let first = format!("{before}&#{}", "0".repeat(1000));
        let chunks = std::iter::once(first).chain((0..300_000).map(|_| "0".to_owned())).chain(["65;".to_owned()]);
        assert_eq!(stream_chunks(chunks, "div", true).trim(), format!("| \"{before}A\""));
        assert!(start.elapsed() < Duration::from_secs(10), "after {before:?}: {:?}", start.elapsed());
    }
}

/// Any string: none panics, nor loops.
#[test]
fn any_string_is_parsed() {
    let mut random = Random(3);
    for _ in 0..3000 {
        let source = random.markup(40);
        parse(&source, None, true);
        parse(&source, Some("svg svg"), false);
    }
    for _ in 0..3000 {
        let bytes: Vec<u8> = (0..60).map(|_| if random.below(3) == 0 { b"<>/!-&;#\"'= ?[]"[random.below(15)] } else { random.below(256) as u8 }).collect();
        parse(&String::from_utf8_lossy(&bytes), None, false);
    }
    for case in corpora().iter().step_by(7) {
        for (end, _) in case.data.char_indices() {
            parse(&case.data[..end], case.fragment.as_deref(), true);
        }
    }
}
