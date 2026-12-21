//! What a load takes up of the load before it (`cascade::kept`), and that the page is the same one compiled without it:
//!
//! `cargo run --release --example kept_cost -- <folder to write in> <site folder> [page] [WxH] [rounds]`
//!
//! The page as it is, then with one rule changed, one text changed, one element added, one sheet removed and at another
//! width: each compiled from nothing and from what the page as it was left, the two bundles compared byte by byte.

use lilyframe_compiler::cascade::kept::{Keeper, Report, during};
use lilyframe_host::live::LiveSite;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

struct Opened {
    /// The page's bundle, as an app's own launch keeps it.
    bundle: Vec<u8>,
    ms: f64,
    report: Option<Report>,
    data: Option<Vec<u8>>,
}

fn open(site: &str, page: &str, (w, h): (f64, f64), keeper: Option<Option<Vec<u8>>>) -> Opened {
    let left = Rc::new(RefCell::new((None, None)));
    let keeper = keeper.map(|kept| {
        let left = left.clone();
        Keeper { kept, done: Box::new(move |report, data| *left.borrow_mut() = (Some(report), data)) }
    });
    let t = Instant::now();
    let bundle = during(keeper, || LiveSite::open(site, page, w, h).unwrap().compile_inspected(|_| {}).unwrap());
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let (report, data) = left.take();
    Opened { bundle: bundle.write_page(), ms, report, data }
}

/// `text` with the first `from` after `after` replaced.
fn replaced(text: &str, after: &str, from: &str, to: &str) -> Option<String> {
    let at = text.find(after)?;
    let at = at + text[at..].find(from)?;
    Some(format!("{}{to}{}", &text[..at], &text[at + from.len()..]))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, site) = (args[0].as_str(), args[1].as_str());
    let page = args.get(2).map_or("index.html", String::as_str);
    let size = args.get(3).and_then(|s| s.split_once('x')).map_or((1280.0, 780.0), |(w, h)| (w.parse().unwrap(), h.parse().unwrap()));
    let rounds: usize = args.get(4).map_or(3, |n| n.parse().unwrap());
    let best = |keeper: &dyn Fn() -> Option<Option<Vec<u8>>>, site: &str, page: &str, size| {
        let mut all: Vec<Opened> = (0..rounds).map(|_| open(site, page, size, keeper())).collect();
        all.sort_by(|a, b| a.ms.total_cmp(&b.ms));
        all.swap_remove(0)
    };
    open(site, page, size, None);
    let html = std::fs::read_to_string(format!("{site}/{page}")).unwrap();
    // (In the site's own folder, whose pictures and sheets it names; removed at the end.)
    let name = format!("kept-cost-{}.html", std::process::id());
    let changed = format!("{out}/{name}");
    let mut bad = 0;
    let mut say = |label: &str, fresh: &Opened, taken: &Opened| {
        let r = taken.report.unwrap_or(Report::default());
        let same = fresh.bundle == taken.bundle;
        bad += usize::from(!same);
        println!(
            "{label:18} {:7.1} ms, taken up {:7.1} ms: compiled in {:.1} ms, {} of {} elements{}, {} KB to write{}",
            fresh.ms, taken.ms, r.took.as_secs_f64() * 1000.0, r.reused, r.elements, if r.same_rules { ", same rules" } else { "" },
            taken.data.as_ref().map_or(0, Vec::len) >> 10,
            if same { "" } else { "  <-- ANOTHER PAGE" }
        );
    };
    if std::env::var_os("KEPT_ONLY").is_some() {
        // (For a profile: the same page again and again.)
        let data = open(site, page, size, Some(None)).data;
        let same = best(&|| Some(data.clone()), site, page, size);
        println!("same page {:.1} ms, compiled in {:.1} ms", same.ms, same.report.unwrap().took.as_secs_f64() * 1000.0);
        return;
    }
    let fresh = best(&|| None, site, page, size);
    let again = best(&|| None, site, page, size);
    if fresh.bundle != again.bundle {
        println!("(compiled twice from nothing, the two bundles are not the same bytes)");
    }
    let first = best(&|| Some(None), site, page, size);
    say("first load", &fresh, &first);
    let data = first.data.clone().expect("nothing kept");
    println!("{:18} {} KB kept, {} KB of bundle", "", data.len() >> 10, fresh.bundle.len() >> 10);
    say("same page", &fresh, &best(&|| Some(Some(data.clone())), site, page, size));
    say("another width", &best(&|| None, site, page, (700.0, size.1)), &best(&|| Some(Some(data.clone())), site, page, (700.0, size.1)));
    let sheet = html.find("<link rel=\"stylesheet\"").or_else(|| html.find("<style"));
    let removed = sheet.and_then(|at| {
        let end = if html[at..].starts_with("<style") { html[at..].find("</style>")? + 8 } else { html[at..].find('>')? + 1 };
        Some(format!("{}{}", &html[..at], &html[at + end..]))
    });
    let variants = [
        ("a rule more", replaced(&html, "</head", "</head", "<style>p > a, div:first-child { color: rgb(1, 2, 3) }</style></head")),
        ("a text changed", replaced(&html, "<body", "</p>", " and more</p>").or_else(|| replaced(&html, "<body", "</div>", " and more</div>"))),
        ("an element more", replaced(&html, "<body", "</div>", "<p class=\"new\"><a href=\"#\">new</a></p></div>")),
        ("a sheet less", removed),
    ];
    for (label, text) in variants {
        let Some(text) = text else {
            println!("{label:18} (not for this page)");
            continue;
        };
        std::fs::write(&changed, text).unwrap();
        let fresh = best(&|| None, out, &name, size);
        say(label, &fresh, &best(&|| Some(Some(data.clone())), out, &name, size));
    }
    let _ = std::fs::remove_file(&changed);
    std::process::exit(i32::from(bad > 0));
}
