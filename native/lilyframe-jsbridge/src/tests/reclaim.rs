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

// ---- Wrappers held weakly (01-core.js): a subtree out of every document is freed once script holds none of its
// wrappers, and kept whole, with what its wrappers carry, while it holds one. ----

/// A full collection, as the host's trim asks for when the world is idle, and the jobs it queued run (the registry's
/// callbacks, which name the wrappers collected).
fn collect(w: &World) {
    unsafe {
        lfjs_trim(w.js);
        lfjs_run_jobs(w.js);
    }
}

/// `n` times: a collection, then the host's end-of-call pass (which unholds what was collected and frees, or weakens
/// what is out of every document).
fn passes(w: &World, n: usize) {
    for _ in 0..n {
        collect(w);
        w.call("__lily_mutations", "");
    }
}

/// Whether this engine holds wrappers weakly (WeakRef and FinalizationRegistry): without them, a wrapper made is kept
/// for the world's life, as before, and these tests have nothing to see.
fn holds_weakly(w: &World) -> bool {
    let on = w.eval("typeof WeakRef + typeof FinalizationRegistry") == "functionfunction";
    if !on {
        eprintln!("this engine has no WeakRef or FinalizationRegistry: wrappers stay strong");
    }
    on
}

/// The live element of this `id` attribute, wherever it is (in a document or out of every one).
fn by_id(w: &World, id: &str) -> Id {
    let d = dom(w);
    (1..d.nodes.len() as Id)
        .find(|&n| d.node(n).flags & dom::FREE == 0 && d.kind(n) == dom::ELEMENT && d.get_attr(n, "id") == Some(id))
        .unwrap_or_else(|| panic!("no element #{id}"))
}

fn subtree(w: &World, root: Id) -> Vec<Id> {
    std::iter::once(root).chain(under(w, root)).collect()
}

fn all_free(w: &World, ids: &[Id]) -> bool {
    ids.iter().all(|&id| dom(w).node(id).flags == dom::FREE)
}

fn none_free(w: &World, ids: &[Id]) -> bool {
    ids.iter().all(|&id| dom(w).node(id).flags & dom::FREE == 0)
}

#[test]
fn a_detached_subtree_script_let_go_of_is_freed_once_its_wrappers_are_collected() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    w.eval("list = document.getElementById('list'); list.innerHTML = '<li id=a>one <b id=b>two</b></li>'");
    w.call("__lily_mutations", "");
    let row = subtree(&w, by_id(&w, "a"));
    // Script holds the bold element and takes the row out: the row is kept whole, its wrappers held weakly.
    w.eval("kept = list.querySelector('b'); list.firstChild.remove()");
    w.call("__lily_mutations", "");
    assert!(none_free(&w, &row));
    assert!(row.iter().all(|&id| dom(&w).node(id).flags & dom::WEAK != 0));
    passes(&w, 3);
    assert!(none_free(&w, &row));
    assert_eq!(w.eval("kept.parentNode.id + '|' + kept.textContent"), "a|two");
    // Let go of: the pass after a collection frees it whole.
    w.eval("kept = null");
    passes(&w, 1);
    assert!(all_free(&w, &row), "{:?}", row.iter().map(|&id| dom(&w).node(id).flags).collect::<Vec<_>>());
    // Some seconds later, its ids are given to new nodes.
    end_quarantine(&w);
    w.eval("for (let i = 0; i < 8; i++) list.append(document.createElement('i'))");
    let list = list(&w);
    let d = dom(&w);
    assert!(d.children(list).any(|id| row.contains(&id)), "no new node got a freed id");
    assert_eq!(w.eval("list.children.length + list.firstChild.localName"), "8i");
}

#[test]
fn expandos_and_listeners_of_a_detached_subtree_survive_collections_and_its_return() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    w.eval(
        "list = document.getElementById('list'); list.innerHTML = '<li id=a>one <b id=b>two</b><i id=c>three</i></li>';
         (() => {
           const b = list.querySelector('b');
           b.mark = 'bold';
           b.addEventListener('click', () => { window.clicked = (window.clicked || 0) + 1; });
           list.querySelector('i').mark = 'italic';
         })();
         row = list.firstChild; row.mark = 'row'; row.remove();",
    );
    let nodes = subtree(&w, by_id(&w, "a"));
    // Script holds the row only: the wrappers of its other nodes go nowhere, nor what they carry.
    passes(&w, 4);
    assert!(none_free(&w, &nodes));
    assert_eq!(w.eval("row.querySelector('b').mark + row.querySelector('i').mark + row.mark"), "bolditalicrow");
    assert_eq!(w.eval("row.querySelector('b').click(); String(window.clicked)"), "1");
    // Put back in the page, let go of: its wrappers are strong again, and keep what they carry.
    w.eval("list.append(row); row = null");
    passes(&w, 3);
    assert!(none_free(&w, &nodes));
    assert_eq!(w.eval("document.getElementById('b').mark + document.getElementById('c').mark"), "bolditalic");
    assert_eq!(w.eval("document.getElementById('b').click(); String(window.clicked)"), "2");
}

#[test]
fn a_detached_subtree_is_kept_whole_while_script_holds_any_of_its_wrappers() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    w.eval(
        "list = document.getElementById('list');
         list.innerHTML = '<li id=a><p id=p>one <b id=b>two <i id=i>three</i></b></p><p id=q>four</p></li>';
         (() => { const top = list.firstChild; top.mark = 'top'; leaf = document.getElementById('i'); top.remove(); })();",
    );
    let nodes = subtree(&w, by_id(&w, "a"));
    for round in 0..4 {
        passes(&w, 1);
        assert!(none_free(&w, &nodes), "round {round}");
    }
    // From the leaf, every other node, with its wrapper's expando.
    assert_eq!(w.eval("leaf.closest('li').querySelector('#q').textContent + '|' + leaf.closest('li').mark"), "four|top");
    // Wrappers made since (the paragraph's) join the others; all go once script holds none.
    passes(&w, 2);
    assert!(none_free(&w, &nodes));
    w.eval("leaf = null");
    passes(&w, 1);
    assert!(all_free(&w, &nodes));
}

#[test]
fn a_change_to_a_detached_subtree_held_weakly_is_seen_by_its_wrappers_and_observers() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    w.eval(
        "list = document.getElementById('list'); list.innerHTML = '<li id=a>one <b id=b>two</b></li>';
         log = []; mo = new MutationObserver((rs) => { for (const r of rs) log.push(r.type + ':' + r.addedNodes.length + ':' + r.target.localName); });
         row = list.firstChild; row.remove(); mo.observe(row, { childList: true, subtree: true });",
    );
    let nodes = subtree(&w, by_id(&w, "a"));
    passes(&w, 2);
    // Changes to it while weak: strong again first, observed, the new nodes in it with the others.
    w.eval("row.querySelector('b').append(document.createElement('u')); row.firstChild.data = 'ONE '; row.querySelector('b').textContent += '!'");
    passes(&w, 3);
    assert_eq!(w.eval("log.join()"), "childList:1:b,childList:1:b");
    assert_eq!(w.eval("row.textContent + '|' + row.querySelectorAll('*').length"), "ONE two!|1");
    w.eval("row.querySelector('b').innerHTML = '<s id=s>new</s>'");
    passes(&w, 2);
    assert_eq!(w.eval("document.getElementById('s') === null && row.querySelector('#s').textContent"), "new");
    let s = by_id(&w, "s");
    // Let go of: freed, the observer's registration forgotten.
    w.eval("row = null");
    passes(&w, 2);
    assert!(all_free(&w, &nodes[..1]) && all_free(&w, &[s]));
    assert_eq!(w.eval("mo.takeRecords().length + '|' + log.length"), "0|3");
}

#[test]
fn nodes_made_and_never_put_in_a_document_are_freed_once_collected() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    passes(&w, 2);
    let before = dom(&w).live_nodes();
    w.eval(
        "for (let i = 0; i < 50; i++) { const d = document.createElement('div'); d.innerHTML = '<span>x</span><b>y</b>'; d.append('text'); d.mark = i; }
         keptOne = document.createElement('p'); keptOne.append('still here');",
    );
    assert!(dom(&w).live_nodes() > before + 200);
    passes(&w, 3);
    // The kept paragraph and its text: nothing else stays.
    assert_eq!(dom(&w).live_nodes(), before + 2);
    assert_eq!(w.eval("keptOne.textContent"), "still here");
}

#[test]
fn a_task_queued_for_a_detached_image_holds_it_until_it_fires() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    passes(&w, 2);
    let before = dom(&w).live_nodes();
    w.eval(
        "done = '';
         (() => { const i = new Image(); i.onload = () => { done += 'load'; }; i.addEventListener('error', () => { done += 'error'; }); i.src = 'nowhere.png'; })();",
    );
    passes(&w, 3);
    assert_eq!(dom(&w).live_nodes(), before + 1, "the image is kept until its task ran");
    for t in 0..50 {
        if !w.eval("done").is_empty() {
            break;
        }
        w.call("__lily_pump", &(t * 10).to_string());
    }
    // (Whichever the host answers for the file: the image's listener ran.)
    assert!(matches!(w.eval("done").as_str(), "load" | "error"), "{}", w.eval("done"));
    passes(&w, 2);
    assert_eq!(dom(&w).live_nodes(), before);
}

#[test]
fn a_range_and_a_static_range_keep_the_detached_subtree_of_their_boundaries() {
    let w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    // (Set once the rows are out: a live range in a node taken out moves to where the node was.)
    w.eval(
        "list = document.getElementById('list'); list.innerHTML = '<li id=a>one <b id=b>two</b></li><li id=c>three <i>four</i></li>';
         (() => {
           const a = list.firstChild, i = list.querySelector('i');
           list.replaceChildren();
           r = document.createRange(); r.setStart(a.querySelector('b').firstChild, 1); r.setEnd(a, 2);
           s = new StaticRange({ startContainer: i, startOffset: 0, endContainer: i, endOffset: 1 });
         })();",
    );
    let first = subtree(&w, by_id(&w, "a"));
    let second = subtree(&w, by_id(&w, "c"));
    passes(&w, 4);
    assert!(none_free(&w, &first) && none_free(&w, &second));
    assert_eq!(w.eval("r.toString() + '|' + r.startContainer.parentNode.id"), "wo|b");
    assert_eq!(w.eval("s.startContainer.textContent + '|' + s.startContainer.parentNode.id"), "four|c");
    // A range set in a subtree held weakly: strong again at once, and kept while the range lives.
    w.eval("r2 = new Range(); r2.selectNodeContents(s.startContainer.parentNode)");
    passes(&w, 2);
    assert_eq!(w.eval("r2.toString()"), "three four");
    w.eval("r = null");
    passes(&w, 3);
    assert!(all_free(&w, &first));
    assert!(none_free(&w, &second));
    w.eval("s = null; r2 = null");
    passes(&w, 3);
    assert!(all_free(&w, &second));
}

#[test]
fn an_observed_element_script_let_go_of_is_freed_and_its_id_not_taken_for_it() {
    let mut w = loaded();
    if !holds_weakly(&w) {
        return;
    }
    passes(&w, 2);
    let before = dom(&w).live_nodes();
    w.eval(
        "seen = []; ro = new ResizeObserver((es) => { for (const e of es) seen.push(e.target.localName); }); io = new IntersectionObserver(() => {});
         (() => { const d = document.createElement('div'); d.id = 'gone'; ro.observe(d); io.observe(d); })();",
    );
    let gone = by_id(&w, "gone");
    passes(&w, 3);
    assert_eq!(dom(&w).live_nodes(), before, "an observer does not keep its target");
    end_quarantine(&w);
    // Its id given to a new element of the page, laid out: the observers forgot it, they do not take it for theirs.
    w.eval("fresh = document.createElement('section'); document.body.append(fresh)");
    assert!(dom(&w).is_html(gone, "section"), "the new element did not get the freed id: the test proves nothing");
    let host = dom(&w).host_id_of(0, gone).expect("a host id");
    let rect = |y: f64| Laid { rect: [0.0, y, 400.0, 50.0], around: None, scrolls: None, drawn: None };
    w.host.laid_out.insert(Box::leak(host.to_string().into_boxed_str()), rect(0.0));
    w.host.laid_out.insert("3", rect(50.0));
    w.eval("ro.observe(document.body)");
    w.call("__lily_pump", "20");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.join()"), "body");
}

/// The list page whose iframes run their scripts.
fn framed() -> World {
    let w = World::new();
    w.call("__lily_load", &LIST.replace("\"viewport\"", "\"frameScripts\":true,\"viewport\""));
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w
}

#[test]
fn a_subtree_whose_wrappers_two_realms_hold_is_kept_until_both_let_go() {
    let w = framed();
    if !holds_weakly(&w) {
        return;
    }
    // The iframe's script makes a tree out of every document and hands one node of it to its parent.
    let r = settle(
        &w,
        "const f = document.createElement('iframe'); f.id = 'f';
         f.srcdoc = '<script>kept = document.createElement(\"div\"); kept.id = \"fd\"; kept.mark = \"frame\"; kept.innerHTML = \"<b id=fb>x</b>\"; parent.fromFrame = kept.firstChild;</' + 'script>';
         document.body.append(f);
         await new Promise((r) => setTimeout(r, 30));
         return typeof fromFrame;",
    );
    assert_eq!(r, "\"object\"");
    let nodes = subtree(&w, by_id(&w, "fd"));
    passes(&w, 3);
    assert!(none_free(&w, &nodes));
    assert_eq!(w.eval("fromFrame.parentNode.mark + '|' + (fromFrame.ownerDocument !== document)"), "frame|true");
    // The iframe lets go: the parent's node keeps the tree, and the wrapper the iframe's realm made, with its expando.
    w.eval("document.getElementById('f').contentWindow.kept = null");
    passes(&w, 3);
    assert!(none_free(&w, &nodes));
    assert_eq!(w.eval("fromFrame.parentNode.mark"), "frame");
    w.eval("fromFrame = null");
    passes(&w, 2);
    assert!(all_free(&w, &nodes));
}

