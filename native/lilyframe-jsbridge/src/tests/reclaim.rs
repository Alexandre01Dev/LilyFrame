//! The nodes a page's script took out, freed once nothing reaches them: at the end of the host's call to
//! `__lily_mutations` (09-host.js, reclaimNodes), the native side frees the subtrees no wrapper holds (`Dom::reclaim`)
//! and every realm forgets what it kept by their ids, which other nodes get once their quarantine passed.

use super::*;
use crate::dom::{self, Id};

/// A page with a list in its body (host id 4).
const LIST: &str = r##"{"href":"file:///site/list.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"ul","a":{"id":"list"},"c":[]}]}]}]}}"##;

fn loaded() -> World {
    let w = World::new();
    w.call("__lily_load", LIST);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w
}

/// The world's native DOM.
fn dom(w: &World) -> &mut dom::Dom {
    unsafe { &mut (*(lilyjs_dom(w.js) as *mut dom::ffi::DomWorld)).dom }
}

/// The page's list, natively.
fn list(w: &World) -> Id {
    let d = dom(w);
    d.descendants(d.main).find(|&id| d.get_attr(id, "id") == Some("list")).unwrap()
}

fn under(w: &World, root: Id) -> Vec<Id> {
    dom(w).descendants(root).collect()
}

/// The ids freed so far given again: their quarantine over, as it would be some seconds later.
fn end_quarantine(w: &World) {
    let freed = dom(w).reclaim(std::time::Instant::now() + dom::QUARANTINE, &[]);
    assert!(freed.is_empty(), "nothing was waiting to be freed: {freed:?}");
}

fn rows(round: usize) -> String {
    (0..5).map(|i| format!("<li class=\"row\" data-n=\"{round}\">row {round}.{i} <b>bold</b></li>")).collect()
}

#[test]
fn rows_innerhtml_wrote_again_are_freed_at_the_end_of_the_hosts_call_and_their_ids_given_again() {
    let w = loaded();
    let list = list(&w);
    let mut live = Vec::new();
    for round in 0..30 {
        let old = under(&w, list);
        w.eval(&format!("document.getElementById('list').innerHTML = '{}'", rows(round)));
        let records = w.call("__lily_mutations", "");
        assert!(records.contains(&format!("row {round}.4")), "{records}");
        for id in old {
            assert_eq!(dom(&w).node(id).flags, dom::FREE, "round {round}: {id} kept");
        }
        live.push(dom(&w).live_nodes());
    }
    // As many nodes in use after the last round as after the first: nothing piles up.
    assert_eq!(live[1], live[29], "{live:?}");
    // Some seconds later, the freed ids are given to the new rows: the arena does not grow.
    end_quarantine(&w);
    let size = dom(&w).nodes.len();
    for round in 30..50 {
        w.eval(&format!("document.getElementById('list').innerHTML = '{}'", rows(round)));
        w.call("__lily_mutations", "");
    }
    assert_eq!(dom(&w).nodes.len(), size);
    assert_eq!(w.eval("document.getElementById('list').textContent"), (0..5).map(|i| format!("row 49.{i} bold")).collect::<String>());
    assert_eq!(w.eval("[...document.querySelectorAll('li')].map(li => li.dataset.n).join()"), "49,49,49,49,49");
}

#[test]
fn a_node_script_holds_keeps_its_subtree_which_can_be_put_back_whole() {
    let w = loaded();
    w.eval("list = document.getElementById('list'); list.innerHTML = '<li id=a>one <b>two</b></li><li id=c>three</li>'");
    w.call("__lily_mutations", "");
    let d = dom(&w);
    let third = d.descendants(d.main).find(|&id| d.get_attr(id, "id") == Some("c")).unwrap();
    // Script reached the bold element: its row stays, whole; the other row goes.
    w.eval("kept = list.querySelector('b'); list.innerHTML = '<li>new</li>'");
    w.call("__lily_mutations", "");
    assert_eq!(dom(&w).node(third).flags, dom::FREE);
    assert_eq!(w.eval("kept.parentNode.id + '|' + kept.parentNode.firstChild.data + '|' + kept.textContent"), "a|one |two");
    w.eval("list.append(kept.parentNode)");
    assert_eq!(w.eval("list.textContent"), "newone two");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains("\"o\":\"insert\"") && records.contains("one ") && records.contains("two"), "{records}");
}

#[test]
fn an_element_given_a_freed_scripts_id_is_not_taken_for_it() {
    let w = loaded();
    // Scripts innerHTML puts in are marked already started, by id: they never run.
    w.eval("document.getElementById('list').innerHTML = '<li><script>window.ran = -100</script></li>'.repeat(4)");
    w.call("__lily_mutations", "");
    let list = list(&w);
    let d = dom(&w);
    let old: Vec<Id> = d.descendants(list).filter(|&id| d.is_html(id, "script")).collect();
    assert_eq!(old.len(), 4);
    w.eval("document.getElementById('list').innerHTML = ''");
    w.call("__lily_mutations", "");
    assert!(old.iter().all(|&id| dom(&w).node(id).flags == dom::FREE));
    end_quarantine(&w);
    // New scripts get the freed ids, and each runs once put in the page.
    let ran = w.eval(
        "window.ran = 0; const made = []; for (let i = 0; i < 12; i++) made.push(document.createElement('script')); \
         for (const s of made) { s.textContent = 'window.ran++'; document.body.append(s); } String(window.ran)",
    );
    assert_eq!(ran, "12");
    let d = dom(&w);
    let body = d.node(list).parent;
    let given: Vec<Id> = d.children(body).filter(|id| old.contains(id)).collect();
    assert!(!given.is_empty(), "no new script got a freed one's id: the test proves nothing");
    assert!(given.iter().all(|&id| d.is_html(id, "script")));
}

#[test]
fn a_task_queued_for_a_freed_image_finds_it_gone() {
    let w = loaded();
    // An image's load is a task queued with its raw id; the image is taken out, and freed, before the task runs.
    w.eval("errors = []; window.onerror = (m) => errors.push(m); document.getElementById('list').innerHTML = '<li><img src=\"nowhere.png\"></li>'");
    let list = list(&w);
    let d = dom(&w);
    let img = d.descendants(list).find(|&id| d.is_html(id, "img")).unwrap();
    w.eval("document.getElementById('list').innerHTML = ''");
    w.call("__lily_mutations", "");
    assert_eq!(dom(&w).node(img).flags, dom::FREE);
    w.call("__lily_pump", "0");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("String(errors.length)"), "0");
    assert!(!w.host.console.iter().any(|line| line.contains("rror")), "{:?}", w.host.console);
}

#[test]
fn a_node_kept_by_raw_id_keeps_its_subtree_one_pass_and_the_next_frees_it() {
    let w = loaded();
    w.eval("document.getElementById('list').innerHTML = '<li>one <b>two</b></li>'");
    w.call("__lily_mutations", "");
    let list = list(&w);
    let d = dom(&w);
    let bold = d.descendants(list).find(|&id| d.is_html(id, "b")).unwrap();
    let row = d.node(list).first;
    // What a realm keeps by raw id (a range's boundary, the hovered element) is named before the pass: `__dom.keep`.
    w.eval("document.getElementById('list').innerHTML = ''");
    unsafe { dom::ffi::lfdom_keep(lilyjs_dom(w.js) as *mut dom::ffi::DomWorld, bold) };
    w.call("__lily_mutations", "");
    assert_eq!(dom(&w).node(row).flags & dom::FREE, 0, "kept this pass");
    assert_eq!(dom(&w).text_content(row), "one two");
    w.call("__lily_mutations", "");
    assert_eq!(dom(&w).node(row).flags, dom::FREE, "freed the next");
    assert_eq!(dom(&w).node(bold).flags, dom::FREE);
}
