//! The live collections (`liveList`, dom/js/01-core.js): what they hold after each change a script makes, whatever was read
//! of them before, and how far the trees are walked for it.

use super::*;
use crate::dom::ffi::STEPS;

const PAGE: &str = r##"{"href":"file:///site/lists.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}}"##;

fn loaded() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w
}

/// Six hundred changes in an order that looks random (the same at each run), and after each a list read at one index, or
/// whole: always what a walk by firstChild and nextSibling finds, however little of it had been read.
#[test]
fn a_live_list_is_what_a_walk_finds_after_every_change() {
    let w = loaded();
    let out = w.eval(
        r#"(() => {
        let seed = 7;
        const upTo = (n) => (seed = (seed * 48271) % 2147483647) % n;
        const kids = (x) => { const r = []; for (let c = x.firstChild; c; c = c.nextSibling) r.push(c); return r; };
        const all = (x) => kids(x).filter((c) => c.nodeType === 1).flatMap((c) => [c, ...all(c)]);
        const is = (...names) => (x) => names.includes(x.localName);
        const box = document.createElement('div'); document.body.append(box);
        const table = document.createElement('table'), select = document.createElement('select'), list = document.createElement('ul');
        box.append(list, table, select);
        const lists = {
          childNodes: [() => list.childNodes, () => kids(list)],
          children: [() => list.children, () => kids(list).filter((c) => c.nodeType === 1)],
          tag: [() => box.getElementsByTagName('li'), () => all(box).filter(is('li'))],
          any: [() => box.getElementsByTagName('*'), () => all(box)],
          ns: [() => box.getElementsByTagNameNS('*', 'tr'), () => all(box).filter(is('tr'))],
          byClass: [() => box.getElementsByClassName('on'), () => all(box).filter((c) => c.className === 'on')],
          rows: [() => table.rows, () => { const k = kids(table), rows = (s) => kids(s).filter(is('tr'));
            return [...k.filter(is('thead')).flatMap(rows), ...k.flatMap((c) => is('tr')(c) ? [c] : is('tbody')(c) ? rows(c) : []), ...k.filter(is('tfoot')).flatMap(rows)]; }],
          tBodies: [() => table.tBodies, () => kids(table).filter(is('tbody'))],
          options: [() => select.options, () => all(select).filter(is('option'))],
          all: [() => document.all, () => all(document)],
        };
        const names = Object.keys(lists), wrong = [];
        const make = (name) => document.createElement(name);
        const changes = [
          () => { const x = make('li'); x.textContent = 'a'; list.insertBefore(x, list.childNodes[upTo(5)] ?? null); },
          () => list.append('text'),
          () => list.childNodes[upTo(6)]?.remove(),
          () => list.lastChild?.remove(),
          () => { const x = list.children[upTo(4)]; if (x) x.textContent = 'b' + upTo(9); },
          () => { const x = list.children[upTo(4)]; if (x) x.className = upTo(2) ? 'on' : ''; },
          () => { const x = list.firstElementChild; if (x) x.innerHTML = '<li class="on">c</li>d<b>e</b>'; },
          () => { const f = document.createDocumentFragment(); f.append(make('li'), 'f', make('li')); list.prepend(f); },
          () => list.normalize(),
          () => list.append(list.firstChild ?? 'g'),
          () => table.insertRow(upTo(Math.min(3, table.rows.length + 1))),
          () => table.insertRow(),
          () => table.append(make(['tr', 'tbody', 'thead', 'tfoot'][upTo(4)])),
          () => { const s = table.children[upTo(4)]; if (s && s.insertRow) s.insertRow(); },
          () => { if (table.rows.length) table.deleteRow(upTo(2) ? -1 : 0); },
          () => table.rows[upTo(4)]?.remove(),
          () => { const s = table.children[upTo(4)]; if (s && s.rows?.length) s.deleteRow(-1); },
          () => { select.add(make('option')); },
          () => { const g = make('optgroup'); g.append(make('option')); select.append(g); },
          () => select.options[upTo(3)]?.remove(),
          () => { if (list.childNodes.length > 40) list.textContent = 'h'; if (table.rows.length > 30) table.innerHTML = '<tr><td>i<tr>'; },
        ];
        for (let turn = 0; turn < 600 && !wrong.length; turn++) {
          const change = upTo(changes.length);
          changes[change]();
          for (let k = 0; k < 3; k++) {
            const name = names[upTo(names.length)], [live, walked] = lists[name], want = walked(), at = upTo(want.length + 2);
            const l = live(), ok = l[at] === want[at] && l.item(at) === (want[at] ?? null) && at in l === at < want.length
              && (upTo(3) > 0 || (l.length === want.length && [...l].every((x, i) => x === want[i])));
            if (!ok) wrong.push(`turn ${turn}, after change ${change}: ${name}[${at}] of ${want.length}`);
          }
        }
        return wrong.join('; ') || 'ok';
    })()"#,
    );
    assert_eq!(out, "ok");
}

/// Of a list that holds elements, a text or a comment next to the last item read says nothing when it goes elsewhere: the
/// list is read on from there all the same.
#[test]
fn a_list_of_elements_is_read_on_past_a_text_that_left() {
    let w = loaded();
    let out = w.eval(
        r#"(() => {
        const r = [];
        const made = (html, name = 'div') => { const x = document.createElement(name); x.innerHTML = html; return x; };
        // (Made before the lists: what makes or moves an element makes them old.)
        const other = made('<i></i><i></i>');
        const ways = {
          removed: (x) => x.remove(),
          elsewhere: (x) => other.prepend(x),
          atTheEnd: (x) => x.parentNode.append(x),
          replaced: (x) => x.replaceWith('u', document.createComment('v')),
          followed: (x) => x.after('w'),
        };
        const lists = {
          children: () => made('<b id=x></b> <b id=y></b>'),
          rows: () => made('<tbody><tr id=x></tr> <tr id=y></tr></tbody>', 'table'),
          bodies: () => made('<tbody id=x></tbody> <tbody id=y></tbody>', 'table'),
          section: () => made('<tbody><tr id=x></tr> <tr id=y></tr></tbody>', 'table').firstChild,
          cells: () => made('<tbody><tr><td id=x></td> <th id=y></th></tr></tbody>', 'table').rows[0],
        };
        const of = { children: 'children', rows: 'rows', bodies: 'tBodies', section: 'rows', cells: 'cells' };
        for (const name in lists) for (const way in ways) {
          const from = lists[name](), list = from[of[name]], first = list[0];
          ways[way](first.nextSibling);
          const ids = [first?.id, list[1]?.id, list[2]?.id, list.length].join();
          if (ids !== 'x,y,,2') r.push(`${name} ${way}: ${ids}`);
        }
        // Nothing passed yet but a text, and an element that is none of the list's.
        const a = made(' <b id=x></b>'); a.children.item(0); a.firstChild.remove(); a.children[0].id === 'x' || r.push('first');
        const t = made('<caption></caption>', 'table'); t.append('t', made('<tr id=x></tr>', 'tbody'));
        t.tBodies.length; t.childNodes[1].remove(); t.rows[0]?.id === 'x' || r.push('caption');
        return r.join('|') || 'ok';
    })()"#,
    );
    assert_eq!(out, "ok");
}

/// Every live list a page has, begun, then read on after changes that may not concern it (texts and comments that come, go
/// and move, elements too), is what a list made anew by firstChild and nextSibling holds.
#[test]
fn a_live_list_read_on_after_changes_is_what_one_made_anew_holds() {
    let w = loaded();
    // (By twenty turns: a script has so many seconds.)
    w.eval(
        r#"(() => {
        let seed = 11;
        const upTo = (n) => (seed = (seed * 48271) % 2147483647) % n;
        const one = (list) => list[upTo(list.length)];
        const kids = (x) => { const r = []; for (let c = x.firstChild; c; c = c.nextSibling) r.push(c); return r; };
        const nodes = (x) => kids(x).flatMap((c) => [c, ...nodes(c)]);
        const all = (x) => nodes(x).filter((c) => c.nodeType === 1);
        const is = (...names) => (x) => names.includes(x.localName);
        const has = (name) => (x) => x.getAttribute(name) !== null;
        const holds = { ul: ['li', 'b'], li: ['b', 'li'], table: ['tr', 'tbody', 'thead', 'tfoot', 'caption'], tbody: ['tr'], thead: ['tr'], tfoot: ['tr'],
          tr: ['td', 'th', 'i'], select: ['option', 'optgroup'], optgroup: ['option'], datalist: ['option'], map: ['area', 'i'], form: ['input', 'fieldset', 'a', 'img'], fieldset: ['input', 'i'] };
        const make = (name) => {
          const x = document.createElement(name);
          if (!upTo(3)) x.className = 'on';
          if (is('a', 'area')(x) && upTo(2)) x.setAttribute('href', '#a');
          if (is('a', 'input')(x) && upTo(2)) x.setAttribute('name', 'n');
          return x;
        };
        const box = document.createElement('div'); document.body.append(box);
        const [ul, table, select, datalist, map, form] = ['ul', 'table', 'select', 'datalist', 'map', 'form'].map((name) => box.appendChild(document.createElement(name)));
        const body = table.appendChild(document.createElement('tbody')), row = body.appendChild(document.createElement('tr'));
        const field = form.appendChild(document.createElement('fieldset'));
        const fixed = new Set([body, row, field]);
        const inBox = (test) => all(box).filter(test), rowsOf = (s) => kids(s).filter(is('tr'));
        const lists = {
          childNodes: [() => ul.childNodes, () => kids(ul)],
          children: [() => ul.children, () => kids(ul).filter((c) => c.nodeType === 1)],
          boxNodes: [() => row.childNodes, () => kids(row)],
          tag: [() => box.getElementsByTagName('li'), () => inBox(is('li'))],
          any: [() => box.getElementsByTagName('*'), () => all(box)],
          ns: [() => box.getElementsByTagNameNS('*', 'tr'), () => inBox(is('tr'))],
          byClass: [() => box.getElementsByClassName('on'), () => inBox((x) => x.className === 'on')],
          byName: [() => document.getElementsByName('n'), () => inBox((x) => x.getAttribute('name') === 'n')],
          rows: [() => table.rows, () => { const k = kids(table);
            return [...k.filter(is('thead')).flatMap(rowsOf), ...k.flatMap((c) => is('tr')(c) ? [c] : is('tbody')(c) ? rowsOf(c) : []), ...k.filter(is('tfoot')).flatMap(rowsOf)]; }],
          tBodies: [() => table.tBodies, () => kids(table).filter(is('tbody'))],
          sectionRows: [() => body.rows, () => rowsOf(body)],
          cells: [() => row.cells, () => kids(row).filter(is('td', 'th'))],
          options: [() => select.options, () => all(select).filter(is('option'))],
          datalist: [() => datalist.options, () => all(datalist).filter(is('option'))],
          areas: [() => map.areas, () => all(map).filter(is('area'))],
          elements: [() => form.elements, () => all(form).filter(is('input', 'fieldset'))],
          fieldset: [() => field.elements, () => all(field).filter(is('input', 'fieldset'))],
          forms: [() => document.forms, () => inBox(is('form'))],
          images: [() => document.images, () => inBox(is('img'))],
          links: [() => document.links, () => inBox((x) => is('a', 'area')(x) && has('href')(x))],
          anchors: [() => document.anchors, () => inBox((x) => is('a')(x) && has('name')(x))],
          all: [() => document.all, () => all(document)],
        };
        const parents = () => inBox((x) => holds[x.localName]);
        const put = (x, parent) => parent.insertBefore(x, one([...kids(parent), null]));
        const words = () => nodes(box).filter((x) => x.nodeType !== 1);
        // A step: an element more, a text or a comment more, one of these gone or moved (often), an element gone or moved.
        const element = () => { const p = one(parents()); put(make(one(holds[p.localName])), p); };
        const word = () => put(upTo(2) ? document.createTextNode('t') : document.createComment('c'), one(parents()));
        const lessWord = () => one(words())?.remove();
        const moveWord = () => { const x = one(words()); if (x) upTo(2) ? put(x, one(parents())) : x.parentNode.append(x); };
        const some = () => one(inBox((x) => x.parentNode !== box && !fixed.has(x) && ![...fixed].some((f) => x.contains(f))));
        const lessElement = () => some()?.remove();
        const moveElement = () => { const x = some(); if (x) put(x, x.parentNode); };
        const wrong = [], names = Object.keys(lists);
        let readOn = 0, turn = 0;
        globalThis.turns = () => { for (const end = turn + 20; turn < end && !wrong.length; turn++) {
          (inBox(() => true).length > 45 ? lessElement : one([element, element, moveElement, lessElement]))();
          if (words().length < 40) { word(); word(); }
          const begun = names.map((name) => { const live = lists[name][0](), upTo4 = upTo(4); for (let i = 0; i < upTo4; i++) live[i]; return live; });
          const steps = [];
          for (let k = 1 + upTo(3); k > 0; k--) { const step = one([word, lessWord, lessWord, lessWord, moveWord, moveWord, element, lessElement]); steps.push([word, lessWord, moveWord, element, lessElement].indexOf(step)); step(); }
          names.forEach((name, i) => {
            const want = lists[name][1](), live = begun[i], got = [];
            for (let at = 0; live[at]; at++) got.push(live[at]);
            readOn += got.length;
            if (got.length !== want.length || live.length !== want.length || got.some((x, at) => x !== want[at])) wrong.push(`turn ${turn}, steps ${steps}: ${name} has ${got.length} (length ${live.length}) of ${want.length}`);
          });
        } return wrong.join('; ') || readOn; };
        return '';
    })()"#,
    );
    let read = (0..20).map(|_| w.eval("String(turns())")).inspect(|read| assert!(read.parse::<u32>().is_ok(), "{read}")).last();
    assert!(read.is_some_and(|read| read.parse::<u32>().unwrap() > 20_000), "few items were read on");
}

/// A loop over a live list sees what its own steps change, as an array's iterator does (DOM's collections and Web IDL's
/// iterables have Array.prototype's): taking out each item leaves every other one, and an item added is come to (Chromium
/// 152, run: `for (const c of a.childNodes) c.remove()` on four children leaves two). forEach stops at the length there was.
/// A static list stays as it is.
#[test]
fn a_loop_over_a_live_list_follows_it() {
    let w = loaded();
    let out = w.eval(
        r#"(() => {
        const make = () => { const u = document.createElement('ul'); u.innerHTML = '<li>0<li>1<li>2<li>3<li>4'; return u; };
        const left = (u) => [...u.children].map((x) => x.textContent).join('');
        const r = [];
        const loops = {
          childNodes: (u) => { for (const x of u.childNodes) x.remove(); },
          children: (u) => { for (const x of u.children) x.remove(); },
          entries: (u) => { for (const [, x] of u.childNodes.entries()) x.remove(); },
          keys: (u) => { for (const k of u.childNodes.keys()) u.childNodes[k].remove(); },
          forEach: (u) => u.childNodes.forEach((x) => x.remove()),
          copy: (u) => { for (const x of [...u.children]) x.remove(); },
          selected: (u) => { for (const x of u.querySelectorAll('li')) x.remove(); },
          added: (u) => { let n = 0; for (const x of u.children) if (n++ < 2) u.append(x.cloneNode(true)); u.append('n' + n); },
          addedInForEach: (u) => { let n = 0; u.childNodes.forEach((x) => { n++; u.append(x.cloneNode(true)); }); u.append('n' + n); },
        };
        for (const name in loops) { const u = make(); loops[name](u); r.push(name + ' ' + left(u) + (u.lastChild?.nodeType === 3 ? u.lastChild.data : '')); }
        return r.join('|');
    })()"#,
    );
    assert_eq!(out, "childNodes 13|children 13|entries 13|keys 13|forEach 13|copy |selected |added 0123401n7|addedInForEach 0123401234n5");
}

/// Loops many pages make over what a live list holds, and the last row a table is given or loses: the trees are walked
/// about once for all their steps, never once for each. (A thousand items: 500,000 steps and more when it was.)
#[test]
fn a_loop_over_a_live_list_does_not_walk_it_at_each_step() {
    let w = loaded();
    let steps = |name: &str, script: &str| {
        w.eval(
            "document.body.innerHTML = '<ul>' + '<li>a</li>'.repeat(1000) + '</ul><table><tbody>' + '<tr><td>b</td></tr>'.repeat(1000) + '</tbody></table>';
             globalThis.ul = document.querySelector('ul'); globalThis.table = document.querySelector('table'); ''",
        );
        let before = STEPS.with(|s| s.get());
        assert_eq!(w.eval(script), "ok", "{name}");
        STEPS.with(|s| s.get()) - before
    };
    for (name, script) in [
        ("an attribute of each child", "for (let i = 0; i < ul.children.length; i++) ul.children[i].className = 'x'; ul.lastChild.className === 'x' ? 'ok' : 'no'"),
        ("the text of each child", "for (let i = 0; i < ul.children.length; i++) ul.children[i].textContent = 'x'; ul.lastChild.textContent === 'x' ? 'ok' : 'no'"),
        ("the text of each by its tag", "{ const l = document.getElementsByTagName('li'); for (let i = 0; i < l.length; i++) l[i].textContent = 'x'; } ul.lastChild.textContent === 'x' ? 'ok' : 'no'"),
        ("the first child out until none is left", "while (ul.children[0]) ul.children[0].remove(); ul.firstChild === null ? 'ok' : 'no'"),
        ("the first node out until none is left", "while (ul.childNodes[0]) ul.removeChild(ul.childNodes[0]); ul.firstChild === null ? 'ok' : 'no'"),
        ("a row out at the start, one in at the end", "for (let i = 0; i < 1000; i++) { table.rows[0].remove(); table.insertRow().id = 'r' + i; } table.rows.length === 1000 && table.rows[999].id === 'r999' ? 'ok' : 'no'"),
        ("a section's rows made and unmade at its end", "{ const b = table.tBodies[0]; for (let i = 0; i < 1000; i++) b.insertRow(); for (let i = 0; i < 2000; i++) b.deleteRow(-1); } table.rows.length === 0 ? 'ok' : 'no'"),
    ] {
        let walked = steps(name, script);
        assert!(walked < 60_000, "{name}: {walked} steps for a thousand items");
    }
}
