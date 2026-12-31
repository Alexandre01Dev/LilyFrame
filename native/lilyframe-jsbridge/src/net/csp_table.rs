//! csp.rs against what Chromium does. (Beside it: csp.rs is lilyframe-embed's too, whose tests read another JSON.)

use super::csp::Connects;
use super::url::Url;
use crate::json::Json;

/// Each list on each address as Chromium 152 has it, by the table that holds the main process's reader too: its rows of
/// `connect-src`, those of a page of another origin (`selves`) and of a header's reading (`read`).
#[test]
fn each_list_lets_through_what_it_does_in_chromium() {
    let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../unbound-electron/test/fixtures/csp/chromium.json")).unwrap();
    let table = Json::parse(&table).unwrap();
    let urls: Vec<&str> = table.get("urls").unwrap().array().iter().filter_map(|u| u.str()).collect();
    let (mut wrong, mut judged) = (Vec::new(), 0);
    let mut row = |header: &str, own: &str, bits: &str| {
        let connects = Connects::of(header, &format!("{own}/dir/page"));
        // (A host with a dot at its end is the same without it here, the one connected to (url.rs): not Chromium's reading.)
        for (url, bit) in urls.iter().zip(bits.chars()).filter(|(url, bit)| *bit != '-' && !url.contains(".test./")) {
            // (An address `a/to?b` is sent on from a to b.)
            let (first, then) = url.split_once("/to?").map_or((url.to_string(), None), |(first, then)| (format!("{first}/to"), Some(then)));
            let (Ok(first), then) = (Url::parse(&first), then.map(Url::parse)) else { continue };
            if matches!(then, Some(Err(_))) {
                continue;
            }
            judged += 1;
            let lets = connects.refusal(&first, false).is_none() && then.is_none_or(|then| connects.refusal(&then.unwrap(), true).is_none());
            if lets != (bit == '1') {
                wrong.push(format!("{own} {header} | {url}: Chromium {bit}"));
            }
        }
    };
    let each = |name: &str| match table.get(name) {
        Some(Json::Obj(rows)) => rows.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<Vec<_>>(),
        _ => panic!("no table {name}"),
    };
    for (list, bits) in each("connect-src") {
        row(&format!("connect-src {list}"), "http://page.test", bits.str().unwrap());
    }
    for (key, bits) in each("selves") {
        let (own, list) = key.split_once(' ').unwrap();
        row(&format!("connect-src {list}"), own, bits.str().unwrap());
    }
    let headers = each("headers");
    for (key, bits) in each("read") {
        let lines = &headers.iter().find(|(k, _)| *k == key).unwrap().1;
        let said: Vec<&str> = lines.array().iter().filter_map(|l| l.str()).collect();
        row(&said.join(", "), "http://page.test", bits.str().unwrap());
    }
    assert!(judged > 5000, "only {judged} judged");
    assert_eq!(wrong, Vec::<String>::new());
}
