//! A pass written down (results.json: every page's status and its first wrong box), read back, summed up by domain
//! (never a rate over the compiled pages alone: every count is beside the pages that exist), with the causes failures
//! share, and two passes compared (pages won and lost).

use crate::page::box_json;
use crate::run::{First, Outcome, TOLERANCE};
use lilyframe_host::json::{self, Json, quote};
use std::collections::BTreeMap;
use std::fmt::Write;

pub fn results_json(meta: &[(&str, String)], outcomes: &[Outcome]) -> String {
    let mut s = String::from("{\n\"meta\":{");
    s.push_str(&meta.iter().map(|(k, v)| format!("{}:{}", quote(k), quote(v))).collect::<Vec<_>>().join(","));
    s.push_str("},\n\"pages\":[\n");
    for (i, o) in outcomes.iter().enumerate() {
        let _ = write!(s, "{{\"page\":{},\"domain\":{},\"status\":{}", quote(&o.page), quote(&o.domain), quote(&o.status));
        if !o.reason.is_empty() {
            let _ = write!(s, ",\"reason\":{}", quote(&o.reason));
        }
        if matches!(o.status.as_str(), "pass" | "fail") {
            let worst = if o.worst.is_finite() { format!("{}", (o.worst * 1000.0).round() / 1000.0) } else { "-1".into() };
            let _ = write!(s, ",\"worst\":{worst},\"exact\":{},\"elements\":{},\"missing\":{}", o.exact, o.elements, o.missing);
        }
        if !o.signature.is_empty() {
            let _ = write!(s, ",\"signature\":{}", quote(&o.signature));
        }
        if let Some(f) = &o.first {
            let _ = write!(
                s,
                ",\"first\":{{\"index\":{},\"element\":{},\"expected\":{},\"got\":{}}}",
                f.index,
                quote(&f.name),
                box_json(&f.expected),
                box_json(&f.got)
            );
        }
        if !o.unsupported.is_empty() {
            let _ = write!(s, ",\"unsupported\":[{}]", o.unsupported.iter().map(|u| quote(u)).collect::<Vec<_>>().join(","));
        }
        let _ = write!(s, ",\"ms\":{}}}{}\n", o.ms, if i + 1 < outcomes.len() { "," } else { "" });
    }
    s.push_str("]}\n");
    s
}

fn a_box(j: Option<&Json>) -> Option<[f64; 4]> {
    let a = j?.array();
    (a.len() == 4).then(|| [a[0].num().unwrap_or(0.0), a[1].num().unwrap_or(0.0), a[2].num().unwrap_or(0.0), a[3].num().unwrap_or(0.0)])
}

/// A results.json read back: its meta and its pages.
pub fn read_results(path: &str) -> Result<(BTreeMap<String, String>, Vec<Outcome>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let j = json::parse(&text).ok_or_else(|| format!("{path}: not a results file"))?;
    let mut meta = BTreeMap::new();
    if let Some(Json::Object(m)) = j.get("meta") {
        for (k, v) in m {
            meta.insert(k.clone(), v.str().unwrap_or("").to_string());
        }
    }
    let text_of = |p: &Json, k: &str| p.get(k).and_then(Json::str).unwrap_or("").to_string();
    let pages = j.get("pages").map(|p| p.array()).unwrap_or(&[]);
    let outcomes = pages
        .iter()
        .map(|p| Outcome {
            page: text_of(p, "page"),
            domain: text_of(p, "domain"),
            status: text_of(p, "status"),
            reason: text_of(p, "reason"),
            worst: p.get("worst").and_then(Json::num).unwrap_or(0.0),
            exact: p.get("exact").and_then(Json::boolean).unwrap_or(false),
            elements: p.get("elements").and_then(Json::int).unwrap_or(0) as usize,
            missing: p.get("missing").and_then(Json::int).unwrap_or(0) as usize,
            signature: text_of(p, "signature"),
            first: p.get("first").map(|f| First {
                index: f.get("index").and_then(Json::int).unwrap_or(0) as usize,
                name: text_of(f, "element"),
                expected: a_box(f.get("expected")),
                got: a_box(f.get("got")),
            }),
            unsupported: p.get("unsupported").map(|u| u.array().iter().map(|s| s.str().unwrap_or("").to_string()).collect()).unwrap_or_default(),
            ms: p.get("ms").and_then(Json::int).unwrap_or(0) as u64,
        })
        .collect();
    Ok((meta, outcomes))
}

#[derive(Default, Clone)]
struct Counts {
    existing: usize,
    tried: usize,
    compiled: usize,
    pass: usize,
    exact: usize,
    fail: usize,
    not_compiled: usize,
    no_reference: usize,
}

fn count(outcomes: &[&Outcome]) -> Counts {
    let mut c = Counts { existing: outcomes.len(), ..Default::default() };
    for o in outcomes {
        match o.status.as_str() {
            "skipped" => continue,
            "pass" => {
                c.pass += 1;
                c.compiled += 1;
                c.exact += o.exact as usize;
            }
            "fail" => {
                c.fail += 1;
                c.compiled += 1;
            }
            "no-reference" => {
                c.no_reference += 1;
                c.compiled += 1;
            }
            _ => c.not_compiled += 1,
        }
        c.tried += 1;
    }
    c
}

fn percent(n: usize, of: usize) -> String {
    if of == 0 { "-".into() } else { format!("{:.1} %", 100.0 * n as f64 / of as f64) }
}

fn by_domain(outcomes: &[Outcome]) -> BTreeMap<&str, Vec<&Outcome>> {
    let mut map: BTreeMap<&str, Vec<&Outcome>> = BTreeMap::new();
    for o in outcomes {
        map.entry(o.domain.as_str()).or_default().push(o);
    }
    map
}

/// Values that vary from page to page taken out of a reason, so that pages share it (`width: 10.5px` → `width: <n>`).
fn general(reason: &str) -> String {
    let mut out = String::new();
    let mut digits = false;
    for c in reason.chars() {
        if c.is_ascii_digit() || (digits && c == '.') {
            if !digits {
                out.push_str("<n>");
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out.chars().take(160).collect()
}

fn top<'a>(items: impl Iterator<Item = (String, &'a str)>, n: usize) -> Vec<(String, usize, Vec<&'a str>)> {
    let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (key, page) in items {
        groups.entry(key).or_default().push(page);
    }
    let mut list: Vec<(String, usize, Vec<&str>)> = groups.into_iter().map(|(k, pages)| (k, pages.len(), pages.into_iter().take(3).collect())).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    list.truncate(n);
    list
}

fn row(name: &str, c: &Counts) -> String {
    format!(
        "| {name} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        c.existing,
        c.tried,
        c.compiled,
        c.pass,
        c.exact,
        c.fail,
        c.not_compiled,
        c.no_reference,
        percent(c.pass, c.tried),
        percent(c.pass, c.existing)
    )
}

/// The pass in Markdown: the table by domain, then for each domain the causes its failures share.
pub fn markdown(meta: &BTreeMap<String, String>, outcomes: &[Outcome], causes: usize) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# lilyframe-wpt: the Rust host against Edge, boxes within {TOLERANCE} px\n");
    for (k, v) in meta {
        let _ = writeln!(s, "- {k}: {v}");
    }
    s.push_str("\nA page passes when every element Edge shows under its body has Edge's border box within the tolerance. *Existing*: the test pages of the domain in the checkout (references and support files left out). *Tried*: those the bench lays out (not the manual, crash, script-only and SVG-document tests). *Compiled*: tried pages the compiler and the core gave a layout for. *Not compiled*: refused, panicked, crashed or timed out. *No reference*: laid out, but Edge's boxes are not in the cache.\n\n");
    s.push_str("| Domain | Existing | Tried | Compiled | Passed | Exact | Failed | Not compiled | No reference | Passed / tried | Passed / existing |\n|---|---|---|---|---|---|---|---|---|---|---|\n");
    let domains = by_domain(outcomes);
    for (name, list) in &domains {
        s.push_str(&row(name, &count(list)));
    }
    let all: Vec<&Outcome> = outcomes.iter().collect();
    s.push_str(&row("**All**", &count(&all)));

    for (name, list) in &domains {
        let c = count(list);
        let _ = writeln!(s, "\n## {name}: {} of {} tried pass ({}), {} exist\n", c.pass, c.tried, percent(c.pass, c.tried), c.existing);
        let skipped = top(list.iter().filter(|o| o.status == "skipped").map(|o| (o.reason.clone(), o.page.as_str())), 10);
        if !skipped.is_empty() {
            s.push_str("Not tried:\n");
            for (why, n, _) in skipped {
                let _ = writeln!(s, "- {n}: {why}");
            }
            s.push('\n');
        }
        let not_compiled =
            top(list.iter().filter(|o| matches!(o.status.as_str(), "not-compiled" | "panic" | "timeout" | "crash")).map(|o| (format!("{}: {}", o.status, general(&o.reason)), o.page.as_str())), causes);
        if !not_compiled.is_empty() {
            s.push_str("Not compiled, by reason:\n\n| Pages | Reason | Examples |\n|---|---|---|\n");
            for (why, n, pages) in not_compiled {
                let _ = writeln!(s, "| {n} | {} | {} |", why.replace('|', "\\|"), pages.join(", "));
            }
            s.push('\n');
        }
        let no_reference = top(list.iter().filter(|o| o.status == "no-reference").map(|o| (general(&o.reason), o.page.as_str())), 5);
        if !no_reference.is_empty() {
            s.push_str("No reference:\n");
            for (why, n, pages) in no_reference {
                let _ = writeln!(s, "- {n}: {why} (e.g. {})", pages.join(", "));
            }
            s.push('\n');
        }
        let failed: Vec<&&Outcome> = list.iter().filter(|o| o.status == "fail").collect();
        if failed.is_empty() {
            continue;
        }
        let _ = writeln!(s, "Failures by where they start (the first element whose box differs from Edge's relative to its parent's), the {causes} largest:\n\n| Pages | First wrong box | Examples |\n|---|---|---|");
        for (why, n, pages) in top(failed.iter().map(|o| (o.signature.clone(), o.page.as_str())), causes) {
            let _ = writeln!(s, "| {n} | {} | {} |", why.replace('|', "\\|"), pages.join(", "));
        }
        let approximated = top(failed.iter().flat_map(|o| o.unsupported.iter().map(|u| (general(u), o.page.as_str()))), causes);
        if !approximated.is_empty() {
            let _ = writeln!(s, "\nWhat the compiler says it approximated in the failed pages (a page counts under each), the {causes} largest:\n\n| Failed pages | Approximated | Examples |\n|---|---|---|");
            for (why, n, pages) in approximated {
                let _ = writeln!(s, "| {n} | {} | {} |", why.replace('|', "\\|"), pages.join(", "));
            }
        }
    }
    s
}

/// The table alone, for the terminal.
pub fn table(outcomes: &[Outcome]) -> String {
    let mut s = format!(
        "{:<34} {:>8} {:>6} {:>8} {:>6} {:>6} {:>6} {:>8} {:>7}  {:>12} {:>15}\n",
        "domain", "existing", "tried", "compiled", "passed", "exact", "failed", "not comp", "no ref", "passed/tried", "passed/existing"
    );
    let line = |name: &str, c: &Counts| {
        format!(
            "{:<34} {:>8} {:>6} {:>8} {:>6} {:>6} {:>6} {:>8} {:>7}  {:>12} {:>15}\n",
            name,
            c.existing,
            c.tried,
            c.compiled,
            c.pass,
            c.exact,
            c.fail,
            c.not_compiled,
            c.no_reference,
            percent(c.pass, c.tried),
            percent(c.pass, c.existing)
        )
    };
    for (name, list) in by_domain(outcomes) {
        s.push_str(&line(name, &count(&list)));
    }
    let all: Vec<&Outcome> = outcomes.iter().collect();
    s.push_str(&line("all", &count(&all)));
    s
}

fn first_line(o: &Outcome) -> String {
    let mut s = o.status.clone();
    if !o.signature.is_empty() {
        let _ = write!(s, ": {}", o.signature);
    } else if !o.reason.is_empty() {
        let _ = write!(s, ": {}", o.reason);
    }
    if let Some(f) = &o.first {
        let _ = write!(s, " [{} expected {} got {}]", f.name, box_json(&f.expected), box_json(&f.got));
    }
    s
}

/// One line a page: its status and its first wrong box.
pub fn page_lines(outcomes: &[Outcome], only_failures: bool) -> String {
    let mut s = String::new();
    for o in outcomes.iter().filter(|o| o.status != "skipped" && !(only_failures && o.status == "pass")) {
        let _ = writeln!(s, "{}\t{}", o.page, first_line(o));
    }
    s
}

/// Two passes compared: the pages won (pass now, not before) and lost, by domain; the pages one pass alone has.
pub fn compare(before: &[Outcome], after: &[Outcome]) -> String {
    let was: BTreeMap<&str, &Outcome> = before.iter().map(|o| (o.page.as_str(), o)).collect();
    let now: BTreeMap<&str, &Outcome> = after.iter().map(|o| (o.page.as_str(), o)).collect();
    let (mut won, mut lost, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for (page, a) in &now {
        let Some(b) = was.get(page) else { continue };
        match (b.status == "pass", a.status == "pass") {
            (false, true) => won.push((*b, *a)),
            (true, false) => lost.push((*b, *a)),
            (false, false) if b.status != a.status => changed.push((*b, *a)),
            _ => {}
        }
    }
    let mut s = String::new();
    let (cb, ca) = (count(&before.iter().collect::<Vec<_>>()), count(&after.iter().collect::<Vec<_>>()));
    let _ = writeln!(s, "Before: {} of {} tried pass ({}), {} exist. After: {} of {} ({}), {} exist.", cb.pass, cb.tried, percent(cb.pass, cb.tried), cb.existing, ca.pass, ca.tried, percent(ca.pass, ca.tried), ca.existing);
    let _ = writeln!(s, "Won: {}. Lost: {}. Net: {:+}.\n", won.len(), lost.len(), won.len() as i64 - lost.len() as i64);
    let mut domains: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (_, a) in &won {
        domains.entry(a.domain.as_str()).or_default().0 += 1;
    }
    for (_, a) in &lost {
        domains.entry(a.domain.as_str()).or_default().1 += 1;
    }
    for (domain, (w, l)) in &domains {
        let _ = writeln!(s, "  {domain}: +{w} -{l}");
    }
    let _ = writeln!(s, "\nLOST ({}):", lost.len());
    for (_, a) in &lost {
        let _ = writeln!(s, "  {}\t{}", a.page, first_line(a));
    }
    let _ = writeln!(s, "\nWON ({}):", won.len());
    for (b, a) in &won {
        let _ = writeln!(s, "  {}\twas {}", a.page, first_line(b));
    }
    let _ = writeln!(s, "\nStill not passing, another status ({}):", changed.len());
    for (b, a) in &changed {
        let _ = writeln!(s, "  {}\t{} -> {}", a.page, b.status, first_line(a));
    }
    let only_before: Vec<&str> = was.keys().filter(|p| !now.contains_key(*p)).copied().collect();
    let only_after: Vec<&str> = now.keys().filter(|p| !was.contains_key(*p)).copied().collect();
    if !only_before.is_empty() || !only_after.is_empty() {
        let _ = writeln!(s, "\nPages of one pass only (another filter or checkout): {} before, {} after.", only_before.len(), only_after.len());
    }
    s
}
