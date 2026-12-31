//! ARIA's attributes as properties of an element (dom/js/03-html.js), each asked what Chrome was (aria.json).

use super::*;

/// Every property Chrome 152 has: what it reads before anything is written, the attribute a value makes and what is read then, what
/// null and undefined leave, on an element and on the internals of a custom one, which write no attribute.
#[test]
fn each_aria_property_mirrors_its_attribute_as_in_chrome() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(&format!(
        "globalThis.aria = {};
         class Its extends HTMLElement {{ constructor() {{ super(); this.its = this.attachInternals(); }} }} customElements.define('its-own', Its);
         globalThis.made = (e) => [...e.attributes].map((a) => a.name + '=' + a.value).join();
         globalThis.asked = (e, on, n) => {{ const said = [String(on[n])]; on[n] = true; said.push(made(e), on[n]); on[n] = null; said.push(made(e), String(on[n])); on[n] = 'x'; on[n] = undefined; said.push(made(e), String(on[n])); return said.join(' | '); }}; 0",
        include_str!("aria.json")
    ));
    assert_eq!(w.eval("aria.strings.length"), "44");
    assert_eq!(w.eval("(() => { const e = document.createElement('div'); return aria.strings.filter(([n, a]) => asked(e, e, n) !== `null | ${a}=true | true |  | null |  | null`).join(); })()"), "");
    assert_eq!(w.eval("(() => { const e = document.createElementNS('http://www.w3.org/2000/svg', 'g'); return aria.strings.filter(([n, a]) => asked(e, e, n) !== `null | ${a}=true | true |  | null |  | null`).join(); })()"), "");
    assert_eq!(w.eval("(() => { const e = document.createElement('its-own'); return aria.strings.filter(([n]) => asked(e, e.its, n) !== 'null |  | true |  | null |  | null').join(); })()"), "");
    // They are Element's own, as a page that looks for them finds them.
    assert_eq!(
        w.eval("aria.strings.filter(([n]) => { const d = Object.getOwnPropertyDescriptor(Element.prototype, n); return !(d && d.enumerable && d.configurable && d.get.name === 'get ' + n && d.set.name === 'set ' + n); }).join()"),
        ""
    );
    // The attribute is read too, whatever letters wrote it; one of another namespace is another attribute.
    assert_eq!(
        w.eval("(() => { const e = document.createElement('div'); e.setAttribute('ARIA-label', 'b'); e.setAttributeNS('urn:x', 'aria-hidden', 'c'); return [e.ariaLabel, e.ariaHidden].map(String).join(); })()"),
        "b,null"
    );
    // A style of the attribute's holds.
    assert_eq!(w.eval("(() => { const e = document.body.appendChild(document.createElement('div')); e.ariaChecked = true; const on = e.matches('[aria-checked=true]'); e.ariaChecked = false; return [on, e.matches('[aria-checked=true]'), e.outerHTML].join(); })()"), "true,false,<div aria-checked=\"false\"></div>");
    // (Not here yet: those whose value is an element.)
    assert_eq!(w.eval("aria.elements.filter((n) => n in document.body).join()"), "");
}

/// The class of a custom element's internals is in the window, where a page looks for it before it counts on them; nobody makes one
/// but an element (Chrome 152's answers).
#[test]
fn the_internals_of_an_element_are_a_class_of_the_window() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let said = w.eval(
        "class Its extends HTMLElement { constructor() { super(); this.its = this.attachInternals(); } } customElements.define('its-own', Its);
         const i = document.createElement('its-own').its, P = ElementInternals.prototype, error = (f) => { try { f(); return 'none'; } catch (e) { return e.name + ': ' + e.message; } };
         [error(() => new ElementInternals()), String(i), Object.keys(i).length, i instanceof ElementInternals, String(i.states), i.shadowRoot,
          ['form', 'willValidate', 'validity', 'validationMessage', 'labels', 'states', 'shadowRoot', 'checkValidity', 'reportValidity', 'setFormValue', 'setValidity', 'role', 'ariaChecked'].filter((n) => !(n in P)).length,
          P.setFormValue.length, P.setValidity.length, i.checkValidity()].map(String).join(' | ')",
    );
    assert_eq!(said, "TypeError: Failed to construct 'ElementInternals': Illegal constructor | [object ElementInternals] | 0 | true | [object CustomStateSet] | null | 0 | 1 | 1 | true");
}
