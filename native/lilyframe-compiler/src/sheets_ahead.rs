//! A page's style sheets read on other cores as they come: their rules and their selectors, which were most of what
//! opening a page of many rules took before anything of it showed (GitHub's 31 sheets, 2.4 MB). The page's thread asks
//! for the next sheet's file meanwhile, then puts them in the cascade in their order, as if it had read them itself.
//! A sheet whose reading did not start (one core, no threads) or did not end well is read there.
use crate::css_parser::{cuts, parse_piece, parse_source, strip_comments, Rule, Stylesheet};
use crate::selector::{self, ParseError, SelectorList};
use std::cell::RefCell;
use crate::fast::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// A sheet shorter than this is read sooner than handed over.
const WORTH: usize = 8 << 10;
/// The most threads reading at once (the page's own thread and the host's work beside them).
const READERS: usize = 4;
/// A long sheet is read by several at once when some are free, in pieces no shorter than this.
const PIECE: usize = 48 << 10;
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

/// How many threads are reading now, in the whole process.
static READING: AtomicUsize = AtomicUsize::new(0);

/// Some of the threads that may read, theirs until it goes.
struct Taken(usize);

impl Taken {
    /// Up to `most` of those that are free.
    fn up_to(most: usize) -> Taken {
        let mut taken = 0;
        let _ = READING.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
            taken = most.min(most_readers().saturating_sub(now));
            Some(now + taken)
        });
        Taken(taken)
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        READING.fetch_sub(self.0, Ordering::Relaxed);
    }
}

fn read(css: &str) -> Read {
    READING.fetch_add(1, Ordering::Relaxed);
    let _this = Taken(1);
    let others = Taken::up_to((css.len() / PIECE).saturating_sub(1).min(READERS));
    if others.0 > 0
        && let Some(read) = in_pieces(&strip_comments(css), others.0 + 1)
    {
        return read;
    }
    let sheet = parse_source(css);
    let mut selectors = Selectors::default();
    selectors_of(&sheet.rules, &mut selectors);
    Read { sheet, selectors }
}

/// A sheet's text read by `pieces` threads, this one among them; None when it cannot be cut so (`parse_piece`).
fn in_pieces(text: &str, pieces: usize) -> Option<Read> {
    let cuts = cuts(text, pieces);
    if cuts.is_empty() {
        return None;
    }
    let one = |from: usize, to: usize| {
        let rules = parse_piece(text, from, to, cuts.len() + 1)?;
        let mut selectors = Selectors::default();
        selectors_of(&rules, &mut selectors);
        Some((rules, selectors))
    };
    let one = &one;
    let read = std::thread::scope(|scope| {
        let others: Vec<_> = (0..cuts.len())
            .map(|i| {
                let to = cuts.get(i + 1).copied().unwrap_or(text.len());
                let from = cuts[i];
                std::thread::Builder::new().name("style sheet".into()).stack_size(STACK).spawn_scoped(scope, move || one(from, to))
            })
            .collect();
        let first = one(0, cuts[0]);
        let mut all = vec![first];
        all.extend(others.into_iter().map(|piece| piece.ok()?.join().ok()?));
        all
    });
    let mut read = read.into_iter().collect::<Option<Vec<_>>>()?.into_iter();
    let (mut rules, mut selectors) = read.next()?;
    for (more, theirs) in read {
        rules.extend(more);
        selectors.extend(theirs);
    }
    Some(Read { sheet: Stylesheet { rules }, selectors })
}

fn selectors_of(rules: &[Rule], into: &mut Selectors) {
    for rule in rules {
        match rule {
            Rule::Style { selectors, .. } if !selectors.is_empty() => {
                into.insert(selectors.as_ptr() as usize, selector::parse(selectors, false));
            }
            // (A keyframe's selectors are percentages.)
            Rule::Block { name, rules, .. } if !name.ends_with("keyframes") && name != "function" => selectors_of(rules, into),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_sheet_is_read_the_same_by_several() {
        let css: String = (0..4000).map(|i| format!("/* {i} */ .a{i} > b, .c{i}:is(.d,.e){{f:{i}px}}@media (min-width:{i}px){{g{i}{{h:i}}}}\n")).collect();
        let whole = |read: &Read| {
            let mut found = Vec::new();
            fn walk(rules: &[Rule], read: &Read, found: &mut Vec<String>) {
                for rule in rules {
                    match rule {
                        Rule::Style { selectors, .. } => found.push(format!("{:?}", read.selectors[&(selectors.as_ptr() as usize)])),
                        Rule::Block { rules, .. } => walk(rules, read, found),
                        _ => {}
                    }
                }
            }
            walk(&read.sheet.rules, read, &mut found);
            (format!("{:?}", read.sheet.rules), found)
        };
        let sheet = parse_source(&css);
        let mut selectors = Selectors::default();
        selectors_of(&sheet.rules, &mut selectors);
        let alone = whole(&Read { sheet, selectors });
        for pieces in 2..5 {
            assert!(whole(&in_pieces(&strip_comments(&css), pieces).unwrap()) == alone);
        }
        assert!(whole(&read(&css)) == alone);
    }

    #[test]
    fn no_more_threads_are_taken_than_may_read() {
        let taken: Vec<Taken> = (0..8).map(|_| Taken::up_to(3)).collect();
        assert!(taken.iter().map(|t| t.0).sum::<usize>() <= most_readers());
    }
}
