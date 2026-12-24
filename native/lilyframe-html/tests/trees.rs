//! The parser's trees against Chromium's and html5lib's.

mod support;
use support::{Case, asked, html5lib, of_chromium, parse, read, text_of};

/// Compares each case's tree (and its mode, where the case says it): the cases that differ, in full.
fn differing(cases: &[Case]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (n, case) in cases.iter().enumerate() {
        // (One that does not say whether scripts run is the same either way, as html5lib's suite asks.)
        for scripting in case.scripting.map_or(vec![true, false], |s| vec![s]) {
            let (_, tree, parsed) = parse(&case.data, case.fragment.as_deref(), scripting);
            let quirks = parsed.mode == lilyframe_html::Mode::Quirks;
            let mode = case.fragment.is_none() && case.quirks.is_some_and(|q| q != quirks);
            if tree.trim_end() != case.tree.trim_end() || mode {
                let mode = if mode { format!("\n(quirks mode: {quirks})") } else { String::new() };
                out.push((n, format!("{:?} in {:?}, scripting {scripting}{mode}\n--- expected\n{}--- got\n{tree}", case.data, case.fragment, case.tree)));
                break;
            }
        }
    }
    out
}

/// How many of the cases that differ are printed.
fn shown() -> usize {
    std::env::var("SHOWN").ok().and_then(|n| n.parse().ok()).unwrap_or(8)
}

/// Chromium 152.0.7977.30's trees: cases written for each rule (`chromium.dat`), and markup drawn at random from the tags,
/// attributes and texts those rules speak of (`random.dat`), each parsed by Chromium into a document
/// (`document.write`), or by `innerHTML` for a fragment.
#[test]
fn trees_are_chromiums() {
    for (file, count) in [(include_str!("data/chromium.dat"), 909), (include_str!("data/random.dat"), 1203)] {
        let cases = of_chromium(file);
        assert_eq!(cases.len(), count);
        let differing = differing(&cases);
        for (n, text) in differing.iter().take(8) {
            println!("case {n}: {text}");
        }
        assert!(differing.is_empty(), "{} of {count} trees differ", differing.len());
    }
}

/// The same with trees asked of Chromium since (`tools/fuzz.py`), a file named by `TREES`.
#[test]
fn trees_of_another_file_are_chromiums() {
    let cases = asked();
    let differing = differing(&cases);
    for (n, text) in differing.iter().take(shown()) {
        println!("case {n}: {text}");
    }
    println!("{} of {} trees are Chromium's", cases.len() - differing.len(), cases.len());
    assert!(differing.is_empty());
}

/// html5lib's tree construction suite. `html5lib-exceptions.txt` lists the cases whose tree is another in Chromium 152, by file and
/// place, each with its reason: one that agrees again fails the test, as one that differs and is not in it.
#[test]
fn trees_are_html5libs_but_where_chromium_differs() {
    let files = html5lib();
    if files.is_empty() {
        println!("html5lib-tests is not on this machine: skipped");
        return;
    }
    let exceptions: std::collections::BTreeSet<&str> =
        include_str!("data/html5lib-exceptions.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| l.split_whitespace().next()).collect();
    let (mut total, mut wrong, mut met) = (0, Vec::new(), std::collections::BTreeSet::new());
    for file in files {
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let cases = read(&text_of(&file), false);
        total += cases.len();
        for (n, text) in differing(&cases) {
            let id = format!("{name}:{n}");
            if exceptions.contains(id.as_str()) {
                met.insert(id);
            } else {
                wrong.push(format!("{id} {text}"));
            }
        }
    }
    for text in wrong.iter().take(shown()) {
        println!("{text}\n");
    }
    println!("html5lib-tests: {total} cases, {} as in the suite, {} as Chromium's other tree", total - wrong.len() - met.len(), met.len());
    assert!(wrong.is_empty(), "{} trees differ from html5lib's", wrong.len());
    let agreeing: Vec<_> = exceptions.iter().filter(|e| !met.contains(**e)).collect();
    assert!(agreeing.is_empty(), "no longer exceptions: {agreeing:?}");
}
