//! A page's style sheets read on other cores as they come: their rules and their selectors, which were most of what
//! opening a page of many rules took before anything of it showed (GitHub's 31 sheets, 2.4 MB). The page's thread asks
//! for the next sheet's file meanwhile, then puts them in the cascade in their order, as if it had read them itself.
//! A sheet whose reading did not start (one core, no threads) or did not end well is read there.
use crate::css_parser::{parse_source, Rule, Stylesheet};
use crate::selector::{self, ParseError, SelectorList};
use std::cell::RefCell;
use crate::fast::HashMap;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// A sheet shorter than this is read sooner than handed over.
const WORTH: usize = 8 << 10;
/// The most threads reading at once (the page's own thread and the host's work beside them).
const READERS: usize = 4;
/// Rules nest and so do their selectors, each to its bound: what the page's own thread has for them.
const STACK: usize = 8 << 20;

/// A sheet's selector lists as they parse, by where each is written (`Rule::Style::selectors`, which stays in place).
pub(crate) type Selectors = HashMap<usize, Result<SelectorList, ParseError>>;

pub(crate) struct Read {
    pub sheet: Stylesheet,
    pub selectors: Selectors,
}

type Job = (Box<str>, Sender<Read>);

struct Ahead {
    jobs: Sender<Job>,
    waiting: Arc<Mutex<Receiver<Job>>>,
    readers: usize,
    /// The sheets handed over, each until the cascade asks for it.
    coming: Vec<(Rc<str>, Receiver<Read>)>,
}

thread_local! {
    static AHEAD: RefCell<Option<Ahead>> = const { RefCell::new(None) };
}

fn most_readers() -> usize {
    static MOST: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| std::thread::available_parallelism().map_or(0, |n| (n.get() - 1).min(READERS)))
}

/// Has `css` read on another core, for the `take` of the same text.
pub(crate) fn begin(css: &Rc<str>) {
    // (A page opened from its archive has them read there.)
    if css.len() < WORTH || most_readers() == 0 || crate::prepared::archive().is_some() {
        return;
    }
    AHEAD.with_borrow_mut(|ahead| {
        let a = ahead.get_or_insert_with(|| {
            let (jobs, waiting) = channel();
            Ahead { jobs, waiting: Arc::new(Mutex::new(waiting)), readers: 0, coming: Vec::new() }
        });
        if a.readers < most_readers() {
            let waiting = a.waiting.clone();
            // (Each ends once the page's sheets are all in: their sender goes, `end`.)
            let read_on = move || loop {
                let job = waiting.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((css, answer)) = job else { return };
                let _ = answer.send(read(&css));
            };
            a.readers += std::thread::Builder::new().name("style sheets".into()).stack_size(STACK).spawn(read_on).is_ok() as usize;
        }
        if a.readers > 0 {
            let (answer, read) = channel();
            if a.jobs.send((Box::from(&**css), answer)).is_ok() {
                a.coming.push((css.clone(), read));
            }
        }
    });
}

/// `css` as another core read it; None: it was not handed over, or not read to its end.
pub(crate) fn take(css: &str) -> Option<Read> {
    let read = AHEAD.with_borrow_mut(|ahead| {
        let coming = &mut ahead.as_mut()?.coming;
        let at = coming.iter().position(|(text, _)| std::ptr::eq(&**text, css))?;
        Some(coming.remove(at).1)
    })?;
    read.recv().ok()
}

/// The page's sheets are in its cascade: the threads end, once what they still read is read.
pub(crate) fn end() {
    AHEAD.with_borrow_mut(|ahead| *ahead = None);
}

fn read(css: &str) -> Read {
    let sheet = parse_source(css);
    let mut selectors = Selectors::default();
    selectors_of(&sheet.rules, &mut selectors);
    Read { sheet, selectors }
}

fn selectors_of(rules: &[Rule], into: &mut Selectors) {
    for rule in rules {
        match rule {
            Rule::Style { selectors, .. } if !selectors.is_empty() => {
                into.insert(selectors.as_ptr() as usize, selector::parse(selectors, false));
            }
            // (A keyframe's selectors are percentages.)
            Rule::Block { name, rules, .. } if !name.ends_with("keyframes") => selectors_of(rules, into),
            _ => {}
        }
    }
}
