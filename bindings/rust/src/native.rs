//! The C interface (native/lilyframe-embed/include/lilyframe_embed.h): the library found and loaded, its structures, and
//! its calls that take a pointer made safe. The only module with unsafe code. A function of numbers alone is declared safe
//! to call, from any thread: the header promises that a wrong number is a status and nothing worse.

use std::any::Any;
use std::cell::RefCell;
use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
use std::ffi::{CStr, CString, c_char, c_void};
use std::marker::PhantomData;
use std::mem::offset_of;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use crate::error::{Error, Status};
use crate::picture::{Format, Frame, Rect};
use crate::view::{Driver, Takes, Wake};

const ABI: u32 = 1;

pub const OK: u32 = 0;
pub const BUFFER_TOO_SMALL: u32 = 2;
pub const NOTHING: u32 = 3;
pub const INVALID_VIEW: u32 = 5;
const BUSY: u32 = 13;

pub const SURFACE_PIXELS: u32 = 0;
pub const SURFACE_IOSURFACE: u32 = 1;

const MAX_DIRTY: usize = 8;

// ---- The header's structures. ----

#[repr(C)]
pub struct LibraryOptions {
    size: u32,
    flags: u32,
    scripts_library: *const c_char,
    data_folder: *const c_char,
    frog: *const c_char,
    page_host: *const c_char,
    reserved: [*const c_void; 3],
}

#[repr(C)]
#[derive(Default)]
pub struct RawMachine {
    size: u32,
    pub abi: u32,
    pub surfaces: u32,
    pub targets: u32,
    pub scripts: u32,
    pub max_side: u32,
    pub max_pixels: u64,
    pub max_views: u32,
    pub web: u32,
}

/// `lfe_view_options` without its wake: `Handle::create` adds it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RawOptions {
    pub flags: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub format: u32,
    pub grants: u32,
    pub color_scheme: u32,
    pub max_fps: u32,
    pub draw_threads: u32,
}

#[repr(C)]
pub struct ViewOptions {
    size: u32,
    options: RawOptions,
    wake: Option<unsafe extern "C" fn(*mut c_void, u64)>,
    context: *mut c_void,
    reserved: [*const c_void; 4],
}

#[repr(C)]
pub struct Source {
    name: *const c_char,
    text: *const c_char,
    length: u32,
    reserved: u32,
}

#[repr(C)]
pub struct RawFrame {
    size: u32,
    kind: u32,
    since: u64,
    device: *mut c_void,
    number: u64,
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    scale: f32,
    dirty_count: u32,
    dirty: [Rect; MAX_DIRTY],
    pixels: *const u8,
    surface: *mut c_void,
    token: u64,
}

#[repr(C)]
#[derive(Default)]
pub struct RawEvent {
    size: u32,
    pub kind: u32,
    pub value: i32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub text_length: u32,
}

const _: () = {
    assert!(size_of::<RawEvent>() == 32 && size_of::<Rect>() == 16);
    #[cfg(target_pointer_width = "64")]
    assert!(
        size_of::<LibraryOptions>() == 64
            && offset_of!(LibraryOptions, page_host) == 32
            && size_of::<Source>() == 24
            && size_of::<RawMachine>() == 40
            && offset_of!(RawMachine, web) == 36
            && size_of::<ViewOptions>() == 88
            && offset_of!(ViewOptions, wake) == 40
            && size_of::<RawFrame>() == 208
            && offset_of!(RawFrame, pixels) == 184
    );
};

// ---- Its functions. ----

/// The library's functions, as fields named as in the header.
macro_rules! functions {
    ($($name:ident: $kind:ty;)*) => {
        pub struct Functions { $(pub $name: $kind,)* }

        impl Functions {
            /// # Safety
            /// `library` is a loaded lilyframe_embed of this ABI.
            unsafe fn find(library: *mut c_void) -> Result<Functions, String> {
                Ok(Functions {
                    // SAFETY: a function of this name has this signature in the ABI the library says it has.
                    $($name: unsafe { std::mem::transmute::<*mut c_void, $kind>(system::symbol(library, stringify!($name))?) },)*
                })
            }
        }
    };
}

type Text = unsafe extern "C" fn(u64, *const c_char, u32) -> u32;
type AppFunction = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u32, *mut c_void);

functions! {
    lfe_version: extern "C" fn() -> *const c_char;
    lfe_last_error: unsafe extern "C" fn(*mut c_char, u32, *mut u32) -> u32;
    lfe_init: unsafe extern "C" fn(u32, *const LibraryOptions) -> u32;
    lfe_machine_info: unsafe extern "C" fn(*mut RawMachine) -> u32;
    lfe_view_create: unsafe extern "C" fn(u32, *const ViewOptions, *mut u64) -> u32;
    lfe_view_destroy: extern "C" fn(u64) -> u32;
    lfe_view_load_folder: unsafe extern "C" fn(u64, *const c_char, *const c_char) -> u32;
    lfe_view_load_file: unsafe extern "C" fn(u64, *const c_char) -> u32;
    lfe_view_load_html: Text;
    lfe_view_update: unsafe extern "C" fn(u64, *mut f64) -> u32;
    lfe_view_resize: extern "C" fn(u64, u32, u32, f32) -> u32;
    lfe_view_focus: extern "C" fn(u64, u32) -> u32;
    lfe_view_visible: extern "C" fn(u64, u32) -> u32;
    lfe_view_color_scheme: extern "C" fn(u64, u32) -> u32;
    lfe_view_copy_pixels: unsafe extern "C" fn(u64, *mut RawFrame, *mut u8, u64) -> u32;
    lfe_view_acquire: unsafe extern "C" fn(u64, *mut RawFrame) -> u32;
    lfe_view_release: extern "C" fn(u64) -> u32;
    lfe_view_alpha_at: unsafe extern "C" fn(u64, f32, f32, *mut u32) -> u32;
    lfe_view_poll: unsafe extern "C" fn(u64, *mut RawEvent, *mut c_char, u32) -> u32;
    lfe_view_wait: extern "C" fn(u64, u32, u32) -> u32;
    lfe_view_pointer: extern "C" fn(u64, u32, f32, f32, u32, u32) -> u32;
    lfe_view_wheel: extern "C" fn(u64, f32, f32, f32, f32, u32, u32) -> u32;
    lfe_view_key: unsafe extern "C" fn(u64, u32, u32, u32, *const c_char) -> u32;
    lfe_view_text: Text;
    lfe_view_compose: unsafe extern "C" fn(u64, *const c_char, u32, u32, u32) -> u32;
    lfe_view_clipboard: Text;
    lfe_key_from_name: unsafe extern "C" fn(*const c_char) -> u32;
    lfe_view_post: Text;
    lfe_view_open: unsafe extern "C" fn(u64, *const c_char) -> u32;
    lfe_view_open_sources: unsafe extern "C" fn(u64, *const Source, u32) -> u32;
    lfe_view_set: unsafe extern "C" fn(u64, *const c_char, *const c_char, u32) -> u32;
    lfe_view_get: unsafe extern "C" fn(u64, *const c_char, *mut c_char, u32, *mut u32) -> u32;
    lfe_view_call: unsafe extern "C" fn(u64, *const c_char, *const c_char, u32, *mut u32) -> u32;
    lfe_view_result: unsafe extern "C" fn(u64, u32, u32, *mut c_char, u32, *mut u32) -> u32;
    lfe_view_define: unsafe extern "C" fn(u64, *const c_char, Option<AppFunction>, *mut c_void) -> u32;
    lfe_view_answer: unsafe extern "C" fn(u64, u32, *const c_char, u32, *const c_char) -> u32;
    lfe_view_style: unsafe extern "C" fn(u64, *const c_char, *const c_char) -> u32;
    lfe_view_describe: unsafe extern "C" fn(u64, *mut c_char, u32, *mut u32) -> u32;
    lfe_view_allow: unsafe extern "C" fn(u64, *const c_char, *const c_char, *const c_char) -> u32;
    lfe_view_run: unsafe extern "C" fn(u64, *const c_char, *const c_char, u32, *mut u32) -> u32;
    lfe_view_go: extern "C" fn(u64, u32) -> u32;
    lfe_reply_json: unsafe extern "C" fn(*mut c_void, *const c_char, u32) -> u32;
    lfe_reply_error: unsafe extern "C" fn(*mut c_void, *const c_char) -> u32;
    lfe_reply_later: unsafe extern "C" fn(*mut c_void, *mut u32) -> u32;
}

// ---- The library, found and loaded. ----

/// The library, loaded for the life of the process: its threads and its views do not outlive its code.
pub struct Api {
    pub f: Functions,
    file: PathBuf,
}

/// The library; `given`: where the application says it is.
pub fn api(given: Option<&Path>) -> Result<&'static Api, Error> {
    static LOADED: Mutex<Option<&'static Api>> = Mutex::new(None);
    let mut loaded = lock(&LOADED);
    if let Some(api) = *loaded {
        return match given {
            Some(file) if file != api.file => {
                Err(Error::new(Status::AlreadySet, format!("the library is loaded already, from {}", api.file.display())))
            }
            _ => Ok(api),
        };
    }
    let api: &'static Api = Box::leak(Box::new(load(find(places(given))?)?));
    *loaded = Some(api);
    Ok(api)
}

/// Where the library may be, the likeliest first.
fn places(given: Option<&Path>) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = given.map(Path::to_owned).into_iter().collect();
    places.extend(std::env::var_os("LILYFRAME_EMBED").map(PathBuf::from));
    let file = format!("{DLL_PREFIX}lilyframe_embed{DLL_SUFFIX}");
    let program = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    if let Some(folder) = program.as_deref().and_then(Path::parent) {
        places.push(folder.join(&file));
        if cfg!(target_os = "macos") {
            places.push(folder.join("../Frameworks").join(&file));
        }
    }
    // (Never in a program that ships: its user's machine may have something else at that path.)
    if cfg!(debug_assertions) {
        places.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../lib").join(&file));
    }
    places
}

fn find(places: Vec<PathBuf>) -> Result<PathBuf, Error> {
    let there = places.iter().find(|p| p.is_file());
    there.cloned().ok_or_else(|| {
        let looked: Vec<String> = places.iter().map(|p| p.display().to_string()).collect();
        let why = format!("the LilyFrame library is not there: looked for {} (bindings/build.sh makes it)", looked.join(", "));
        Error::new(Status::NoLibrary, why)
    })
}

fn load(file: PathBuf) -> Result<Api, Error> {
    let failed = |why: String| Error::new(Status::NoLibrary, format!("{}: {why}", file.display()));
    // (Absolute: without a folder in its name, the system would look for it elsewhere.)
    let full = std::path::absolute(&file).map_err(|e| failed(e.to_string()))?;
    // SAFETY: the library the application chose; its first function has kept its signature in every ABI.
    let f = unsafe {
        let library = system::open(&full).map_err(failed)?;
        let abi = system::symbol(library, "lfe_abi_version").map_err(failed)?;
        let abi = std::mem::transmute::<*mut c_void, extern "C" fn() -> u32>(abi)();
        if abi != ABI {
            let why = format!("{}: the library has ABI {abi}, this crate is made for ABI {ABI}", file.display());
            return Err(Error::new(Status::AbiMismatch, why));
        }
        Functions::find(library).map_err(failed)?
    };
    Ok(Api { f, file })
}

#[cfg(unix)]
mod system {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    unsafe extern "C" {
        fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    const NOW: c_int = 2;
    const LOCAL: c_int = if cfg!(target_vendor = "apple") { 4 } else { 0 };

    fn failure() -> String {
        // SAFETY: null, or a text of this thread's that stays until its next call of these functions.
        let why = unsafe { dlerror() };
        if why.is_null() {
            return "unknown to the system".to_owned();
        }
        // SAFETY: as above.
        unsafe { CStr::from_ptr(why) }.to_string_lossy().into_owned()
    }

    /// # Safety
    /// Loading a library runs its code.
    pub unsafe fn open(file: &Path) -> Result<*mut c_void, String> {
        let file = CString::new(file.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: a text that ends with a NUL.
        let library = unsafe { dlopen(file.as_ptr(), NOW | LOCAL) };
        if library.is_null() { Err(failure()) } else { Ok(library) }
    }

    /// # Safety
    /// `library` comes from `open`.
    pub unsafe fn symbol(library: *mut c_void, name: &str) -> Result<*mut c_void, String> {
        let name = CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: a library that is loaded, a text that ends with a NUL.
        let at = unsafe { dlsym(library, name.as_ptr()) };
        if at.is_null() { Err(failure()) } else { Ok(at) }
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::{CString, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(file: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// What the library itself needs is looked for beside it.
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 8;

    fn failure(what: &str) -> String {
        format!("{what}: {}", std::io::Error::last_os_error())
    }

    /// # Safety
    /// Loading a library runs its code.
    pub unsafe fn open(file: &Path) -> Result<*mut c_void, String> {
        let file: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a text that ends with a NUL.
        let library = unsafe { LoadLibraryExW(file.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if library.is_null() { Err(failure("LoadLibraryExW")) } else { Ok(library) }
    }

    /// # Safety
    /// `library` comes from `open`.
    pub unsafe fn symbol(library: *mut c_void, name: &str) -> Result<*mut c_void, String> {
        let text = CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: a library that is loaded, a text that ends with a NUL.
        let at = unsafe { GetProcAddress(library, text.as_ptr()) };
        if at.is_null() { Err(failure(name)) } else { Ok(at) }
    }
}

// ---- What goes in. ----

fn c_text(text: &str) -> Result<CString, Error> {
    CString::new(text).map_err(|_| Error::new(Status::InvalidArgument, format!("a text with a NUL in it: {text:?}")))
}

/// A path as the library takes it: absolute (an empty one stays so), UTF-8, and ended by a NUL.
pub fn path(path: &Path) -> Result<CString, Error> {
    if path.as_os_str().is_empty() {
        return Ok(CString::default());
    }
    let wrong = |why: String| Error::new(Status::InvalidArgument, format!("{}: {why}", path.display()));
    let full = std::path::absolute(path).map_err(|e| wrong(e.to_string()))?;
    c_text(full.to_str().ok_or_else(|| wrong("a path that is not Unicode".to_owned()))?)
}

/// What a page is opened by, as the library takes it: an address of the web as it is, else a path.
fn place(given: &Path) -> Result<CString, Error> {
    let is = |text: &str, scheme: &str| text.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme));
    match given.to_str() {
        Some(address) if is(address, "http://") || is(address, "https://") => c_text(address),
        _ => path(given),
    }
}

/// Why something failed, as the library takes it: a text of a page or a panic may be long, and hold a NUL.
fn why(text: &str) -> CString {
    let text: String = text.chars().take(4000).map(|c| if c == '\0' { ' ' } else { c }).collect();
    CString::new(text).unwrap_or_default()
}

fn length(length: usize) -> Result<u32, Error> {
    u32::try_from(length).map_err(|_| Error::new(Status::InvalidArgument, "a text of 4 GiB or more"))
}

impl Api {
    /// Whether the call did something (`LFE_OK`) or had nothing to do (`LFE_NOTHING`), else its error.
    pub fn check(&self, status: u32) -> Result<bool, Error> {
        match status {
            OK => Ok(true),
            NOTHING => Ok(false),
            failed => Err(Error::new(failed.into(), self.last_error())),
        }
    }

    fn last_error(&self) -> String {
        // SAFETY: a buffer of the size told.
        let write = |text, capacity, length: &mut u32| unsafe { (self.f.lfe_last_error)(text, capacity, length) };
        read(write).1
    }

    /// A text of the library's, or None when it has none.
    fn text(&self, write: impl FnMut(*mut c_char, u32, &mut u32) -> u32) -> Result<Option<String>, Error> {
        let (status, text) = read(write);
        Ok(self.check(status)?.then_some(text))
    }

    /// Answers a question of the page's. What is no JSON is told to the page as an error.
    pub fn answer(&self, view: u64, ask: u32, answer: Result<&str, &str>) -> Result<(), Error> {
        let fail = |text: &str| {
            // SAFETY: no JSON, and a text that ends with a NUL.
            self.check(unsafe { (self.f.lfe_view_answer)(view, ask, null(), 0, why(text).as_ptr()) }).map(drop)
        };
        let json = match answer {
            Ok(json) => json,
            Err(text) => return fail(text),
        };
        // SAFETY: a text and its length, and no error.
        let status = unsafe { (self.f.lfe_view_answer)(view, ask, json.as_ptr().cast(), length(json.len())?, null()) };
        self.check(status).map(drop).inspect_err(|e| drop(fail(&e.to_string())))
    }

    pub fn version(&self) -> String {
        // SAFETY: a constant of the library's that ends with a NUL.
        unsafe { CStr::from_ptr((self.f.lfe_version)()) }.to_string_lossy().into_owned()
    }

    pub fn init(
        &self,
        scripts: Option<&CStr>,
        data: Option<&CStr>,
        frog: Option<&CStr>,
        page_host: Option<&CStr>,
    ) -> Result<(), Error> {
        let options = LibraryOptions {
            size: size_of::<LibraryOptions>() as u32,
            flags: 0,
            scripts_library: scripts.map_or(null(), CStr::as_ptr),
            data_folder: data.map_or(null(), CStr::as_ptr),
            frog: frog.map_or(null(), CStr::as_ptr),
            page_host: page_host.map_or(null(), CStr::as_ptr),
            reserved: [null(); 3],
        };
        // SAFETY: a structure and texts that outlive the call.
        self.check(unsafe { (self.f.lfe_init)(ABI, &options) }).map(drop)
    }

    pub fn machine(&self) -> Result<RawMachine, Error> {
        let mut machine = RawMachine { size: size_of::<RawMachine>() as u32, ..RawMachine::default() };
        // SAFETY: a structure whose size is set.
        self.check(unsafe { (self.f.lfe_machine_info)(&mut machine) }).map(|_| machine)
    }

    pub fn key(&self, name: &str) -> u32 {
        // SAFETY: a text that ends with a NUL.
        CString::new(name).map_or(0, |name| unsafe { (self.f.lfe_key_from_name)(name.as_ptr()) })
    }
}

/// A text the library writes in a buffer, asked for again with more room when it is longer.
fn read(mut write: impl FnMut(*mut c_char, u32, &mut u32) -> u32) -> (u32, String) {
    let mut text = vec![0u8; 1024];
    loop {
        let mut length = 0;
        let status = write(text.as_mut_ptr().cast(), text.len() as u32, &mut length);
        if matches!(status, OK | BUFFER_TOO_SMALL) && length as usize >= text.len() && length < u32::MAX {
            text.resize(length as usize + 1, 0);
            continue;
        }
        return (status, String::from_utf8_lossy(&text[..(length as usize).min(text.len())]).into_owned());
    }
}

pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- What a view keeps of the application's. ----

type Shared<F> = Arc<Mutex<Box<F>>>;

/// Functions of the application's by their names, for a view driven by `D`.
pub struct Shelf<D, F: ?Sized>(Mutex<Vec<(String, Shared<F>)>>, PhantomData<fn(D)>);

// SAFETY: what is here goes to another thread with its view alone. One that may, `View<Threaded>`, takes only functions that
// may too (`Takes`, asked for wherever one is put here); the other, `View<Driven>`, does not leave its thread.
unsafe impl<D, F: ?Sized> Send for Shelf<D, F> {}
// SAFETY: as above; each function is behind its own lock.
unsafe impl<D, F: ?Sized> Sync for Shelf<D, F> {}

/// (Whether it may leave its thread is the shelf's to say, by `Takes`, and not its type's.)
#[allow(clippy::arc_with_non_send_sync)]
fn shared<F: ?Sized>(f: Box<F>) -> Shared<F> {
    Arc::new(Mutex::new(f))
}

impl<D, F: ?Sized> Shelf<D, F> {
    pub fn new() -> Shelf<D, F> {
        Shelf(Mutex::new(Vec::new()), PhantomData)
    }

    pub fn named(&self, name: &str) -> Vec<Shared<F>> {
        lock(&self.0).iter().filter(|(n, _)| n == name).map(|(_, f)| f.clone()).collect()
    }

    /// Puts one in the place of the one of that name, or takes that one away; gives it back.
    fn put(&self, name: &str, function: Option<Box<F>>) -> Option<Shared<F>> {
        let mut all = lock(&self.0);
        let before = all.iter().position(|(n, _)| n == name).map(|at| all.swap_remove(at).1);
        all.extend(function.map(|f| (name.to_owned(), shared(f))));
        before
    }
}

impl<D> Shelf<D, dyn FnMut(&str)> {
    /// Adds one, beside those of the same name; `tell` calls it.
    pub fn listen<F: 'static>(&self, name: &str, mut f: F, tell: fn(&mut F, &str))
    where
        D: Takes<F>,
    {
        lock(&self.0).push((name.to_owned(), shared(Box::new(move |json| tell(&mut f, json)))));
    }
}

type Function = dyn FnMut(&str, &mut Reply);

/// What the library may call until the view is destroyed.
struct Kept<D> {
    api: &'static Api,
    view: AtomicU64,
    wake: Option<Wake>,
    functions: Shelf<D, Function>,
}

/// The answer to a call of the page's, given while the function it called runs.
pub struct Reply<'a> {
    pub api: &'static Api,
    pub view: u64,
    raw: *mut c_void,
    during: PhantomData<&'a ()>,
}

impl Reply<'_> {
    /// The answer in JSON, or why there is none, thrown where the page called.
    pub fn give(&mut self, answer: Result<String, String>) {
        let fail = |text: &str| {
            // SAFETY: the reply of the call under way, and a text that ends with a NUL.
            unsafe { (self.api.f.lfe_reply_error)(self.raw, why(text).as_ptr()) };
        };
        let json = match answer {
            Ok(json) => json,
            Err(text) => return fail(&text),
        };
        let given = length(json.len()).and_then(|length| {
            // SAFETY: the reply of the call under way, a text and its length.
            self.api.check(unsafe { (self.api.f.lfe_reply_json)(self.raw, json.as_ptr().cast(), length) })
        });
        if let Err(error) = given {
            fail(&error.to_string());
        }
    }

    /// The number to answer by later (`Api::answer`); None when nobody waits for an answer, or the page cannot wait.
    pub fn later(&mut self) -> Option<u32> {
        let mut ask = 0;
        // SAFETY: the reply of the call under way, and a number to write.
        (unsafe { (self.api.f.lfe_reply_later)(self.raw, &mut ask) } == OK).then_some(ask)
    }
}

/// What a panic said.
fn said(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no reason was given")
}

/// The page's thread, inside its turn: the page calls a function of the application's.
unsafe extern "C" fn answer<D>(
    context: *mut c_void,
    name: *const c_char,
    arguments: *const c_char,
    length: u32,
    reply: *mut c_void,
) {
    // SAFETY: `Handle` keeps it until the library says that the view has ended.
    let kept = unsafe { &*context.cast::<Kept<D>>() };
    let mut reply = Reply { api: kept.api, view: kept.view.load(Ordering::Relaxed), raw: reply, during: PhantomData };
    if name.is_null() || arguments.is_null() {
        return reply.give(Err("a call without a name or without arguments".to_owned()));
    }
    // SAFETY: a text that ends with a NUL, and one by its length, that stay until this returns.
    let (name, arguments) =
        unsafe { (CStr::from_ptr(name).to_string_lossy(), std::slice::from_raw_parts(arguments.cast(), length as usize)) };
    let call = || {
        let Some(function) = kept.functions.named(&name).pop() else { return };
        match function.try_lock() {
            Ok(mut f) => f(&String::from_utf8_lossy(arguments), &mut reply),
            Err(TryLockError::Poisoned(f)) => f.into_inner()(&String::from_utf8_lossy(arguments), &mut reply),
            Err(TryLockError::WouldBlock) => reply.give(Err(format!("{name} is running already"))),
        };
    };
    if let Err(panic) = catch_unwind(AssertUnwindSafe(call)) {
        reply.give(Err(format!("{name} panicked: {}", said(&*panic))));
    }
}

// ---- A view. ----

/// The library's thread, or the application's own: rings the application.
unsafe extern "C" fn ring<D>(context: *mut c_void, _view: u64) {
    // SAFETY: `Handle` keeps it until the library says that the view has ended.
    let kept = unsafe { &*context.cast::<Kept<D>>() };
    if let Some(wake) = &kept.wake {
        // (A panic has told what it had to by now, on the standard error; it goes no further.)
        let _ = catch_unwind(AssertUnwindSafe(wake));
    }
}

/// A view of the library's, destroyed with this.
pub struct Handle<D: Driver> {
    pub api: &'static Api,
    pub id: u64,
    /// (None only while this is dropped.)
    kept: Option<Arc<Kept<D>>>,
    driver: PhantomData<D>,
}

impl<D: Driver> Handle<D> {
    pub fn create(options: &RawOptions, wake: Option<Wake>) -> Result<Handle<D>, Error> {
        let api = api(None)?;
        let kept = Arc::new(Kept::<D> { api, view: AtomicU64::new(0), wake, functions: Shelf::new() });
        let options = ViewOptions {
            size: size_of::<ViewOptions>() as u32,
            options: *options,
            wake: kept.wake.as_ref().map(|_| ring::<D> as _),
            context: Arc::as_ptr(&kept).cast_mut().cast(),
            reserved: [null(); 4],
        };
        let mut id = 0;
        // SAFETY: a structure that outlives the call; what is kept outlives the view (see Drop).
        api.check(unsafe { (api.f.lfe_view_create)(ABI, &options, &mut id) })?;
        kept.view.store(id, Ordering::Relaxed);
        Ok(Handle { api, id, kept: Some(kept), driver: PhantomData })
    }

    // ---- What the page and the application share. ----

    pub fn open(&self, given: &Path) -> Result<(), Error> {
        let given = place(given)?;
        // SAFETY: a text that ends with a NUL.
        self.api.check(unsafe { (self.api.f.lfe_view_open)(self.id, given.as_ptr()) }).map(drop)
    }

    pub fn open_sources(&self, files: &[(&str, &str)]) -> Result<(), Error> {
        let names = files.iter().map(|(name, _)| c_text(name)).collect::<Result<Vec<_>, _>>()?;
        let source = |((_, text), name): (&(&str, &str), &CString)| {
            Ok(Source { name: name.as_ptr(), text: text.as_ptr().cast(), length: length(text.len())?, reserved: 0 })
        };
        let sources = files.iter().zip(&names).map(source).collect::<Result<Vec<_>, Error>>()?;
        // SAFETY: as many structures as told, whose texts outlive the call.
        let status = unsafe { (self.api.f.lfe_view_open_sources)(self.id, sources.as_ptr(), length(sources.len())?) };
        self.api.check(status).map(drop)
    }

    pub fn set(&self, name: &str, json: &str) -> Result<(), Error> {
        let (name, count) = (c_text(name)?, length(json.len())?);
        // SAFETY: a text that ends with a NUL, and one with its length.
        self.api.check(unsafe { (self.api.f.lfe_view_set)(self.id, name.as_ptr(), json.as_ptr().cast(), count) }).map(drop)
    }

    pub fn get(&self, name: &str) -> Result<Option<String>, Error> {
        let name = c_text(name)?;
        // SAFETY: a text that ends with a NUL, and a buffer of the size told.
        self.api.text(|text, room, length| unsafe { (self.api.f.lfe_view_get)(self.id, name.as_ptr(), text, room, length) })
    }

    /// The call's number, when its answer is `wanted`.
    pub fn call(&self, function: &str, arguments: &str, wanted: bool) -> Result<u32, Error> {
        let (function, count) = (c_text(function)?, length(arguments.len())?);
        let mut call = 0;
        let number = if wanted { &raw mut call } else { null_mut() };
        // SAFETY: a text that ends with a NUL, one with its length, and a number to write, or null.
        let status = unsafe { (self.api.f.lfe_view_call)(self.id, function.as_ptr(), arguments.as_ptr().cast(), count, number) };
        self.api.check(status).map(|_| call)
    }

    pub fn result(&self, call: u32, milliseconds: u32) -> Result<String, Error> {
        // SAFETY: a buffer of the size told.
        let write = |text, room, length: &mut u32| unsafe {
            (self.api.f.lfe_view_result)(self.id, call, milliseconds, text, room, length)
        };
        self.turned(self.api.text(write)).map(Option::unwrap_or_default)
    }

    /// Gives the page the function `f`, called through `call`.
    pub fn define<F: 'static>(&self, name: &str, mut f: F, call: fn(&mut F, &str, &mut Reply)) -> Result<(), Error>
    where
        D: Takes<F>,
    {
        let function = move |arguments: &str, reply: &mut Reply| call(&mut f, arguments, reply);
        // (The one before is let go once the library has seen that it is not running.)
        let _before = self.kept.as_ref().and_then(|kept| kept.functions.put(name, Some(Box::new(function))));
        self.give(name, Some(answer::<D>)).inspect_err(|_| {
            drop(self.kept.as_ref().and_then(|kept| kept.functions.put(name, None)));
        })
    }

    pub fn undefine(&self, name: &str) -> Result<(), Error> {
        self.give(name, None)?;
        drop(self.kept.as_ref().and_then(|kept| kept.functions.put(name, None)));
        Ok(())
    }

    fn give(&self, name: &str, function: Option<AppFunction>) -> Result<(), Error> {
        let (name, context) = (c_text(name)?, self.kept.as_ref().map_or(null(), Arc::as_ptr));
        // SAFETY: a text that ends with a NUL; what is kept outlives the view (see Drop).
        let status = unsafe { (self.api.f.lfe_view_define)(self.id, name.as_ptr(), function, context.cast_mut().cast()) };
        self.api.check(status).map(drop)
    }

    pub fn style(&self, name: &str, value: &str) -> Result<(), Error> {
        let (name, value) = (c_text(name)?, c_text(value)?);
        // SAFETY: texts that end with a NUL.
        self.api.check(unsafe { (self.api.f.lfe_view_style)(self.id, name.as_ptr(), value.as_ptr()) }).map(drop)
    }

    pub fn describe(&self) -> Result<Option<String>, Error> {
        // SAFETY: a buffer of the size told.
        self.api.text(|text, room, length| unsafe { (self.api.f.lfe_view_describe)(self.id, text, room, length) })
    }

    /// given: the names of the functions and of the values, with a space between; None: nothing any more.
    pub fn allow(&self, origin: &str, given: Option<(&str, &str)>) -> Result<(), Error> {
        let origin = c_text(origin)?;
        let given = given.map(|(functions, values)| Ok((c_text(functions)?, c_text(values)?))).transpose()?;
        let (functions, values) = given.as_ref().map_or((null(), null()), |(f, v)| (f.as_ptr(), v.as_ptr()));
        // SAFETY: texts that end with a NUL, or null.
        self.api.check(unsafe { (self.api.f.lfe_view_allow)(self.id, origin.as_ptr(), functions, values) }).map(drop)
    }

    /// The number of the script's call.
    pub fn run(&self, script: &str, origin: Option<&str>) -> Result<u32, Error> {
        let (origin, count) = (origin.map(c_text).transpose()?, length(script.len())?);
        let origin = origin.as_ref().map_or(null(), |origin| origin.as_ptr());
        let mut call = 0;
        // SAFETY: a text that ends with a NUL or null, one with its length, and a number to write.
        let status = unsafe { (self.api.f.lfe_view_run)(self.id, origin, script.as_ptr().cast(), count, &mut call) };
        let ran = self.api.check(status)?;
        if ran { Ok(call) } else { Err(Error::new(Status::Nothing, self.api.last_error())) }
    }

    pub fn go(&self, place: u32) -> Result<bool, Error> {
        self.api.check((self.api.f.lfe_view_go)(self.id, place))
    }

    /// After a turn of the page's on this thread: ends the views that a function let go of meanwhile.
    fn turned<T>(&self, answer: Result<T, Error>) -> Result<T, Error> {
        if !matches!(&answer, Err(e) if e.status() == Status::Busy) {
            let _ = ENDING.try_with(|ending| drop(ending.take()));
        }
        answer
    }

    // ---- The rest. ----

    pub fn wait(&self, what: u32, milliseconds: u32) -> Result<(), Error> {
        self.turned(self.api.check((self.api.f.lfe_view_wait)(self.id, what, milliseconds))).map(drop)
    }

    pub fn load_folder(&self, folder: &Path, page: &str) -> Result<(), Error> {
        let (folder, page) = (path(folder)?, c_text(page)?);
        // SAFETY: texts that end with a NUL.
        self.api.check(unsafe { (self.api.f.lfe_view_load_folder)(self.id, folder.as_ptr(), page.as_ptr()) }).map(drop)
    }

    pub fn load_file(&self, file: &Path) -> Result<(), Error> {
        let file = path(file)?;
        // SAFETY: a text that ends with a NUL.
        self.api.check(unsafe { (self.api.f.lfe_view_load_file)(self.id, file.as_ptr()) }).map(drop)
    }

    fn text(&self, call: Text, text: &str) -> Result<(), Error> {
        let length = length(text.len())?;
        // SAFETY: `call` is one of the library's functions that take a view, a text and its length.
        self.api.check(unsafe { call(self.id, text.as_ptr().cast(), length) }).map(drop)
    }

    pub fn load_html(&self, html: &str) -> Result<(), Error> {
        self.text(self.api.f.lfe_view_load_html, html)
    }

    pub fn typed(&self, text: &str) -> Result<(), Error> {
        self.text(self.api.f.lfe_view_text, text)
    }

    pub fn clipboard(&self, text: &str) -> Result<(), Error> {
        self.text(self.api.f.lfe_view_clipboard, text)
    }

    pub fn post(&self, json: &str) -> Result<(), Error> {
        self.text(self.api.f.lfe_view_post, json)
    }

    pub fn compose(&self, text: &str, start: usize, end: usize) -> Result<(), Error> {
        let (count, start, end) = (length(text.len())?, length(start)?, length(end)?);
        // SAFETY: a text and its length.
        self.api.check(unsafe { (self.api.f.lfe_view_compose)(self.id, text.as_ptr().cast(), count, start, end) }).map(drop)
    }

    pub fn key(&self, action: u32, key: u32, mods: u32, text: Option<&str>) -> Result<(), Error> {
        let text = text.map(c_text).transpose()?;
        // SAFETY: null, or a text that ends with a NUL.
        let status =
            unsafe { (self.api.f.lfe_view_key)(self.id, action, key, mods, text.as_deref().map_or(null(), CStr::as_ptr)) };
        self.api.check(status).map(drop)
    }

    /// Whether there is a new picture, and in how many seconds the page wants its next turn.
    pub fn update(&self) -> Result<(bool, f64), Error> {
        let mut next = -1.0;
        // SAFETY: a number to write.
        let drawn = self.turned(self.api.check(unsafe { (self.api.f.lfe_view_update)(self.id, &mut next) }))?;
        Ok((drawn, next))
    }

    pub fn alpha_at(&self, x: f32, y: f32) -> Result<u32, Error> {
        let mut alpha = 0;
        // SAFETY: a number to write.
        self.api.check(unsafe { (self.api.f.lfe_view_alpha_at)(self.id, x, y, &mut alpha) })?;
        Ok(alpha)
    }

    /// The status, and the event; its text is written in `buffer` when it fits.
    pub fn poll(&self, buffer: &mut [u8]) -> (u32, RawEvent) {
        let mut event = RawEvent { size: size_of::<RawEvent>() as u32, ..RawEvent::default() };
        let capacity = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: a structure whose size is set, a buffer of the size told.
        let status = unsafe { (self.api.f.lfe_view_poll)(self.id, &mut event, buffer.as_mut_ptr().cast(), capacity) };
        (status, event)
    }

    /// The newest picture written in `pixels`, which holds the one numbered `since`, its rows without a gap. An error
    /// `BufferTooSmall` says how many bytes it takes.
    pub fn copy_pixels(&self, since: u64, pixels: &mut [u8]) -> Result<Option<Frame>, (Error, usize)> {
        let mut raw = RawFrame::ask(SURFACE_PIXELS, since);
        // SAFETY: a structure whose size is set, a buffer of the size told.
        let status = unsafe { (self.api.f.lfe_view_copy_pixels)(self.id, &mut raw, pixels.as_mut_ptr(), pixels.len() as u64) };
        match self.api.check(status) {
            Ok(false) => Ok(None),
            Ok(true) => raw.checked().map(Some).map_err(|e| (e, 0)),
            Err(e) => Err((e, (raw.stride as usize).saturating_mul(raw.height as usize))),
        }
    }

    pub fn acquire(&self, kind: u32, since: u64) -> Result<Option<Held>, Error> {
        let mut raw = RawFrame::ask(kind, since);
        // SAFETY: a structure whose size is set.
        if !self.api.check(unsafe { (self.api.f.lfe_view_acquire)(self.id, &mut raw) })? {
            return Ok(None);
        }
        // (Its token first: a picture refused below is given back.)
        let mut held =
            Held { api: self.api, token: raw.token, frame: Frame::default(), pixels: raw.pixels, surface: raw.surface };
        held.frame = raw.checked()?;
        if if kind == SURFACE_PIXELS { raw.pixels.is_null() } else { raw.surface.is_null() } {
            return Err(Error::new(Status::Panic, "the library gave a picture without its pixels"));
        }
        Ok(Some(held))
    }
}

impl<D: Driver> Drop for Handle<D> {
    fn drop(&mut self) {
        let mut view = Ending { api: self.api, id: self.id, kept: self.kept.take() };
        if view.end() != BUSY {
            return;
        }
        // Let go of inside a wake or a function that a page is calling, which the library would wait for: the view ends
        // after it, on another thread, or on this one when the page belongs here.
        if D::THREADED {
            let _ = std::thread::Builder::new().spawn(move || drop(view));
        } else {
            let _ = ENDING.try_with(|ending| ending.borrow_mut().push(Box::new(view)));
        }
    }
}

thread_local! {
    static ENDING: RefCell<Vec<Box<dyn Any>>> = const { RefCell::new(Vec::new()) };
}

/// A view to destroy. What the library may call is let go of only when the library says that it will not, or never.
struct Ending<D> {
    api: &'static Api,
    id: u64,
    kept: Option<Arc<Kept<D>>>,
}

impl<D> Ending<D> {
    fn end(&mut self) -> u32 {
        let status = (self.api.f.lfe_view_destroy)(self.id);
        if matches!(status, OK | INVALID_VIEW) {
            self.kept = None;
        }
        status
    }
}

impl<D> Drop for Ending<D> {
    fn drop(&mut self) {
        if self.kept.is_some() {
            self.end();
            std::mem::forget(self.kept.take());
        }
    }
}

// ---- Pictures. ----

impl RawFrame {
    fn ask(kind: u32, since: u64) -> RawFrame {
        RawFrame {
            size: size_of::<RawFrame>() as u32,
            kind,
            since,
            device: null_mut(),
            number: 0,
            width: 0,
            height: 0,
            stride: 0,
            format: 0,
            scale: 0.0,
            dirty_count: 0,
            dirty: [Rect::default(); MAX_DIRTY],
            pixels: null(),
            surface: null_mut(),
            token: 0,
        }
    }

    /// The picture told, once its numbers are seen to agree with each other.
    fn checked(&self) -> Result<Frame, Error> {
        let within = |r: &Rect| {
            r.x.checked_add(r.width).is_some_and(|right| right <= self.width)
                && r.y.checked_add(r.height).is_some_and(|bottom| bottom <= self.height)
        };
        let row = self.width.checked_mul(4).is_some_and(|row| row <= self.stride);
        let bytes = (self.stride as usize).checked_mul(self.height as usize).is_some_and(|bytes| bytes <= isize::MAX as usize);
        match self.dirty.get(..self.dirty_count as usize) {
            Some(dirty) if row && bytes && dirty.iter().all(within) => Ok(Frame {
                number: self.number,
                width: self.width,
                height: self.height,
                stride: self.stride,
                format: if self.format == 0 { Format::Bgra } else { Format::Rgba },
                scale: self.scale,
                dirty: dirty.to_vec(),
            }),
            _ => Err(Error::new(Status::Panic, "the library described a picture whose numbers do not agree")),
        }
    }
}

/// A picture held without a copy: it does not change until this is dropped, whatever the page does, also after its view's
/// end. Four at most at a time: hold one or two.
pub struct Held {
    api: &'static Api,
    token: u64,
    frame: Frame,
    pixels: *const u8,
    surface: *mut c_void,
}

// SAFETY: a picture held is not written by anyone, and is given back from any thread.
unsafe impl Send for Held {}
// SAFETY: as above.
unsafe impl Sync for Held {}

impl Held {
    /// Its size, its number, and what changed.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// `frame().height` rows of `frame().stride` bytes, the top one first.
    pub fn pixels(&self) -> &[u8] {
        if self.pixels.is_null() {
            return &[];
        }
        // SAFETY: as many bytes as the library says, checked not to overflow, and unchanged until the release in Drop.
        unsafe { std::slice::from_raw_parts(self.pixels, self.frame.stride as usize * self.frame.height as usize) }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn surface(&self) -> *mut c_void {
        self.surface
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        (self.api.f.lfe_view_release)(self.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_that_is_not_there_is_told_with_the_places() {
        let error = find(vec!["/no/such/place/lilyframe".into(), "/nor/this/one".into()]).unwrap_err();
        assert_eq!(error.status(), Status::NoLibrary);
        assert!(error.to_string().contains("/no/such/place/lilyframe, /nor/this/one"), "{error}");
    }

    #[test]
    fn a_file_that_is_no_library_of_ours_is_refused() {
        let error = load(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).err().expect("no library");
        assert_eq!(error.status(), Status::NoLibrary);
        assert!(error.to_string().contains("Cargo.toml"), "{error}");
    }

    #[test]
    fn the_place_given_comes_first() {
        assert_eq!(places(Some(Path::new("/given")))[0], Path::new("/given"));
    }

    #[test]
    fn a_picture_whose_numbers_do_not_agree_is_refused() {
        let frame = || RawFrame { width: 10, height: 5, stride: 40, dirty_count: 1, ..RawFrame::ask(SURFACE_PIXELS, 0) };
        assert!(frame().checked().is_ok());
        assert!(RawFrame { stride: 39, ..frame() }.checked().is_err());
        assert!(RawFrame { dirty_count: 9, ..frame() }.checked().is_err());
        let dirty = [Rect { x: 9, y: 0, width: u32::MAX, height: 1 }; MAX_DIRTY];
        assert!(RawFrame { dirty, ..frame() }.checked().is_err());
    }
}
