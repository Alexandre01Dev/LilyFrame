//! What a press on an element of a page does when no script of the page listens (HTML §6.4, activation behaviour), read
//! from its DOM alone: whether the page itself answers it (a box to tick), whether it is a document's work (a link, a
//! list, a form), or nobody's. A page of HTML and CSS alone needs no scripts' world to be pressed on.
use crate::html::{Dom, ElementId, DOCUMENT};
use crate::selector::{disabled, input_kind, radio_group};

/// What a press on an element does (`press_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Nothing a document does: what it shows is its states' (`:hover`, `:active`, `:focus`), the view's.
    Nothing,
    /// This checkbox or radio button is ticked: itself pressed, or its label.
    Tick(ElementId),
    /// A link, a list, a `details`, a popover, a field or a form: the scripts' world's work.
    Document,
}

/// What a press on `pressed` does: the nearest element around it that has something to do, as the bridge's `activationOf`
/// (03-html.js) and Chromium have it.
pub fn press_of(dom: &Dom, pressed: ElementId) -> Press {
    // (A label leaves what is inside it and reacts by itself to be pressed alone: `interactiveInside`.)
    let mut left = false;
    let mut at = Some(pressed);
    while let Some(e) = at {
        let element = &dom[e];
        at = element.parent;
        match element.tag.as_str() {
            "a" | "area" if element.has_attr("href") || element.has_attr("xlink:href") => return Press::Document,
            "a" | "details" | "embed" | "iframe" => left = true,
            "input" if input_kind(element) == "hidden" => {}
            "input" | "button" | "select" | "textarea" => return control(dom, e),
            "summary" | "option" | "optgroup" => return Press::Document,
            "label" if left => return Press::Nothing,
            "label" => return labelled(dom, e).map_or(Press::Nothing, |c| control(dom, c)),
            _ if element.attr("contenteditable").is_some_and(|v| !v.eq_ignore_ascii_case("false")) => return Press::Document,
            _ => {}
        }
    }
    Press::Nothing
}

/// What the keys of the element that has the focus do: its own press's, never that of a label or a link around it.
pub fn key_of(dom: &Dom, focused: ElementId) -> Press {
    let element = &dom[focused];
    match element.tag.as_str() {
        "a" | "area" | "input" | "button" | "select" | "textarea" | "summary" => press_of(dom, focused),
        _ if element.attr("contenteditable").is_some_and(|v| !v.eq_ignore_ascii_case("false")) => Press::Document,
        _ => Press::Nothing,
    }
}

/// What a press on a control does.
fn control(dom: &Dom, e: ElementId) -> Press {
    let element = &dom[e];
    if disabled(dom, e) {
        return Press::Nothing;
    }
    let kind = input_kind(element);
    match element.tag.as_str() {
        // (One of a form it is not in, by its `form`: its group is that form's, which the style sheets do not know.)
        "input" if matches!(kind.as_str(), "checkbox" | "radio") => {
            if element.has_attr("form") { Press::Document } else { Press::Tick(e) }
        }
        "button" => {
            let opens = ["popovertarget", "commandfor", "command", "interestfor"].iter().any(|name| element.has_attr(name));
            // (A type that is none sends the form.)
            let of_form = !element.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("button"))
                && (element.has_attr("form") || std::iter::successors(element.parent, |&p| dom[p].parent).any(|p| dom[p].tag == "form"));
            if opens || of_form { Press::Document } else { Press::Nothing }
        }
        _ => Press::Document,
    }
}

/// The control of a label: its `for`'s, else the first in it (HTML §4.10.4, « labeled control »).
pub fn labelled(dom: &Dom, label: ElementId) -> Option<ElementId> {
    let labelable = |&e: &ElementId| match dom[e].tag.as_str() {
        "input" => input_kind(&dom[e]) != "hidden",
        tag => matches!(tag, "button" | "meter" | "output" | "progress" | "select" | "textarea"),
    };
    match dom[label].attr("for") {
        Some(id) => dom.find_by_id(DOCUMENT, id).filter(labelable),
        None => dom.descendants_and_self(label).into_iter().skip(1).find(labelable),
    }
}

/// What ticking a checkbox or a radio button changes: each control whose tick changes, with the one it now has. A radio
/// button already chosen changes nothing; one chosen now takes the tick of the others of its group.
pub fn ticked(dom: &Dom, control: ElementId) -> Vec<(ElementId, bool)> {
    let on = dom[control].has_attr("checked");
    if input_kind(&dom[control]) != "radio" {
        return vec![(control, !on)];
    }
    if on {
        return Vec::new();
    }
    let others = radio_group(dom, control).filter(|&e| dom[e].has_attr("checked")).map(|e| (e, false));
    std::iter::once((control, true)).chain(others).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dom(body: &str) -> Dom {
        crate::html::parse(&format!("<!doctype html><body>{body}"), false)
    }

    fn named(dom: &Dom, id: &str) -> ElementId {
        dom.find_by_id(DOCUMENT, id).unwrap_or_else(|| panic!("no #{id}"))
    }

    /// What a press on `#p` does: the id of what it ticks, `-` for nothing, `document`.
    fn press(body: &str) -> String {
        let dom = dom(body);
        match press_of(&dom, named(&dom, "p")) {
            Press::Nothing => "-".into(),
            Press::Document => "document".into(),
            Press::Tick(e) => dom[e].attr("id").unwrap_or("?").into(),
        }
    }

    #[test]
    fn a_press_ticks_the_box_it_is_on_or_labels() {
        for (body, does) in [
            ("<input type=checkbox id=p>", "p"),
            ("<input type=RADIO id=p>", "p"),
            ("<label><b id=p>x</b><input type=checkbox id=c></label>", "c"),
            ("<input type=checkbox id=c hidden><label for=c id=p>x</label>", "c"),
            ("<input type=checkbox id=c><label for=c><input type=radio id=r><i id=p></i></label>", "c"),
            ("<label for=none id=p>x<input type=checkbox id=c></label>", "-"),
            ("<label id=p>x<input type=hidden><input type=checkbox id=c></label>", "c"),
            ("<label id=p>nothing in it</label>", "-"),
            ("<label id=p>x<input id=c></label>", "document"),
            ("<label id=p>x<input type=checkbox id=c disabled></label>", "-"),
            ("<fieldset disabled><label id=p>x<input type=checkbox id=c></label></fieldset>", "-"),
            ("<fieldset disabled><legend><label id=p>x<input type=checkbox id=c></label></legend></fieldset>", "c"),
            ("<label>x<input type=checkbox id=c><a><b id=p></b></a></label>", "-"),
            ("<label>x<input type=checkbox id=c><a href=y><b id=p></b></a></label>", "document"),
            ("<a href=y><label id=p>x<input type=checkbox id=c></label></a>", "c"),
        ] {
            assert_eq!(press(body), does, "{body}");
        }
    }

    #[test]
    fn a_press_asks_for_the_document_only_for_what_it_does() {
        for (body, does) in [
            ("<p id=p>text</p>", "-"),
            ("<div tabindex=0 id=p></div>", "-"),
            ("<button id=p>x</button>", "-"),
            ("<button id=p popovertarget=o>x</button>", "document"),
            ("<button id=p commandfor=o command=show-modal>x</button>", "document"),
            ("<form><button id=p type=button>x</button></form>", "-"),
            ("<form><button id=p>x</button></form>", "document"),
            ("<form><button id=p type=no-such-type>x</button></form>", "document"),
            ("<button id=p form=f>x</button>", "document"),
            ("<form><button id=p disabled>x</button></form>", "-"),
            ("<input type=radio form=f id=p>", "document"),
            ("<input type=button id=p>", "document"),
            ("<input id=p>", "document"),
            ("<select><option id=p>x</option></select>", "document"),
            ("<details><summary><b id=p>x</b></summary></details>", "document"),
            ("<details open><summary>x</summary><p id=p>y</p></details>", "-"),
            ("<div contenteditable><b id=p>x</b></div>", "document"),
            ("<a id=p>x</a>", "-"),
            ("<a href='#x'><img id=p></a>", "document"),
        ] {
            assert_eq!(press(body), does, "{body}");
        }
    }

    #[test]
    fn a_radio_button_takes_the_tick_of_its_group() {
        let mut d = dom("<input type=radio name=a id=1 checked><form><input type=radio name=a id=2 checked><input type=radio name=a id=3><input type=radio name=b id=4 checked></form><input type=checkbox id=5>");
        let id = |d: &Dom, n| named(d, n);
        assert_eq!(ticked(&d, id(&d, "3")), [(id(&d, "3"), true), (id(&d, "2"), false)]);
        assert_eq!(ticked(&d, id(&d, "2")), []);
        let five = id(&d, "5");
        assert_eq!(ticked(&d, five), [(five, true)]);
        d[five].set_attr("checked", String::new());
        assert_eq!(ticked(&d, five), [(five, false)]);
    }
}
