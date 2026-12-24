//! What the application shares with a page of the web: nothing, but what it gives the sites it names (`lfe_view_allow`), by
//! their origin. The application's side is here, for any thread; `Guest` is the page's, on its thread, between the view and
//! `web::Site`. What each may say is looked at when it is said, by the document that is there then: a document is known by its
//! number, which no other page of the view has (`Bound::speaker`).
//!
//! What the application says goes to the page whose address it knows (`Known`), or to none: it may not have heard yet that
//! the user followed a link.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::bound::{Called, Caller, MAX_VALUES, UNANSWERED, answer_to, named};
use crate::error::{Answer, Failure, Status};
use crate::json;
use crate::said::{Line, shown};
use crate::view::{Command, Event, EventKind, Much, Shared, State};
use crate::web::allow::{Given, MOST_SITES, Named};
use crate::web::{self, Came, Site};

#[cfg(all(test, target_os = "macos"))]
mod tests;

/// The names a site is given, of functions and of values.
const MOST_NAMES: usize = 1024;
/// What it writes, all its values together.
const MOST_VALUES: usize = 8 << 20;
/// What it says in one turn of the page's: more waits for the next one.
const LINES: usize = 256;
const LINES_TIME: Duration = Duration::from_millis(10);
/// The answers that wait for it to take them: past them, what it says waits.
pub const MOST_ANSWERS: Much = Much { count: 1024, bytes: 8 << 20 };

/// The page the application speaks to: the one whose address it knows.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Known {
    /// A page of its own, or none.
    #[default]
    Own,
    /// The page a load of its brings (`Progress::asked`), of this origin; None: whatever comes.
    Load(u64, Option<Arc<str>>),
    /// This document, of this origin.
    Document(u64, Arc<str>),
}

/// The document of the web that is there.
pub struct There {
    pub number: u64,
    /// The page load it is of (`Bound::epoch`), and the last one asked for when it came, by `lfe_view_go` too.
    pub epoch: u64,
    pub load: u64,
    pub origin: Arc<str>,
    /// It may be bound: `web::Came::sound`.
    pub sound: bool,
    /// What it wrote, by the names it is given: gone with it, and never in the place of the application's.
    pub values: BTreeMap<String, String>,
}

/// What an event tells of the page there, once the application takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tells {
    epoch: u64,
    load: u64,
    number: u64,
    origin: Arc<str>,
}

impl Tells {
    /// A page of the application's own, of the load `epoch`.
    pub fn own(epoch: u64) -> Box<Tells> {
        Box::new(Tells { epoch, load: epoch, number: 0, origin: Arc::from("") })
    }
}

/// lfe_view_go's `where`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    Back,
    Forward,
    Reload,
    Stop,
}

const REPLACED: &str = "the page was replaced, and the application has not taken the event that says by which one (LFE_EVENT_ADDRESS, or \
     LFE_EVENT_LOAD_FAILED when the page there stays)";
const ENDED: &str = "no page is there: its process ended, or it did not come";
const NOT_OWN: &str = "the page was replaced, or did not open: it was for one of the application's own";
pub const NOTHING_NOW: &str = "the application gives this page nothing any more";

pub fn not_given(function: &str) -> String {
    format!("the application gives this site no function {}", shown(function))
}

// ---- The application's side. ----

fn names(text: &str, what: &str) -> Answer<BTreeSet<String>> {
    let mut all = BTreeSet::new();
    for name in text.split_ascii_whitespace() {
        named(name, what)?;
        if all.len() >= MOST_NAMES {
            return Err(Failure::new(Status::TooMany, format!("a site is given {MOST_NAMES} names at most")));
        }
        all.insert(name.to_owned());
    }
    Ok(all)
}

impl Shared {
    /// Binds a site to the view, in place of what it had; `functions` None: it has nothing any more. Once this returns, nothing
    /// is heard of it but what it is given now.
    pub fn allow(&self, origin: &str, functions: Option<&str>, values: &str) -> Answer {
        let site = Named::read(origin).map_err(Failure::argument)?;
        let given = match functions {
            Some(functions) => Some(Given { functions: names(functions, "a function")?, values: names(values, "a value")? }),
            None => None,
        };
        let runs = {
            let mut s = self.state();
            if !s.bound.allowed.set(site, given) {
                return Err(Failure::new(Status::TooMany, format!("a view has {MOST_SITES} sites at most")));
            }
            s.bound.allows += 1;
            s.takes_back();
            s.bound.runs_ungiven()
        };
        self.news();
        self.ends(runs)
    }

    /// Runs a script in the page of the web there; `origin`: only in one of that site.
    pub fn run(&self, origin: Option<&str>, script: &str, wanted: bool) -> Answer<u32> {
        let site = origin.map(Named::read).transpose().map_err(Failure::argument)?;
        let number = {
            let mut s = self.state();
            let there = s.bound.there.as_ref();
            let to = match (&site, &s.bound.known) {
                (_, Known::Own) => {
                    // (Or the application has not heard that the page of its own does not come.)
                    let why = if there.is_some() { REPLACED } else { "no page of the web is there" };
                    return Err(Failure::new(Status::Nothing, why));
                }
                // (Without a site named, whatever that load brings.)
                (None, Known::Load(load, _)) => Known::Load(*load, None),
                (None, known) => known.clone(),
                // A site named settles it, whatever address the application knows: that of the page asked for, else there.
                (Some(site), known) => {
                    let (load, origin, sound) = match known {
                        Known::Load(load, Some(origin)) if there.is_none_or(|t| t.load < *load) => (*load, origin, true),
                        _ => match there {
                            Some(t) => (t.load, &t.origin, t.sound),
                            None => return Err(Failure::new(Status::Nothing, "no page of the web is there")),
                        },
                    };
                    if !site.has(origin) || !sound {
                        let why = if sound { format!("the page there is one of {origin}") } else { UNSOUND.to_owned() };
                        return Err(Failure::new(Status::Nothing, format!("the script is not run: {why}")));
                    }
                    Known::Load(load, Some(origin.clone()))
                }
            };
            let number = s.bound.numbered(wanted)?;
            let payload = format!("[{number},{}]", json::quote(script));
            if let Err(why) = s.queue(Command::Tell(to, "lf:run", payload)) {
                s.bound.unnumbered(number);
                return Err(why);
            }
            number
        };
        self.nudge();
        Ok(if wanted { number } else { 0 })
    }

    pub fn post(&self, json: String) -> Answer {
        let to = self.state().bound.known.clone();
        self.send(Command::Post(to, json))
    }

    /// The user's buttons.
    pub fn go(&self, way: Way) -> Answer {
        let (by, why) = match way {
            Way::Back => (-1, "there is no page to go back to"),
            Way::Forward => (1, "there is no page to go forward to"),
            Way::Reload => (0, "no page of the web is there"),
            Way::Stop => (0, "no page is on its way"),
        };
        {
            let mut s = self.state();
            // (Where this one leads, the next one starts from.)
            let ways = if way == Way::Stop { s.bound.ways.stopped() } else { s.bound.ways.by(by) };
            let ways = ways.ok_or_else(|| Failure::new(Status::Nothing, why))?;
            if way == Way::Stop {
                s.queue(Command::Stop)?;
            } else {
                let load = s.progress.asked + 1;
                s.queue(Command::Step { by, load })?;
                s.asks_for(load);
                // (The address of the page loaded again is known already; where the others are is told when they come.)
                let known = match &s.bound.known {
                    _ if way != Way::Reload => None,
                    Known::Document(n, _) if s.bound.there.as_ref().is_some_and(|t| t.number != *n) => None,
                    Known::Document(_, origin) => Some(Known::Load(load, Some(origin.clone()))),
                    Known::Load(_, origin) => Some(Known::Load(load, origin.clone())),
                    Known::Own => None,
                };
                if let Some(known) = known {
                    s.bound.known = known;
                }
            }
            s.bound.ways = ways;
        }
        self.nudge();
        Ok(())
    }
}

impl State {
    /// What sites wrote and said that they are not given any more goes: their values, the events nobody took yet, and the calls
    /// these tell of, which are answered.
    fn takes_back(&mut self) {
        if let Some(there) = &mut self.bound.there {
            let given = self.bound.allowed.of(&there.origin);
            there.values.retain(|name, _| given.as_ref().is_some_and(|g| g.values.contains(name)));
        }
        let allowed = std::mem::take(&mut self.bound.allowed);
        let mut asked = Vec::new();
        self.forget(|event| {
            let Some(origin) = &event.from else { return false };
            let name = event.text.split('=').next().unwrap_or_default();
            let stays = allowed.of(origin).is_some_and(|given| match event.kind {
                EventKind::Value => given.values.contains(name),
                EventKind::Called => given.functions.contains(name),
                _ => true,
            });
            if !stays && event.kind == EventKind::Called {
                asked.push((event.value as u32, not_given(name)));
            }
            !stays
        });
        self.bound.allowed = allowed;
        for (number, why) in asked {
            if let Some((page, ask)) = self.bound.take_question(number) {
                self.push(answer_to(page, ask, Err(&why)));
            }
        }
    }

    /// The document there, for an event that tells of it.
    pub fn tells(&self) -> Option<Box<Tells>> {
        let There { epoch, load, number, ref origin, .. } = *self.bound.there.as_ref()?;
        Some(Box::new(Tells { epoch, load, number, origin: origin.clone() }))
    }

    /// The application takes an event that tells where the page is, or that another did not come and it is still there.
    pub fn knows(&mut self, kind: EventKind, tells: Tells) {
        if kind == EventKind::Address {
            self.bound.addressed = tells.number;
        } else if self.bound.addressed != tells.number {
            return;
        }
        // (An own page's: what is said is for it since it was asked for.)
        if tells.number != 0 && !self.is_late(&tells) {
            self.bound.known = Known::Document(tells.number, tells.origin);
        }
    }

    /// Whether another page was asked for since, and may come: what is said now is for that one.
    pub fn is_late(&self, tells: &Tells) -> bool {
        if tells.number == 0 {
            // (A page of its own took the place of the site there: that is so also once it ended.)
            return self.is_overtaken(tells.load);
        }
        let asked = |load: u64| matches!(self.bound.known, Known::Load(asked, _) if asked > load && asked != self.missed);
        !self.bound.hears(tells.epoch) || asked(tells.load)
    }
}

// ---- The page's side. ----

/// What waits for the page.
struct Word {
    to: Known,
    /// Messages.js's `lf:…`, or web.js's.
    channel: &'static str,
    payload: String,
    /// The value it sets.
    sets: Option<String>,
}

/// Where a word goes.
enum Goes {
    Now,
    Later,
    Nowhere(Why),
}

enum Why {
    /// By another page of the web, or by one that was asked for later.
    Replaced(&'static str),
    /// The application gives this origin nothing.
    Nothing(Arc<str>),
    Unsound,
}

impl Why {
    fn text(&self) -> String {
        match self {
            Why::Replaced(how) => (*how).to_owned(),
            Why::Nothing(origin) => format!("the application allows {origin} nothing"),
            Why::Unsound => UNSOUND.to_owned(),
        }
    }
}

const UNSOUND: &str = "this page is given nothing whatever its address: its server says that it is no page of HTML, or shuts it \
                       in a sandbox, or it came by http";

#[derive(Default)]
pub struct Guest {
    /// What waits for the page, and how much of it the application said, or answers the page's own calls.
    words: VecDeque<Word>,
    said: Much,
    answers: Much,
    /// The questions of the page there that nobody answers, by its numbers: it is given nothing any more.
    unanswered: VecDeque<u32>,
    /// The calls the page there was given and has not answered; true: lfe_view_run's.
    calls: HashMap<u32, bool>,
    /// What its origin has, as of `Bound::allows`; and whether it has the object that serves for it.
    given: Option<Arc<Given>>,
    allows: u64,
    bound: bool,
    /// The last load asked for, the origin of its address, and the values set since, until it comes.
    load: u64,
    asked: Option<Arc<str>>,
    late: BTreeSet<String>,
    /// It was said that this page has nothing.
    refused: bool,
    /// The values it was said this page is not given.
    unnamed: BTreeSet<String>,
    /// The last line taken from the page, which is not told so yet.
    took: Option<i64>,
}

/// What is left of what one turn hears of the page.
pub struct Hearing {
    lines: usize,
    time: Duration,
}

impl Hearing {
    pub fn new() -> Hearing {
        Hearing { lines: LINES, time: LINES_TIME }
    }
}

fn warning(text: String) -> Event {
    Event { value: 1, ..Event::text(EventKind::Console, text) }
}

impl Guest {
    /// How much of what the application said waits for the page.
    pub fn waits(&self) -> Much {
        self.said
    }

    pub fn load(&self) -> u64 {
        self.load
    }

    pub fn is_idle(&self) -> bool {
        self.words.is_empty() && self.unanswered.is_empty() && self.took.is_none() && (self.bound || self.given.is_none())
    }

    /// A page of the web is asked for: `load`, of the origin of `address`. What waits for the one before is refused by `speak`.
    pub fn asks(&mut self, load: u64, address: &str) {
        (self.load, self.refused) = (load, false);
        self.asked = web::allow::origin(address).map(Arc::from);
    }

    /// The application asks for another page: what it said to the one there and that one was not given is dropped, and the calls
    /// among it were told so. The page's own calls are answered, and those it was given wait for its answer: it stays if that
    /// other does not come.
    pub fn renew(&mut self) {
        // (A value among it is its own again then: `stays`.)
        let sets: Vec<String> = self.words.iter_mut().filter_map(|word| word.sets.take()).collect();
        sets.into_iter().for_each(|name| self.is_late(name));
        self.keep(|word| word.channel == "lf:answer");
    }

    fn is_late(&mut self, name: String) {
        if self.late.len() < MAX_VALUES {
            self.late.insert(name);
        }
    }

    /// Another document is there, numbered by the view.
    pub fn came(&mut self, shared: &Shared, site: &Site, came: &Came, number: u64, epoch: u64) {
        let mut s = shared.state();
        self.fail(&mut s, UNANSWERED, |_| true);
        // (What was refused while the application waited for this one was said of it.)
        self.refused &= site.is_waited_for();
        self.unnamed.clear();
        self.late.clear();
        self.unanswered.clear();
        // (The values that waited were for the one before: this one is given them all.)
        self.keep(|word| word.sets.is_none());
        self.took = None;
        let origin: Arc<str> = web::allow::origin(&came.address).unwrap_or_default().into();
        let there = There { number, epoch, load: self.load, origin, sound: came.sound, values: BTreeMap::new() };
        s.bound.speaker = number;
        s.bound.arrives(epoch);
        s.bound.there = Some(there);
        (self.given, self.bound) = (None, came.bound);
        self.gives(&mut s);
    }

    /// Its process ended.
    pub fn ended(&mut self, shared: &Shared) {
        let mut s = shared.state();
        self.fail(&mut s, "the page's process ended before it answered", |_| true);
        s.bound.there = None;
        s.bound.forget_questions();
        self.unanswered.clear();
        (self.given, self.took) = (None, None);
    }

    /// The document there stays, for the one asked for did not come: the values given since then are for it.
    pub fn stays(&mut self, shared: &Shared) {
        let s = shared.state();
        let late = std::mem::take(&mut self.late);
        let Some((there, given)) = s.bound.there.as_ref().zip(self.given.clone()) else { return };
        for name in late.into_iter().filter(|name| given.values.contains(name)) {
            if let Some(value) = s.bound.value_of(there.epoch, &name) {
                let (to, payload) = (Known::Document(there.number, there.origin.clone()), set(&name, value));
                self.push(Word { to, channel: "lf:set", payload, sets: Some(name) });
            }
        }
    }

    fn fail(&mut self, s: &mut State, why: &str, which: impl Fn(bool) -> bool) {
        self.calls.retain(|number, run| {
            let fails = which(*run);
            if fails {
                s.answered(*number, Err(why.to_owned()));
            }
            !fails
        });
    }

    /// A page of the application's own is there in its place: what it was asked, and what was still to be asked, has no answer.
    pub fn leaves(mut self, s: &mut State) {
        self.fail(s, UNANSWERED, |_| true);
        for number in self.words.iter().filter(|w| matches!(w.channel, "lf:call" | "lf:run")).filter_map(|w| numbered(&w.payload))
        {
            s.answered(number, Err(UNANSWERED.to_owned()));
        }
    }

    /// Gives the document there what the application gives its origin now, and what it had not. (The object that serves for it
    /// goes before anything else: `speak`.)
    fn gives(&mut self, s: &mut State) {
        self.allows = s.bound.allows;
        let there = s.bound.there.as_ref().filter(|t| t.sound);
        let (given, number, epoch, origin) = match there {
            Some(t) => (s.bound.allowed.of(&t.origin), t.number, t.epoch, t.origin.clone()),
            None => (None, 0, 0, Arc::from("")),
        };
        let had = std::mem::replace(&mut self.given, given.clone());
        self.unnamed.clear();
        let Some(given) = given else {
            self.fail(s, "the page was given nothing any more before it answered", |run| !run);
            return;
        };
        self.keep(|word| word.sets.as_ref().is_none_or(|name| given.values.contains(name)));
        // (Before what waits for it already. Those set for a page that is still to come are not for this one.)
        let new = given.values.iter().filter(|name| had.as_ref().is_none_or(|had| !had.values.contains(*name)));
        for (name, value) in new.rev().filter_map(|name| Some((name, s.bound.value_of(epoch, name)?))) {
            let to = Known::Document(number, origin.clone());
            let word = Word { to, channel: "lf:set", payload: set(name, value), sets: Some(name.clone()) };
            self.count(&word).more(word.payload.len());
            self.words.push_front(word);
        }
    }

    /// Whether lfe_view_allow was called since the last look.
    fn renewed(&mut self, s: &mut State) {
        if s.bound.allows != self.allows {
            self.gives(s);
        }
    }

    /// What the application asks of the page.
    pub fn takes(&mut self, shared: &Shared, site: &Site, command: Command, told: &mut Vec<Event>) {
        let (to, channel, payload) = match command {
            Command::Set { name, value } => return self.sets(shared, site, name, &value, told),
            Command::Post(to, json) => (to, "lf:message", format!("[{json}]")),
            Command::Tell(to, channel, payload) => (to, channel, payload),
            Command::Answer { page, payload } => {
                let s = shared.state();
                match s.bound.there.as_ref().filter(|t| t.number == page) {
                    Some(t) => (Known::Document(page, t.origin.clone()), "lf:answer", payload),
                    None => return,
                }
            }
            _ => return,
        };
        self.push(Word { to, channel, payload, sets: None });
    }

    fn count(&mut self, word: &Word) -> &mut Much {
        if word.channel == "lf:answer" { &mut self.answers } else { &mut self.said }
    }

    fn push(&mut self, word: Word) {
        self.count(&word).more(word.payload.len());
        self.words.push_back(word);
    }

    /// Lets go of the words that are not `kept`.
    fn keep(&mut self, kept: impl Fn(&Word) -> bool) {
        (self.said, self.answers) = (Much::default(), Much::default());
        for word in std::mem::take(&mut self.words) {
            if kept(&word) {
                self.push(word);
            }
        }
    }

    /// A value: for the document there when no other is asked for, else kept for that one (`gives`).
    fn sets(&mut self, shared: &Shared, site: &Site, name: String, value: &str, told: &mut Vec<Event>) {
        let mut s = shared.state();
        self.renewed(&mut s);
        if site.waits() {
            self.is_late(name.clone());
            let origin = self.asked.clone().unwrap_or_default();
            match s.bound.allowed.of(&origin) {
                None => self.refuses(Why::Nothing(origin), told),
                Some(given) if !given.values.contains(&name) => self.is_unnamed(name, &origin, told),
                Some(_) => {}
            }
            return;
        }
        let Some(there) = &s.bound.there else { return };
        let Some(given) = &self.given else {
            let why = if there.sound { Why::Nothing(there.origin.clone()) } else { Why::Unsound };
            return self.refuses(why, told);
        };
        if !given.values.contains(&name) {
            let origin = there.origin.clone();
            return self.is_unnamed(name, &origin, told);
        }
        let payload = set(&name, value);
        // (Among the values set since anything else was said, one of each name waits.)
        let mut last = self.words.iter_mut().rev().take_while(|w| w.channel == "lf:set");
        if let Some(word) = last.find(|w| w.sets.as_ref() == Some(&name)) {
            self.said.bytes = self.said.bytes + payload.len() - word.payload.len();
            word.payload = payload;
            return;
        }
        let to = Known::Document(there.number, there.origin.clone());
        self.push(Word { to, channel: "lf:set", payload, sets: Some(name) });
    }

    /// Said once for each value and document.
    fn is_unnamed(&mut self, name: String, origin: &str, told: &mut Vec<Event>) {
        if self.unnamed.len() < MOST_NAMES && !self.unnamed.contains(&name) {
            told.push(warning(format!("{origin} does not have the value {name}: the application does not allow it")));
            self.unnamed.insert(name);
        }
    }

    /// Where a word for `to` goes, as things are now.
    fn goes(&self, s: &State, site: &Site, word: &Word) -> Goes {
        // (A script's page is chosen by its caller: it needs nothing given.)
        let run = word.channel == "lf:run";
        let there = s.bound.there.as_ref();
        let here = match &word.to {
            Known::Own => return Goes::Nowhere(Why::Replaced(NOT_OWN)),
            Known::Document(number, _) => there.filter(|t| t.number == *number),
            Known::Load(load, origin) => match there.filter(|t| t.load >= *load) {
                None if site.waits() => {
                    let origin = origin.clone().unwrap_or_default();
                    let given = run || s.bound.allowed.of(&origin).is_some();
                    return if given { Goes::Later } else { Goes::Nowhere(Why::Nothing(origin)) };
                }
                there => there.filter(|t| origin.as_ref().is_none_or(|o| *o == t.origin)),
            },
        };
        match here {
            None => Goes::Nowhere(Why::Replaced(if there.is_none() && !site.waits() { ENDED } else { REPLACED })),
            Some(t) if !run && !t.sound => Goes::Nowhere(Why::Unsound),
            Some(t) if run && !t.sound && matches!(word.to, Known::Load(_, Some(_))) => Goes::Nowhere(Why::Unsound),
            Some(t) if !run && self.given.is_none() => Goes::Nowhere(Why::Nothing(t.origin.clone())),
            Some(_) if site.has_room(word.payload.len()) => Goes::Now,
            Some(_) => Goes::Later,
        }
    }

    /// Sends the page what waits for it, as far as it takes it.
    pub fn speak(&mut self, shared: &Shared, site: &mut Site, told: &mut Vec<Event>) {
        site.frees();
        if let Some(number) = self.took.filter(|_| site.has_room(0)) {
            site.tells("lf:took", &format!("[{number}]"), None);
            self.took = None;
        }
        loop {
            // (What it is given is looked at under the lock each word leaves by.)
            let mut s = shared.state();
            self.renewed(&mut s);
            if self.given.is_some() && !self.bound && site.has_room(0) {
                site.tells("lf:bind", "[]", None);
                self.bound = true;
            }
            let Some(goes) = self.words.front().map(|word| self.goes(&s, site, word)) else { break };
            if matches!(goes, Goes::Later) {
                break;
            }
            let Some(word) = self.words.pop_front() else { break };
            self.count(&word).less(word.payload.len());
            match goes {
                Goes::Nowhere(why) => {
                    drop(s);
                    self.refuse(shared, word, why, told);
                }
                _ => {
                    if let ("lf:call" | "lf:run", Some(number)) = (word.channel, numbered(&word.payload)) {
                        self.calls.insert(number, word.channel == "lf:run");
                        s.bound.gives(number);
                    }
                    site.tells(word.channel, &word.payload, word.sets);
                }
            }
        }
        while let Some(ask) = self.unanswered.front().filter(|_| site.has_room(0)) {
            site.tells("lf:answer", &format!("[{ask},null,{}]", json::quote(NOTHING_NOW)), None);
            self.unanswered.pop_front();
        }
    }

    /// What was said to a page that is not there, or is given nothing: a call among it is answered so.
    fn refuse(&mut self, shared: &Shared, word: Word, why: Why, told: &mut Vec<Event>) {
        let number = numbered(&word.payload);
        match (word.channel, why) {
            ("lf:call" | "lf:run", why) => {
                let said = match &why {
                    Why::Replaced(how) => (*how).to_owned(),
                    why => format!("a page of the web has nothing of the application's to answer with: {}", why.text()),
                };
                if let Some(number) = number {
                    shared.state().answered(number, Err(said));
                }
                if !matches!(why, Why::Replaced(_)) {
                    self.refuses(why, told);
                }
            }
            // (The page that asked is there, and is given nothing any more: it waits no longer.)
            ("lf:answer", Why::Nothing(_)) => self.unanswered.extend(number),
            ("lf:answer" | "lf:set", _) => {}
            (channel, Why::Replaced(how)) => {
                let what = if channel == "lf:style" { "a style" } else { "a message" };
                told.push(warning(format!("{what} of the application's went nowhere: {how}")));
            }
            (_, why) => self.refuses(why, told),
        }
    }

    /// Said once for each document.
    fn refuses(&mut self, why: Why, told: &mut Vec<Event>) {
        if std::mem::replace(&mut self.refused, true) {
            return;
        }
        told.push(warning(format!(
            "a page of the web has nothing of the application's: what is set, called or posted does not reach it: {}",
            why.text()
        )));
    }

    // ---- What the page says. ----

    /// Whether the page has more answers to take than it may leave waiting: until it does, nothing more is heard of it.
    fn is_behind(&self) -> bool {
        self.answers.count + self.unanswered.len() >= MOST_ANSWERS.count || self.answers.bytes >= MOST_ANSWERS.bytes
    }

    /// Hears what the page said, as much as is left of the turn's `hearing`. False: it said nothing, and nothing waits for the
    /// next turn but what waits for the page itself.
    pub fn hear(&mut self, shared: &Shared, site: &mut Site, hearing: &mut Hearing) -> bool {
        let (since, mut heard) = (Instant::now(), false);
        while hearing.lines > 0 && since.elapsed() < hearing.time && !self.is_behind() {
            let Some((number, line)) = site.word() else { break };
            (self.took, heard) = (Some(number), true);
            hearing.lines -= 1;
            self.said(shared, site, line);
        }
        hearing.time = hearing.time.saturating_sub(since.elapsed());
        heard || !self.is_behind() && site.has_words()
    }

    /// One line of messages.js, or of whatever speaks in its place.
    fn said(&mut self, shared: &Shared, site: &Site, line: Line) {
        let mut s = shared.state();
        self.renewed(&mut s);
        let Some(there) = s.bound.there.as_ref() else { return };
        let (page, origin) = (there.number, there.origin.clone());
        // (Under the lock that `allow` and `load` take: once they return, nothing is told by what was given before.)
        let given = s.bound.given();
        let (ask, answer, ran) = match (line, given) {
            // (Only the calls this page was given: another's number is nothing to it.)
            (Line::Answer(number, answer), _) => {
                if self.calls.remove(&number).is_some() {
                    s.answered(number, answer);
                }
                return;
            }
            (Line::Message(text), Some(_)) => {
                s.tell(Event { from: Some(origin), ..Event::text(EventKind::Message, text) });
                return;
            }
            (Line::Value { name, json }, Some(given)) => {
                // (What the application set since is on its way there.)
                if s.sets(&name) || site.sets(&name) || self.words.iter().any(|w| w.sets.as_ref() == Some(&name)) {
                    return;
                }
                let why = if given.values.contains(&name) {
                    let mine = &mut s.bound.there.as_mut().expect("the document there").values;
                    if mine.get(&name) == Some(&json) {
                        return;
                    }
                    if fits_in(mine, &name, &json, MOST_VALUES) {
                        let event = Event::text(EventKind::Value, format!("{name}={json}"));
                        mine.insert(name, json);
                        s.tell(Event { from: Some(origin), ..event });
                        return;
                    }
                    "the values it writes have 8 MB at most"
                } else {
                    "the application does not allow it"
                };
                drop(s);
                return site.warns(&format!("the page wrote the value {}, which is not kept: {why}", shown(&name)));
            }
            (Line::Lost(what), Some(_)) => {
                drop(s);
                return site.warns(&what);
            }
            (Line::Message(_) | Line::Value { .. } | Line::Lost(_), None) => return,
            (Line::Refused { why, ask }, given) => {
                drop(s);
                if given.is_some() {
                    site.warns(&why);
                }
                (ask, Err(why), false)
            }
            (Line::Call { name, arguments, ask }, given) => {
                drop(s);
                match shared.called(Caller::Site, &name, &arguments, ask) {
                    Called::Told => return,
                    Called::Answered(answer) => (ask, answer, true),
                    Called::Refused(why) => {
                        if given.is_some() {
                            site.warns(&format!("{why} ({origin})"));
                        }
                        (ask, Err(why), false)
                    }
                }
            }
        };
        let Some(ask) = ask else { return };
        let answer = answer_to(page, ask, answer.as_deref().map_err(String::as_str));
        let mut s = shared.state();
        if ran && s.asked() {
            // (After what its function asked of the page before it answered. A call that is refused goes by what waits for a
            // page that is being built: a site makes as many as it likes.)
            s.push(answer);
        } else if let Command::Answer { payload, .. } = answer {
            self.push(Word { to: Known::Document(page, origin), channel: "lf:answer", payload, sets: None });
        }
    }
}

/// Whether what a page wrote stays within `most` bytes with this value.
fn fits_in(all: &BTreeMap<String, String>, name: &str, value: &str, most: usize) -> bool {
    let others: usize = all.iter().filter(|(n, _)| *n != name).map(|(n, v)| n.len() + v.len()).sum();
    others + name.len() + value.len() <= most
}

fn set(name: &str, value: &str) -> String {
    format!("[{},{value}]", json::quote(name))
}

/// The number at the start of a call's or an answer's parts.
pub fn numbered(payload: &str) -> Option<u32> {
    payload.strip_prefix('[')?.split([',', ']']).next()?.parse().ok()
}
