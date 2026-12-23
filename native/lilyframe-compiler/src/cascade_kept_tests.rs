use super::*;
use crate::html::parse;

/// The numbers of a run, always the same.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % sides
    }
    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.roll(of.len())]
    }
}

#[derive(Clone, Default)]
struct Node {
    tag: &'static str,
    attributes: Vec<(&'static str, String)>,
    children: Vec<Node>,
    text: String,
}

const TAGS: &[&str] = &["div", "p", "a", "span", "ul", "li", "input", "section", "textarea", "details", "fieldset", "button", "b"];
const CLASSES: &[&str] = &["a", "b", "c", "d", "e", "unread", "random-1", "random-2"];
const ATTRIBUTES: &[(&str, &[&str])] = &[
    ("href", &["https://a.test/x", "/b", "#c"]),
    ("type", &["checkbox", "text", "email"]),
    ("checked", &[""]),
    ("disabled", &[""]),
    ("required", &[""]),
    ("value", &["", "v"]),
    ("open", &[""]),
    ("lang", &["fr", "fr-CA", "en"]),
    ("dir", &["rtl", "ltr"]),
    ("data-k", &["1", "2", "three four"]),
    ("data-z", &["1", "2", "3"]),
    ("placeholder", &["p"]),
    ("readonly", &[""]),
    ("contenteditable", &["", "true", "false"]),
    ("hidden", &[""]),
    ("style", &["color: red", "margin: 1px"]),
];

fn node(dice: &mut Dice, depth: usize) -> Node {
    let mut out = Node { tag: dice.one(TAGS), ..Default::default() };
    if dice.roll(3) > 0 {
        let words: Vec<&str> = (0..1 + dice.roll(3)).map(|_| dice.one(CLASSES)).collect();
        out.attributes.push(("class", words.join(" ")));
    }
    if dice.roll(6) == 0 {
        out.attributes.push(("id", format!("i{}", dice.roll(5))));
    }
    for _ in 0..dice.roll(3) {
        let (name, values) = ATTRIBUTES[dice.roll(ATTRIBUTES.len())];
        if !out.attributes.iter().any(|a| a.0 == name) {
            out.attributes.push((name, dice.one(values).to_string()));
        }
    }
    if dice.roll(3) == 0 {
        out.text = "text".into();
    }
    if depth > 0 && !matches!(out.tag, "input" | "textarea" | "a" | "p" | "button") {
        out.children = (0..dice.roll(5)).map(|_| node(dice, depth - 1)).collect();
    }
    out
}

impl Node {
    fn write(&self, out: &mut String) {
        out.push_str(&format!("<{}", self.tag));
        self.attributes.iter().for_each(|(n, v)| out.push_str(&format!(" {n}=\"{v}\"")));
        out.push_str(&format!(">{}", self.text));
        if self.tag != "input" {
            self.children.iter().for_each(|c| c.write(out));
            out.push_str(&format!("</{}>", self.tag));
        }
    }

    fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }

    /// The node at a place in the tree's order.
    fn at(&mut self, place: &mut usize) -> Option<&mut Node> {
        if *place == 0 {
            return Some(self);
        }
        *place -= 1;
        self.children.iter_mut().find_map(|c| c.at(place))
    }
}

fn page(body: &Node) -> String {
    let mut out = String::from("<!DOCTYPE html><html><head><title>t</title></head>");
    body.write(&mut out);
    out + "</html>"
}

const SIMPLE: &[&str] = &[
    ".a", ".b", ".c", ".d", ".e", "#i1", "#i2", "div", "p", "a", "li", "span", "ul", "input", "*", "[data-k]", "[data-k='1']", "[data-k~=four]", "[href^=https]",
    "[type=text i]", "[hidden]", "[class*=nre]", ":first-child", ":last-child", ":only-child", ":first-of-type", ":last-of-type", ":only-of-type", ":nth-child(2n+1)",
    ":nth-child(3)", ":nth-last-child(2)", ":nth-of-type(2n)", ":nth-last-of-type(1)", ":empty", ":not(.a)", ":not(:first-child)", ":not(.b .c)", ":is(.a, .b)",
    ":is(.a > .b, .c)", ":where(.d + .e)", ":where(.a ~ .c, #i3)", ":link", ":any-link", ":checked", ":disabled", ":enabled", ":required", ":optional",
    ":placeholder-shown", ":read-only", ":read-write", ":open", ":lang(fr)", ":dir(rtl)", ":valid", ":invalid", ":hover", ":focus", ":root", ":indeterminate",
    ":has(.a)", ":has(> .b)", ":has(+ .c)", ":nth-child(2 of .a)", ":not(:has(.d))", ":not(:last-child)", ":not([hidden])", ":default",
];

fn selector_text(dice: &mut Dice) -> String {
    let mut out = String::new();
    for i in 0..1 + dice.roll(4) {
        if i > 0 {
            out.push_str(dice.one(&[" ", " ", " > ", " + ", " ~ "]));
        }
        let mut compound = dice.one(SIMPLE).to_string();
        if dice.roll(3) == 0 {
            // (A type comes first.)
            let more = dice.one(SIMPLE);
            compound = if more.starts_with(['.', '#', '[', ':']) { compound + more } else if compound.starts_with(['.', '#', '[', ':']) { format!("{more}{compound}") } else { compound };
        }
        out.push_str(&compound);
    }
    if dice.roll(12) == 0 {
        out.push_str("::before");
    }
    out
}

fn rule(dice: &mut Dice) -> String {
    let list: Vec<String> = (0..1 + dice.roll(2)).map(|_| selector_text(dice)).collect();
    let property = dice.one(&["color", "margin", "width", "content", "all", "--x"]);
    let text = format!("{} {{ {property}: v{}{} }}", list.join(", "), dice.roll(9), dice.one(&["", "", "", " !important"]));
    match dice.roll(12) {
        0 => format!("@media (min-width: 700px) {{ {text} }}"),
        1 => format!("@media (max-width: 699px) {{ {text} }}"),
        2 => format!("@layer {} {{ {text} }}", dice.one(&["one", "two"])),
        3 => format!("@container (min-width: 10px) {{ {text} }}"),
        _ => text,
    }
}

/// What the page's elements are given, as `Compilation::run` asks for it, and what is kept of it.
fn compiled(html: &str, rules: &[String], width: f64, keeper: Option<Option<Vec<u8>>>) -> (Vec<String>, Option<(Report, Option<Vec<u8>>)>) {
    let dom = parse(html, false);
    let mut cascade = Cascade::new(Media { width, height: 600.0, dark: false, scripting: true }, None);
    cascade.any_case = dom.matches_in_any_case();
    cascade.add("div, p { display: block } a:any-link { color: blue } :disabled { color: gray }", Origin::UserAgent, "ua", None, None);
    cascade.add(&rules.join("\n"), Origin::Author, "a.css", None, None);
    let window = Default::default();
    let _pass = selector::start_match_pass(&window, "test");
    let report = Rc::new(RefCell::new(None));
    let to = report.clone();
    cascade.start_kept(&dom, keeper.map(|kept| Keeper { kept, done: Box::new(move |r, d| *to.borrow_mut() = Some((r, d))) }));
    let mut out = Vec::new();
    for e in dom.descendants_and_self(DOCUMENT).into_iter().skip(1) {
        let mut pseudo = Vec::new();
        let own = cascade.cascade(&dom, e, dom[e].attr("style"), &mut pseudo);
        let shown = |c: &Cascaded| format!("{}:{}{} {}", c.declaration.property, c.declaration.value, c.declaration.important, c.source);
        out.push(format!("{} {:?} {:?}", dom[e].tag, own.iter().map(shown).collect::<Vec<_>>(), pseudo.iter().map(|(n, c)| (n, shown(c))).collect::<Vec<_>>()));
    }
    cascade.end_kept(true);
    assert!(cascade.kept.is_none());
    drop(cascade);
    (out, Rc::into_inner(report).unwrap().into_inner())
}

/// Random pages and sheets, each then changed: what is kept gives each element what matching it gives.
#[test]
fn an_element_kept_has_the_rules_it_matches() {
    let (mut reused, mut elements) = (0, 0);
    for seed in 0..400u64 {
        let dice = &mut Dice(seed * 7919 + 1);
        let mut body = Node { tag: "body", children: (0..3).map(|_| node(dice, 4)).collect(), ..Default::default() };
        let mut rules: Vec<String> = (0..30).map(|_| rule(dice)).collect();
        let mut width = 800.0;
        let (fresh, _) = compiled(&page(&body), &rules, width, None);
        let (first, kept) = compiled(&page(&body), &rules, width, Some(None));
        assert_eq!(first, fresh, "seed {seed}: elements of one signature\n{}\n{}", rules.join("\n"), page(&body));
        let (report, data) = kept.expect("a report");
        assert_eq!((report.reused, report.same_rules), (0, false));
        let mut data = data.expect("something to keep");
        let (again, kept) = compiled(&page(&body), &rules, width, Some(Some(data.clone())));
        assert_eq!(again, fresh, "seed {seed}: the same page");
        let (report, new) = kept.unwrap();
        assert!(report.same_rules && new.is_none(), "seed {seed}: nothing changed, {report:?}");
        for step in 0..6 {
            let count = body.count();
            match dice.roll(7) {
                0 => {
                    let at = dice.roll(rules.len());
                    rules[at] = rule(dice);
                }
                1 => {
                    rules.remove(dice.roll(rules.len()));
                }
                2 => rules.insert(dice.roll(rules.len() + 1), rule(dice)),
                3 => {
                    let to = body.at(&mut (dice.roll(count))).unwrap();
                    if !matches!(to.tag, "input" | "textarea" | "a" | "p" | "button") {
                        let at = dice.roll(to.children.len() + 1);
                        to.children.insert(at, node(dice, 1));
                    }
                }
                4 => {
                    let to = body.at(&mut (dice.roll(count))).unwrap();
                    if !to.children.is_empty() {
                        to.children.remove(dice.roll(to.children.len()));
                    }
                }
                5 => {
                    let to = body.at(&mut (dice.roll(count))).unwrap();
                    let new = node(dice, 0);
                    (to.attributes, to.text) = (new.attributes, new.text);
                }
                _ => width = 1300.0 - width,
            }
            let html = page(&body);
            let (fresh, _) = compiled(&html, &rules, width, None);
            let (partial, kept) = compiled(&html, &rules, width, Some(Some(data.clone())));
            assert_eq!(partial, fresh, "seed {seed}, step {step}\n{}\n{html}", rules.join("\n"));
            let (report, new) = kept.unwrap();
            (reused, elements) = (reused + report.reused, elements + report.elements);
            data = new.unwrap_or(data);
        }
    }
    eprintln!("{reused} of {elements} elements kept");
    assert!(reused * 2 > elements, "{reused} of {elements} elements kept");
}

fn sheet() -> Vec<String> {
    [".row { color: red }", ".row a { color: blue }", ".row:nth-child(2n) { width: 1px }", "h1 { margin: 0 }", ".note { width: 3px }"].map(String::from).to_vec()
}

fn rows(count: usize, top: &str) -> String {
    let rows: String = (0..count).map(|i| format!("<div class=row><a href=/{i}>{i}</a></div>")).collect();
    format!("<!DOCTYPE html><html><head></head><body>{top}<h1>t</h1><main>{rows}</main></body></html>")
}

/// How much of a page is matched again for each change a page has.
#[test]
fn only_what_a_change_may_reach_is_matched_again() {
    let load = |html: &str, rules: &[String], data: &[u8]| compiled(html, rules, 800.0, Some(Some(data.to_vec()))).1.unwrap().0;
    let data = compiled(&rows(100, ""), &sheet(), 800.0, Some(None)).1.unwrap().1.unwrap();
    let all = load(&rows(100, ""), &sheet(), &data);
    assert_eq!((all.reused, all.same_rules), (all.elements, true));
    // Another text, a class no rule has, an element above: the others are as they were.
    let changed = load(&rows(100, "<p class=x9f3>new</p>").replace(">7<", ">seven<"), &sheet(), &data);
    assert_eq!((changed.elements - changed.reused, changed.same_rules), (1, true));
    // A rule's declaration: the elements it styles.
    let mut rules = sheet();
    rules[3] = "h1 { margin: 9px }".into();
    let restyled = load(&rows(100, ""), &rules, &data);
    assert_eq!((restyled.elements - restyled.reused, restyled.same_rules), (1, false));
    // A rule added: the elements it matches.
    rules = sheet();
    rules.insert(0, "main { color: green }".into());
    let added = load(&rows(100, ""), &rules, &data);
    assert_eq!(added.elements - added.reused, 1);
    // One taken out.
    rules.remove(0);
    rules.remove(1);
    let removed = load(&rows(100, ""), &rules, &data);
    assert_eq!(removed.elements - removed.reused, 100);
}

/// A page whose doctype changed since the load before: its classes and ids match in any case, or no longer do.
#[test]
fn nothing_kept_of_a_page_in_quirks_mode_is_taken_in_another() {
    let rules = [".ROW { width: 7px }", "#Top a { width: 8px }", "h1 { margin: 0 }"].map(String::from);
    let page = |doctype: &str| format!("{doctype}<html><head></head><body><div class=row id=top><a>x</a></div><p class=Row>y</p><h1>t</h1></body></html>");
    let fresh = ["", "<!DOCTYPE html>"].map(|doctype| compiled(&page(doctype), &rules, 800.0, Some(None)));
    assert_ne!(fresh[0].0, fresh[1].0);
    for (now, before) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let data = fresh[before].1.as_ref().unwrap().1.clone().unwrap();
        let (records, report) = compiled(&page(["", "<!DOCTYPE html>"][now]), &rules, 800.0, Some(Some(data)));
        assert!(records == fresh[now].0, "{before} then {now}");
        let report = report.unwrap().0;
        assert_eq!((report.reused == report.elements, report.same_rules), (now == before, now == before), "{before} then {now}");
    }
}

/// Whatever is read is this format whole, or nothing.
#[test]
fn what_is_kept_is_read_whole_or_not_at_all() {
    let html = rows(5, "");
    let data = compiled(&html, &sheet(), 800.0, Some(None)).1.unwrap().1.unwrap();
    assert!(Before::decode(&data).is_some());
    for n in 0..data.len() {
        assert!(Before::decode(&data[..n]).is_none(), "cut at {n}");
    }
    let mut more = data.clone();
    more.push(0);
    assert!(Before::decode(&more).is_none());
    let mut other = data.clone();
    other[0] ^= 1;
    assert!(Before::decode(&other).is_none(), "another format");
    // A byte changed anywhere: refused, or read without going out of what it holds (its store refuses it before that).
    let fresh = compiled(&html, &sheet(), 800.0, None).0.len();
    for at in 0..data.len() {
        let mut wrong = data.clone();
        wrong[at] ^= 0x41;
        assert_eq!(compiled(&html, &sheet(), 800.0, Some(Some(wrong))).0.len(), fresh);
    }
}
