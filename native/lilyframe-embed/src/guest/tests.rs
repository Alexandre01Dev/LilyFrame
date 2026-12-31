//! The page's side of what a site is given, without a page: the test says what it says, and looks at what it is sent.

use std::ffi::{c_char, c_void};

use super::*;
use crate::bound::{AppFn, Reply};
use crate::picture::Format;
use crate::view::{self, Options};

const SITE: &str = "https://a.example";

/// A view, and a page of SITE's in it.
struct Page {
    shared: Arc<Shared>,
    guest: Guest,
    site: Site,
    lines: i64,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = view::destroy(self.shared.id);
    }
}

impl Page {
    /// It is there, `bound` from its start, and ready to be spoken to.
    fn new(bound: bool) -> Page {
        let options = Options {
            threaded: false,
            transparent: false,
            scripts: true,
            dark: false,
            format: Format::Bgra,
            grants: 0,
            max_fps: 60,
            draw_threads: 1,
            watch: false,
            width: 10,
            height: 10,
            scale: 1.0,
        };
        let id = view::create(options, None, std::ptr::null_mut()).expect("a view");
        let shared = view::find(id).expect("it");
        {
            let mut s = shared.state();
            (s.progress.asked, s.bound.epoch) = (1, 1);
        }
        let site = Site::of_nobody(id);
        let mut page = Page { shared, guest: Guest::default(), site, lines: 0 };
        page.shows(1, bound);
        page.site.is_ready();
        page
    }

    fn shows(&mut self, number: u64, bound: bool) {
        self.site.shows(number);
        let came = Came { address: format!("{SITE}/{number}"), sound: true, bound };
        self.guest.came(&self.shared, &self.site, &came, number, 1);
    }

    fn allows(&self, functions: Option<&str>, values: &str) {
        self.shared.allow(SITE, functions, values).expect("allowed");
    }

    fn says(&mut self, line: &str) {
        self.lines += 1;
        self.site.says(self.lines, line);
    }

    /// The view's turn, as `page::Runner` takes it: what its page is sent.
    fn turn(&mut self) -> Vec<String> {
        let (commands, _) = self.shared.take_commands(false, false);
        let (mut told, mut hearing) = (Vec::new(), Hearing::new());
        for command in commands {
            self.guest.takes(&self.shared, &self.site, command, &mut told);
        }
        for _ in 0..2 {
            self.guest.hear(&self.shared, &mut self.site, &mut hearing);
            self.guest.speak(&self.shared, &mut self.site, &mut told);
        }
        self.shared.state().keeps(self.guest.waits());
        self.site.is_sent()
    }

    /// Turns until all it said is heard: what its page is sent.
    fn turns(&mut self) -> Vec<String> {
        let mut words = self.turn();
        while self.site.has_words() {
            words.extend(self.turn());
        }
        words
    }

    /// What the application finds.
    fn events(&self) -> Vec<(EventKind, i32, String)> {
        std::iter::from_fn(|| self.shared.poll(|e| ((e.kind, e.value, e.text.clone()), true)).ok()).collect()
    }
}

/// One of its words as it is sent: "lf:set", and its parts.
fn sent(word: &str) -> (&str, &str) {
    let word = word.strip_prefix("{\"t\":\"lfe\",\"c\":\"").and_then(|w| w.strip_suffix('}')).expect("a word");
    word.split_once("\",\"p\":").expect("its parts")
}

/// The calls `words` answer, by the page's numbers; `refused`: or refuse.
fn answers(words: &[String], refused: bool) -> Vec<u32> {
    let all =
        words.iter().map(|w| sent(w)).filter(|(channel, parts)| *channel == "lf:answer" && parts.contains("null,\"") == refused);
    all.filter_map(|(_, parts)| numbered(parts)).collect()
}

/// `context`: how many times it ran.
unsafe extern "C" fn counts(context: *mut c_void, _: *const c_char, _: *const c_char, _: u32, reply: *mut Reply) {
    // SAFETY: the counter the test keeps for as long as its view, and the reply the library gives.
    let (ran, reply) = unsafe { (&*context.cast::<std::cell::Cell<usize>>(), &mut *reply) };
    ran.set(ran.get() + 1);
    reply.give(Ok("1")).expect("one answer");
}

/// `context`: the view, one of whose values it sets before it answers.
unsafe extern "C" fn sets(context: *mut c_void, _: *const c_char, _: *const c_char, _: u32, reply: *mut Reply) {
    // SAFETY: the view's number, and the reply the library gives.
    let (view, reply) = unsafe { (*context.cast::<u64>(), &mut *reply) };
    view::find(view).and_then(|v| v.set("v", "2")).expect("set");
    reply.give(Ok("1")).expect("one answer");
}

fn defines<T>(page: &Page, name: &str, function: AppFn, context: &T) {
    page.shared.define(name, Some((function, std::ptr::from_ref(context) as usize))).expect("defined");
}

#[test]
fn what_is_taken_back_is_heard_no_more() {
    let mut page = Page::new(true);
    page.allows(Some("f g"), "v w");
    for line in ["lf:app [\"f\",[],1]", "lf:app [\"g\",[],2]", "lf:value [\"v\",1]", "lf:value [\"w\",2]", "\"hello\""] {
        page.says(line);
    }
    page.turn();
    // What nobody took yet goes with the right to say it; a call is refused, the rest stays.
    page.allows(Some("g"), "w");
    let words = page.turn();
    assert_eq!((answers(&words, true), answers(&words, false)), (vec![1], vec![]));
    let stays =
        [(EventKind::Called, 2, "g=[]".into()), (EventKind::Value, 0, "w=2".into()), (EventKind::Message, 0, "\"hello\"".into())];
    assert_eq!(page.events(), stays);
    assert!(page.shared.get("v", |_| Ok(())).is_err() && page.shared.get("w", |v| Ok(v == "2")).is_ok_and(|same| same));
    // At the last moment: whoever asks, the function is looked for as things are then.
    let ran = std::cell::Cell::new(0usize);
    defines(&page, "g", counts, &ran);
    assert_eq!(page.shared.called(Caller::Site, "g", "[]", Some(3)), Called::Answered(Ok("1".into())));
    page.says("lf:app [\"g\",[],4]");
    page.says("lf:value [\"w\",3]");
    page.says("\"late\"");
    page.allows(None, "");
    assert_eq!(page.shared.called(Caller::Site, "g", "[]", Some(3)), Called::Refused(NOTHING_NOW.to_owned()));
    let words = page.turn();
    assert_eq!((answers(&words, true), ran.get(), page.events()), (vec![4], 1, vec![]));
    assert!(page.shared.get("w", |_| Ok(())).is_err());
}

#[test]
fn a_page_left_is_heard_no_more() {
    // With its process there, and ended meanwhile.
    for ended in [false, true] {
        let mut page = Page::new(true);
        page.allows(Some("f"), "v");
        for line in ["lf:app [\"f\",[],1]", "lf:value [\"v\",1]", "\"hello\""] {
            page.says(line);
        }
        page.turn();
        if ended {
            page.guest.ended(&page.shared);
        }
        page.says("\"late\"");
        page.shared.load(view::Source::Html(String::new()), None).expect("a page");
        page.guest.hear(&page.shared, &mut page.site, &mut Hearing::new());
        assert_eq!(page.events(), [], "{ended}");
        assert!(matches!(page.shared.called(Caller::Site, "f", "[]", None), Called::Refused(_)));
    }
}

#[test]
fn the_object_a_page_has_comes_before_what_is_for_it() {
    let mut page = Page::new(false);
    page.shared.set("v", "1").expect("set");
    // Given, taken back and given again before the page takes anything.
    page.shows(2, false);
    for functions in [Some(""), None, Some("")] {
        page.allows(functions, "v");
        assert_eq!(page.turn(), Vec::<String>::new());
    }
    page.shared.post("7".into()).expect("posted");
    page.site.is_ready();
    page.shared.state().bound.known = Known::Document(2, SITE.into());
    page.shared.post("8".into()).expect("posted");
    let words = page.turn();
    let words: Vec<_> = words.iter().map(|w| sent(w)).collect();
    assert_eq!(words, [("lf:bind", "[]"), ("lf:set", "[\"v\",1]"), ("lf:message", "[8]")]);
    // Once is enough.
    page.allows(None, "");
    page.turn();
    page.allows(Some(""), "");
    assert_eq!(page.turn(), Vec::<String>::new());
}

#[test]
fn a_value_goes_to_the_page_there() {
    let mut page = Page::new(true);
    page.allows(Some(""), "v");
    page.shows(2, true);
    page.shared.set("v", "1").expect("set");
    page.turn();
    // (Page 2 was never ready: its value waits, and goes with it.)
    page.shows(3, true);
    page.shared.set("v", "2").expect("set");
    page.site.is_ready();
    let words = page.turn();
    assert_eq!(words.last().map(|w| sent(w)), Some(("lf:set", "[\"v\",2]")));
    assert!(page.guest.is_idle());
}

#[test]
fn a_page_that_takes_nothing_holds_nobody() {
    let mut page = Page::new(true);
    let ran = std::cell::Cell::new(0usize);
    defines(&page, "f", counts, &ran);
    page.allows(Some("f"), "");
    let mut asked = 0;
    let mut turns = |page: &mut Page, count: usize| {
        let mut words = Vec::new();
        for _ in 0..count {
            for _ in 0..200 {
                asked += 1;
                page.says(&format!("lf:app [\"f\",[],{asked}]"));
            }
            words.extend(page.turn());
        }
        words
    };
    let first = answers(&turns(&mut page, 30), false).len();
    // (1024 are sent, among them that its lines were heard; 1024 wait; then its lines do.)
    let most = ran.get();
    assert!((900..=1024).contains(&first) && (1900..=2400).contains(&most), "{first} sent, {most} run");
    assert_eq!(answers(&turns(&mut page, 10), false).len() + ran.get(), most);
    // The application said none of that: what it asks is not refused for it.
    assert_eq!(page.guest.waits(), Much::default());
    page.shared.state().bound.known = Known::Document(1, SITE.into());
    while page.shared.post("1".into()).is_ok() {}
    page.turn();
    assert!(page.shared.post("1".into()).is_err());
    assert!(page.shared.go(Way::Back).is_err_and(|e| e.status == Status::Nothing));
    page.shared.load(view::Source::Html(String::new()), None).expect("another page");
    page.shared.send(Command::Visible(false)).expect("hidden");
    // (Also when the turn of the page left ends after that.)
    page.shared.state().keeps(page.guest.waits());
    page.shared.post("2".into()).expect("posted to the next page");
}

#[test]
fn what_a_page_takes_makes_room_whatever_it_said_before() {
    let mut page = Page::new(true);
    let ran = std::cell::Cell::new(0usize);
    defines(&page, "f", counts, &ran);
    page.allows(Some("f"), "");
    let (mut asked, mut answered, mut words) = (0, Vec::new(), Vec::new());
    // It takes nothing until its lines wait for that; then what it was sent, turn after turn.
    for round in 0..100 {
        for _ in 0..if round < 40 { 200 } else { 0 } {
            asked += 1;
            page.says(&format!("lf:app [\"f\",[],{asked}]"));
        }
        if round >= 40 {
            page.site.took(words.len());
            words.clear();
        }
        words.extend(page.turn());
        if round >= 39 {
            answered.extend(answers(&words, false));
        }
    }
    // (Of its lines, 1024 wait and more are lost: a page's own runtime sends no more.)
    assert!(ran.get() > 2500 && answered.len() == ran.get(), "{} run, {} answered", ran.get(), answered.len());
    assert!(answered.is_sorted() && page.guest.is_idle());
}

#[test]
fn a_call_refused_waits_for_room() {
    let mut page = Page::new(true);
    let ran = std::cell::Cell::new(0usize);
    defines(&page, "f", counts, &ran);
    page.allows(Some("f"), "");
    let mut words = Vec::new();
    for ask in 1..=1500 {
        page.says(&format!("lf:app [\"f\",[],{ask}]"));
        if ask % 100 == 0 {
            words.extend(page.turns());
        }
    }
    page.allows(None, "");
    for ask in 1501..=1510 {
        page.says(&format!("lf:app [\"f\",[],{ask}]"));
    }
    words.extend(page.turns());
    let first = answers(&words, false).len();
    assert!(first < 1100 && answers(&words, true).is_empty());
    page.site.took(words.len());
    words.extend(page.turn());
    let mut all = [answers(&words, false), answers(&words, true)].concat();
    all.sort_unstable();
    assert_eq!((all, ran.get()), ((1..=1510).collect::<Vec<_>>(), 1500));
}

#[test]
fn calls_that_are_refused_leave_the_application_its_place() {
    let mut page = Page::new(true);
    page.allows(Some(""), "v");
    // (Another page is being built: what the application says waits for it, and the one there is heard meanwhile.)
    page.shared.set("v", "1").expect("set");
    let (mut refused, mut words) = (0, 0);
    for ask in 1..=5000 {
        page.says(&format!("lf:app [\"f\",[],{ask}]"));
        if ask % 100 == 0 {
            while page.site.has_words() {
                page.guest.hear(&page.shared, &mut page.site, &mut Hearing::new());
                page.guest.speak(&page.shared, &mut page.site, &mut Vec::new());
            }
            let sent = page.site.is_sent();
            (refused, words) = (refused + answers(&sent, true).len(), words + sent.len());
            page.site.took(words);
        }
    }
    assert_eq!(refused, 5000);
    page.shared.set("w", "1").expect("there is room for what the application says");
}

#[test]
fn a_page_of_its_own_keeps_so_much() {
    let kept = |page: &Page, name: &str| page.shared.state().bound.value(name).is_some();
    // By the word that it begins, and by what it writes: so many, and so much, their names too.
    for channel in ["lf:ready", "lf:value"] {
        let page = Page::new(false);
        let says = |name: &str| {
            let line = if channel == "lf:ready" { format!("{{\"values\":{{\"{name}\":1}}}}") } else { format!("[\"{name}\",1]") };
            page.shared.spoken(1, channel, &line);
        };
        let large: Vec<_> = (0..30).map(|n| format!("{n}{}", "x".repeat(3 << 20))).collect();
        large.iter().for_each(|name| says(name));
        assert_eq!(large.iter().filter(|name| kept(&page, name)).count(), 21, "{channel}");
        (0..5000).for_each(|n| says(&format!("v{n}")));
        assert_eq!((0..5000).filter(|n| kept(&page, &format!("v{n}"))).count(), 4096 - 21, "{channel}");
    }
}

#[test]
fn one_turn_hears_so_much() {
    let mut page = Page::new(true);
    page.allows(Some(""), "");
    (0..1000).for_each(|n| page.says(&n.to_string()));
    let mut hearing = Hearing::new();
    assert!(page.guest.hear(&page.shared, &mut page.site, &mut hearing));
    // (Nothing more in this one, but there is for the next.)
    assert!(page.guest.hear(&page.shared, &mut page.site, &mut hearing));
    let heard = page.events().len();
    assert!(heard > 0 && heard <= LINES, "{heard}");
    while page.guest.hear(&page.shared, &mut page.site, &mut Hearing::new()) {}
    assert_eq!(page.events().len() + heard, 1000);
}

#[test]
fn an_answer_comes_after_what_its_function_set() {
    let mut page = Page::new(true);
    let view = page.shared.id;
    defines(&page, "f", sets, &view);
    page.allows(Some("f"), "v");
    page.says("lf:app [\"f\",[],1]");
    let words = [page.turn(), page.turn()].concat();
    let of_both: Vec<_> = words.iter().map(|w| sent(w)).filter(|(channel, _)| *channel != "lf:took").collect();
    assert_eq!(of_both, [("lf:set", "[\"v\",2]"), ("lf:answer", "[1,1]")]);
}

#[test]
fn a_call_nobody_is_told_of_is_answered() {
    let mut page = Page::new(true);
    page.allows(Some("f"), "");
    while page.shared.state().tell(Event::text(EventKind::Message, "1")) {}
    page.says("lf:app [\"f\",[],1]");
    assert_eq!(answers(&page.turn(), true), [1]);
    while page.shared.poll(|_| ((), true)).is_ok() {}
    // Of those it is told of, so many wait.
    let mut words = Vec::new();
    for ask in 1..=1200 {
        page.says(&format!("lf:app [\"f\",[],{ask}]"));
        if ask % 100 == 0 {
            words.extend(page.turns());
        }
    }
    let told = page.events().iter().filter(|(kind, ..)| *kind == EventKind::Called).count();
    assert_eq!((told, answers(&words, true).len()), (1024, 176));
}
