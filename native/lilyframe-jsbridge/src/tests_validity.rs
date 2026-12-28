//! What a form's controls are held to (dom/js/0894-validity.js). The flags and the messages are Chromium's (152), read from
//! the same markup; a range of no bound that holds nothing is HTML's (Chromium says `:in-range` of it).

use super::*;

fn page() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.show = (html) => { document.body.innerHTML = html; };
         globalThis.id = (i) => document.getElementById(i);
         const FLAGS = ['valueMissing', 'typeMismatch', 'patternMismatch', 'tooLong', 'tooShort', 'rangeUnderflow', 'rangeOverflow', 'stepMismatch', 'badInput', 'customError'];
         globalThis.said = (e) => [e.willValidate ? '' : 'barred', FLAGS.filter((f) => e.validity[f]).join('+'), [':valid', ':invalid', ':in-range', ':out-of-range'].filter((s) => e.matches(s)).join(''),
           e.validationMessage].filter(Boolean).join(' ');",
    );
    w
}

#[test]
fn a_control_says_what_is_wrong_with_its_value() {
    let w = page();
    for (markup, wanted) in [
        ("<input required>", "valueMissing :invalid Please fill out this field."),
        ("<input required value=' '>", ":valid"),
        ("<input required readonly>", "barred"),
        ("<input required disabled>", "barred"),
        ("<datalist><input required></datalist>", "barred valueMissing"),
        ("<input type=hidden required>", "barred"),
        ("<input type=checkbox required>", "valueMissing :invalid Please check this box if you want to proceed."),
        ("<input type=radio name=r><input type=radio name=r required>", "valueMissing :invalid Please select one of these options."),
        ("<input type=radio name=r><input type=radio name=r required checked>", ":valid"),
        ("<input type=file required>", "valueMissing :invalid Please select a file."),
        ("<textarea required></textarea>", "valueMissing :invalid Please fill out this field."),
        ("<select required><option value=''>c<option>b</select>", "valueMissing :invalid Please select an item in the list."),
        ("<select required><option>a<option value='' selected>b</select>", ":valid"),
        ("<select required><optgroup><option value=''>a</optgroup></select>", ":valid"),
        ("<select required size=2><option value=''>a</select>", "valueMissing :invalid Please select an item in the list."),
        ("<select required></select>", "valueMissing :invalid Please select an item in the list."),
        ("<input type=email value='a@b'>", ":valid"),
        ("<input type=email value='a@é.fr'>", ":valid"),
        ("<input type=email value='ab'>", "typeMismatch :invalid Please include an '@' in the email address. 'ab' is missing an '@'."),
        ("<input type=email value='a b@c'>", "typeMismatch :invalid A part followed by '@' should not contain the symbol ' '."),
        ("<input type=email value='a@b..c'>", "typeMismatch :invalid '.' is used at a wrong position in 'b..c'."),
        ("<input type=email value='a@'>", "typeMismatch :invalid Please enter a part following '@'. 'a@' is incomplete."),
        ("<input type=email multiple value='a@b, c@d.e'>", ":valid"),
        ("<input type=email multiple value='a@b,'>", "typeMismatch :invalid Please enter a non-empty email address."),
        ("<input type=url value='mailto:x'>", ":valid"),
        ("<input type=url value='a.com'>", "typeMismatch :invalid Please enter a URL."),
        ("<input pattern='[a-z]+' value=abc>", ":valid"),
        ("<input pattern='a|b' value=ab>", "patternMismatch :invalid Please match the requested format."),
        ("<input pattern='[' value=ab>", ":valid"),
        ("<input pattern=a>", ":valid"),
        ("<input type=email multiple pattern='.*@x' value='a@x,b@y'>", "patternMismatch :invalid Please match the requested format."),
        ("<input type=number pattern=a value=1>", ":valid"),
        ("<input type=number min=1 max=5 value=9>", "rangeOverflow :invalid:out-of-range Value must be less than or equal to 5."),
        ("<input type=number min=1 value=0>", "rangeUnderflow :invalid:out-of-range Value must be greater than or equal to 1."),
        ("<input type=number step=0.1 min=0 value=0.3>", ":valid:in-range"),
        ("<input type=number value=1.5>", ":valid"),
        ("<input type=number min=2 step=3 value=6>", "stepMismatch :invalid:in-range Please enter a valid value. The two nearest valid values are 5 and 8."),
        ("<input type=number min=2 max=7 step=3 value=6>", "stepMismatch :invalid:in-range Please enter a valid value. The nearest valid value is 5."),
        ("<input type=number min=0 step=any value=1.55>", ":valid:in-range"),
        ("<input type=range max=10 value=50>", ":valid:in-range"),
        ("<input type=date min=2026-01-02 value=2026-01-01>", "rangeUnderflow :invalid:out-of-range Value must be 01/02/2026 or later."),
        ("<input type=date step=2 min=2026-01-01 value=2026-01-02>", "stepMismatch :invalid:in-range Please enter a valid value. The two nearest valid values are 01/01/2026 and 01/03/2026."),
        ("<input type=time min=22:00 max=06:00 value=12:00>", "rangeUnderflow+rangeOverflow :invalid:out-of-range Value must be between 10:00 PM and 6:00 AM."),
        ("<input type=time min=22:00 max=06:00 value=23:00>", ":valid:in-range Value must be 6:00 AM or earlier."),
        ("<input type=month min=2026-03 value=2026-01>", "rangeUnderflow :invalid:out-of-range Value must be March 2026 or later."),
        ("<input type=week max=2026-W02 value=2026-W05>", "rangeOverflow :invalid:out-of-range Value must be Week 02, 2026 or earlier."),
        ("<input type=datetime-local min=2026-01-01T00:00 value=2025-12-31T23:59>", "rangeUnderflow :invalid:out-of-range Value must be 01/01/2026 12:00 AM or later."),
        ("<input maxlength=2 value=abcd>", ":valid"),
        ("<button>go</button>", ":valid"),
        ("<button type=button>go</button>", "barred"),
        ("<input type=submit>", ":valid"),
        ("<output></output>", "barred"),
    ] {
        w.eval(&format!("show({markup:?})"));
        assert_eq!(w.eval("said([...document.body.querySelectorAll('input, textarea, select, button, output')].at(-1))"), wanted, "{markup}");
    }
}

/// `:invalid` in every question a script asks, of a form and a fieldset too, and as true after a change as before.
#[test]
fn selectors_find_what_is_invalid() {
    let w = page();
    w.eval("show('<form id=f><fieldset id=s><input id=a required><input id=b value=x></fieldset></form><fieldset id=t><input id=c></fieldset>')");
    w.eval("globalThis.ids = (s) => [...document.querySelectorAll(s)].map((e) => e.id).join()");
    assert_eq!(w.eval("[ids(':invalid'), ids(':valid'), ids('input:not(:valid)'), document.querySelector('form:has(:invalid)').id, id('a').closest('form:invalid').id, id('b').matches(':INVALID')].join(' ')"), "f,s,a b,t,c a f f false");
    w.eval("id('a').value = 'x'; id('b').setCustomValidity('no')");
    assert_eq!(w.eval("[ids('input:invalid'), said(id('b')), id('f').checkValidity()].join(' ')"), "b customError :invalid no false");
    w.eval("id('b').setCustomValidity('')");
    assert_eq!(w.eval("[ids(':invalid'), id('f').matches(':valid'), id('f').checkValidity()].join(' ')"), " true true");
    assert_eq!(w.eval("(() => { try { document.querySelector(':invalid['); } catch (e) { return e.name; } })()"), "SyntaxError");
    assert_eq!(w.eval("id('a').validity === id('a').validity && id('a').validity instanceof ValidityState && String(id('a').validity)"), "[object ValidityState]");
}

/// A form with a wrong value goes nowhere: `invalid` at each, the focus on the first and its message under it, no `submit`.
/// `novalidate`, `formnovalidate` and `submit()` ask nothing.
#[test]
fn a_form_with_a_wrong_value_is_kept() {
    let w = page();
    w.eval(
        "globalThis.told = [];
         for (const t of ['invalid', 'submit']) addEventListener(t, (e) => { told.push(t + ' ' + e.target.id + (e.bubbles ? ' bubbles' : '')); if (t === 'submit') e.preventDefault(); }, true);
         globalThis.done = () => { const said = [...told, document.activeElement.id, document.querySelector('[role=alert]')?.textContent].join('; '); told.length = 0; return said; };
         show('<form id=f><input id=a><input id=b required><input id=c pattern=x value=y title=\"One x\"><button id=go>go</button><button id=any formnovalidate>go</button></form>');",
    );
    w.eval("id('go').click()");
    assert_eq!(w.eval("done()"), "invalid b; invalid c; b; !Please fill out this field.");
    w.eval("id('b').value = 'x'; id('f').requestSubmit()");
    assert_eq!(w.eval("done()"), "invalid c; c; !Please match the requested format.One x");
    w.eval("id('any').click()");
    assert!(w.eval("done()").starts_with("submit f bubbles; "));
    w.eval("id('f').noValidate = true; id('go').click(); id('f').noValidate = false");
    assert!(w.eval("done()").starts_with("submit f bubbles; "));
    w.eval("id('c').value = 'x'; id('go').click()");
    assert!(w.eval("done()").starts_with("submit f bubbles; "));
    // (A page that tells the user itself: neither focus nor message.)
    w.eval("id('a').focus(); id('b').value = ''; id('b').oninvalid = (e) => e.preventDefault(); id('go').click()");
    assert_eq!(w.eval("done()"), "invalid b; a; ");
    assert_eq!(w.eval("id('f').checkValidity() + ' ' + done()"), "false invalid b; a; ");
}

/// A length is held to what the user typed alone.
#[test]
fn a_length_is_held_to_what_the_user_typed() {
    let w = page();
    let typed = |text: &str| w.call("__lily_event", &format!(r#"{{"class":"text","init":{{"data":"{text}"}}}}"#));
    w.eval("show('<input id=a minlength=3 maxlength=5>'); id('a').focus(); id('a').value = 'a'");
    assert_eq!(w.eval("said(id('a'))"), ":valid", "a script's");
    typed("b");
    assert_eq!(w.eval("id('a').value"), "ab");
    assert_eq!(w.eval("said(id('a'))"), "tooShort :invalid Please lengthen this text to 3 characters or more (you are currently using 2 characters).");
    typed("c");
    assert_eq!(w.eval("said(id('a'))"), ":valid");
    w.eval("id('a').value = 'abcdefgh'");
    assert_eq!(w.eval("said(id('a'))"), ":valid", "a script's");
    w.call("__lily_event", r#"{"target":"active","class":"keyboard","type":"keydown","init":{"key":"Backspace"}}"#);
    assert_eq!(w.eval("said(id('a'))"), "tooLong :invalid Please shorten this text to 5 characters or less (you are currently using 7 characters).");
}

/// A form of an application's own page opens the page it names: what it holds in the address (a file takes no body), as Chromium
/// goes to one of `file:`.
#[test]
fn a_form_opens_the_page_it_names() {
    let w = page();
    w.eval("show('<form id=f action=\"two.html?old=1#part\"><input name=who value=\"A é&b\"><input type=checkbox name=c checked><input name=off disabled value=x><button name=b value=ok id=go>go</button></form>'); id('go').click()");
    assert_eq!(w.host.navigated, [r#"{"url":"file:///site/two.html?who=A+%C3%A9%26b&c=on&b=ok#part","replace":false}"#]);
    w.eval("id('f').method = 'post'; id('go').click()");
    assert_eq!(w.host.navigated[1..], [r#"{"url":"file:///site/two.html?old=1#part","replace":false}"#]);
    // (Kept: one the page answers itself, and one that posts to the web.)
    w.eval("id('f').onsubmit = () => false; id('go').click(); id('f').onsubmit = null; id('f').action = 'https://else.test/save'; id('go').click()");
    assert_eq!(w.host.navigated.len(), 2);
}
