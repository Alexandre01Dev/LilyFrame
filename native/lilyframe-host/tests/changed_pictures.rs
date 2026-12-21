//! An img with no size of its own takes its picture's, whichever a script gives it after the page's first layout, as
//! Chromium does (`LayoutImage::ImageChanged` lays an image out again when its natural size changed). The natural size is
//! in no field of the node's style: `Page::assign` tells the core its content changed.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

fn picture(width: u32, height: u32) -> String {
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\"><rect width=\"100%\" height=\"100%\" fill=\"red\"/></svg>")
}

/// The page's title once a script gave its img another picture as `how` says: its box, and what follows it.
fn size_after(name: &str, how: &str) -> Option<String> {
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return None;
    };
    let page = format!(
        r#"<!doctype html><html><head><title>start</title><style>body{{margin:0}} img{{display:block}}</style></head><body>
<picture id=p><img id=i src="small.svg"></picture><div id=after>after</div><script>
const i = document.getElementById('i'), p = document.getElementById('p'), after = document.getElementById('after');
const size = () => [i.offsetWidth, i.offsetHeight, after.offsetTop].join(' ');
setTimeout(() => {{ const before = size(); {how}; setTimeout(() => {{ document.title = 'done ' + before + ' then ' + size(); }}, 200); }}, 200);
</script></body></html>"#
    );
    let (small, double, other) = (picture(40, 10), picture(80, 20), picture(30, 60));
    let dir = site(name, &[("index.html", &page), ("small.svg", &small), ("double.svg", &double), ("other.svg", &other)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let mut shown = String::new();
    for _ in 0..200 {
        shown = until_title(view, &host, "", 1);
        if shown.starts_with("done") {
            break;
        }
    }
    destroy(view);
    Some(shown)
}

#[test]
fn an_image_takes_the_size_of_the_picture_a_script_gives_it() {
    // One of the same ratio: nothing of its style changes.
    if let Some(title) = size_after("changed-same-ratio", "i.src = 'double.svg'") {
        assert_eq!(title, "done 40 10 10 then 80 20 20");
    }
    if let Some(title) = size_after("changed-other-ratio", "i.src = 'other.svg'") {
        assert_eq!(title, "done 40 10 10 then 30 60 60");
    }
}

#[test]
fn an_image_takes_the_size_of_the_source_put_before_it() {
    let how = "const s = document.createElement('source'); s.srcset = 'double.svg'; p.prepend(s)";
    if let Some(title) = size_after("changed-source", how) {
        assert_eq!(title, "done 40 10 10 then 80 20 20");
    }
}
