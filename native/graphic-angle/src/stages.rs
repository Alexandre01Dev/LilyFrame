//! Windows: the stages ANGLE has Direct3D compile are compiled once. ANGLE writes each WebGL shader as HLSL and has
//! d3dcompiler_47.dll compile it (`D3DCompile`), on the thread that draws: five seconds for the forty programs of a visit, before
//! its first picture, at every start. What comes out (DXBC) is the same on every graphics card, unlike a program's binary, which
//! ANGLE ties to one: so it can be made before the application is given, and come with it.
//!
//! A stage is looked for by what it is compiled from (`Asked::name`, a SHA-256: nobody makes another with the name of one), in
//! - the folder ShaderCache beside ANGLE's library, which comes with the application and is only read;
//! - the folder stages are kept in: FROG_SHADER_CACHE's (the engine's variable: a folder, or 0 for neither), else the one the
//!   program gives (`keep_stages`), else none. A program that shows the web's pages gives none: how long a shader takes would tell
//!   a page what another has shown;
//!
//! and is compiled when neither has it. What is read is no more trusted than what the compiler gives: Direct3D checks it when a
//! shader is made of it.
//!
//! How: ANGLE asks Windows for `D3DCompile` by its name, through the import of `GetProcAddress` of libGLESv2.dll. That import, in this
//! process's memory and nowhere else, leads to `ask`, which gives `compile` for that one name. An ANGLE without it compiles as before.

use std::ffi::{CStr, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering::{Acquire, Relaxed, Release}};

type Raw = *mut c_void;
type Ask = unsafe extern "system" fn(Raw, *const u8) -> Raw;
type Compile = unsafe extern "system" fn(*const u8, usize, *const i8, *const Define, Raw, *const i8, *const i8, u32, u32, *mut Raw, *mut Raw) -> i32;
type CreateBlob = unsafe extern "system" fn(usize, *mut Raw) -> i32;

/// D3D_SHADER_MACRO: the last of a list has no name.
#[repr(C)]
struct Define {
    name: *const i8,
    is: *const i8,
}

static ASK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static COMPILE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static CREATE_BLOB: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static GIVEN: OnceLock<PathBuf> = OnceLock::new();
static PLACES: OnceLock<Places> = OnceLock::new();
static COMPILED: AtomicU32 = AtomicU32::new(0);
static READ: AtomicU32 = AtomicU32::new(0);

struct Places {
    /// Beside the library: read only.
    ready: Option<PathBuf>,
    kept: Option<PathBuf>,
    /// The bytes `kept` holds, counted at the first stage written; no more is written past `MOST`.
    held: AtomicU64,
}

const UNCOUNTED: u64 = u64::MAX;
const MOST: u64 = 64 << 20;
const LARGEST: u64 = 8 << 20;

/// Where the stages compiled from now on are kept (an absolute folder, made when it is not there). To be called before the process's
/// first display; FROG_SHADER_CACHE goes before it.
pub fn keep_stages(folder: PathBuf) {
    if folder.is_absolute() {
        let _ = GIVEN.set(folder);
    }
}

/// How many stages were compiled, and how many were read instead, by this copy of the crate.
pub fn stages() -> (u32, u32) {
    (COMPILED.load(Relaxed), READ.load(Relaxed))
}

/// Has the ANGLE loaded as `library` (the file `gles`) go through here. Once: the library stays loaded for the process's life.
pub(crate) fn watch(library: Raw, gles: &Path) {
    let set = std::env::var_os("FROG_SHADER_CACHE").filter(|v| !v.is_empty());
    if set.as_deref().is_some_and(|v| v == "0") {
        return;
    }
    PLACES.get_or_init(|| {
        let kept = set.map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| GIVEN.get().cloned());
        Places { ready: gles.parent().map(|p| p.join("ShaderCache")).filter(|p| p.is_dir()), kept, held: AtomicU64::new(UNCOUNTED) }
    });
    static WATCHED: std::sync::Once = std::sync::Once::new();
    // SAFETY: a library this process loaded and never unloads; `ask` has the signature of what it takes the place of.
    WATCHED.call_once(|| unsafe {
        if let Some(cell) = import(library.cast(), b"kernel32.dll", b"GetProcAddress") {
            replace(cell, ask as Ask as Raw);
        }
    });
}

/// Where a library holds the address of the function `name` it imports from `from` (in small letters).
unsafe fn import(base: *const u8, from: &[u8], name: &[u8]) -> Option<*mut Raw> {
    // SAFETY (the caller's): a library Windows loaded: its headers and its import tables are in its memory, as the PE format says.
    unsafe {
        let word = |at: usize| base.add(at).cast::<u32>().read_unaligned() as usize;
        let text = |at: usize| CStr::from_ptr(base.add(at).cast()).to_bytes();
        let header = word(0x3C);
        // (PE32+ alone: 64 bits. Its second data directory is the imports'.)
        if word(header) != 0x4550 || base.add(header + 24).cast::<u16>().read_unaligned() != 0x20B || word(header + 24 + 120) == 0 {
            return None;
        }
        let mut entry = word(header + 24 + 120);
        while word(entry + 12) != 0 {
            let (names, cells) = (word(entry), word(entry + 16));
            if names != 0 && text(word(entry + 12)).eq_ignore_ascii_case(from) {
                let mut k = 0;
                loop {
                    let of = base.add(names + 8 * k).cast::<u64>().read_unaligned();
                    if of == 0 {
                        break;
                    }
                    // (One by its number has its highest bit; else two bytes come before its name.)
                    if of >> 63 == 0 && text(of as usize + 2) == name {
                        return Some(base.add(cells + 8 * k).cast::<Raw>().cast_mut());
                    }
                    k += 1;
                }
            }
            entry += 20;
        }
        None
    }
}

unsafe fn replace(cell: *mut Raw, with: Raw) {
    unsafe extern "system" {
        fn VirtualProtect(at: Raw, size: usize, protection: u32, before: *mut u32) -> i32;
    }
    const READ_WRITE: u32 = 4;
    let mut before = 0;
    // SAFETY (the caller's): an import's own 8 bytes, aligned. Written at once; what was there is known before anybody may be led here.
    unsafe {
        if VirtualProtect(cell.cast(), 8, READ_WRITE, &mut before) != 0 {
            ASK.store(*cell, Release);
            AtomicPtr::from_ptr(cell).store(with, Release);
            VirtualProtect(cell.cast(), 8, before, &mut before);
        }
    }
}

/// `GetProcAddress`, as ANGLE has it.
unsafe extern "system" fn ask(module: Raw, name: *const u8) -> Raw {
    // SAFETY: what `replace` found in this import, GetProcAddress; the caller's own arguments. (A name under 64 K is a number.)
    unsafe {
        let real = std::mem::transmute::<Raw, Ask>(ASK.load(Acquire));
        let found = real(module, name);
        if found.is_null() || (name as usize) < 1 << 16 || CStr::from_ptr(name.cast()).to_bytes() != b"D3DCompile" {
            return found;
        }
        let blob = real(module, c"D3DCreateBlob".as_ptr().cast());
        if blob.is_null() {
            return found;
        }
        CREATE_BLOB.store(blob, Release);
        COMPILE.store(found, Release);
        compile as Compile as Raw
    }
}

/// `D3DCompile`, as ANGLE has it.
#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn compile(
    source: *const u8, size: usize, called: *const i8, defines: *const Define, include: Raw, entry: *const i8, target: *const i8, flags: u32, effect: u32, code: *mut Raw,
    errors: *mut Raw,
) -> i32 {
    // SAFETY: D3DCompile itself, which `ask` was given, with the caller's own arguments; then what its documentation says of them: a
    // text of `size` bytes, a list of defines that ends with one without a name, texts that end with a zero, and two places for blobs.
    unsafe {
        let real = std::mem::transmute::<Raw, Compile>(COMPILE.load(Acquire));
        let whole = || real(source, size, called, defines, include, entry, target, flags, effect, code, errors);
        let places = PLACES.get();
        if places.is_none() || source.is_null() || !include.is_null() || entry.is_null() || target.is_null() || code.is_null() {
            return whole();
        }
        let asked = Asked { source: std::slice::from_raw_parts(source, size), defines, entry: CStr::from_ptr(entry), target: CStr::from_ptr(target), flags, effect };
        // (Nothing of this may unwind into ANGLE: what fails is compiled.)
        let name = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asked.name())).ok().flatten();
        let (Some(name), Some(places)) = (name, places) else { return whole() };
        if let Some(blob) = std::panic::catch_unwind(|| places.find(&name)).ok().flatten().and_then(|stage| blob_of(&stage)) {
            *code = blob;
            if !errors.is_null() {
                *errors = std::ptr::null_mut();
            }
            READ.fetch_add(1, Relaxed);
            return 0;
        }
        let answer = whole();
        COMPILED.fetch_add(1, Relaxed);
        if answer == 0 && !(*code).is_null() {
            let stage = bytes_of(*code);
            let _ = std::panic::catch_unwind(|| places.keep(&name, stage));
        }
        answer
    }
}

/// A method of an ID3DBlob, by its place among them.
unsafe fn method(blob: Raw, at: usize) -> Raw {
    // SAFETY (the caller's): a live COM object: its first word leads to its methods.
    unsafe { *(*(blob as *const *const Raw)).add(at) }
}

unsafe fn bytes_of<'a>(blob: Raw) -> &'a [u8] {
    type Pointer = unsafe extern "system" fn(Raw) -> *const u8;
    type Size = unsafe extern "system" fn(Raw) -> usize;
    // SAFETY (the caller's): a live ID3DBlob, its GetBufferPointer and its GetBufferSize, after IUnknown's three.
    unsafe {
        let (at, size) = (std::mem::transmute::<Raw, Pointer>(method(blob, 3))(blob), std::mem::transmute::<Raw, Size>(method(blob, 4))(blob));
        if at.is_null() { &[] } else { std::slice::from_raw_parts(at, size) }
    }
}

/// A blob of the compiler's own, with these bytes.
unsafe fn blob_of(stage: &[u8]) -> Option<Raw> {
    let mut blob = std::ptr::null_mut();
    // SAFETY: D3DCreateBlob, which `ask` was given; a blob of the size asked for, which nobody else has yet.
    unsafe {
        let create = std::mem::transmute::<Raw, CreateBlob>(CREATE_BLOB.load(Acquire));
        if create(stage.len(), &mut blob) != 0 || blob.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(stage.as_ptr(), bytes_of(blob).as_ptr().cast_mut(), stage.len());
    }
    Some(blob)
}

struct Asked<'a> {
    source: &'a [u8],
    defines: *const Define,
    entry: &'a CStr,
    target: &'a CStr,
    flags: u32,
    effect: u32,
}

impl Asked<'_> {
    /// The file this stage is kept in: all it is compiled from, each part after its length. (The name its source is called by is in
    /// the compiler's messages alone.)
    fn name(&self) -> Option<String> {
        let mut all = Vec::with_capacity(self.source.len() + 256);
        let mut part = |bytes: &[u8]| {
            all.extend((bytes.len() as u64).to_le_bytes());
            all.extend(bytes);
        };
        part(b"angle-hlsl-dxbc-1");
        part(self.target.to_bytes());
        part(self.entry.to_bytes());
        part(&self.flags.to_le_bytes());
        part(&self.effect.to_le_bytes());
        let mut define = self.defines;
        // SAFETY: the caller's list: it ends with a define without a name; each text ends with a zero.
        unsafe {
            while !define.is_null() && !(*define).name.is_null() {
                part(CStr::from_ptr((*define).name).to_bytes());
                part(if (*define).is.is_null() { b"" } else { CStr::from_ptr((*define).is).to_bytes() });
                define = define.add(1);
            }
        }
        part(self.source);
        let digest = sha256(&all)?;
        Some(digest[..20].iter().map(|b| format!("{b:02x}")).collect::<String>() + ".dxbc")
    }
}

/// Windows' own SHA-256.
fn sha256(of: &[u8]) -> Option<[u8; 32]> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptHash(algorithm: Raw, secret: *const u8, secret_size: u32, of: *const u8, size: u32, hash: *mut u8, hash_size: u32) -> i32;
    }
    /// BCRYPT_SHA256_ALG_HANDLE.
    const SHA256: usize = 0x41;
    let mut hash = [0; 32];
    // SAFETY: the system's own handle, no secret, a slice and its size, room for 32 bytes.
    let failed = unsafe { BCryptHash(SHA256 as Raw, std::ptr::null(), 0, of.as_ptr(), u32::try_from(of.len()).ok()?, hash.as_mut_ptr(), 32) };
    (failed == 0).then_some(hash)
}

/// Whether these bytes are a whole compiled stage: its four letters, and the size it says of itself.
fn whole(stage: &[u8]) -> bool {
    stage.len() > 32 && stage.starts_with(b"DXBC") && stage[24..28] == (stage.len() as u32).to_le_bytes()
}

impl Places {
    fn find(&self, name: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        [&self.ready, &self.kept].into_iter().flatten().find_map(|folder| {
            let mut stage = Vec::new();
            std::fs::File::open(folder.join(name)).ok()?.take(LARGEST).read_to_end(&mut stage).ok()?;
            whole(&stage).then_some(stage)
        })
    }

    /// Written beside its place, then put there: nobody reads half of one.
    fn keep(&self, name: &str, stage: &[u8]) -> Option<()> {
        let folder = self.kept.as_ref().filter(|_| whole(stage) && (stage.len() as u64) < LARGEST)?;
        std::fs::create_dir_all(folder).ok()?;
        if self.held.load(Relaxed) == UNCOUNTED {
            let held = std::fs::read_dir(folder).ok()?.flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
            self.held.store(held, Relaxed);
        }
        if self.held.fetch_add(stage.len() as u64, Relaxed) + stage.len() as u64 > MOST {
            self.held.fetch_sub(stage.len() as u64, Relaxed);
            return None;
        }
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let beside = folder.join(format!("{name}.{}-{}.partial", std::process::id(), NUMBER.fetch_add(1, Relaxed)));
        let done = std::fs::write(&beside, stage).and_then(|()| std::fs::rename(&beside, folder.join(name)));
        if done.is_err() {
            let _ = std::fs::remove_file(&beside);
        }
        done.ok()
    }
}
