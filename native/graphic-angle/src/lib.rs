//! ANGLE, loaded at run time: where its library is taken from (`places`), its EGL display (`Display`), OpenGL ES
//! contexts made current on a thread (`Context`), its entry points (`Egl`, `Gl`: unsafe to call, as any C function
//! is) and a surface shared (`SharedSurface`): on macOS by the GPU and the CPU (or Metal), over an IOSurface; on Windows
//! by ANGLE and another Direct3D 11 device. On macOS, `Context::send` says when what it drew is whole (`Drawn`).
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
#[cfg(target_os = "macos")]
mod event;
#[cfg(feature = "ffi")]
pub mod ffi;
mod owner;
#[cfg(target_os = "macos")]
mod shared;
#[cfg(windows)]
#[path = "shared_win.rs"]
mod shared;
#[cfg(windows)]
mod stages;
mod tables;

pub use owner::{adopt, is_lent, owner, set_lender, Lender};
#[cfg(target_os = "macos")]
pub use event::Drawn;
#[cfg(any(target_os = "macos", windows))]
pub use shared::SharedSurface;
#[cfg(target_os = "macos")]
pub use shared::Kept;
#[cfg(windows)]
pub use stages::{keep_stages, stages};
pub use tables::{Egl, Gl};

use std::ffi::{CStr, c_void};
use std::fmt;
use std::path::{Path, PathBuf};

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
    /// The process's owner (`adopt`) has no display: its reason.
    Owner(String),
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
            Error::Owner(why) => write!(f, "{why}"),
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

    /// The one of this system's that asks for `platform` and `device`.
    fn of(platform: i32, device: i32) -> Backend {
        backends().iter().copied().find(|b| (b.platform, b.device) == (platform, device)).unwrap_or(Backend { name: "another", platform, device })
    }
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
    /// (Others once the display was closed and opened again: `reopen`.)
    display: std::sync::atomic::AtomicPtr<std::ffi::c_void>,
    config: std::sync::atomic::AtomicPtr<std::ffi::c_void>,
    version: String,
    place: Place,
    backend: Backend,
    max_major: u8,
    /// What `Context::send` asks EGL for, looked for once; None where this ANGLE has it not.
    #[cfg(target_os = "macos")]
    syncs: std::sync::OnceLock<Option<event::Syncs>>,
    // The libraries stay loaded for the process's life (ANGLE keeps threads of its own: never unloaded).
    _libs: Vec<dl::Lib>,
}

// SAFETY: an EGL display and config are handles every thread may use; the tables are function pointers.
unsafe impl Send for Display {}
unsafe impl Sync for Display {}

impl Display {
    /// The process's display (its owner's: `owner.rs`), opened at the first call (with `given` as `places` says); later
    /// calls give the same answer, the error included, whatever their `given`.
    pub fn shared(given: Option<&Path>) -> Result<&'static Display, &'static Error> {
        owner::shared(given)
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
        let (egl, gl, libs) = Display::library(place)?;
        let mut failed = Vec::new();
        for &backend in order {
            // SAFETY: every entry point was found; the attribute lists end with EGL_NONE; strings copied at once; a
            // display that is not kept is terminated before the next is asked for.
            match unsafe { Display::display_on(&egl, backend) } {
                Ok((display, config, version, max_major)) => {
                    return Ok(Display { egl, gl, display: display.into(), config: config.into(), version, place: place.clone(), backend, max_major, #[cfg(target_os = "macos")] syncs: Default::default(), _libs: libs });
                }
                // Not ANGLE at all: no other API will change that.
                Err(e @ Error::Version(_)) => return Err(e),
                Err(e) => failed.push((backend.name, e.to_string())),
            }
        }
        Err(Error::NoBackend(failed))
    }

    /// Has the driver give back what it keeps for this display's Direct3D 11 device (`IDXGIDevice3::Trim`): the memory it
    /// sends textures and buffers through, 32 MB at a time, which it holds for good after a scene that sent some at each
    /// frame (325 MB for three pictures of 610 px). It takes some again as it draws. Its contexts are to be idle (glFinish).
    /// Whether it was asked.
    #[cfg(windows)]
    pub fn give_back(&self) -> bool {
        #[repr(C)]
        struct Guid(u32, u16, u16, [u8; 8]);
        type Asked = unsafe extern "system" fn(Handle, *const Guid, *mut Handle) -> i32;
        type Told = unsafe extern "system" fn(Handle) -> u32;
        const DXGI_DEVICE_3: Guid = Guid(0x6007_896C, 0x3244, 0x4AFD, [0xBF, 0x18, 0xA6, 0xD3, 0xBE, 0xDA, 0x50, 0x23]);
        let (Some(display), Some(device)) = (self.optional(b"eglQueryDisplayAttribEXT\0"), self.optional(b"eglQueryDeviceAttribEXT\0")) else {
            return false;
        };
        // SAFETY: EGL_EXT_device_query's entry points by their C signatures, one value written by each; the device is ANGLE's
        // own, alive as long as its display. An IDXGIDevice3, then: its method after IUnknown's three, IDXGIObject's four,
        // IDXGIDevice's five, IDXGIDevice1's two and IDXGIDevice2's three, and the reference taken given back.
        unsafe {
            let display = std::mem::transmute::<Handle, unsafe extern "C" fn(Handle, i32, *mut isize) -> u32>(display);
            let device = std::mem::transmute::<Handle, unsafe extern "C" fn(Handle, i32, *mut isize) -> u32>(device);
            let (mut of, mut d3d) = (0isize, 0isize);
            // EGL_DEVICE_EXT, EGL_D3D11_DEVICE_ANGLE
            if display(self.handles().0, 0x322C, &mut of) == 0 || device(of as Handle, 0x33A1, &mut d3d) == 0 || d3d == 0 {
                return false;
            }
            let method = |of: Handle, at: usize| *(*(of as *const *const Handle)).add(at);
            let mut dxgi: Handle = std::ptr::null_mut();
            if std::mem::transmute::<Handle, Asked>(method(d3d as Handle, 0))(d3d as Handle, &DXGI_DEVICE_3, &mut dxgi) < 0 || dxgi.is_null() {
                return false;
            }
            std::mem::transmute::<Handle, Told>(method(dxgi, 17))(dxgi);
            std::mem::transmute::<Handle, Told>(method(dxgi, 2))(dxgi);
        }
        true
    }

    /// An entry point not every ANGLE has, by its name (NUL-terminated).
    #[cfg(any(target_os = "macos", windows))]
    pub(crate) fn optional(&self, name: &[u8]) -> Option<Handle> {
        entry(&self._libs, name)
    }

    /// The entry points of the library at `place` (both paths absolute), and the library itself.
    fn library(place: &Place) -> Result<(Egl, Gl, Vec<dl::Lib>), Error> {
        if !place.egl.is_absolute() || !place.gles.is_absolute() {
            return Err(Error::NotFound(vec![place.egl.clone()]));
        }
        let mut libs = vec![dl::Lib::open(&place.egl).ok_or_else(|| Error::NotFound(vec![place.egl.clone()]))?];
        if place.gles != place.egl {
            libs.push(dl::Lib::open(&place.gles).ok_or_else(|| Error::NotFound(vec![place.gles.clone()]))?);
        }
        #[cfg(windows)]
        stages::watch(libs[libs.len() - 1].handle(), &place.gles);
        let egl = Egl::load(&libs[0]).map_err(Error::Missing)?;
        let gl = Gl::load(&libs[libs.len() - 1]).map_err(Error::Missing)?;
        Ok((egl, gl, libs))
    }

    /// A display another copy of this crate opened, of the library at `place`: its handles (display, configuration).
    fn of(place: &Place, (display, config): (Handle, Handle), version: String, backend: Backend, max_major: u8) -> Result<Display, Error> {
        let (egl, gl, libs) = Display::library(place)?;
        Ok(Display { egl, gl, display: display.into(), config: config.into(), version, place: place.clone(), backend, max_major, #[cfg(target_os = "macos")] syncs: Default::default(), _libs: libs })
    }

    /// A display on the ID3D11Device `device`, another's of this process (owner.rs, `Lender`), of the first place that gives
    /// one with OpenGL ES 3: with less, one on a device of its own is worth its price.
    fn open_lent(given: Option<&Path>, device: Handle) -> Result<Display, Error> {
        let mut failed = Error::NotFound(Vec::new());
        for place in places(given).into_iter().filter(|p| p.egl.is_file() && p.gles.is_file()) {
            let (egl, gl, libs) = Display::library(&place)?;
            // SAFETY: ANGLE's entry points; a device alive for as long as it is lent.
            match unsafe { Display::display_of(&egl, &libs, device) } {
                Ok((display, config, version, 3)) => {
                    let (display, config, backend) = (display.into(), config.into(), Backend::D3D11);
                    return Ok(Display { egl, gl, display, config, version, place, backend, max_major: 3, #[cfg(target_os = "macos")] syncs: Default::default(), _libs: libs });
                }
                Ok((display, ..)) => {
                    // SAFETY: the display just made, which nothing uses.
                    unsafe { (egl.Terminate)(display) };
                    failed = Error::NoConfig;
                }
                Err(e) => failed = e,
            }
        }
        Err(failed)
    }

    /// An initialized display on the ID3D11Device `device` (EGL_ANGLE_device_creation_d3d11, EGL_EXT_platform_device), as
    /// `display_on` gives one.
    unsafe fn display_of(egl: &Egl, libs: &[dl::Lib], device: Handle) -> Result<(Handle, Handle, String, u8), Error> {
        let Some(create) = entry(libs, b"eglCreateDeviceANGLE\0") else { return Err(Error::Surface("no display on a device")) };
        // SAFETY (the caller's): the entry point by its C signature (EGL_D3D11_DEVICE_ANGLE, the device, no attribute); EGL
        // keeps a reference of its own of the device.
        unsafe {
            let create = std::mem::transmute::<Handle, unsafe extern "C" fn(i32, Handle, *const isize) -> Handle>(create);
            let device = create(0x33A1, device, std::ptr::null());
            if device.is_null() {
                return Err(Error::NoDisplay((egl.GetError)()));
            }
            Display::initialized(egl, (egl.GetPlatformDisplayEXT)(0x313F, device, std::ptr::null())) // PLATFORM_DEVICE_EXT
        }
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
        unsafe { Display::initialized(egl, (egl.GetPlatformDisplayEXT)(EGL_PLATFORM_ANGLE_ANGLE, std::ptr::null_mut(), attrs.as_ptr())) }
    }

    /// `display` initialized: with its configuration, its version string and its OpenGL ES version.
    unsafe fn initialized(egl: &Egl, display: Handle) -> Result<(Handle, Handle, String, u8), Error> {
        // SAFETY (the caller's): the entry points are ANGLE's.
        unsafe {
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
            for es in [3, 2] {
                if let Some(config) = Display::configuration(egl, display, es) {
                    return Ok((display, config, version, es));
                }
            }
            (egl.Terminate)(display);
            Err(Error::NoConfig)
        }
    }

    /// An RGBA8 configuration of an initialized display for pbuffers and contexts of OpenGL ES `es` (3 or 2).
    unsafe fn configuration(egl: &Egl, display: Handle, es: u8) -> Option<Handle> {
        // SURFACE_TYPE PBUFFER_BIT, RENDERABLE_TYPE OPENGL_ES3_BIT (else OPENGL_ES2_BIT), RGBA8.
        let want = [0x3033, 1, 0x3040, if es == 3 { 0x40 } else { 0x4 }, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3038];
        let (mut config, mut n) = (std::ptr::null_mut(), 0);
        // SAFETY (the caller's): ANGLE's entry point; the list ends with EGL_NONE; one handle written.
        let found = unsafe { (egl.ChooseConfig)(display, want.as_ptr(), &mut config, 1, &mut n) } != 0 && n >= 1;
        found.then_some(config)
    }

    /// Lets go of the graphics device, the process's last context gone (owner.rs `rest`): some 30 MB of the driver's.
    fn close(&self) {
        let none = std::ptr::null_mut();
        let display = self.handles().0;
        // SAFETY: an initialized display, no context of it left. Its handle stays the platform's, to be opened again.
        unsafe {
            (self.egl.MakeCurrent)(display, none, none, none);
            (self.egl.Terminate)(display);
        }
    }

    /// The display opened again after `close`, on the device lent (null: one of ANGLE's own); false when it cannot be.
    fn reopen(&self, lent: Handle) -> bool {
        // SAFETY: the library's entry points; no context of the display left, whose handle ANGLE gives again for the same
        // device.
        let opened = unsafe {
            if lent.is_null() { Display::display_on(&self.egl, self.backend) } else { Display::display_of(&self.egl, &self._libs, lent) }
        };
        let Ok((display, config, _, es)) = opened else { return false };
        if es < self.max_major {
            return false;
        }
        self.keep(display, config);
        true
    }

    /// Its handles from now on.
    fn keep(&self, display: Handle, config: Handle) {
        self.display.store(display, std::sync::atomic::Ordering::Release);
        self.config.store(config, std::sync::atomic::Ordering::Release);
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
        (self.display.load(std::sync::atomic::Ordering::Acquire), self.config.load(std::sync::atomic::Ordering::Acquire))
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

/// An entry point of the library not every ANGLE has, by its name (NUL-terminated).
fn entry(libs: &[dl::Lib], name: &[u8]) -> Option<Handle> {
    let found = |p: Handle| (!p.is_null()).then_some(p);
    let symbol = |name: &[u8]| libs.iter().find_map(|lib| found(lib.sym(name)));
    symbol(name).or_else(|| {
        // SAFETY: EGL's own function of this name; a NUL-terminated name.
        let ask = unsafe { std::mem::transmute::<Handle, unsafe extern "C" fn(*const u8) -> Handle>(symbol(b"eglGetProcAddress\0")?) };
        found(unsafe { ask(name.as_ptr()) })
    })
}

/// This thread's turn at ANGLE (one thread at a time in a process: owner.rs), taken when it has none, waiting up to
/// `patience` for another thread to hand it over; false when it did not come (the caller answers as when ANGLE is
/// missing). Call it before any use of a context: making it current, its GL calls, dropping it.
pub fn take_turn(patience: std::time::Duration) -> bool {
    owner::take_turn(patience)
}

/// After a call: the turn handed over when another thread waits for it (this thread's current context's work flushed
/// first).
pub fn end_call() {
    owner::end_call();
}

/// This thread's turn let go, its current context's work flushed first (sent to the GPU, not waited for).
pub fn release_turn() {
    owner::release_turn();
}

/// With this thread's turn: ANGLE's graphics device let go of when no context of the process is left, made again by the
/// next one (some 60 ms). Whether it was.
pub fn rest() -> bool {
    owner::rest()
}

/// An OpenGL ES context of a display, without a surface of its own (it draws into framebuffers it makes).
pub struct Context<'d> {
    d: &'d Display,
    ctx: Handle,
    /// Among the owner's (`owner::enter`).
    counted: bool,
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
        let entered = owner::enter();
        if let Some(config) = entered {
            d.keep(owner::screen().unwrap_or(d.handles().0), config);
        }
        let (display, config) = d.handles();
        // SAFETY: the display's handles; the list ends with EGL_NONE.
        let ctx = unsafe { (d.egl.CreateContext)(display, config, std::ptr::null_mut(), attrs.as_ptr()) };
        if ctx.is_null() {
            if entered.is_some() {
                owner::leave();
            }
            // SAFETY: an entry point of the display.
            return Err(Error::Context(unsafe { (d.egl.GetError)() }));
        }
        Ok(Context { d, ctx, counted: entered.is_some() })
    }

    /// Made current on this thread (a no-op when it is); false when it cannot be (its device gone).
    pub fn make_current(&self) -> bool {
        let (egl, gl) = (&self.d.egl, &self.d.gl);
        owner::make_current(&owner::Target { context: self.ctx, display: self.d.handles().0, make: egl.MakeCurrent, flush: gl.Flush })
    }

    /// Whether it is current on this thread.
    pub fn is_current(&self) -> bool {
        owner::current() == self.ctx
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
        owner::let_go(self.ctx);
        // SAFETY: a context of this display, current no more on this thread, destroyed once.
        unsafe { (self.d.egl.DestroyContext)(self.d.handles().0, self.ctx) };
        if self.counted {
            owner::leave();
        }
    }
}
