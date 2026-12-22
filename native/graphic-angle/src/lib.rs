//! ANGLE, loaded at run time: where its library is taken from (`places`), its EGL display (`Display`), OpenGL ES
//! contexts made current on a thread (`Context`), its entry points (`Egl`, `Gl`: unsafe to call, as any C function
//! is) and, on macOS, a surface the GPU and the CPU (or Metal) share (`SharedSurface`, over an IOSurface).
//!
//! Nothing here panics when ANGLE is missing or unusable: every step answers an `Error`. Nothing here knows what the
//! contexts are used for.
//!
//! The library is looked for only in the places `places` lists, in order: a path the caller gives (absolute), the
//! folder of the running executable, then, on macOS only, the copy the system carries inside WebKit (a private
//! library of Apple's: present on every macOS since 13, but not ours to redistribute, and free to change with an
//! update; which is why every entry point and the version string are checked before anything is called). Never the
//! current folder, never a name searched for by the system's loader.

#![allow(non_snake_case)]

mod dl;
#[cfg(feature = "ffi")]
pub mod ffi;
#[cfg(target_os = "macos")]
mod shared;
mod tables;

#[cfg(target_os = "macos")]
pub use shared::SharedSurface;
pub use tables::{Egl, Gl};

use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// An EGL handle (display, config, context, surface, client buffer).
pub type Handle = *mut c_void;
/// A GL sync object.
pub type GlSync = *const c_void;

/// Why ANGLE cannot be had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// None of the places held a library that could be loaded (the places tried).
    NotFound(Vec<PathBuf>),
    /// The library lacks an entry point (its name).
    Missing(&'static str),
    /// No display of the platform's API (EGL's error).
    NoDisplay(i32),
    /// None of the system's graphics APIs gave a display (each one tried, and why).
    NoBackend(Vec<(&'static str, String)>),
    /// An EGL older than 1.4, or one that is not ANGLE's (its version string).
    Version(String),
    /// No RGBA8 OpenGL ES 3 configuration.
    NoConfig,
    /// A context could not be made (EGL's error).
    Context(i32),
    /// A surface could not be made.
    Surface(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::NotFound(p) if p.is_empty() => write!(f, "no place to look for ANGLE on this system"),
            Error::NotFound(p) => write!(f, "ANGLE could not be loaded from {}", p.iter().map(|x| x.display().to_string()).collect::<Vec<_>>().join(", ")),
            Error::Missing(n) => write!(f, "ANGLE lacks {n}"),
            Error::NoDisplay(e) => write!(f, "ANGLE gave no display (EGL error 0x{e:x})"),
            Error::NoBackend(v) if v.is_empty() => write!(f, "ANGLE has no graphics API to run on on this system"),
            Error::NoBackend(v) => write!(f, "ANGLE ran on none of this system's graphics APIs: {}", v.iter().map(|(n, why)| format!("{n} ({why})")).collect::<Vec<_>>().join(", ")),
            Error::Version(v) => write!(f, "unexpected EGL \"{v}\""),
            Error::NoConfig => write!(f, "ANGLE has no RGBA8 OpenGL ES 3 configuration"),
            Error::Context(e) => write!(f, "ANGLE made no context (EGL error 0x{e:x})"),
            Error::Surface(why) => write!(f, "ANGLE made no surface: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// A place ANGLE may be: its EGL library and its GLES library (the same file for WebKit's build).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub egl: PathBuf,
    pub gles: PathBuf,
}

/// The system's own ANGLE (WebKit's, macOS).
#[cfg(target_os = "macos")]
pub const SYSTEM_ANGLE: &str = "/System/Library/Frameworks/WebKit.framework/Versions/A/Frameworks/WebCore.framework/Versions/A/Frameworks/libANGLE-shared.dylib";

/// The files of an ANGLE shipped in a folder, as each platform names them: WebKit's single library first (macOS),
/// then the usual pair.
fn in_folder(dir: &Path) -> Vec<Place> {
    let pair = |e: &str, g: &str| Place { egl: dir.join(e), gles: dir.join(g) };
    let mut v = Vec::new();
    if cfg!(target_os = "macos") {
        v.push(pair("libANGLE-shared.dylib", "libANGLE-shared.dylib"));
        v.push(pair("libEGL.dylib", "libGLESv2.dylib"));
    } else if cfg!(windows) {
        v.push(pair("libEGL.dll", "libGLESv2.dll"));
    } else {
        v.push(pair("libEGL.so", "libGLESv2.so"));
    }
    v
}

/// Where ANGLE is looked for, in order: `given` (a file, the single library, or a folder holding it; absolute paths
/// only), the running executable's folder, then the system's copy (macOS). Never the current folder.
pub fn places(given: Option<&Path>) -> Vec<Place> {
    let mut v = Vec::new();
    if let Some(p) = given.filter(|p| p.is_absolute()) {
        if p.is_dir() {
            v.extend(in_folder(p));
        } else {
            v.push(Place { egl: p.to_path_buf(), gles: p.to_path_buf() });
        }
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).filter(|d| d.is_absolute()) {
        v.extend(in_folder(&dir));
    }
    #[cfg(target_os = "macos")]
    v.push(Place { egl: PathBuf::from(SYSTEM_ANGLE), gles: PathBuf::from(SYSTEM_ANGLE) });
    v
}

/// A graphics API ANGLE runs OpenGL ES on: its EGL_PLATFORM_ANGLE_TYPE_ANGLE, and the device asked of it (0: the GPU;
/// else EGL_PLATFORM_ANGLE_DEVICE_TYPE_ANGLE's value, a renderer on the CPU).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backend {
    pub name: &'static str,
    pub platform: i32,
    pub device: i32,
}

impl Backend {
    pub const METAL: Backend = Backend { name: "Metal", platform: 0x3489, device: 0 };
    pub const D3D11: Backend = Backend { name: "Direct3D 11", platform: 0x3208, device: 0 };
    /// Direct3D 11 drawn on the CPU (WARP, part of Windows): slow, but there without a usable GPU.
    pub const D3D11_WARP: Backend = Backend { name: "Direct3D 11 WARP", platform: 0x3208, device: 0x320B };
    /// OpenGL ES 2 only (WebGL 1).
    pub const D3D9: Backend = Backend { name: "Direct3D 9", platform: 0x3207, device: 0 };
    pub const VULKAN: Backend = Backend { name: "Vulkan", platform: 0x3450, device: 0 };
    /// Vulkan drawn on the CPU (SwiftShader, when it is shipped beside ANGLE).
    pub const SWIFTSHADER: Backend = Backend { name: "SwiftShader", platform: 0x3450, device: 0x3487 };
    pub const OPENGL: Backend = Backend { name: "OpenGL", platform: 0x320D, device: 0 };
    pub const OPENGLES: Backend = Backend { name: "OpenGL ES", platform: 0x320E, device: 0 };
}

/// The graphics APIs ANGLE is asked for on this system, in order: the first that gives a display with an OpenGL ES
/// configuration is kept for the process. Chosen by the system alone (no setting). ANGLE has no Direct3D 12 backend.
pub fn backends() -> &'static [Backend] {
    if cfg!(any(target_os = "macos", target_os = "ios")) {
        &[Backend::METAL, Backend::OPENGL, Backend::OPENGLES]
    } else if cfg!(windows) {
        &[Backend::D3D11, Backend::VULKAN, Backend::OPENGL, Backend::D3D11_WARP, Backend::D3D9]
    } else if cfg!(target_os = "android") {
        &[Backend::VULKAN, Backend::OPENGLES]
    } else if cfg!(unix) {
        &[Backend::VULKAN, Backend::OPENGL, Backend::OPENGLES, Backend::SWIFTSHADER]
    } else {
        &[]
    }
}

/// ANGLE's display: its library, its entry points, an EGL display on the first of the system's graphics APIs that
/// gives one (`backends`: Metal on macOS, Direct3D 11 on Windows, Vulkan on Linux and Android, then the others) and an
/// RGBA8 OpenGL ES 3 configuration (or OpenGL ES 2: WebGL 1 only). Contexts borrow it.
pub struct Display {
    egl: Egl,
    gl: Gl,
    display: Handle,
    config: Handle,
    version: String,
    place: Place,
    backend: Backend,
    max_major: u8,
    // The libraries stay loaded for the process's life (ANGLE keeps threads of its own: never unloaded).
    _libs: Vec<dl::Lib>,
}

// SAFETY: an EGL display and config are handles every thread may use; the tables are function pointers.
unsafe impl Send for Display {}
unsafe impl Sync for Display {}

impl Display {
    /// The process's display, opened at the first call (with `given` as `places` says); later calls give the same
    /// answer, the error included, whatever their `given`.
    pub fn shared(given: Option<&Path>) -> Result<&'static Display, &'static Error> {
        static SHARED: OnceLock<Result<Display, Error>> = OnceLock::new();
        SHARED.get_or_init(|| Display::open(given)).as_ref()
    }

    /// A display of the first place that gives one.
    pub fn open(given: Option<&Path>) -> Result<Display, Error> {
        let list = places(given);
        let mut tried = Vec::new();
        for place in list {
            // (The system's copy lives in the dyld shared cache: no file on disk, yet loadable.)
            let system = cfg!(target_os = "macos") && place.egl.as_os_str() == SYSTEM_ANGLE_OS;
            if !system && !(place.egl.is_file() && place.gles.is_file()) {
                continue;
            }
            match Display::open_at(&place) {
                Err(Error::NotFound(_)) => tried.push(place.egl.clone()),
                r => return r,
            }
        }
        Err(Error::NotFound(tried))
    }

    /// A display of the library at `place` (both paths absolute), on the first of `backends()` that gives one.
    pub fn open_at(place: &Place) -> Result<Display, Error> {
        Display::open_on(place, backends())
    }

    /// A display of the library at `place` on the first of `order` that gives one (`open_at` with the system's order).
    pub fn open_on(place: &Place, order: &[Backend]) -> Result<Display, Error> {
        if !place.egl.is_absolute() || !place.gles.is_absolute() {
            return Err(Error::NotFound(vec![place.egl.clone()]));
        }
        let egl_lib = dl::Lib::open(&place.egl).ok_or_else(|| Error::NotFound(vec![place.egl.clone()]))?;
        let gles_lib = if place.gles == place.egl { None } else { Some(dl::Lib::open(&place.gles).ok_or_else(|| Error::NotFound(vec![place.gles.clone()]))?) };
        let egl = Egl::load(&egl_lib).map_err(Error::Missing)?;
        let gl = Gl::load(gles_lib.as_ref().unwrap_or(&egl_lib)).map_err(Error::Missing)?;
        let mut failed = Vec::new();
        for &backend in order {
            // SAFETY: every entry point was found; the attribute lists end with EGL_NONE; strings copied at once; a
            // display that is not kept is terminated before the next is asked for.
            match unsafe { Display::display_on(&egl, backend) } {
                Ok((display, config, version, max_major)) => {
                    let mut libs = vec![egl_lib];
                    libs.extend(gles_lib);
                    return Ok(Display { egl, gl, display, config, version, place: place.clone(), backend, max_major, _libs: libs });
                }
                // Not ANGLE at all: no other API will change that.
                Err(e @ Error::Version(_)) => return Err(e),
                Err(e) => failed.push((backend.name, e.to_string())),
            }
        }
        Err(Error::NoBackend(failed))
    }

    /// An initialized EGL display of ANGLE on `backend`, its RGBA8 configuration (OpenGL ES 3, else 2), its version
    /// string and the OpenGL ES version its contexts can have.
    unsafe fn display_on(egl: &Egl, backend: Backend) -> Result<(Handle, Handle, String, u8), Error> {
        const EGL_PLATFORM_ANGLE_ANGLE: u32 = 0x3202;
        let mut attrs = vec![0x3203, backend.platform];
        if backend.device != 0 {
            attrs.extend([0x3209, backend.device]); // PLATFORM_ANGLE_DEVICE_TYPE_ANGLE
        }
        attrs.push(0x3038);
        // SAFETY (the caller's): the entry points are ANGLE's; the list ends with EGL_NONE.
        unsafe {
            let display = (egl.GetPlatformDisplayEXT)(EGL_PLATFORM_ANGLE_ANGLE, std::ptr::null_mut(), attrs.as_ptr());
            if display.is_null() {
                return Err(Error::NoDisplay((egl.GetError)()));
            }
            let (mut major, mut minor) = (0, 0);
            if (egl.Initialize)(display, &mut major, &mut minor) == 0 {
                let e = (egl.GetError)();
                (egl.Terminate)(display);
                return Err(Error::NoDisplay(e));
            }
            let v = (egl.QueryString)(display, 0x3054); // EGL_VERSION
            let version = if v.is_null() { String::new() } else { CStr::from_ptr(v).to_string_lossy().into_owned() };
            if (major, minor) < (1, 4) || !version.contains("ANGLE") {
                (egl.Terminate)(display);
                return Err(Error::Version(format!("{major}.{minor} {version}")));
            }
            // SURFACE_TYPE PBUFFER_BIT, RENDERABLE_TYPE OPENGL_ES3_BIT (else OPENGL_ES2_BIT), RGBA8.
            for (bit, es) in [(0x40, 3u8), (0x4, 2u8)] {
                let want = [0x3033, 1, 0x3040, bit, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038];
                let mut config = std::ptr::null_mut();
                let mut n = 0;
                if (egl.ChooseConfig)(display, want.as_ptr(), &mut config, 1, &mut n) != 0 && n >= 1 {
                    return Ok((display, config, version, es));
                }
            }
            (egl.Terminate)(display);
            Err(Error::NoConfig)
        }
    }

    /// EGL's version string (it names ANGLE and its build).
    pub fn version(&self) -> &str {
        &self.version
    }
    /// Where the library was found.
    pub fn place(&self) -> &Place {
        &self.place
    }
    /// The graphics API ANGLE runs on.
    pub fn backend(&self) -> Backend {
        self.backend
    }
    /// The OpenGL ES version its contexts can have: 3 (WebGL 2 and 1), or 2 (WebGL 1 only).
    pub fn max_major(&self) -> u8 {
        self.max_major
    }
    pub fn egl(&self) -> &Egl {
        &self.egl
    }
    pub fn gl(&self) -> &Gl {
        &self.gl
    }
    /// The EGL display and config.
    pub fn handles(&self) -> (Handle, Handle) {
        (self.display, self.config)
    }
}

#[cfg(target_os = "macos")]
const SYSTEM_ANGLE_OS: &str = SYSTEM_ANGLE;
#[cfg(not(target_os = "macos"))]
const SYSTEM_ANGLE_OS: &str = "";

/// What a context is made with.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// OpenGL ES 2 or 3.
    pub major: u8,
    /// ANGLE's strict mode for untrusted content (its context attribute 0x33AC): its own validation and its shader
    /// translator's checks, extensions given only when requested, no names made by binding, no client arrays.
    pub strict: bool,
    /// Every resource starts zeroed, and out-of-bounds reads of shaders give zeros (robust access).
    pub robust: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options { major: 3, strict: false, robust: true }
    }
}

/// ANGLE is used by one thread at a time in this process: Apple's build takes no lock of its own across threads, and its
/// Metal queue runs the command buffers of every context in the order they were begun, so a context's work left
/// unflushed on one thread holds back another thread's readback (two worlds drawing at once on two threads read back
/// zeros, or wait for ever: the jsbridge's page tests, run in parallel). A thread keeps its turn across calls (no lock
/// per call) and hands it over, its current context's work flushed, when another thread waits (`end_call`) or when it
/// lets ANGLE go (`release_turn`). One page thread per process, the usual case, never waits.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
static WAITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// This thread's turn, taken when it has none, waiting up to `patience` for another thread to hand it over; false when
/// it did not come (the caller answers as when ANGLE is missing). Call it before any use of a context: making it
/// current, its GL calls, dropping it.
pub fn take_turn(patience: std::time::Duration) -> bool {
    use std::sync::TryLockError;
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if h.is_some() {
            return true;
        }
        let first = match TURN.try_lock() {
            Ok(g) => Some(g),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        };
        if first.is_some() {
            *h = first;
            return true;
        }
        WAITING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let start = std::time::Instant::now();
        let got = loop {
            match TURN.try_lock() {
                Ok(g) => break Some(g),
                Err(TryLockError::Poisoned(e)) => break Some(e.into_inner()),
                Err(TryLockError::WouldBlock) if start.elapsed() < patience => std::thread::sleep(std::time::Duration::from_micros(250)),
                Err(TryLockError::WouldBlock) => break None,
            }
        };
        WAITING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        let ok = got.is_some();
        *h = got;
        ok
    })
}

/// After a call: the turn handed over when another thread waits for it (this thread's current context's work flushed
/// first). One relaxed load when no one waits.
pub fn end_call() {
    if WAITING.load(std::sync::atomic::Ordering::Relaxed) > 0 {
        release_turn();
    }
}

/// This thread's turn let go, its current context's work flushed first (sent to the GPU, not waited for).
pub fn release_turn() {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if h.is_some() {
            let d = CURRENT_DISPLAY.with(|c| c.get());
            if CURRENT.with(|c| c.get()) != 0 && !d.is_null() {
                // SAFETY: a context is current on this thread, so its display (which outlives it) is alive.
                unsafe { ((*d).gl.Flush)() };
            }
            *h = None;
        }
    })
}

thread_local! {
    /// The context current on this thread (ANGLE's: another API's, CGL's for one, is never touched).
    static CURRENT: Cell<usize> = const { Cell::new(0) };
    /// Its display (set with it).
    static CURRENT_DISPLAY: Cell<*const Display> = const { Cell::new(std::ptr::null()) };
    /// This thread's turn at ANGLE (`take_turn`).
    static HELD: std::cell::RefCell<Option<std::sync::MutexGuard<'static, ()>>> = const { std::cell::RefCell::new(None) };
}

/// An OpenGL ES context of a display, without a surface of its own (it draws into framebuffers it makes).
pub struct Context<'d> {
    d: &'d Display,
    ctx: Handle,
}

impl<'d> Context<'d> {
    pub fn new(d: &'d Display, o: Options) -> Result<Context<'d>, Error> {
        if o.major.clamp(2, 3) > d.max_major {
            return Err(Error::Context(0x3009)); // EGL_BAD_MATCH: the display has no configuration for it
        }
        let mut attrs = vec![0x3098, o.major.clamp(2, 3) as i32]; // CONTEXT_CLIENT_VERSION
        if o.strict {
            // WEBGL_COMPATIBILITY_ANGLE, BIND_GENERATES_RESOURCE_CHROMIUM off, CLIENT_ARRAYS_ENABLED_ANGLE off.
            attrs.extend([0x33AC, 1, 0x33AD, 0, 0x3452, 0]);
        }
        if o.robust {
            // ROBUST_RESOURCE_INITIALIZATION_ANGLE, CONTEXT_OPENGL_ROBUST_ACCESS.
            attrs.extend([0x3453, 1, 0x30BF, 1]);
        }
        attrs.push(0x3038);
        // SAFETY: the display's handles; the list ends with EGL_NONE.
        let ctx = unsafe { (d.egl.CreateContext)(d.display, d.config, std::ptr::null_mut(), attrs.as_ptr()) };
        if ctx.is_null() {
            // SAFETY: an entry point of the display.
            return Err(Error::Context(unsafe { (d.egl.GetError)() }));
        }
        Ok(Context { d, ctx })
    }

    /// Made current on this thread (a no-op when it is); false when it cannot be (its device gone).
    pub fn make_current(&self) -> bool {
        let key = self.ctx as usize;
        if CURRENT.with(|c| c.get()) == key {
            return true;
        }
        // The context current before (another canvas's) flushed first: ANGLE's Metal queue runs the command buffers of
        // every context in the order they were begun, so work it left begun would hold back this one's readback for ever.
        let before = CURRENT_DISPLAY.with(|c| c.get());
        if CURRENT.with(|c| c.get()) != 0 && !before.is_null() {
            // SAFETY: a context is current on this thread, so its display (which outlives it) is alive.
            unsafe { ((*before).gl.Flush)() };
        }
        // SAFETY: this context, surfaceless (EGL_KHR_surfaceless_context).
        let ok = unsafe { (self.d.egl.MakeCurrent)(self.d.display, std::ptr::null_mut(), std::ptr::null_mut(), self.ctx) } != 0;
        CURRENT.with(|c| c.set(if ok { key } else { 0 }));
        CURRENT_DISPLAY.with(|c| c.set(if ok { self.d as *const Display } else { std::ptr::null() }));
        ok
    }

    /// Whether it is current on this thread.
    pub fn is_current(&self) -> bool {
        CURRENT.with(|c| c.get()) == self.ctx as usize
    }

    /// Its entry points (call them only while it is current).
    pub fn gl(&self) -> &'d Gl {
        &self.d.gl
    }

    pub fn display(&self) -> &'d Display {
        self.d
    }

    /// A string of the context (GL_VENDOR, GL_RENDERER, GL_VERSION...), made current first; empty when none.
    pub fn string(&self, name: u32) -> String {
        if !self.make_current() {
            return String::new();
        }
        // SAFETY: the context is current; the string copied at once.
        unsafe {
            let p = (self.d.gl.GetString)(name);
            if p.is_null() { String::new() } else { CStr::from_ptr(p.cast()).to_string_lossy().into_owned() }
        }
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        // SAFETY: the context is let go on this thread before it is destroyed.
        unsafe {
            if self.is_current() {
                (self.d.egl.MakeCurrent)(self.d.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
                CURRENT.with(|c| c.set(0));
            }
            (self.d.egl.DestroyContext)(self.d.display, self.ctx);
        }
    }
}
