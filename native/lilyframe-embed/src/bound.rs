//! What the application and its page share: values either may set, functions each calls of the other's, the styles the
//! application changes. The application's side is here, for any thread; the page's side is its bridge (made by
//! `frog embed`) or `js/bound.js`, which speak on channels named `lf:…` (Froglet's Docs/froglet/embed.md).

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::{c_char, c_void};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::describe::{Description, unknown};
use crate::error::{Answer, Failure, Status};
use crate::guest::{Known, NOTHING_NOW, There, not_given};
use crate::json;
use crate::said::{Line, shown};
use crate::view::{self, Command, Event, EventKind, Much, Shared, State, not_from_wake, this_thread};
use crate::web::Ways;
use crate::web::allow::{Allowed, Given};

/// The most values, calls whose answer is not taken, and questions of the page's not answered, of a site's.
pub const MAX_VALUES: usize = 4096;
const MAX_CALLS: usize = 4096;
const MAX_ASKS: usize = 4096;
const MAX_ASKS_OF_A_SITE: usize = 1024;
/// What a page of the application's own says while another is asked for, and its questions then: past that, it is lost.
const MOST_HELD: Much = Much { count: 4096, bytes: 8 << 20 };
const MAX_LEFT: usize = 1 << 16;
/// What an own page writes, all its values together; those shorter than `SHORT` are not counted.
const MOST_WRITTEN: usize = 64 << 20;
const SHORT: usize = 4096;

/// A function of the application's (the header's lfe_function).
pub type AppFn = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u32, *mut Reply);

/// A call into the page.
struct Call {
    /// The last load asked for when it was made.
    load: u64,
    /// The page it was given to (`Bound::speaker`), whose answer it takes; 0: none yet.
    given: u64,
    how: How,
}

/// How it went.
enum How {
    Waiting,
    /// The same, and nobody waits for its answer: only its failure is told.
    Unwanted,
    Done(Result<String, String>),
}

/// A value, in JSON.
struct Kept {
    json: String,
    /// The application set it or the page changed it: it is not what the page starts with.
    touched: bool,
    /// The last load asked for when the application set it; 0: the page said it.
    set: u64,
}

/// Why a call has no answer when its page is gone.
pub const UNANSWERED: &str = "the page was replaced before it answered";
const TOO_LARGE: &str = "those a page writes have 64 MB at most, their names too";

fn too_many() -> String {
    format!("a page has {MAX_VALUES} at most")
}

fn not_kept(name: &str, why: &str) -> String {
    format!("the page wrote the value {}, which is not kept: {why}", shown(name))
}

/// What the application knows of a page: of the last one asked for, and of the one there until that one has come.
#[derive(Default)]
struct Facts {
    /// The load that opens it.
    load: u64,
    /// It is Froglet's: its description comes with its first build, when it has none yet.
    froglet: bool,
    description: Option<Arc<Description>>,
    /// The last value of each name.
    values: BTreeMap<String, Kept>,
    /// The styles the application gave, by the names it knows them by, and the last load asked for then.
    styles: BTreeMap<String, (String, u64)>,
    /// The values it changed while another page was asked for, which the application was not told of.
    untold: BTreeSet<String>,
}

impl Facts {
    /// Whether the page may write this too. Err: why not.
    fn has_room(&self, name: &str, json: &str) -> Result<(), String> {
        if self.values.len() >= MAX_VALUES && !self.values.contains_key(name) {
            return Err(too_many());
        }
        let written = self.values.iter().filter(|(n, k)| *n != name && k.set == 0);
        let others = || written.map(|(n, k)| n.len() + k.json.len()).sum::<usize>();
        if name.len() + json.len() >= SHORT && others() + name.len() + json.len() > MOST_WRITTEN {
            return Err(TOO_LARGE.to_owned());
        }
        Ok(())
    }

    /// The page changed a value. False: that is the one it had. Err: it is not kept, and why.
    fn takes(&mut self, name: &str, json: &str) -> Result<bool, String> {
        self.has_room(name, json)?;
        let before = self.values.insert(name.to_owned(), Kept { json: json.to_owned(), touched: true, set: 0 });
        Ok(before.is_none_or(|kept| kept.json != json))
    }

    /// The page of `other` does not come, and this one is there: what the application set for that one was given to this one.
    fn takes_over(&mut self, other: Facts) {
        let own = self.description.clone();
        for (name, kept) in other.values.into_iter().filter(|(_, kept)| kept.set != 0) {
            // (What it does not take, it says itself, and keeps what it had.)
            if fits(own.as_deref(), &name, &kept.json).is_ok()
                && (self.values.len() < MAX_VALUES || self.values.contains_key(&name))
            {
                self.untold.remove(&name);
                self.values.insert(name, kept);
            }
        }
        for (name, (value, set)) in other.styles {
            if value.is_empty() {
                self.styles.remove(&name);
            } else if name.starts_with("--") || own.as_ref().is_none_or(|d| d.styles.contains_key(&name)) {
                self.styles.insert(name, (value, set));
            }
        }
    }

    /// The page is loaded again by the load `load`, as `description` now says it is: the values and the styles to give it
    /// back, and what is said of those that cannot be kept. The others start as the new page says.
    fn again(&mut self, load: u64, description: Option<Arc<Description>>) -> Again {
        let Again { mut styles, mut lost, .. } = Again::default();
        if std::mem::replace(&mut self.load, load) != load {
            // (Another page was there meanwhile, for this one did not come at first: it has what was set since it was asked for.)
            self.values.retain(|_, kept| kept.set >= load);
            self.styles.retain(|_, (_, set)| *set >= load);
        }
        self.styles.retain(|_, (value, _)| !value.is_empty());
        self.values.retain(|name, kept| {
            let fits = fits(description.as_deref(), name, &kept.json);
            if let Err(why) = &fits
                && kept.touched
            {
                lost.push(format!("a value was not kept: {why}"));
            }
            kept.touched && fits.is_ok()
        });
        self.styles.retain(|name, (value, _)| {
            let property = match description.as_deref() {
                _ if name.starts_with("--") => Some(name),
                Some(d) => d.styles.get(name).and_then(Option::as_ref),
                None => None,
            };
            match property {
                Some(property) => styles.push((property.clone(), value.clone())),
                None => lost.push(format!("a style was not kept: the page has no {name} to change any more")),
            }
            property.is_some()
        });
        self.untold.retain(|name| self.values.contains_key(name));
        self.description = description;
        let values = self.values.iter().map(|(n, k)| (n.clone(), k.json.clone())).collect();
        Again { values, styles, lost, changed: Vec::new() }
    }
}

/// Whether a page that is as `description` says it is takes the value `json` for `name`.
fn fits(description: Option<&Description>, name: &str, json: &str) -> Result<(), String> {
    let Some(d) = description else { return Ok(()) };
    let wanted = d.values.get(name).ok_or_else(|| format!("the page has no value {name} any more"))?;
    d.check(json, wanted, name)
}

/// What a page says of its values while it is being opened: it is so once the page is there.
#[derive(Default)]
struct Begun {
    load: u64,
    /// The last JSON of each name, and whether the page changed it since it began.
    values: BTreeMap<String, (String, bool)>,
    bytes: usize,
    /// The first that is not kept, and why.
    lost: Option<String>,
}

impl Begun {
    /// `changed`: by the page; else what it says it begins with, where it changed nothing.
    fn takes(&mut self, name: String, json: String, changed: bool) {
        let (before, bytes) = (self.values.get(&name).map(|(json, _)| name.len() + json.len()), name.len() + json.len());
        let is_new = before.is_none();
        if !changed && !is_new {
            return;
        }
        let bytes = self.bytes - before.unwrap_or_default() + bytes;
        let too_much = if is_new && self.values.len() >= MAX_VALUES {
            Some(too_many())
        } else {
            (bytes > MOST_WRITTEN).then(|| TOO_LARGE.to_owned())
        };
        if let Some(why) = too_much {
            self.lost.get_or_insert_with(|| not_kept(&name, &why));
            return;
        }
        self.bytes = bytes;
        self.values.insert(name, (json, changed));
    }
}

/// What a page that is loaded again is given back, and what is said of what it cannot take.
#[derive(Default)]
pub struct Again {
    /// Names and their JSON.
    pub values: Vec<(String, String)>,
    /// Custom properties and their CSS values.
    pub styles: Vec<(String, String)>,
    pub lost: Vec<String>,
    /// The values it changed itself as it opened, for the application.
    pub changed: Vec<(String, String)>,
}

/// What a page of the application's own said while another was asked for.
pub enum Word {
    /// Its bridge's, by its channel and its payload.
    Line(String, String),
    Told(Event),
}

impl Word {
    fn bytes(&self) -> usize {
        match self {
            Word::Line(channel, payload) => channel.len() + payload.len(),
            Word::Told(event) => event.text.len(),
        }
    }
}

/// What a page that goes on, for the one asked for did not come, is told and tells.
#[derive(Default)]
pub struct Stays {
    /// Its questions that nobody answers any more, by its own numbers.
    pub asked: Vec<u32>,
    /// The values it changed meanwhile, and their JSON.
    pub values: Vec<(String, String)>,
    /// What else it said meanwhile, in order, and whether some of it is lost.
    pub said: Vec<Word>,
    pub lost: bool,
}

/// Who calls a function of the application's: the page of its own this load opened, or the page of the web there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Caller {
    Own(u64),
    /// The same, and it stands still until it has the answer: also while another page is asked for, which may not come.
    Now(u64),
    Site,
}

/// What became of such a call.
#[derive(Debug, PartialEq)]
pub enum Called {
    Answered(Result<String, String>),
    /// lfe_view_answer gives its answer, or nobody waits for one.
    Told,
    /// The page may not call it, and why.
    Refused(String),
}

/// A function of the application's that runs, called by the page.
pub struct Running {
    name: String,
    pub site: bool,
    thread: u64,
}

/// A question of a page's, which waits for the application's answer.
struct Question {
    /// The page that asked it (`Bound::speaker`), and its own number for it.
    page: u64,
    ask: u32,
    /// The function a page of the web called.
    of_a_site: Option<String>,
}

#[derive(Default)]
pub struct Bound {
    /// The last page load asked for: what the page of an earlier one still says is nothing to the application any more.
    pub epoch: u64,
    /// The load of the page that is still there because none asked for since came: that one is heard.
    stayed: u64,
    /// What it knows of the page that is heard; and of those asked for before the last one, until that one has come or has not.
    now: Facts,
    before: Vec<Facts>,
    /// The page that is being opened now.
    begun: Option<Begun>,
    /// The page that runs, by its number: another load, or the same page loaded again, has another. A question is of the page
    /// that asked it, and so is its answer: each page counts its questions from 1.
    pub speaker: u64,
    calls: HashMap<u32, Call>,
    /// The page's questions, by the number the application has.
    asks: HashMap<u32, Question>,
    /// Those the page there had when another was asked for, `(page, its own number)`: refused if that one does not come.
    left: Vec<(u64, u32)>,
    /// What the page there says while another is asked for, by its number: told if that one does not come.
    held: Vec<(u64, Word)>,
    held_bytes: usize,
    held_lost: Option<u64>,
    /// The page that is there, or that stayed: the load that opened it, and its number when it is one of the application's own.
    is_there: (u64, u64),
    next: u32,
    functions: HashMap<String, (AppFn, usize)>,
    running: Option<Running>,
    /// What the application gives sites of the web, and how often that changed (`guest`).
    pub allowed: Allowed,
    pub allows: u64,
    /// The document of the web there, and the page the application speaks to.
    pub there: Option<There>,
    pub known: Known,
    /// The last document whose address the application took.
    pub addressed: u64,
    /// `web::Site::ways`, and what was asked since.
    pub ways: Ways,
}

impl Bound {
    fn number(&mut self) -> u32 {
        // (Never 0, which is no number, and never negative in an event's value.)
        self.next = if self.next >= 0x7FFF_FFFE { 1 } else { self.next + 1 };
        self.next
    }

    /// A call begins: the number of its answer.
    pub fn numbered(&mut self, wanted: bool) -> Answer<u32> {
        if self.calls.len() >= MAX_CALLS {
            return Err(Failure::new(Status::TooMany, "too many calls whose answers are not taken (lfe_view_result)"));
        }
        let number = self.number();
        let how = if wanted { How::Waiting } else { How::Unwanted };
        self.calls.insert(number, Call { load: self.epoch, given: 0, how });
        Ok(number)
    }

    /// The call `number` is given to the page there: it is this one's to answer, and no other's.
    pub fn gives(&mut self, number: u32) {
        if let Some(call) = self.calls.get_mut(&number) {
            call.given = self.speaker;
        }
    }

    /// Whether the page that speaks was given the call `number`.
    fn is_given(&self, number: u32) -> bool {
        self.calls.get(&number).is_some_and(|call| call.given == self.speaker)
    }

    /// It was not asked after all.
    pub fn unnumbered(&mut self, number: u32) {
        self.calls.remove(&number);
    }

    /// The value of the page the application speaks with.
    pub fn value(&self, name: &str) -> Option<&str> {
        // (One that begins may ask for something of the application's, which looks at what it has.)
        let begun = self.begun.as_ref().filter(|begun| self.hears(begun.load)).and_then(|begun| begun.values.get(name));
        begun.map(|(json, _)| json.as_str()).or_else(|| Some(self.now.values.get(name)?.json.as_str()))
    }

    /// The application's value for the page of the load `load`.
    pub fn value_of(&self, load: u64, name: &str) -> Option<&str> {
        let facts = if self.hears(load) { &self.now } else { self.before.iter().find(|facts| facts.load == load)? };
        facts.values.get(name).map(|kept| kept.json.as_str())
    }

    /// What is known of the page of the load `load`, when it is there or asked for.
    fn facts(&mut self, load: u64) -> Option<&mut Facts> {
        if self.hears(load) { Some(&mut self.now) } else { self.before.iter_mut().find(|facts| facts.load == load) }
    }

    /// A question of the page there, `ask` its own number for it: the application's number.
    fn question(&mut self, ask: u32, by: Caller, function: &str) -> u32 {
        let number = self.number();
        let of_a_site = (by == Caller::Site).then(|| function.to_owned());
        self.asks.insert(number, Question { page: self.speaker, ask, of_a_site });
        number
    }

    /// The page of the application's own that the load `load` opened says something: while another page is asked for, it waits
    /// for that one not to come. Some: the page is heard now, and this is told.
    pub fn holds(&mut self, load: u64, word: Word) -> Option<Word> {
        if self.hears(load) {
            return Some(word);
        }
        if self.held.len() < MOST_HELD.count && self.held_bytes + word.bytes() <= MOST_HELD.bytes {
            self.held_bytes += word.bytes();
            self.held.push((self.speaker, word));
            return None;
        }
        self.held_lost = Some(self.speaker);
        // (Who waits for an answer is told that there is none.)
        if let Word::Line(channel, payload) = &word
            && let Some(Line::Call { ask: Some(ask), .. } | Line::Refused { ask: Some(ask), .. }) = Line::of(channel, payload)
            && self.left.len() < MAX_LEFT
        {
            self.left.push((self.speaker, ask));
        }
        None
    }

    /// The page there, which said this while another was asked for, is loaded again: it says it as the one numbered `speaker`
    /// now. A question of its own nobody waits for any more.
    fn says_again(&mut self, page: u64) {
        let speaker = self.speaker;
        let mut is_lost = self.held_lost == Some(page);
        self.held.retain_mut(|(of, word)| {
            if *of != page {
                return true;
            }
            let asks = matches!(word, Word::Line(channel, payload)
                if matches!(Line::of(channel, payload), Some(Line::Call { ask: Some(_), .. } | Line::Refused { ask: Some(_), .. })));
            is_lost |= asks;
            *of = speaker;
            !asks
        });
        if is_lost {
            self.held_lost = Some(speaker);
        }
    }

    /// Lets go of what pages said that are not the one numbered `page`.
    fn lets_go(&mut self, page: u64) {
        self.held.retain(|(of, _)| *of == page);
        self.held_bytes = self.held.iter().map(|(_, word)| word.bytes()).sum();
        self.held_lost = self.held_lost.filter(|of| *of == page);
        self.left.retain(|(of, _)| *of == page);
        self.asks.retain(|_, asked| asked.page == page);
    }

    /// Another page is being opened, numbered `page`, by the load `load`: what asks the application from now on is that one.
    pub fn begins(&mut self, page: u64, load: u64) {
        (self.speaker, self.begun) = (page, Some(Begun { load, ..Begun::default() }));
    }

    /// The page being opened is the one numbered `page`; or it does not open, and `page` is the one that was there before it.
    pub fn begun(&mut self, page: u64, opened: bool) {
        self.speaker = page;
        if !opened {
            self.begun = None;
            self.lets_go(page);
        }
    }

    /// The question `number` is not the application's to answer any more: the page that asked it, and the page's number.
    pub fn take_question(&mut self, number: u32) -> Option<(u64, u32)> {
        self.asks.remove(&number).map(|q| (q.page, q.ask))
    }

    /// What the application gives the page of the web there, now. None: nothing, or that page is heard no more.
    pub fn given(&self) -> Option<Arc<Given>> {
        let there = self.there.as_ref().filter(|t| t.sound && self.hears(t.epoch))?;
        self.allowed.of(&there.origin)
    }

    /// Whether the page may call the application's function `name` now; else why not.
    fn may_call(&self, by: Caller, name: &str) -> Result<(), String> {
        match by {
            Caller::Own(load) if self.hears(load) => Ok(()),
            Caller::Now(load) if self.hears(load) || self.before.iter().any(|facts| facts.load == load) => Ok(()),
            Caller::Own(_) | Caller::Now(_) => Err("the page was replaced: another was asked for".to_owned()),
            Caller::Site => match self.given() {
                None => Err(NOTHING_NOW.to_owned()),
                Some(given) if given.functions.contains(name) => Ok(()),
                Some(_) => Err(not_given(name)),
            },
        }
    }

    /// Whether a function of the application's runs that is one of `which`, called on another thread than this one.
    pub fn runs(&self, which: impl Fn(&Running) -> bool) -> bool {
        self.running.as_ref().is_some_and(|running| running.thread != this_thread() && which(running))
    }

    /// Whether one runs for the site there that it is not given any more.
    pub fn runs_ungiven(&self) -> bool {
        self.runs(|running| running.site && !self.given().is_some_and(|given| given.functions.contains(&running.name)))
    }

    /// The page that asked them is gone: their numbers are nobody's.
    pub fn forget_questions(&mut self) {
        self.lets_go(0);
    }

    /// Another page is asked for: what is set and known from now on is of that one.
    pub fn renew(&mut self, epoch: u64, froglet: bool, description: Option<Arc<Description>>) {
        let mut now = Facts { load: epoch, froglet, description, ..Facts::default() };
        // (The calls of the one there wait until it is gone, and are told so then. What was set before any page is for the first.)
        if self.epoch == 0 {
            (now.values, now.styles) = (std::mem::take(&mut self.now.values), std::mem::take(&mut self.now.styles));
            now.values.values_mut().for_each(|kept| kept.set = epoch);
            now.styles.values_mut().for_each(|(_, set)| *set = epoch);
            self.calls.values_mut().for_each(|call| call.load = epoch);
            self.now = now;
        } else {
            self.before.push(std::mem::replace(&mut self.now, now));
        }
        (self.epoch, self.stayed) = (epoch, 0);
        self.left.extend(self.asks.drain().map(|(_, asked)| (asked.page, asked.ask)));
    }

    /// The load `load` is taken up, and those before it are over. What was set for those that did not come is the page's that
    /// the load `there` opened, if it is there.
    pub fn takes_up(&mut self, load: u64, there: u64) {
        let is_over = |facts: &Facts| facts.load < load && facts.load != there;
        let (over, before): (Vec<_>, Vec<_>) = std::mem::take(&mut self.before).into_iter().partition(is_over);
        self.before = before;
        if let Some(page) = self.before.iter_mut().find(|facts| facts.load == there) {
            over.into_iter().for_each(|facts| page.takes_over(facts));
        }
    }

    /// The page of the load `load` is there, and speaks (`speaker`): those before it are gone, with what was known of them.
    pub fn arrives(&mut self, load: u64) {
        if load == self.epoch {
            self.stayed = 0;
        }
        self.before.retain(|facts| facts.load >= load);
        self.lets_go(self.speaker);
        self.is_there = (load, self.speaker);
    }

    /// The page of the load `load` is there, as `description` says it is. `again`: it was there before; what it is given back.
    pub fn opens(&mut self, load: u64, description: Option<Arc<Description>>, again: bool) -> Again {
        let (heard, (loaded, page)) = (self.hears(load), self.is_there);
        if again && !heard && loaded == load {
            self.says_again(page);
        }
        // (The one asked for before the last comes after all, its files mended: it has what the page there has.)
        let there = if again && self.facts(load).is_none() {
            self.before.iter().position(|facts| facts.load == loaded).map(|at| self.before.remove(at))
        } else {
            None
        };
        self.arrives(load);
        let begun = self.begun.take().unwrap_or_default();
        let facts = match there {
            Some(there) => {
                self.before.insert(0, there);
                self.before.first_mut()
            }
            None => self.facts(load),
        };
        let Some(facts) = facts else { return Again::default() };
        let mut back = if again {
            facts.again(load, description)
        } else {
            facts.description = description;
            Again::default()
        };
        let mut lost = begun.lost;
        for (name, (json, changed)) in begun.values {
            // (What the application set since it asked for the page is on its way there.)
            if facts.values.contains_key(&name) {
                continue;
            }
            if let Err(why) = facts.has_room(&name, &json) {
                lost.get_or_insert_with(|| not_kept(&name, &why));
                continue;
            }
            if changed && heard {
                back.changed.push((name.clone(), json.clone()));
            } else if changed {
                facts.untold.insert(name.clone());
            }
            facts.values.insert(name, Kept { json, touched: changed, set: 0 });
        }
        back.lost.extend(lost);
        back
    }

    /// None of the pages asked for came: that of the load `there` goes on, as it was; what was set since is for it.
    pub fn stays(&mut self, there: u64) -> Stays {
        let mut values = Vec::new();
        self.stayed = there;
        self.is_there.0 = there;
        self.takes_up(self.epoch, there);
        if let Some(at) = self.before.iter().position(|facts| facts.load == there) {
            let page = self.before.swap_remove(at);
            let failed = std::mem::replace(&mut self.now, page);
            self.now.takes_over(failed);
            for name in std::mem::take(&mut self.now.untold) {
                let json = self.value(&name).map(str::to_owned);
                values.extend(json.map(|json| (name, json)));
            }
        }
        self.before.clear();
        self.lets_go(self.speaker);
        self.held_bytes = 0;
        Stays {
            asked: std::mem::take(&mut self.left).into_iter().map(|(_, ask)| ask).collect(),
            values,
            said: std::mem::take(&mut self.held).into_iter().map(|(_, word)| word).collect(),
            lost: self.held_lost.take().is_some(),
        }
    }

    /// Whether the page the load `load` opened, or is to open, is the one the application speaks with.
    pub fn hears(&self, load: u64) -> bool {
        load == self.epoch || load == self.stayed
    }

    fn description(&self) -> Option<&Description> {
        self.now.description.as_deref()
    }
}

fn checked(answer: Result<(), String>) -> Answer {
    answer.map_err(Failure::argument)
}

/// A name a value, a function or a style may have.
pub fn named(name: &str, what: &str) -> Answer {
    let good = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.' | '-');
    if name.is_empty() || name.len() > 256 || !name.chars().all(good) {
        return Err(Failure::argument(format!("{what} is not a name: letters, digits, _ $ . and -")));
    }
    Ok(())
}

fn compact(text: &str, what: &str) -> Answer<String> {
    json::compact(text).ok_or_else(|| {
        let shown: String = text.chars().take(60).collect();
        Failure::argument(format!("{what} is not JSON: {shown}"))
    })
}

impl Shared {
    // ---- What the application asks. ----

    pub fn set(&self, name: &str, value: &str) -> Answer {
        named(name, "the value's name")?;
        let value = compact(value, name)?;
        {
            let mut s = self.state();
            if let Some(d) = s.bound.description() {
                let wanted = d.values.get(name).ok_or_else(|| Failure::argument(unknown("value", name, d.values.keys())))?;
                checked(d.check(&value, wanted, name))?;
            }
            // (A page of the web that wrote it has its own.)
            let theirs = s.bound.there.as_ref().is_some_and(|t| t.values.contains_key(name));
            let set = s.bound.epoch;
            if !theirs && let Some(kept) = s.bound.now.values.get_mut(name).filter(|k| k.touched && k.json == value) {
                // (The page has it. The one asked for last may come still, once its files are mended: it is set for that one too.)
                kept.set = set;
                return Ok(());
            }
            if s.bound.now.values.len() >= MAX_VALUES && !s.bound.now.values.contains_key(name) {
                return Err(Failure::new(Status::TooMany, format!("a page has at most {MAX_VALUES} values")));
            }
            // (Both at once: the page may change it right after.)
            s.queue(Command::Set { name: name.to_owned(), value: value.clone() })?;
            s.bound.now.values.insert(name.to_owned(), Kept { json: value, touched: true, set });
            if let Some(there) = &mut s.bound.there {
                there.values.remove(name);
            }
        }
        self.nudge();
        Ok(())
    }

    pub fn get<R>(&self, name: &str, f: impl FnOnce(&str) -> Answer<R>) -> Answer<R> {
        let s = self.state();
        let theirs = s.bound.there.as_ref().filter(|t| s.bound.hears(t.epoch)).and_then(|t| t.values.get(name));
        match theirs.map(String::as_str).or_else(|| s.bound.value(name)) {
            Some(value) => f(value),
            None => Err(match s.bound.description() {
                Some(d) if !d.values.contains_key(name) => Failure::argument(unknown("value", name, d.values.keys())),
                _ => Failure::nothing(),
            }),
        }
    }

    pub fn describe<R>(&self, f: impl FnOnce(&str) -> Answer<R>) -> Answer<R> {
        match &self.state().bound.now.description {
            Some(d) => f(&d.text),
            None => Err(Failure::nothing()),
        }
    }

    /// Calls the page's function `name`; the number its answer is taken by, 0 when it is not `wanted`.
    pub fn call(&self, name: &str, arguments: &str, wanted: bool) -> Answer<u32> {
        named(name, "the function's name")?;
        let arguments = compact(arguments, "the arguments")?;
        if !arguments.starts_with('[') {
            return Err(Failure::argument("the arguments are a JSON array"));
        }
        let number = {
            let mut s = self.state();
            if let Some(d) = s.bound.description() {
                checked(d.check_call(name, &arguments))?;
            }
            let number = s.bound.numbered(wanted)?;
            let to = s.bound.known.clone();
            if let Err(why) = s.queue(Command::Tell(to, "lf:call", format!("[{number},{},{arguments}]", json::quote(name)))) {
                s.bound.unnumbered(number);
                return Err(why);
            }
            number
        };
        self.nudge();
        Ok(if wanted { number } else { 0 })
    }

    /// The caller stopped waiting. Forget both the slot and any already queued return.
    /// A later reply has no recipient (is_given), even if the command has already reached the page.
    pub fn abandon_result(&self, number: u32) {
        let mut s = self.state();
        s.bound.unnumbered(number);
        s.forget(|event| event.kind == EventKind::Returned && event.value == number as i32);
    }

    /// Takes the answer of the call `number`, waiting for it `time` at most; it stays when `f` does not take it.
    pub fn result<R>(&self, number: u32, time: Duration, mut f: impl FnMut(&str) -> Answer<R>) -> Answer<R> {
        let mut take = |s: &mut State| -> Option<Answer<R>> {
            match s.bound.calls.get(&number).map(|call| &call.how) {
                Some(How::Waiting) => match &s.dead {
                    Some(why) => Some(Err(Failure::new(Status::Panic, format!("the page has ended: {why}")))),
                    None => None,
                },
                Some(How::Done(answer)) => {
                    let given = match answer {
                        Ok(value) => f(value),
                        Err(why) => Err(Failure::new(Status::CallFailed, why.clone())),
                    };
                    if !given.as_ref().is_err_and(|e| e.status == Status::BufferTooSmall) {
                        s.bound.calls.remove(&number);
                        s.forget(|e| e.kind == EventKind::Returned && e.value == number as i32);
                    }
                    Some(given)
                }
                Some(How::Unwanted) | None => Some(Err(Failure::argument(format!("no call waits under the number {number}")))),
            }
        };
        if let Some(answer) = take(&mut self.state()) {
            return answer;
        }
        if time.is_zero() {
            return Err(Failure::new(Status::Timeout, "the page has not answered yet"));
        }
        self.answered(Instant::now() + time, "the page has not answered in the time given", take)
    }

    /// The application's answer to a question of the page's (LFE_EVENT_CALL).
    pub fn answer(&self, ask: u32, answer: Result<&str, &str>) -> Answer {
        let answer = match answer {
            Ok(value) => Ok(compact(value, "the answer")?),
            Err(why) => Err(why),
        };
        {
            // (One lock: the page is not replaced between the look and the word.)
            let mut s = self.state();
            let Some(asked) = s.bound.asks.get(&ask) else {
                return Err(Failure::argument(format!("the page does not wait for an answer {ask}")));
            };
            // (Whatever was asked for since: it goes to the page that asked, while that one is there.)
            let (page, of_page, site) = (asked.page, asked.ask, asked.of_a_site.clone());
            let failed = site.as_ref().map(|name| failed(name));
            s.queue(answer_to(page, of_page, answer.as_deref().map_err(|why| failed.as_deref().unwrap_or(why))))?;
            s.bound.asks.remove(&ask);
            if let (Some(name), Err(why)) = (site, answer) {
                s.tells_why(&name, why);
            }
        }
        self.nudge();
        Ok(())
    }

    /// Sets a style of the page: a MOSS token by its name, or a CSS custom property (`--name`); an empty value takes it back.
    pub fn style(&self, name: &str, value: &str) -> Answer {
        named(name, "the style's name")?;
        if value.len() > 4096 || value.contains([';', '{', '}', '\0']) {
            return Err(Failure::argument(format!("{name}: a style's value is one CSS value")));
        }
        let property = if name.starts_with("--") {
            name.to_owned()
        } else {
            let s = self.state();
            match s.bound.description() {
                Some(d) => match d.styles.get(name) {
                    Some(Some(property)) => property.clone(),
                    Some(None) => {
                        return Err(Failure::argument(format!(
                            "{name} was compiled away: it cannot be changed while the page runs"
                        )));
                    }
                    None => return Err(Failure::argument(unknown("style", name, d.styles.keys()))),
                },
                // (The page is being built for the first time: MOSS's own rule for the property's name.)
                None if s.bound.now.froglet => format!("--lf-{}", name.replace('.', "-")),
                None => return Err(Failure::argument(format!("{name}: a page of CSS has custom properties, --{name}"))),
            }
        };
        // (Known before it is sent: a page loaded again in between is given it twice, not never.)
        {
            let mut s = self.state();
            let set = s.bound.epoch;
            // (Taken back while another page is asked for, it is so of the one there too, if that is the one that stays.)
            if value.is_empty() && s.bound.before.is_empty() {
                s.bound.now.styles.remove(name);
            } else {
                s.bound.now.styles.insert(name.to_owned(), (value.to_owned(), set));
            }
        }
        let to = self.state().bound.known.clone();
        self.send(Command::Tell(to, "lf:style", format!("[{},{}]", json::quote(&property), json::quote(value))))
    }

    pub fn define(&self, name: &str, function: Option<(AppFn, usize)>) -> Answer {
        named(name, "the function's name")?;
        let runs = {
            let mut s = self.state();
            match function {
                Some(f) => s.bound.functions.insert(name.to_owned(), f),
                None => s.bound.functions.remove(name),
            };
            s.bound.runs(|running| running.name == name)
        };
        // (The one it replaces, on the page's thread: its context is the application's again once this returns.)
        self.ends(runs)
    }

    /// Waits for the end of the function of the application's that `runs`, taken back just now: nobody calls it any more. From
    /// inside a wake, or a function another page calls, it would wait for who may wait for this thread: Busy.
    pub fn ends(&self, runs: bool) -> Answer {
        if !runs {
            return Ok(());
        }
        if not_from_wake().is_err() {
            let why = "it is taken back, and runs still: its end cannot be waited for from inside a wake or another function";
            return Err(Failure::new(Status::Busy, why));
        }
        drop(self.calling.lock());
        Ok(())
    }

    // ---- What the page says, on its thread, inside its turn. ----

    /// The page calls the application. `ask`: the page's own number for an answer that may come later, else None.
    pub fn called(&self, by: Caller, name: &str, arguments: &str, ask: Option<u32>) -> Called {
        // (Held from before it is found, and looked at under the lock it is told by: once lfe_view_define or lfe_view_allow takes
        // it back, or another page is asked for, it is not called after.)
        let calling = self.calling.lock();
        let (function, context) = {
            let mut s = self.state();
            if let Err(why) = s.bound.may_call(by, name) {
                return Called::Refused(why);
            }
            let there = s.bound.there.as_ref().filter(|_| by == Caller::Site);
            let (most, from) = (if there.is_some() { MAX_ASKS_OF_A_SITE } else { MAX_ASKS }, there.map(|t| t.origin.clone()));
            if ask.is_some() && s.bound.asks.len() >= most {
                return Called::Answered(Err(format!("{most} calls of this page wait for their answer already")));
            }
            let Some(function) = s.bound.functions.get(name).copied() else {
                // (An application without a function for it finds the call among its events.)
                let number = ask.map_or(0, |ask| s.bound.question(ask, by, name));
                let told = Event { value: number as i32, from, ..Event::text(EventKind::Called, format!("{name}={arguments}")) };
                if !s.tell(told) && s.bound.asks.remove(&number).is_some() {
                    return Called::Answered(Err("the application does not take its events: the call is lost".to_owned()));
                }
                return Called::Told;
            };
            s.bound.running = Some(Running { name: name.to_owned(), site: by == Caller::Site, thread: this_thread() });
            function
        };
        let later = &mut || self.state().bound.question(ask.unwrap_or_default(), by, name);
        let mut reply = Reply { answer: None, later: None, may_wait: ask.is_some(), ask: later };
        let (c_name, c_arguments) = (format!("{name}\0"), format!("{arguments}\0"));
        CALLING.with(|c| c.set(c.get() + 1));
        // SAFETY: the application's function and its context, which it keeps until it takes them back or ends the view; two
        // texts that end with a NUL, and the reply, good until it returns.
        unsafe {
            function(
                context as *mut c_void,
                c_name.as_ptr().cast(),
                c_arguments.as_ptr().cast(),
                arguments.len() as u32,
                (&raw mut reply).cast(),
            );
        }
        CALLING.with(|c| c.set(c.get() - 1));
        let (mut answer, later) = (reply.answer.take(), reply.later);
        {
            let mut s = self.state();
            s.bound.running = None;
            if let (Caller::Site, Some(Err(why))) = (by, &mut answer) {
                s.tells_why(name, &std::mem::replace(why, failed(name)));
            }
        }
        drop(calling);
        match (answer, later) {
            (_, Some(_)) => Called::Told,
            (Some(answer), None) => Called::Answered(answer),
            (None, None) => Called::Answered(Ok("null".to_owned())),
        }
    }

    /// The page's bridge speaks (`lf:…`), on the page's thread, inside its turn.
    pub fn spoken(&self, epoch: u64, channel: &str, payload: &str) {
        let held = || Word::Line(channel.to_owned(), payload.to_owned());
        let (what, ask, answer) = match Line::of(channel, payload) {
            Some(Line::Call { name, arguments, ask }) => {
                if self.state().bound.holds(epoch, held()).is_none() {
                    return;
                }
                match self.called(Caller::Own(epoch), &name, &arguments, ask) {
                    Called::Answered(answer) => (name + ": ", ask, answer),
                    Called::Told => return,
                    // (Another page was asked for just now.)
                    Called::Refused(_) => return drop(self.state().bound.holds(epoch, held())),
                }
            }
            Some(Line::Refused { why, ask }) => {
                if self.state().bound.holds(epoch, held()).is_none() {
                    return;
                }
                (String::new(), ask, Err(why))
            }
            line => return self.heard_bound(epoch, channel, payload, line),
        };
        match (ask, answer) {
            // (The function may have asked for another page: the answer finds its own there, or nobody.)
            (Some(ask), answer) => {
                let mut s = self.state();
                let page = s.bound.speaker;
                s.push(answer_to(page, ask, answer.as_deref().map_err(String::as_str)));
                drop(s);
                self.nudge();
            }
            (None, Err(why)) => {
                self.state().tell(Event { value: 2, ..Event::text(EventKind::Console, format!("{what}{why}")) });
            }
            _ => {}
        }
    }

    /// A message of the page's bridge.
    fn heard_bound(&self, epoch: u64, channel: &str, payload: &str, line: Option<Line>) {
        let mut s = self.state();
        let heard = s.bound.hears(epoch);
        let warn = |value: i32, text: String| Event { value, ..Event::text(EventKind::Console, text) };
        // (Kept up with whatever was asked for since: its values, for if it stays, and its answers.)
        let is_kept = matches!(line, Some(Line::Value { .. } | Line::Answer(..))) || channel == "lf:ready";
        if !is_kept && s.bound.holds(epoch, Word::Line(channel.to_owned(), payload.to_owned())).is_none() {
            return;
        }
        match (line, channel) {
            (Some(Line::Value { name, json }), _) => {
                if name.is_empty() || s.sets(&name) {
                    return;
                }
                if let Some(begun) = &mut s.bound.begun {
                    return begun.takes(name, json, true);
                }
                let Some(facts) = s.bound.facts(epoch) else { return };
                match facts.takes(&name, &json) {
                    Ok(false) => {}
                    Ok(true) if heard => _ = s.tell(Event::text(EventKind::Value, format!("{name}={json}"))),
                    Ok(true) => _ = facts.untold.insert(name),
                    Err(why) => _ = s.tell(warn(1, not_kept(&name, &why))),
                }
            }
            // (Only the calls this page was given: another's number is nothing to it.)
            (Some(Line::Answer(number, answer)), _) => {
                if s.bound.is_given(number) {
                    s.answered(number, answer);
                }
            }
            (Some(Line::Lost(what)), _) => {
                s.tell(warn(2, what));
            }
            (_, "lf:ready") => {
                let values = json::members(payload)
                    .and_then(|m| m.into_iter().find(|(n, _)| n == "values"))
                    .and_then(|(_, v)| json::members(v));
                for (name, value) in values.unwrap_or_default().into_iter().take(MAX_VALUES) {
                    let Some(json) = json::compact(value) else { continue };
                    if let Some(begun) = &mut s.bound.begun {
                        begun.takes(name, json, false);
                    } else if let Some(facts) = s.bound.facts(epoch)
                        && !facts.values.contains_key(&name)
                        && facts.has_room(&name, &json).is_ok()
                    {
                        facts.values.insert(name, Kept { json, touched: false, set: 0 });
                    }
                }
            }
            (_, "lf:fault") => {
                let parts = json::items(payload).unwrap_or_default();
                let text = |i: usize| parts.get(i).and_then(|t| json::string(t)).unwrap_or_default();
                let now = &mut s.bound.now;
                // (It keeps the value it had: what is known here is that one, or what it did not take.)
                if text(0) == "set"
                    && let Some(kept) = now.values.get(&text(1))
                    && (now.description.is_none() || fits(now.description.as_deref(), &text(1), &kept.json).is_err())
                {
                    now.values.remove(&text(1));
                }
                let whose = [text(0), text(1)].join(" ");
                s.tell(warn(2, format!("{}: {}", whose.trim(), text(2))));
            }
            _ => {
                s.tell(warn(1, format!("a message of an unknown kind came from the page's bridge: {channel}")));
            }
        }
    }

    /// The calls made before the load `epoch` was asked for will have no answer, and why; but those the page numbered `stays`
    /// was given, which is there still.
    pub fn abandon(&self, epoch: u64, stays: Option<u64>, why: &str) {
        self.abandon_those(|_, c| c.load < epoch && (c.given == 0 || Some(c.given) != stays), why);
    }

    /// The page there is loaded again: the calls it was given, and those that were on their way to it (`posted`), end so. Those
    /// that wait in the line are for the page that comes, which answers them.
    pub fn abandon_given(&self, posted: &[u32], why: &str) {
        self.abandon_those(|number, c| c.given != 0 || posted.contains(&number), why);
    }

    fn abandon_those(&self, which: impl Fn(u32, &Call) -> bool, why: &str) {
        let mut s = self.state();
        let gone = |n: u32, c: &Call| !matches!(c.how, How::Done(_)) && which(n, c);
        let waiting: Vec<u32> = s.bound.calls.iter().filter(|(n, c)| gone(**n, c)).map(|(n, _)| *n).collect();
        for number in waiting {
            s.answered(number, Err(why.to_owned()));
        }
    }
}

/// The answer to the question `ask` of the page numbered `page`.
pub fn answer_to(page: u64, ask: u32, answer: Result<&str, &str>) -> Command {
    let payload = match answer {
        Ok(value) => format!("[{ask},{value}]"),
        Err(why) => format!("[{ask},null,{}]", json::quote(why)),
    };
    Command::Answer { page, payload }
}

/// What a site is told of a function of the application's that failed: why may name a file, or a person.
fn failed(function: &str) -> String {
    format!("{function} failed")
}

impl State {
    /// Why it failed, for the application alone.
    fn tells_why(&mut self, function: &str, why: &str) {
        self.tell(Event { value: 2, ..Event::text(EventKind::Console, format!("{function}: {why}")) });
    }

    pub fn answered(&mut self, number: u32, answer: Result<String, String>) {
        match self.bound.calls.get_mut(&number).map(|call| &mut call.how) {
            Some(how @ How::Waiting) => {
                *how = How::Done(answer);
                self.tell(Event::value(EventKind::Returned, number as i32));
            }
            Some(How::Unwanted) => {
                self.bound.calls.remove(&number);
                if let Err(why) = answer {
                    self.tell(Event { value: 2, ..Event::text(EventKind::Console, why) });
                }
            }
            _ => {}
        }
    }
}

// ---- The application's function, while it answers. ----

/// What a function of the application's answers with (the header's lfe_reply): good until it returns.
#[repr(C)]
pub struct Reply<'a> {
    answer: Option<Result<String, String>>,
    later: Option<u32>,
    may_wait: bool,
    ask: &'a mut dyn FnMut() -> u32,
}

impl Reply<'_> {
    pub fn give(&mut self, answer: Result<&str, &str>) -> Answer {
        if self.later.is_some() {
            return Err(Failure::argument("this call is answered later, by lfe_view_answer"));
        }
        if self.answer.is_some() {
            return Err(Failure::argument("this call is answered already"));
        }
        self.answer = Some(match answer {
            Ok(value) => Ok(compact(value, "the answer")?),
            Err(why) => Err(why.to_owned()),
        });
        Ok(())
    }

    /// The number to answer by later.
    pub fn later(&mut self) -> Answer<u32> {
        if !self.may_wait {
            return Err(Failure::new(
                Status::Unsupported,
                "the page waits for this answer: it is given before the function returns",
            ));
        }
        let number = *self.later.get_or_insert_with(&mut self.ask);
        Ok(number)
    }
}

thread_local! {
    /// How many functions of the application's run on this thread, called by pages.
    static CALLING: Cell<u32> = const { Cell::new(0) };
}

/// Whether a page's turn is under way on this thread, waiting for a function of the application's.
pub fn inside_a_call() -> bool {
    CALLING.with(Cell::get) > 0
}

/// The page `view` of the load `epoch` asks the application for `name(arguments)` and waits: `=` and the answer's JSON, or
/// `!` and why there is none.
pub fn ask_now(view: u64, epoch: u64, asked: &str) -> String {
    let (name, arguments) = match Line::of("lf:app", asked) {
        Some(Line::Call { name, arguments, .. }) => (name, arguments),
        Some(Line::Refused { why, .. }) => return format!("!{why}"),
        _ => return "!the page's bridge asked for nothing".to_owned(),
    };
    let Ok(shared) = view::find(view) else { return "!the view has ended".to_owned() };
    let by = Caller::Now(epoch);
    let missing = |s: &State| s.bound.may_call(by, &name).is_ok() && !s.bound.functions.contains_key(&name);
    if missing(&shared.state()) {
        return format!("!the application has no function {name} (lfe_view_define)");
    }
    match shared.called(by, &name, &arguments, None) {
        Called::Answered(Ok(value)) => format!("={value}"),
        Called::Answered(Err(why)) | Called::Refused(why) => format!("!{why}"),
        Called::Told => format!("!the application did not answer {name}"),
    }
}
