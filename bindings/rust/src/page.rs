//! A page or a script of the application's own, bound to it: values, functions and styles, by their names.

use std::collections::VecDeque;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use crate::error::{Error, Status};
use crate::event::{Event, Level};
use crate::json::{FromJson, ToJson, Value};
use crate::native::{Api, Reply, Shelf, lock};
use crate::view::{Driven, Driver, Takes, Threaded, Turn, View, ViewOptions, milliseconds};

/// How long `open` waits for a page, which may have to be built.
const OPENING: Duration = Duration::from_secs(60);
/// How long `call` waits for an answer.
const ANSWERING: Duration = Duration::from_secs(10);
/// The most events kept for an application that does not take them.
const MOST_EVENTS: usize = 4096;

/// A page of the application's own, bound to it: a `.fletx` file with its `.moss` styles, or an `.html` one.
///
/// It is a [`View`], with the values, the functions and the styles it shares. Names and types of a Froglet page are checked at
/// each call: the error names the nearest one. Values go as JSON: [`ToJson`] and [`FromJson`] for Rust's own, `…_json` for
/// the text itself.
pub struct Page<D: Driver = Driven> {
    view: View<D>,
    watch: bool,
    listeners: Shelf<D, dyn FnMut(&str)>,
    heard: Mutex<Heard>,
}

/// What the page said and the application has not taken.
#[derive(Default)]
struct Heard {
    said: VecDeque<Event>,
    /// A listener is being told.
    telling: bool,
}

impl<D: Driver> Deref for Page<D> {
    type Target = View<D>;

    fn deref(&self) -> &View<D> {
        &self.view
    }
}

impl Page {
    /// The page of a file, or of a folder, there and drawn; built first when it is Froglet's and it changed. The application
    /// runs it, on this thread. The error says why it cannot be there, with the file, the line and the column.
    pub fn open(path: impl AsRef<Path>, options: ViewOptions) -> Result<Page, Error> {
        let page = Page::new(options)?;
        page.show(path)?;
        page.started()
    }

    /// The same from texts, the page first: `&[("hud.fletx", "…"), ("hud.moss", "…")]`.
    pub fn from_sources(files: &[(&str, &str)], options: ViewOptions) -> Result<Page, Error> {
        let page = Page::new(options)?;
        page.show_sources(files)?;
        page.started()
    }

    fn started(self) -> Result<Page, Error> {
        // (A mistake is this error alone: `hear` would write it too.)
        self.view.wait_loaded(OPENING)?;
        self.hear()?;
        Ok(self)
    }

    /// Nothing yet: [`Page::show`] says what.
    pub fn new(options: ViewOptions) -> Result<Page, Error> {
        let watch = options.watch;
        View::new(options).map(|view| Page::over(view, watch))
    }

    /// The page's turn, now, as [`View::update`]: what listens to a value, and what the page calls, is called from here.
    pub fn update(&self) -> Result<Turn, Error> {
        let turn = self.view.update()?;
        self.hear()?;
        Ok(turn)
    }
}

impl Page<Threaded> {
    /// A page that a thread of the library's runs. Nothing yet: [`Page::show`], then [`Page::wait_loaded`] or
    /// [`Event::Loaded`]. The functions given to it are called on that thread, so they are `Send`:
    ///
    /// ```compile_fail,E0277
    /// use lilyframe_embed::{Page, ViewOptions};
    ///
    /// let (page, bag) = (Page::threaded(ViewOptions::default()).unwrap(), std::rc::Rc::new(3));
    /// page.define("count", move || *bag);
    /// ```
    pub fn threaded(options: ViewOptions) -> Result<Page<Threaded>, Error> {
        let watch = options.watch;
        View::threaded(options).map(|view| Page::over(view, watch))
    }
}

impl<D: Driver> Page<D> {
    fn over(view: View<D>, watch: bool) -> Page<D> {
        Page { view, watch, listeners: Shelf::new(), heard: Mutex::default() }
    }

    /// Shows the page of a file or of a folder in the place of this one. The functions given stay.
    pub fn show(&self, path: impl AsRef<Path>) -> Result<(), Error> {
        self.handle.open(path.as_ref())
    }

    /// The same from texts, the page first.
    pub fn show_sources(&self, files: &[(&str, &str)]) -> Result<(), Error> {
        self.handle.open_sources(files)
    }

    // ---- Values. ----

    /// Gives the page a value. The one it has already costs nothing.
    pub fn set(&self, name: &str, value: impl ToJson) -> Result<(), Error> {
        self.set_json(name, &value.to_json())
    }

    /// The last value, the application's or the page's.
    pub fn get<T: FromJson>(&self, name: &str) -> Result<T, Error> {
        read(name, &self.get_json(name)?)
    }

    /// Gives the page a value, in JSON.
    pub fn set_json(&self, name: &str, json: &str) -> Result<(), Error> {
        self.handle.set(name, json)
    }

    /// The last value, in JSON.
    pub fn get_json(&self, name: &str) -> Result<String, Error> {
        let none = || Error::new(Status::InvalidArgument, format!("{name} has no value: the page has not given one"));
        self.handle.get(name)?.ok_or_else(none)
    }

    /// Calls `listener` with the value when the page changes it: from `update`, `poll` and the waits. What the application
    /// sets itself is not told; a value of another type goes to the standard error.
    pub fn on_change<T: FromJson + 'static, F: FnMut(T) + 'static>(&self, name: &str, listener: F)
    where
        D: Takes<(String, F)>,
    {
        self.listeners.listen(name, (name.to_owned(), listener), |(name, listener), json| match read(name, json) {
            Ok(value) => listener(value),
            Err(why) => eprintln!("{why}"),
        });
    }

    /// The same with the value's JSON.
    pub fn on_value<F: FnMut(&str) + 'static>(&self, name: &str, listener: F)
    where
        D: Takes<F>,
    {
        self.listeners.listen(name, listener, |listener, json| listener(json));
    }

    // ---- The page's functions. ----

    /// Calls a function of the page's and gives its answer: `page.call::<i64>("heal", 10)`; several arguments are a tuple,
    /// none is `()`. Not from a function the page is calling: [`Page::send`].
    pub fn call<T: FromJson>(&self, function: &str, arguments: impl Arguments) -> Result<T, Error> {
        read(function, &self.call_json(function, &arguments.list())?)
    }

    /// The same without waiting; a failure is told on the page's console.
    pub fn send(&self, function: &str, arguments: impl Arguments) -> Result<(), Error> {
        self.send_json(function, &arguments.list())
    }

    /// Calls a function of the page's with a JSON array, `"[10]"`, and gives its answer in JSON.
    pub fn call_json(&self, function: &str, arguments: &str) -> Result<String, Error> {
        self.result(self.start(function, arguments)?, ANSWERING)
    }

    /// The same without waiting.
    pub fn send_json(&self, function: &str, arguments: &str) -> Result<(), Error> {
        self.handle.call(function, arguments, false).map(drop)
    }

    /// Calls a function whose answer is taken later, by its number: [`Event::Returned`], then [`Page::result`].
    pub fn start(&self, function: &str, arguments: &str) -> Result<u32, Error> {
        self.handle.call(function, arguments, true)
    }

    /// The answer in JSON to a call, taken once, waited for this long; an error `Timeout`: it is not there yet.
    pub fn result(&self, call: u32, time: Duration) -> Result<String, Error> {
        let answer = self.handle.result(call, milliseconds(time));
        self.hear()?;
        answer
    }

    // ---- The application's functions. ----

    /// Gives the page a function by its name: `|item: String| price(&item)`. Its parameters are [`FromJson`]; its answer is
    /// [`ToJson`], or a `Result` whose error is thrown where the page called. It runs inside the page's turn. A panic is told
    /// to the page and goes no further. With an [`Answer`] as its first parameter, it answers later. The page keeps it, and what
    /// it keeps, until the page ends or [`Page::undefine`]: if it needs the page itself, give it a `Weak`.
    pub fn define<A, F: Function<A> + 'static>(&self, name: &str, function: F) -> Result<(), Error>
    where
        D: Takes<F>,
    {
        self.handle.define(name, function, |f, arguments, reply| {
            let given = Value::parse(arguments);
            match given.as_ref().and_then(Value::items) {
                Some(given) => f.run(given, reply),
                None => reply.give(Err("the arguments are no list".to_owned())),
            }
        })
    }

    /// The same with JSON: the arguments, an array, and the answer or the error.
    pub fn define_json<F: FnMut(&str) -> Result<String, String> + 'static>(&self, name: &str, function: F) -> Result<(), Error>
    where
        D: Takes<F>,
    {
        self.handle.define(name, function, |f, arguments, reply| {
            let answer = f(arguments);
            reply.give(answer);
        })
    }

    /// Takes a function back: it is not called any more.
    pub fn undefine(&self, name: &str) -> Result<(), Error> {
        self.handle.undefine(name)
    }

    /// Answers an [`Event::Call`], with JSON or an error.
    pub fn answer(&self, ask: u32, answer: Result<&str, &str>) -> Result<(), Error> {
        self.handle.api.answer(self.handle.id, ask, answer)
    }

    // ---- Styles, and what the page is. ----

    /// Changes a MOSS token (`"color.accent"`) or a CSS custom property (`"--accent"`); `""` gives it back its own value.
    pub fn set_style(&self, name: &str, value: &str) -> Result<(), Error> {
        self.handle.style(name, value)
    }

    /// What a Froglet page shares, with its types and its comments; None for another page.
    pub fn describe(&self) -> Result<Option<Value>, Error> {
        Ok(self.handle.describe()?.as_deref().and_then(Value::parse))
    }

    // ---- What the page says. ----

    /// The oldest event not taken yet; None: there is none.
    pub fn poll(&self) -> Result<Option<Event>, Error> {
        self.hear()?;
        Ok(lock(&self.heard).said.pop_front())
    }

    /// Waits as [`View::wait_loaded`].
    pub fn wait_loaded(&self, time: Duration) -> Result<(), Error> {
        self.view.wait_loaded(time).and(self.hear())
    }

    /// Waits as [`View::wait_idle`].
    pub fn wait_idle(&self, time: Duration) -> Result<(), Error> {
        self.view.wait_idle(time).and(self.hear())
    }

    /// Takes what the page said: its listeners are told on this thread, one at a time.
    fn hear(&self) -> Result<(), Error> {
        let mut heard = lock(&self.heard);
        // (A listener that asks something of the page comes back here: whoever tells it goes on with what is new.)
        if heard.telling {
            return Ok(());
        }
        let mut mistaken = false;
        while let Some(event) = self.view.poll()? {
            match &event {
                Event::Value { name, json } => {
                    heard.telling = true;
                    drop(heard);
                    let tell = || self.listeners.named(name).iter().for_each(|listener| lock(listener)(json));
                    let told = catch_unwind(AssertUnwindSafe(tell));
                    heard = lock(&self.heard);
                    heard.telling = false;
                    if let Err(panic) = told {
                        drop(heard);
                        resume_unwind(panic);
                    }
                }
                Event::Diagnostic(said) if self.watch => {
                    mistaken |= said.error;
                    eprintln!("{said}");
                }
                // (A build that fails is told by its mistakes, then as a whole.)
                Event::LoadFailed { why } if self.watch && !mistaken => eprintln!("{why}"),
                Event::Console { level: Level::Error, text } if self.watch => eprintln!("{text}"),
                _ => {}
            }
            if heard.said.len() == MOST_EVENTS {
                heard.said.pop_front();
            }
            heard.said.push_back(event);
        }
        Ok(())
    }
}

/// A Froglet script without a page (`.flet`): rules, tools, mods. What a [`Page`] has, but no picture.
pub struct Script(Page);

impl Script {
    /// The script of a file, started; built first when it changed. This thread runs it, inside `call`, `update` and the waits.
    pub fn open(path: impl AsRef<Path>) -> Result<Script, Error> {
        Page::open(path, ViewOptions { width: 1, height: 1, ..ViewOptions::default() }).map(Script)
    }

    /// The same, loaded again with its values when its files are saved.
    pub fn watched(path: impl AsRef<Path>) -> Result<Script, Error> {
        Page::open(path, ViewOptions { width: 1, height: 1, watch: true, ..ViewOptions::default() }).map(Script)
    }

    /// The same from texts, the script first.
    pub fn from_sources(files: &[(&str, &str)]) -> Result<Script, Error> {
        Page::from_sources(files, ViewOptions { width: 1, height: 1, ..ViewOptions::default() }).map(Script)
    }
}

impl Deref for Script {
    type Target = Page;

    fn deref(&self) -> &Page {
        &self.0
    }
}

fn read<T: FromJson>(name: &str, json: &str) -> Result<T, Error> {
    let value = Value::parse(json).as_ref().and_then(T::from_json);
    value.ok_or_else(|| {
        let wanted = std::any::type_name::<T>();
        Error::new(Status::InvalidArgument, format!("{name}: {json} is no {wanted}"))
    })
}

/// The arguments of a call: one value, a tuple of them, or `()`.
pub trait Arguments {
    /// They as a JSON array.
    fn list(&self) -> String;
}

impl<T: ToJson> Arguments for T {
    fn list(&self) -> String {
        [self].to_json()
    }
}

/// What a function given to a page returns: a value, nothing, or a `Result`.
pub trait IntoAnswer {
    /// The answer in JSON, or why there is none.
    fn into_answer(self) -> Result<String, String>;
}

impl<T: ToJson> IntoAnswer for T {
    fn into_answer(self) -> Result<String, String> {
        Ok(self.to_json())
    }
}

impl IntoAnswer for () {
    fn into_answer(self) -> Result<String, String> {
        Ok("null".to_owned())
    }
}

impl<T: IntoAnswer, E: ToString> IntoAnswer for Result<T, E> {
    fn into_answer(self) -> Result<String, String> {
        self.map_err(|e| e.to_string()).and_then(IntoAnswer::into_answer)
    }
}

/// The answer to a call of the page's, for when it is there, from any thread: the first parameter of a function that does not
/// answer at once. Dropped, it tells the page that there is none.
///
/// A page that waits (Froglet's `extern "app" fun price(item: String): Int`) cannot be answered later: it gets null.
pub struct Answer {
    api: &'static Api,
    view: u64,
    /// None: nobody waits for it, or not any more.
    ask: Option<u32>,
}

impl Answer {
    /// Gives it: a value, or a `Result` whose error is thrown where the page called.
    pub fn send(mut self, answer: impl IntoAnswer) {
        self.give(answer.into_answer());
    }

    fn give(&mut self, answer: Result<String, String>) {
        if let Some(ask) = self.ask.take() {
            // (It fails for a page that is gone alone.)
            let _ = self.api.answer(self.view, ask, answer.as_ref().map(String::as_str).map_err(String::as_str));
        }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.give(Err("the application has no answer".to_owned()));
    }
}

/// A function a page can be given: a closure of up to six parameters that are [`FromJson`], after an [`Answer`] or not, whose
/// result is an [`IntoAnswer`].
pub trait Function<Parameters> {
    /// Calls it with these arguments, and gives its answer.
    #[doc(hidden)]
    fn run(&mut self, given: &[Value], reply: &mut Reply);
}

fn argument<T: FromJson>(given: &[Value], at: usize) -> Result<T, String> {
    let value = given.get(at).unwrap_or(&Value::Null);
    T::from_json(value).ok_or_else(|| format!("argument {}: {value} is no {}", at + 1, std::any::type_name::<T>()))
}

fn at_most(count: usize, given: &[Value]) -> Result<(), String> {
    // (JavaScript gives null for an argument that was left out.)
    match given.iter().rposition(|value| !value.is_null()) {
        Some(last) if last >= count => Err(format!("{} arguments for a function of {count}", last + 1)),
        _ => Ok(()),
    }
}

macro_rules! functions {
    ($count:literal $($name:ident $value:ident $at:literal)*) => {
        impl<Run, Out, $($name),*> Function<($($name,)*)> for Run
        where
            Run: FnMut($($name),*) -> Out,
            Out: IntoAnswer,
            $($name: FromJson,)*
        {
            fn run(&mut self, given: &[Value], reply: &mut Reply) {
                let mut call = || {
                    at_most($count, given)?;
                    self($(argument::<$name>(given, $at)?),*).into_answer()
                };
                reply.give(call());
            }
        }

        impl<Run, $($name),*> Function<(Answer, $($name,)*)> for Run
        where
            Run: FnMut(Answer, $($name),*),
            $($name: FromJson,)*
        {
            fn run(&mut self, given: &[Value], reply: &mut Reply) {
                let mut call = || {
                    at_most($count, given)?;
                    $(let $value = argument::<$name>(given, $at)?;)*
                    self(Answer { api: reply.api, view: reply.view, ask: reply.later() }, $($value),*);
                    Ok(())
                };
                if let Err(why) = call() {
                    reply.give(Err(why));
                }
            }
        }

        impl<$($name: ToJson),*> Arguments for ($($name,)*) {
            fn list(&self) -> String {
                let ($($value,)*) = self;
                let all: &[&dyn ToJson] = &[$($value),*];
                all.to_json()
            }
        }
    };
}

// A threaded page is any thread's.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Page<Threaded>>();
};

functions!(0);
functions!(1 A a 0);
functions!(2 A a 0 B b 1);
functions!(3 A a 0 B b 1 C c 2);
functions!(4 A a 0 B b 1 C c 2 E e 3);
functions!(5 A a 0 B b 1 C c 2 E e 3 G g 4);
functions!(6 A a 0 B b 1 C c 2 E e 3 G g 4 H h 5);
