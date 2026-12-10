//! getElementById and `#id` queries from a page's script, answered by the native DOM's id index (`Dom::indexed_by_id`)
//! through every way a script changes the tree or an id: each answer is also checked against a walk in the tests.

use super::*;

const PAGE: &str = r##"{"href":"file:///site/ids.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":4,"t":"div","a":{"id":"a"},"c":[{"i":5,"t":"p","a":{"id":"t"},"c":[]}]},
  {"i":6,"t":"div","a":{"id":"b"},"c":[{"i":7,"t":"p","a":{"id":"t"},"c":[]}]}]}]}]}}"##;

fn loaded() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w
}

#[test]
fn get_element_by_id_follows_every_change_a_script_makes() {
    let w = loaded();
    let out = w.eval(
        r#"(() => {
        const r = [];
        const $ = (id) => document.getElementById(id);
        const a = $('a'), b = $('b');
        const [ta, tb] = [a.firstChild, b.firstChild];
        r.push($('t') === ta);                                   // duplicates: the first in document order
        a.remove(); r.push($('a') === null, $('t') === tb);      // its subtree out: the second
        document.body.prepend(a); r.push($('a') === a, $('t') === ta); // back in
        ta.id = 'renamed'; r.push($('t') === tb, $('renamed') === ta);  // the id property
        ta.setAttribute('id', 't'); tb.removeAttribute('id'); r.push($('t') === ta);
        tb.setAttributeNS(null, 'id', 'u'); r.push($('u') === tb);
        b.appendChild(a); r.push($('t') === ta, $('a').parentNode === b); // a subtree moved
        b.innerHTML = '<i id="n1"><b id="n2"></b></i>';
        r.push($('a') === null, $('t') === null, $('n2').parentNode === $('n1'));
        $('n1').outerHTML = '<s id="n3"></s>'; r.push($('n1') === null, $('n2') === null, $('n3').parentNode === b);
        const copy = b.cloneNode(true); copy.id = 'copy';
        r.push($('copy') === null, $('n3') === b.firstChild);    // a clone: not in the document
        document.body.replaceChild(copy, b);
        r.push($('copy') === copy, $('b') === null, $('n3') === copy.firstChild);
        const t = document.createElement('template'); t.innerHTML = '<p id="inert"></p>'; document.body.append(t);
        r.push($('inert') === null);                             // a template's contents are inert
        const host = document.createElement('div'); document.body.append(host);
        host.attachShadow({ mode: 'open' }).innerHTML = '<p id="shadowed"></p>';
        r.push($('shadowed') === null, host.shadowRoot.getElementById('shadowed') !== null);
        // querySelector('#id'): a scope's descendants only, never the scope.
        document.body.insertAdjacentHTML('beforeend', '<div id="s1"><p id="q"></p></div><div id="s2"><p id="q"></p></div>');
        const [s1, s2] = [$('s1'), $('s2')];
        r.push(s2.querySelector('#q') === s2.firstChild, document.querySelector('#q') === s1.firstChild);
        r.push(s1.querySelector('#s1') === null, document.querySelectorAll('#q').length === 2, s2.querySelectorAll('#q').length === 1);
        r.push(s1.firstChild.closest('#s1') === s1);
        document.body.textContent = ''; r.push($('s1') === null, $('q') === null, document.querySelector('#q') === null);
        return r.map((x, i) => x ? '' : 'fail ' + i).filter(Boolean).join() || 'ok';
    })()"#,
    );
    assert_eq!(out, "ok");
}
