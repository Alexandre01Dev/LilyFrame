//! Modal dialogs and popovers (dom/js/0896-top-layer.js). The events and their order are Chromium's (152), read from the
//! same page driven in it.

use super::*;

/// #outside and #opener (its popover p); the dialogs d (two buttons, a form with a button) and e (a text); the popovers p
/// (a button opening q, which it holds), m (manual) and h (hint). `log` has the events they get.
fn page() -> World {
    let w = World::new();
    w.call("__lily_load", r##"{"href":"file:///site/test.html","viewport":[800,600,1],"document":{"i":0,"t":"#document","c":[
        {"i":1,"t":"html","c":[{"i":2,"t":"body","c":[
            {"i":3,"t":"button","a":{"id":"outside"}},{"i":4,"t":"button","a":{"id":"opener","popovertarget":"p"}},
            {"i":5,"t":"dialog","a":{"id":"d"},"c":[{"i":6,"t":"p","a":{"id":"text"}},{"i":7,"t":"button","a":{"id":"b1"}},{"i":8,"t":"button","a":{"id":"b2"}},
                {"i":9,"t":"form","a":{"method":"dialog"},"c":[{"i":10,"t":"button","a":{"id":"ok","value":"yes"}},{"i":11,"t":"input","a":{"id":"field"}}]}]},
            {"i":12,"t":"dialog","a":{"id":"e"},"c":[{"i":13,"x":"nothing here"}]},
            {"i":14,"t":"div","a":{"id":"p","popover":""},"c":[{"i":15,"t":"button","a":{"id":"inp","popovertarget":"q"}},{"i":16,"t":"div","a":{"id":"q","popover":"auto"}}]},
            {"i":17,"t":"div","a":{"id":"m","popover":"manual"}},{"i":18,"t":"div","a":{"id":"h","popover":"hint"}}
        ]}]}
    ]}}"##);
    w.call("__lily_run", "");
    w.eval(
        "let log = [];
         const [outside, opener, d, b1, b2, ok, field, e, p, inp, q, m, h] = ['outside', 'opener', 'd', 'b1', 'b2', 'ok', 'field', 'e', 'p', 'inp', 'q', 'm', 'h'].map((x) => document.getElementById(x));
         for (const x of [outside, opener, d, b1, ok, e, p, q, m, h])
           for (const t of ['beforetoggle', 'toggle', 'cancel', 'close', 'focus', 'blur', 'pointerup', 'click', 'command'])
             x.addEventListener(t, (ev) => {
               if (ev.target === x) log.push(x.id + ':' + t + (ev.newState ? '>' + ev.newState + (ev.source ? '@' + ev.source.id : '') : '') + (ev.cancelable && t !== 'click' && t !== 'pointerup' && t !== 'command' ? '!' : ''));
             });
         document.documentElement.addEventListener('click', (ev) => { if (ev.target === document.documentElement) log.push('html:click'); });
         const take = () => log.splice(0).join(' ');
         const at = () => document.activeElement.id || document.activeElement.localName;
         const shown = (x) => x.matches(':popover-open');
         const why = (f) => { try { f(); return 'nothing'; } catch (x) { return x.name; } };",
    );
    w
}

/// The tasks due run (the toggle and close events), then what the page logged.
fn later(w: &World) -> String {
    for t in 1..4 {
        w.call("__lily_pump", &(t * 10).to_string());
    }
    w.eval("take()")
}

fn press(w: &World, kind: &str, id: i32, x: i32, y: i32) {
    w.call("__lily_event", &format!(r#"{{"class":"pointer","type":"{kind}","target":{id},"init":{{"x":{x},"y":{y},"button":0}}}}"#));
}

fn click(w: &World, id: i32, x: i32, y: i32) {
    press(w, "down", id, x, y);
    press(w, "up", id, x, y);
}

#[test]
fn a_modal_dialog_takes_the_focus_and_gives_it_back() {
    let w = page();
    assert_eq!(w.eval("outside.focus(); take(); d.showModal(); [take(), at(), d.open, d.matches(':modal'), d.matches(':open')].join('|')"), "d:beforetoggle>open! outside:blur b1:focus|b1|true|true|true");
    assert_eq!(later(&w), "d:toggle>open");
    assert_eq!(w.eval("outside.focus(); at()"), "b1", "what is under it takes no focus");
    assert_eq!(w.eval("d.close('v'); [take(), at(), d.returnValue, d.matches(':modal')].join('|')"), "d:beforetoggle>closed b1:blur outside:focus|outside|v|false");
    assert_eq!(later(&w), "d:toggle>closed d:close");
    // With nothing in it that takes the focus, the dialog itself; its first `autofocus` before the others.
    assert_eq!(w.eval("e.showModal(); const one = at(); e.close(); b2.setAttribute('autofocus', ''); d.showModal(); [one, at()].join()"), "e,b2");
    // Not modal, it takes it as well, and leaves it where it went since.
    assert_eq!(w.eval("d.close(); d.show(); const was = at(); outside.focus(); d.close(); [was, at(), d.matches(':modal')].join()"), "b2,outside,false");
}

/// `:focus-visible` (the ring) on what a dialog gives the focus: not after a press that moved it, until a key is pressed.
#[test]
fn what_is_focused_shows_it_unless_a_press_opened_the_dialog() {
    let w = page();
    w.eval("outside.onclick = () => d.showModal(); b1.onclick = () => d.close(); const ring = () => at() + (document.activeElement.matches(':focus-visible') ? ' ring' : '')");
    let told = |w: &World| w.host.asked.iter().rfind(|(op, _)| op == "focus").map(|(_, arg)| arg.clone()).unwrap_or_default();
    assert_eq!(w.eval("d.showModal(); ring()"), "b1 ring", "the user did nothing");
    assert_eq!(told(&w), "7 visible");
    w.eval("d.close(); document.activeElement.blur()");
    click(&w, 3, 50, 15);
    assert_eq!(w.eval("ring()"), "b1");
    assert_eq!(told(&w), "7");
    click(&w, 7, 300, 300);
    assert_eq!(w.eval("ring()"), "outside", "closed by a press");
    click(&w, 3, 50, 15);
    select_key(&w, "Escape");
    assert_eq!(w.eval("ring()"), "outside ring", "closed by a key");
    select_key(&w, "Tab");
    assert_eq!(w.eval("ring()"), "opener ring");
    // A field always shows it; what a script focuses after a press on one does not.
    w.eval("d.show()");
    click(&w, 11, 300, 300);
    assert_eq!(w.eval("const one = ring(); b2.focus(); one + '|' + ring()"), "field ring|b2");
}

#[test]
fn a_dialog_says_why_it_cannot_open() {
    let w = page();
    assert_eq!(w.eval("d.show(); [why(() => d.show()), why(() => d.showModal())].join()"), "nothing,InvalidStateError");
    assert_eq!(w.eval("d.close(); d.showModal(); [why(() => d.showModal()), why(() => d.show())].join()"), "nothing,InvalidStateError");
    assert_eq!(w.eval("why(() => document.createElement('dialog').showModal())"), "InvalidStateError");
    assert_eq!(w.eval("d.close(); d.popover = 'auto'; d.showPopover(); why(() => d.showModal())"), "InvalidStateError");
    // Its beforetoggle cancelled, it stays closed.
    assert_eq!(w.eval("e.addEventListener('beforetoggle', (x) => x.preventDefault(), { once: true }); e.showModal(); [e.open, e.matches(':modal')].join()"), "false,false");
}

#[test]
fn escape_asks_the_top_dialog_then_closes_it() {
    let w = page();
    w.eval("outside.focus(); d.showModal(); take()");
    press(&w, "down", 6, 300, 300);
    press(&w, "up", 6, 300, 300);
    w.eval("e.showModal()");
    later(&w);
    assert_eq!(select_key(&w, "Escape"), "prevented");
    assert_eq!(w.eval("[take(), d.open, e.open, at()].join('|')"), "e:cancel e:beforetoggle>closed e:blur d:focus|true|false|d");
    assert_eq!(later(&w), "e:toggle>closed e:close");
    // Its cancel event cancelled keeps it, once for an act of the user's.
    press(&w, "down", 6, 300, 300);
    press(&w, "up", 6, 300, 300);
    w.eval("d.addEventListener('cancel', (x) => x.preventDefault()); field.focus(); take()");
    assert_eq!(select_key(&w, "Escape"), "prevented");
    assert_eq!(w.eval("[take(), d.open].join('|')"), "d:cancel!|true");
    assert_eq!(select_key(&w, "Escape"), "prevented", "from a text field too");
    assert_eq!(w.eval("[take(), d.open, at()].join('|')"), "d:cancel d:beforetoggle>closed outside:focus|false|outside");
    // Not one that is not modal, nor one that says none; the page keeps the key.
    assert_eq!(w.eval("d.show(); d.open"), "true");
    assert_eq!(select_key(&w, "Escape"), "");
    w.eval("d.close(); d.closedBy = 'none'; d.showModal()");
    assert_eq!(select_key(&w, "Escape"), "");
    assert_eq!(w.eval("d.open"), "true");
}

#[test]
fn request_close_and_closedby() {
    let w = page();
    assert_eq!(w.eval("d.showModal(); [d.closedBy, e.closedBy].join()"), "closerequest,none");
    later(&w);
    assert_eq!(w.eval("d.addEventListener('cancel', (x) => x.preventDefault(), { once: true }); d.requestClose('a'); [take(), d.open, d.returnValue].join('|')"), "d:cancel!|true|");
    assert_eq!(w.eval("d.requestClose('b'); [take(), d.open, d.returnValue].join('|')"), "d:cancel! d:beforetoggle>closed|false|b");
    later(&w);
    assert_eq!(w.eval("d.requestClose(); take()"), "", "nothing of a closed one");
    // A press on the backdrop (the dialog's, outside of its box): closedby=any alone.
    w.eval("d.showModal()");
    click(&w, 5, 50, 500);
    assert_eq!(w.eval("d.open"), "true");
    w.eval("d.closedBy = 'any'");
    // (Its box is the test host's: 30 by 40 at 10, 20.)
    click(&w, 5, 20, 30);
    assert_eq!(w.eval("d.open"), "true", "a press in it");
    later(&w);
    click(&w, 5, 50, 500);
    assert_eq!(w.eval("[take(), d.open].join('|')"), "d:cancel! d:beforetoggle>closed d:pointerup d:click|false");
    w.eval("d.show()");
    click(&w, 1, 50, 500);
    assert_eq!(w.eval("d.open"), "false", "one that is not modal");
}

#[test]
fn a_form_of_method_dialog_closes_its_dialog_with_its_buttons_value() {
    let w = page();
    w.eval("d.showModal(); take()");
    click(&w, 10, 300, 300);
    assert_eq!(w.eval("[d.open, d.returnValue].join()"), "false,yes");
    assert!(!w.host.asked.iter().any(|(op, _)| op == "submit"), "nothing is sent");
    // Without a value the last one stays; a submit event cancelled keeps the dialog.
    w.eval("ok.removeAttribute('value'); d.showModal(); d.querySelector('form').addEventListener('submit', (x) => x.preventDefault(), { once: true })");
    assert_eq!(w.eval("ok.click(); const kept = d.open; ok.click(); [kept, d.open, d.returnValue].join()"), "true,false,yes");
}

#[test]
fn what_is_under_a_modal_dialog_is_inert() {
    let w = page();
    w.eval("outside.focus(); d.showModal()");
    later(&w);
    // (A press the backdrop does not take, the page having hidden it.)
    click(&w, 3, 50, 15);
    assert_eq!(w.eval("take()"), "b1:blur html:click");
    w.eval("b1.focus()");
    for next in ["b2", "ok", "field", "b1"] {
        assert_eq!(select_key(&w, "Tab"), "prevented");
        assert_eq!(w.eval("at()"), next, "Tab goes round in it");
    }
    // A dialog over it, then the page again.
    assert_eq!(w.eval("e.showModal(); b1.focus(); const one = at(); e.close(); b2.focus(); const two = at(); d.close(); opener.focus(); [one, two, at()].join()"), "e,b2,opener");
    // What a shadow tree slots in a dialog of its own is in it.
    assert_eq!(
        w.eval(
            "const box = document.createElement('div'); box.innerHTML = '<button id=slotted>x</button>';
             box.attachShadow({ mode: 'open' }).innerHTML = '<dialog><slot></slot></dialog>'; document.body.append(box);
             box.shadowRoot.firstChild.showModal(); at()"
        ),
        "slotted"
    );
}

#[test]
fn the_inert_attribute_keeps_the_focus_and_the_pointer_out() {
    let w = page();
    w.eval("d.show(); outside.focus(); d.inert = true; take()");
    assert_eq!(w.eval("b1.focus(); at()"), "outside");
    click(&w, 7, 50, 15);
    assert_eq!(w.eval("take()"), "outside:blur");
    // A modal dialog in it is not.
    assert_eq!(w.eval("d.close(); d.inert = false; document.body.inert = true; d.showModal(); at()"), "b1");
}

#[test]
fn a_dialog_taken_out_of_the_page_is_modal_no_more() {
    let w = page();
    w.eval("d.showModal()");
    later(&w);
    assert_eq!(w.eval("d.remove(); outside.focus(); [d.open, d.matches(':modal'), at()].join()"), "true,false,outside");
    assert_eq!(w.eval("document.body.append(d); [d.open, d.matches(':modal'), take()].join('|')"), "true|false|b1:blur outside:focus");
    // Its open attribute alone gone: still modal, as Chromium has it, until it is shown and closed again.
    assert_eq!(w.eval("d.close(); d.showModal(); d.removeAttribute('open'); const one = d.matches(':modal'); d.showModal(); d.close(); [one, d.matches(':modal')].join()"), "true,false");
}

#[test]
fn a_popovers_button_opens_and_closes_it_once() {
    let w = page();
    click(&w, 4, 50, 55);
    assert_eq!(w.eval("[take(), shown(p)].join('|')"), "opener:focus opener:pointerup opener:click p:beforetoggle>open@opener!|true");
    assert_eq!(later(&w), "p:toggle>open@opener");
    click(&w, 4, 50, 55);
    assert_eq!(w.eval("[take(), shown(p)].join('|')"), "opener:pointerup opener:click p:beforetoggle>closed@opener|false");
    assert_eq!(later(&w), "p:toggle>closed@opener");
}

#[test]
fn a_press_outside_closes_the_auto_popovers_it_is_not_in() {
    let w = page();
    w.eval("p.showPopover(); q.showPopover(); m.showPopover(); h.showPopover()");
    later(&w);
    // In the popover that holds the other; the manual one stays.
    click(&w, 14, 310, 10);
    assert_eq!(w.eval("[take(), shown(p), shown(m)].join('|')"), "h:beforetoggle>closed q:beforetoggle>closed p:pointerup p:click|true|true");
    w.eval("inp.click()");
    later(&w);
    click(&w, 16, 530, 10);
    assert_eq!(w.eval("[shown(p), shown(q)].join()"), "true,true", "in the one inside");
    // Pressed in it, let go outside of it: it stays. The press's event cancelled changes nothing.
    press(&w, "down", 14, 310, 10);
    press(&w, "up", 1, 50, 300);
    assert_eq!(w.eval("shown(p)"), "true");
    w.eval("take(); document.addEventListener('pointerdown', (x) => x.preventDefault(), { once: true })");
    click(&w, 17, 310, 310);
    assert_eq!(w.eval("[take(), shown(m)].join('|')"), "q:beforetoggle>closed p:beforetoggle>closed m:pointerup m:click|true");
    assert_eq!(later(&w), "q:toggle>closed p:toggle>closed");
}

#[test]
fn escape_closes_the_popovers_one_by_one_and_gives_the_focus_back() {
    let w = page();
    click(&w, 4, 50, 55);
    click(&w, 15, 310, 60);
    later(&w);
    assert_eq!(select_key(&w, "Escape"), "prevented");
    assert_eq!(w.eval("[take(), shown(p), at()].join('|')"), "q:beforetoggle>closed|true|inp");
    assert_eq!(select_key(&w, "Escape"), "prevented");
    assert_eq!(w.eval("[take(), at()].join('|')"), "p:beforetoggle>closed opener:focus|opener");
    assert_eq!(later(&w), "q:toggle>closed p:toggle>closed");
    w.eval("m.showPopover()");
    assert_eq!(select_key(&w, "Escape"), "", "not a manual one");
    assert_eq!(w.eval("shown(m)"), "true");
}

#[test]
fn auto_popovers_close_the_others_and_a_modal_dialog_closes_them_all() {
    let w = page();
    w.eval("q.remove(); document.body.append(q); p.showPopover()");
    later(&w);
    assert_eq!(w.eval("h.showPopover(); [shown(p), shown(h)].join()"), "true,true", "a hint is with them");
    later(&w);
    assert_eq!(w.eval("q.showPopover(); [take(), shown(p), shown(h)].join('|')"), "q:beforetoggle>open! h:beforetoggle>closed p:beforetoggle>closed|false|false");
    later(&w);
    assert_eq!(w.eval("d.showModal(); [take(), shown(q)].join('|')"), "d:beforetoggle>open! q:beforetoggle>closed b1:focus|false");
    // A popover in the dialog, closed by Escape before it; at once with it when the user did nothing in between.
    click(&w, 6, 300, 300);
    w.eval("d.append(p); p.showPopover()");
    select_key(&w, "Escape");
    assert_eq!(w.eval("[shown(p), d.open].join()"), "false,true");
    w.eval("d.close(); d.showModal(); p.showPopover()");
    select_key(&w, "Escape");
    assert_eq!(w.eval("[shown(p), d.open].join()"), "false,false");
}

#[test]
fn popover_methods_and_attribute() {
    let w = page();
    assert_eq!(w.eval("[why(() => outside.showPopover()), why(() => outside.hidePopover()), why(() => p.hidePopover()), why(() => { p.showPopover(); p.showPopover(); })].join()"), "NotSupportedError,NotSupportedError,nothing,nothing");
    assert_eq!(w.eval("p.remove(); [shown(p), why(() => p.showPopover())].join()"), "false,InvalidStateError");
    assert_eq!(w.eval("document.body.append(p); [p.togglePopover(), p.togglePopover(true), p.togglePopover(), p.togglePopover(false)].join()"), "true,true,false,false");
    // One toggle event for what changed before it.
    w.eval("take()");
    assert_eq!(later(&w), "p:toggle>closed");
    assert_eq!(w.eval("p.showPopover(); p.popover = 'manual'; shown(p)"), "false");
    assert_eq!(w.eval("p.popover = 'auto'; inp.setAttribute('autofocus', ''); outside.focus(); p.showPopover(); const one = at(); p.hidePopover(); [one, at()].join()"), "inp,outside");
    assert_eq!(w.eval("outside.popoverTargetElement = p; const same = outside.popoverTargetElement === p; outside.click(); [same, shown(p), opener.popoverTargetElement === p].join()"), "true,true,true");
}

#[test]
fn a_button_commands_a_dialog_or_a_popover() {
    let w = page();
    w.eval("const c = document.createElement('button'); c.id = 'c'; document.body.append(c); c.setAttribute('commandfor', 'd'); c.setAttribute('command', 'show-modal')");
    assert_eq!(w.eval("c.click(); [take(), d.matches(':modal'), c.type, c.command, c.commandForElement === d].join('|')"), "d:command d:beforetoggle>open@c! b1:focus|true|button|show-modal|true");
    assert_eq!(w.eval("b2.commandForElement = d; b2.command = 'close'; b2.value = 'vv'; b2.click(); [d.open, d.returnValue].join()"), "false,vv");
    assert_eq!(w.eval("c.setAttribute('commandfor', 'p'); c.command = 'toggle-popover'; c.click(); const one = shown(p); c.click(); [one, shown(p)].join()"), "true,false");
    assert_eq!(w.eval("take(); c.command = '--mine'; c.click(); c.command = 'none'; c.click(); take()"), "p:command");
}

/// What the host is told: the boxes to put in its top layer, the last opened last.
#[test]
fn the_host_is_told_what_is_in_the_top_layer() {
    let w = page();
    w.call("__lily_mutations", "");
    w.eval("d.showModal(); d.append(p); p.showPopover()");
    let records = w.call("__lily_mutations", "");
    let (modal, popover) = (records.find(r#""i":5,"n":"modal","v":true"#).expect(&records), records.find(r#""n":"popoverOpen","v":true"#).expect(&records));
    assert!(modal < popover, "{records}");
    w.eval("d.close()");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""i":5,"n":"modal","v":false"#), "{records}");
}

/// A select's list opens over the dialog its select is in, which it is part of.
#[test]
fn a_selects_list_is_over_the_dialog_it_is_in() {
    let w = select_world();
    w.eval("const d = document.createElement('dialog'); document.body.append(d); d.append(s); d.showModal(); s.focus()");
    select_key(&w, "Enter");
    let records = w.call("__lily_mutations", "");
    assert!(records.contains(r#""n":"topLayer","v":true"#), "{records}");
    assert_eq!(w.eval("d.open + '|' + !!popup() + '|' + (document.activeElement === s)"), "true|true|true");
    select_key(&w, "Escape");
    assert_eq!(w.eval("d.open + '|' + !!popup()"), "true|false", "Escape closes the list first");
    select_key(&w, "Escape");
    assert_eq!(w.eval("d.open"), "false");
}

/// `:open` matches a details and a dialog that are.
#[test]
fn open_selects_a_details_or_a_dialog() {
    let w = page();
    assert_eq!(w.eval("d.show(); const t = document.createElement('details'); document.body.append(t); const one = document.querySelectorAll(':open').length; t.open = true; outside.setAttribute('open', ''); [one, document.querySelectorAll(':open').length, document.querySelectorAll(':modal').length].join()"), "1,2,0");
}
