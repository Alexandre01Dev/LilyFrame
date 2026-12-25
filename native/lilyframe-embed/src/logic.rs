//! The program of a page or of a script, in Froglet: the library `frog build --lib` made of it, or its bytecode run by
//! FletVm's library, loaded here; and this library standing between it and the engine.
//!
//! The engine opens a page's Froglet library by its path and by the name its functions start with. It is given this library
//! itself, whose functions named `lfe_froglet_…` pass every call on: so what the page says to the application stays here
//! (`send` on a channel `lf:…`), what it asks the application is answered at once, and several pages run together, each
//! with its own copy of a library that has one runtime (Froglet's Docs/froglet/c-abi.md).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

use lilyframe_host::froglet::FrogletWorld;

use crate::bound;
use crate::library;

/// Messages of the author's own kept for the application.
const MAX_SAID: usize = 1024;

// ---- Froglet's C interface. ----

#[repr(C)]
struct FletString {
    utf8: *mut c_char,
    length: usize,
}

/// What a page asks its host (`FrogletDomCall`): the operation, its receiver, its texts and its numbers.
#[repr(C)]
pub struct DomCall {
    pub op: u32,
    reserved: u32,
    pub node: i64,
    pub other: i64,
    pub number: i64,
    text: *const u8,
    text_length: usize,
    text2: *const u8,
    text2_length: usize,
}

impl DomCall {
    /// # Safety
    /// The call is a library's, for the time of its call.
    pub unsafe fn texts(&self) -> (String, String) {
        // SAFETY: as the caller says; an absent text is null or has no length.
        let read = |at: *const u8, length: usize| {
            if at.is_null() || length == 0 {
                String::new()
            } else {
                String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(at, length) }).into_owned()
            }
        };
        (read(self.text, self.text_length), read(self.text2, self.text2_length))
    }

    /// # Safety
    /// As `texts`.
    unsafe fn starts_with(&self, what: &[u8]) -> bool {
        // SAFETY: as the caller says.
        !self.text.is_null()
            && self.text_length >= what.len()
            && unsafe { std::slice::from_raw_parts(self.text, what.len()) } == what
    }
}

/// The answer (`FrogletDomResult`): its text is the host's until its next answer.
#[repr(C)]
pub struct DomResult {
    status: i32,
    has_text: i32,
    value: i64,
    text: *const u8,
    text_length: usize,
    nodes: *const i64,
    node_count: usize,
}

impl DomResult {
    pub const NOTHING: DomResult = DomResult {
        status: 0,
        has_text: 0,
        value: 0,
        text: std::ptr::null(),
        text_length: 0,
        nodes: std::ptr::null(),
        node_count: 0,
    };

    pub fn value(value: i64) -> DomResult {
        DomResult { value, ..DomResult::NOTHING }
    }

    /// `text` stays the host's until its next answer. `status`: 0, or 1 for a refusal, whose reason it is.
    pub fn text(status: i32, text: &str) -> DomResult {
        DomResult { status, has_text: 1, text: text.as_ptr(), text_length: text.len(), ..DomResult::NOTHING }
    }
}

pub type HostFn = unsafe extern "C" fn(*mut c_void, *const DomCall, *mut DomResult);

/// What a host may set when it makes a runtime (`FrogletWorldConfig`). 0: the default. (An older one reads `size` bytes of it.)
#[repr(C)]
struct WorldConfig {
    size: u32,
    pressure_percent: u32,
    quota_bytes: u64,
    gc_threshold: u64,
    pool_capacity: u64,
    fail_at: u64,
    fail_one_in: u64,
    fail_seed: u64,
    fuel_per_tick: u64,
    slowdown_percent: u64,
    profile: *const c_char,
    gc_budget_ns: u64,
    gc_idle_only: u64,
    trim_threshold_bytes: u64,
}

/// What a call may spend in bytecode, which is what an author runs while writing: about ten seconds of an endless loop, then an
/// error with its line, where the application would hang. `$FLETVM_STEPS` and `$FLETVM_MEMORY` say otherwise.
const STEPS: i64 = 100_000_000;
const BYTES: i64 = 512 << 20;

/// The operations of std.dom met here.
pub const SEND: u32 = 5;
pub const GET_ATTRIBUTE: u32 = 47;
/// What a generated call that wants its answer at once writes before its JSON.
const ASK: &str = "lf:app ";

#[derive(Clone, Copy)]
struct Functions {
    create: unsafe extern "C" fn(*mut *mut c_void) -> i32,
    destroy: unsafe extern "C" fn(*mut c_void),
    error_code: unsafe extern "C" fn(*const c_void) -> *const c_char,
    error_message: unsafe extern "C" fn(*const c_void) -> *const c_char,
    string_free: unsafe extern "C" fn(*mut FletString),
    start: unsafe extern "C" fn(*mut c_void) -> i32,
    attach: unsafe extern "C" fn(*mut c_void, Option<HostFn>, *mut c_void) -> i32,
    dispatch: unsafe extern "C" fn(*mut c_void, i64, i64) -> i32,
    message: unsafe extern "C" fn(*mut c_void, i64, *const u8, usize, *const u8, usize) -> i32,
    forget: Option<unsafe extern "C" fn(*mut c_void, i64) -> i32>,
    create_with: Option<unsafe extern "C" fn(*mut *mut c_void, *const WorldConfig) -> i32>,
    /// FletVm's library only: reads the bytecode and runs its top level.
    open: Option<unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut FletString) -> i32>,
    /// FletVm's library only: the most a call may spend, in steps and in bytes held; 0 for no limit.
    limits: Option<unsafe extern "C" fn(*mut c_void, i64, i64) -> i32>,
}

// ---- Libraries, one runtime each. ----

/// A library in memory, for as long as the process is there.
struct Image {
    path: PathBuf,
    stamp: Option<(SystemTime, u64)>,
    prefix: String,
    functions: Functions,
    busy: bool,
}

static IMAGES: Mutex<Vec<Image>> = Mutex::new(Vec::new());

/// One image, taken for one runtime.
struct Taken(usize);

impl Drop for Taken {
    fn drop(&mut self) {
        IMAGES.lock().unwrap_or_else(PoisonError::into_inner)[self.0].busy = false;
    }
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let about = std::fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// The library at `path` for one runtime: loaded the first time; when it is in use already, or its file is another than the
/// one loaded, a copy of it is (a system loads one file once).
fn take(path: &Path, prefix: &str) -> Result<(Taken, Functions), String> {
    let mut images = IMAGES.lock().unwrap_or_else(PoisonError::into_inner);
    let now = stamp(path);
    let same = |i: &Image| i.path == path && i.prefix == prefix;
    if let Some(at) = images.iter().position(|i| same(i) && !i.busy && i.stamp == now) {
        images[at].busy = true;
        return Ok((Taken(at), images[at].functions));
    }
    let functions = if images.iter().any(|i| i.path == path) {
        let folder =
            library::Folder::new(0).map_err(|e| format!("{} could not be copied for a second page: {e}", path.display()))?;
        let copy = folder.path().join(path.file_name().unwrap_or_default());
        std::fs::copy(path, &copy).map_err(|e| format!("{} could not be copied for a second page: {e}", path.display()))?;
        // (The copy's file goes at once: the system keeps what it loaded. Windows keeps the file too, until the process ends.)
        functions_of(&copy, prefix)?
    } else {
        functions_of(path, prefix)?
    };
    images.push(Image { path: path.to_owned(), stamp: now, prefix: prefix.to_owned(), functions, busy: true });
    Ok((Taken(images.len() - 1), functions))
}

fn functions_of(path: &Path, prefix: &str) -> Result<Functions, String> {
    let module = library::open_library(path)?;
    let find = |name: &str| library::symbol(module, &format!("{prefix}_{name}\0"));
    let need =
        |name: &str| find(name).ok_or_else(|| format!("{} has no {prefix}_{name}: is it built by this frog?", path.display()));
    let abi = need("abi_version")?;
    // SAFETY: the functions of a library `frog build --lib` made, of the types its C interface says (version 1 or 2, read first).
    unsafe {
        let abi = std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(abi)();
        if !(1..=2).contains(&abi) {
            return Err(format!("{} speaks version {abi} of Froglet's C interface; this library speaks 2", path.display()));
        }
        let attach = find("dom_attach").ok_or_else(|| {
            format!("{} is not a page's or a script's library, or an older frog built it: build it again", path.display())
        })?;
        Ok(Functions {
            create: std::mem::transmute(need("runtime_create")?),
            destroy: std::mem::transmute(need("runtime_destroy")?),
            error_code: std::mem::transmute(need("error_code")?),
            error_message: std::mem::transmute(need("error_message")?),
            string_free: std::mem::transmute(need("string_free")?),
            start: std::mem::transmute(need("start")?),
            attach: std::mem::transmute(attach),
            dispatch: std::mem::transmute(need("dom_dispatch")?),
            message: std::mem::transmute(need("dom_message")?),
            forget: find("dom_forget").map(|f| std::mem::transmute(f)),
            create_with: find("runtime_create_with").map(|f| std::mem::transmute(f)),
            open: find("open").map(|f| std::mem::transmute(f)),
            limits: find("limits").map(|f| std::mem::transmute(f)),
        })
    }
}

/// What runs a page's or a script's logic.
#[derive(Debug, Clone, PartialEq)]
pub enum Program {
    /// Its library, and the name its functions start with.
    Native(PathBuf, String),
    /// Its bytecode.
    Bytecode(PathBuf),
}

/// Froglet's machine as this library loads it, beside itself.
const MACHINE: &str = "fletvm_dom";

/// A program with its runtime made: its top level has run, nothing else of it.
pub struct Running {
    functions: Functions,
    runtime: *mut c_void,
    _taken: Taken,
}

impl Running {
    pub fn start(program: &Program) -> Result<Running, String> {
        let (taken, functions) = match program {
            Program::Native(path, prefix) => take(path, prefix)?,
            Program::Bytecode(_) => take(&library::machine()?, MACHINE)?,
        };
        let mut runtime = std::ptr::null_mut();
        // The collector looks at every value of the machine's: not at each call's end, only once enough of them wait.
        let settings = WorldConfig {
            size: size_of::<WorldConfig>() as u32,
            pressure_percent: 0,
            quota_bytes: 0,
            gc_threshold: 0,
            pool_capacity: 0,
            fail_at: 0,
            fail_one_in: 0,
            fail_seed: 0,
            fuel_per_tick: 0,
            slowdown_percent: 0,
            profile: std::ptr::null(),
            gc_budget_ns: 0,
            gc_idle_only: 1,
            trim_threshold_bytes: 0,
        };
        // SAFETY: the library's own functions, given where to write its runtime, and settings that say their size.
        let status = match (program, functions.create_with) {
            (Program::Bytecode(_), Some(create)) => unsafe { create(&mut runtime, &settings) },
            _ => unsafe { (functions.create)(&mut runtime) },
        };
        let running = Running { functions, runtime, _taken: taken };
        if status != 0 {
            return Err(if runtime.is_null() { "its runtime could not be made".to_owned() } else { running.error() });
        }
        if let Program::Bytecode(path) = program {
            let open = functions.open.ok_or("Froglet's machine cannot open bytecode: it is of another version")?;
            let path = path.to_str().ok_or("the bytecode's path is not Unicode")?;
            if let (Some(limits), None, None) =
                (functions.limits, std::env::var_os("FLETVM_STEPS"), std::env::var_os("FLETVM_MEMORY"))
            {
                // SAFETY: the runtime just made.
                running.done(unsafe { limits(runtime, STEPS, BYTES) })?;
            }
            let mut said = FletString { utf8: std::ptr::null_mut(), length: 0 };
            // SAFETY: the runtime just made, a text and its length, and where to write the answer, freed after it is read.
            let (status, why) = unsafe {
                let status = open(runtime, path.as_ptr(), path.len(), &mut said);
                let why = if said.utf8.is_null() {
                    String::new()
                } else {
                    String::from_utf8_lossy(std::slice::from_raw_parts(said.utf8.cast::<u8>(), said.length)).into_owned()
                };
                (functions.string_free)(&mut said);
                (status, why)
            };
            if status != 0 || !why.is_empty() {
                return Err(if why.is_empty() { running.error() } else { why });
            }
        }
        Ok(running)
    }

    /// The last failure's code and message.
    pub fn error(&self) -> String {
        // SAFETY: the runtime there is; texts it keeps until its next call.
        let (code, message) = unsafe {
            (
                library::text_at((self.functions.error_code)(self.runtime)),
                library::text_at((self.functions.error_message)(self.runtime)),
            )
        };
        if code.is_empty() || message.starts_with(&code) { message } else { format!("{code}: {message}") }
    }

    fn done(&self, status: i32) -> Result<(), String> {
        if status == 0 { Ok(()) } else { Err(self.error()) }
    }

    /// # Safety
    /// `context` is what `host` takes, good until this ends.
    pub unsafe fn attach(&self, host: HostFn, context: *mut c_void) -> Result<(), String> {
        // SAFETY: as the caller says.
        self.done(unsafe { (self.functions.attach)(self.runtime, Some(host), context) })
    }

    pub fn begin(&self) -> Result<(), String> {
        // SAFETY: the runtime there is.
        self.done(unsafe { (self.functions.start)(self.runtime) })
    }

    pub fn dispatch(&self, listener: i64) -> Result<(), String> {
        // SAFETY: as above; a listener the program gave.
        self.done(unsafe { (self.functions.dispatch)(self.runtime, listener, 0) })
    }

    pub fn message(&self, listener: i64, channel: &str, payload: &str) -> Result<(), String> {
        // SAFETY: as above, and two texts by their lengths.
        self.done(unsafe {
            (self.functions.message)(self.runtime, listener, channel.as_ptr(), channel.len(), payload.as_ptr(), payload.len())
        })
    }

    pub fn forget(&self, listener: i64) {
        if let Some(forget) = self.functions.forget {
            // SAFETY: as above; nothing names this listener any more.
            unsafe { forget(self.runtime, listener) };
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: the runtime this owns, ended once.
        unsafe { (self.functions.destroy)(self.runtime) };
    }
}

// ---- What the program says to the application. ----

/// Whose program it is, and the messages of its author's own.
pub struct Side {
    pub view: u64,
    pub epoch: u64,
    said: RefCell<VecDeque<(String, String)>>,
}

impl Side {
    pub fn new(view: u64, epoch: u64) -> Rc<Side> {
        Rc::new(Side { view, epoch, said: RefCell::default() })
    }

    pub fn take_said(&self) -> VecDeque<(String, String)> {
        std::mem::take(&mut self.said.borrow_mut())
    }

    pub fn send(&self, channel: String, payload: String) {
        if channel.starts_with("lf:") {
            if let Ok(shared) = crate::view::find(self.view) {
                shared.spoken(self.epoch, &channel, &payload);
            }
            return;
        }
        let mut said = self.said.borrow_mut();
        if said.len() < MAX_SAID {
            said.push_back((channel, payload));
        }
    }

    /// The answer to an attribute that is a question to the application, kept in `keep`; None: it is an attribute.
    pub fn attribute(&self, call: &DomCall, keep: &RefCell<String>) -> Option<DomResult> {
        // SAFETY: a library's call, met during it.
        if call.op != GET_ATTRIBUTE || !unsafe { call.starts_with(ASK.as_bytes()) } {
            return None;
        }
        // SAFETY: as above.
        let (asked, _) = unsafe { call.texts() };
        let answer = bound::ask_now(self.view, self.epoch, &asked[ASK.len()..]);
        let mut keep = keep.borrow_mut();
        *keep = answer;
        Some(DomResult::text(0, &keep))
    }
}

// ---- This library, as the engine opens it. ----

/// The runtime the engine holds: the program's, and the engine's own host behind this one. (Shared, never borrowed whole for
/// itself: the program calls its host from inside the calls it is given.)
struct Between {
    running: Option<Running>,
    side: Rc<Side>,
    host: Cell<Option<HostFn>>,
    context: Cell<*mut c_void>,
    answer: RefCell<String>,
}

thread_local! {
    /// What the engine's next runtime on this thread is made of.
    static NEXT: RefCell<Option<(Running, Rc<Side>)>> = const { RefCell::new(None) };
}

/// The world of a page whose logic is `program`.
pub fn world(program: &Program, side: &Rc<Side>) -> Result<(FrogletWorld, Place), String> {
    let running = Running::start(program)?;
    let place = Place::free()?;
    NEXT.with(|n| *n.borrow_mut() = Some((running, side.clone())));
    let world = FrogletWorld::open(&place.path, "lfe_froglet");
    // (Not taken: what the engine opened is not this library. Its file was replaced, and that name brought the new one.)
    if NEXT.with(|n| n.borrow_mut().take()).is_some() {
        let file = library::own_file().unwrap_or_else(|| place.path.clone());
        return Err(format!("{} was replaced or moved while it is in use: start the program again", file.display()));
    }
    Ok((world?, place))
}

/// This library's own file by one of its names: the engine runs one page a name, and `lib/../lib/x` is another than `lib/x`.
pub struct Place {
    path: PathBuf,
    number: usize,
}

static PLACES: Mutex<Vec<bool>> = Mutex::new(Vec::new());

impl Place {
    fn free() -> Result<Place, String> {
        let own = library::own_file()
            .ok_or("this library's own file is not found (is it linked in the program?): pages of Froglet need it")?;
        let (Some(folder), Some(name)) = (own.parent(), own.file_name()) else {
            return Err("this library's own file has no folder".to_owned());
        };
        let mut places = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
        let number = places.iter().position(|busy| !busy).unwrap_or(places.len());
        if number == places.len() {
            places.push(false);
        }
        let mut path = folder.to_owned();
        if let Some(last) = folder.file_name() {
            for _ in 0..number {
                path.push("..");
                path.push(last);
            }
        } else if number > 0 {
            return Err("this library lies at a disk's root: one page of Froglet runs at a time there".to_owned());
        }
        places[number] = true;
        path.push(name);
        Ok(Place { path, number })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        PLACES.lock().unwrap_or_else(PoisonError::into_inner)[self.number] = false;
    }
}

unsafe extern "C" fn between(context: *mut c_void, call: *const DomCall, result: *mut DomResult) {
    // SAFETY: the context given at `attach`, a `Between` that lives until its runtime is destroyed; the library's call and
    // where it reads the answer.
    let (b, asked) = unsafe { (&*context.cast::<Between>(), &*call) };
    let mine = catch_unwind(AssertUnwindSafe(|| {
        if asked.op == SEND {
            // SAFETY: a library's call, during it.
            let (channel, payload) = unsafe { asked.texts() };
            b.side.send(channel, payload);
            return Some(DomResult::NOTHING);
        }
        b.side.attribute(asked, &b.answer)
    }));
    let answer = match mine {
        Ok(Some(answer)) => answer,
        Ok(None) => {
            if let Some(host) = b.host.get() {
                // SAFETY: the engine's own host with its own context, given the call as it came.
                unsafe { host(b.context.get(), call, result) };
                return;
            }
            DomResult::text(1, "no page is attached")
        }
        Err(_) => DomResult::text(1, "the application's side failed on this call"),
    };
    // SAFETY: as above.
    unsafe { result.write(answer) };
}

/// # Safety
/// `at` is a runtime `lfe_froglet_runtime_create` gave, not destroyed.
unsafe fn between_at<'a>(at: *const c_void) -> &'a Between {
    // SAFETY: as the caller says; the engine uses it on one thread.
    unsafe { &*at.cast::<Between>() }
}

#[cfg(test)]
mod tests {
    /// (froglet.h's, on a machine of 64 bits: two numbers of 32 bits, then twelve fields of 64.)
    #[test]
    fn the_settings_are_as_froglet_reads_them() {
        assert_eq!(size_of::<super::WorldConfig>(), 104);
        assert_eq!(std::mem::offset_of!(super::WorldConfig, gc_idle_only), 88);
    }
}

#[unsafe(no_mangle)]
extern "C" fn lfe_froglet_abi_version() -> i32 {
    2
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_runtime_create(out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return 1;
    }
    let next = NEXT.with(|n| n.borrow_mut().take());
    let made = next.map(|(running, side)| {
        Box::new(Between {
            running: Some(running),
            side,
            host: Cell::new(None),
            context: Cell::new(std::ptr::null_mut()),
            answer: RefCell::default(),
        })
    });
    let status = i32::from(made.is_none());
    // SAFETY: where the engine reads its runtime; null when nothing was to be made (another caller than this library).
    unsafe { out.write(made.map_or(std::ptr::null_mut(), |b| Box::into_raw(b).cast())) };
    status
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_runtime_destroy(runtime: *mut c_void) {
    if !runtime.is_null() {
        // SAFETY: made by `create`, ended once.
        let mut between = unsafe { Box::from_raw(runtime.cast::<Between>()) };
        // (The program ends while its host is still there.)
        drop(between.running.take());
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_error_code(runtime: *const c_void) -> *const c_char {
    if runtime.is_null() {
        return c"".as_ptr();
    }
    // SAFETY: a runtime of ours.
    let b = unsafe { between_at(runtime) };
    // SAFETY: the program's own.
    b.running.as_ref().map_or(c"".as_ptr(), |r| unsafe { (r.functions.error_code)(r.runtime) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_error_message(runtime: *const c_void) -> *const c_char {
    if runtime.is_null() {
        return c"".as_ptr();
    }
    // SAFETY: a runtime of ours.
    let b = unsafe { between_at(runtime) };
    // SAFETY: the program's own.
    b.running.as_ref().map_or(c"".as_ptr(), |r| unsafe { (r.functions.error_message)(r.runtime) })
}

/// (Nothing of ours gives a text to free: the engine asks for the function.)
#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_string_free(_: *mut c_void) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_start(runtime: *mut c_void) -> i32 {
    // SAFETY: a runtime of ours, and the program's own function.
    unsafe { between_at(runtime) }.running.as_ref().map_or(1, |r| unsafe { (r.functions.start)(r.runtime) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_dom_attach(runtime: *mut c_void, host: Option<HostFn>, context: *mut c_void) -> i32 {
    // SAFETY: a runtime of ours.
    let b = unsafe { between_at(runtime) };
    b.host.set(host);
    b.context.set(context);
    // SAFETY: the program's own function; `between` with this runtime, which outlives the program's.
    b.running.as_ref().map_or(1, |r| unsafe { (r.functions.attach)(r.runtime, Some(between), runtime) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_dom_dispatch(runtime: *mut c_void, listener: i64, event: i64) -> i32 {
    // SAFETY: as `start`.
    unsafe { between_at(runtime) }.running.as_ref().map_or(1, |r| unsafe { (r.functions.dispatch)(r.runtime, listener, event) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_dom_message(
    runtime: *mut c_void,
    listener: i64,
    channel: *const u8,
    channel_length: usize,
    payload: *const u8,
    payload_length: usize,
) -> i32 {
    // SAFETY: as `start`; the engine's texts passed on.
    unsafe { between_at(runtime) }
        .running
        .as_ref()
        .map_or(1, |r| unsafe { (r.functions.message)(r.runtime, listener, channel, channel_length, payload, payload_length) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lfe_froglet_dom_forget(runtime: *mut c_void, listener: i64) -> i32 {
    // SAFETY: as `start`.
    if let Some(r) = &unsafe { between_at(runtime) }.running {
        r.forget(listener);
    }
    0
}
