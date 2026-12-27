//! Which program runs an app's main process on unbound-electron (std.unbound, `unbound.rs`), and the official Electron
//! it may need.
//!
//! An app's native modules are built for its Electron's ABI (its own NODE_MODULE_VERSION, which no Node from nodejs.org
//! has), so its main process runs, in order of preference, on:
//!
//! 1. the app's own executable as a plain Node (ELECTRON_RUN_AS_NODE=1), when its RunAsNode fuse is on;
//! 2. the official Electron of the same version, from the cache (`runtimes_dir`), whose fuses are the defaults (on);
//! 3. the Node the host was given, where native modules built for Electron do not load.
//!
//! The second is installed only when the user asked for it (`start`'s `install: true`, after the page showed the probe's
//! `runtime`): the release's SHASUMS256.txt and zip are fetched from GitHub's electron/electron releases with the
//! system's curl, the zip checked against its SHA-256 and unpacked with the system's tar (unzip on Linux), into
//! `<runtimes>/<version>`. Nothing is hard-coded for any app: the version is read from the app's executable.
//! On macOS only a verified arm64 Electron stub with a matching enabled framework can serve as Node.
//! All other bundles use the supplied Node. The cached/downloaded runtime is never selected on macOS.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The Electron fuse wire's sentinel (@electron/fuses): after it a version byte, the number of fuses, then one byte
/// per fuse, the first RunAsNode ('1' on, '0' off, 'r' removed).
pub const FUSE_SENTINEL: &[u8] = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX";

/// What every Electron's user agent holds, its version after it.
const VERSION_MARK: &[u8] = b"Electron/";

/// Where the official Electrons come from.
const RELEASES: &str = "https://github.com/electron/electron/releases/download";

/// About what an Electron zip weighs, for the page's offer before anything is fetched.
pub const APPROX_MB: u64 = 150;

/// What scanning an executable found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scan {
    /// The RunAsNode fuse: Some(true) on, Some(false) off or removed, None with no fuse wire.
    pub run_as_node: Option<bool>,
    /// The Electron version its user agent names.
    pub version: Option<String>,
}

/// A version unbound-electron may fetch and name a folder after: `1.2.3`, or `1.2.3-beta.4`.
pub fn valid_version(text: &str) -> bool {
    let (core, pre) = match text.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (text, None),
    };
    let numbers: Vec<&str> = core.split('.').collect();
    let number = |n: &str| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit());
    if numbers.len() != 3 || !numbers.iter().all(|n| number(n)) {
        return false;
    }
    match pre {
        None => true,
        Some(p) => match p.split_once('.') {
            Some((tag, n)) => !tag.is_empty() && tag.len() <= 12 && tag.bytes().all(|b| b.is_ascii_lowercase()) && number(n),
            None => false,
        },
    }
}

/// The version that starts at `bytes` (digits, dots, a pre-release tag), if it is one.
fn version_at(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|b| !(b.is_ascii_alphanumeric() || *b == b'.' || *b == b'-')).unwrap_or(bytes.len());
    let text = std::str::from_utf8(&bytes[..end]).ok()?;
    valid_version(text).then(|| text.to_owned())
}

/// The fuse and version of the executable `file`, read in one pass.
pub fn scan_exe(file: &Path) -> std::io::Result<Scan> {
    let mut input = std::fs::File::open(file)?;
    // (What a match needs after its mark: the fuse's version, count and first fuse; a version's characters.)
    let keep = FUSE_SENTINEL.len() + 40;
    let mut window: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 4 << 20];
    let mut scan = Scan::default();
    let mut at_end = false;
    while !at_end {
        let read = input.read(&mut chunk)?;
        at_end = read == 0;
        window.extend_from_slice(&chunk[..read]);
        // A match too close to the window's end waits for the next chunk, unless the file ended.
        let limit = if at_end { window.len() } else { window.len().saturating_sub(keep) };
        if scan.run_as_node.is_none() {
            if let Some(at) = find(&window, FUSE_SENTINEL).filter(|at| *at < limit || at_end) {
                let fuses = &window[at + FUSE_SENTINEL.len()..];
                if fuses.len() >= 3 {
                    scan.run_as_node = Some(fuses[1] >= 1 && fuses[2] == b'1');
                }
            }
        }
        if scan.version.is_none() {
            let mut from = 0;
            while let Some(at) = find(&window[from..], VERSION_MARK).map(|a| a + from) {
                if at >= limit && !at_end {
                    break;
                }
                if let Some(version) = version_at(&window[at + VERSION_MARK.len()..]) {
                    scan.version = Some(version);
                    break;
                }
                from = at + 1;
            }
        }
        if scan.run_as_node.is_some() && scan.version.is_some() {
            break;
        }
        let cut = window.len().saturating_sub(keep);
        window.drain(..cut);
    }
    Ok(scan)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

// On macOS fuses belong to the framework, while ELECTRON_RUN_AS_NODE is passed
// to the app's executable. Never infer that the latter is Electron just because
// a framework or another large executable happens to be in the bundle.
#[cfg(target_os = "macos")]
mod macos {
    use super::{FUSE_SENTINEL, Scan, valid_version};
    use std::ffi::{CStr, c_char, c_void};
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    type Object = *const c_void;
    #[repr(C)]
    struct Range {
        location: isize,
        length: isize,
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataCreate(allocator: Object, data: *const u8, len: isize) -> Object;
        fn CFPropertyListCreateWithData(allocator: Object, data: Object, options: usize, format: *mut isize, error: *mut Object) -> Object;
        fn CFGetTypeID(value: Object) -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFDictionaryGetValue(dict: Object, key: Object) -> Object;
        fn CFStringGetTypeID() -> usize;
        fn CFStringCreateWithCString(allocator: Object, text: *const c_char, encoding: u32) -> Object;
        fn CFStringGetCharacters(value: Object, range: Range, buf: *mut u16);
        fn CFStringGetLength(value: Object) -> isize;
        fn CFRelease(value: Object);
    }

    struct Owned(Object);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Each non-null object was returned by a Create call.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn regular(path: &Path) -> Option<std::fs::File> {
        let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()?;
        file.metadata().ok()?.is_file().then_some(file)
    }

    // Read binary and XML plists without loading a bundle or running a helper.
    fn plist(path: &Path) -> Option<Owned> {
        const LIMIT: usize = 1 << 20;
        let mut bytes = Vec::new();
        regular(path)?.take((LIMIT + 1) as u64).read_to_end(&mut bytes).ok()?;
        if bytes.is_empty() || bytes.len() > LIMIT { return None; }
        // SAFETY: The data is copied, the plist owns its contents, and both
        // objects are released on every return path. No format or error out-param.
        unsafe {
            let data = Owned(CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize));
            if data.0.is_null() { return None; }
            let dict = Owned(CFPropertyListCreateWithData(std::ptr::null(), data.0, 0, std::ptr::null_mut(), std::ptr::null_mut()));
            (!dict.0.is_null() && CFGetTypeID(dict.0) == CFDictionaryGetTypeID()).then_some(dict)
        }
    }

    fn string(dict: &Owned, name: &CStr) -> Option<String> {
        const UTF8: u32 = 0x0800_0100;
        let mut buf = [0u16; 256];
        // SAFETY: dict is a live CFDictionary. The borrowed string stays alive
        // through conversion. Its full length excludes embedded NULs in a name.
        unsafe {
            let key = Owned(CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8));
            if key.0.is_null() { return None; }
            let value = CFDictionaryGetValue(dict.0, key.0);
            if value.is_null() || CFGetTypeID(value) != CFStringGetTypeID() { return None; }
            let length = CFStringGetLength(value);
            let text = buf.get_mut(..usize::try_from(length).ok()?)?;
            CFStringGetCharacters(value, Range { location: 0, length }, text.as_mut_ptr());
            String::from_utf16(text).ok().filter(|s| !s.contains('\0'))
        }
    }

    const ARM64: u32 = 0x0100_000c;
    const EXECUTE: u32 = 2;
    const DYLIB: u32 = 6;
    const ELECTRON: &[u8] = b"@rpath/Electron Framework.framework/Electron Framework";

    fn word(bytes: &[u8], i: usize) -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?))
    }

    fn wide(bytes: &[u8], i: usize) -> Option<u64> {
        Some(u64::from_le_bytes(bytes.get(i..i + 8)?.try_into().ok()?))
    }

    fn name(bytes: &[u8], i: usize) -> Option<&[u8]> {
        let rest = bytes.get(i..)?;
        rest.get(..rest.iter().position(|b| *b == 0)?)
    }

    // A standard universal header is big-endian. Only a single, generic
    // arm64 slice is eligible. Reject aliases, overlaps and truncated slices.
    fn arm64(header: &[u8], len: u64) -> Option<(u64, u64)> {
        let stride = match word(header, 0)?.swap_bytes() {
            0xcafe_babe => 20,
            0xcafe_babf => 32,
            _ => return Some((0, len)), // The thin header is checked below.
        };
        let count = word(header, 4)?.swap_bytes() as usize;
        if !(1..=16).contains(&count) { return None; }
        let end = 8 + count * stride;
        let mut ranges = Vec::new();
        let mut found = None;
        for arch in header.get(8..end)?.chunks_exact(stride) {
            let (at, size) = if stride == 20 {
                (u64::from(word(arch, 8)?.swap_bytes()), u64::from(word(arch, 12)?.swap_bytes()))
            } else {
                (wide(arch, 8)?.swap_bytes(), wide(arch, 16)?.swap_bytes())
            };
            let last = at.checked_add(size)?;
            if at < end as u64 || size < 32 || last > len || ranges.iter().any(|&(a, b)| at < b && a < last) { return None; }
            ranges.push((at, last));
            if word(arch, 0)?.swap_bytes() == ARM64 {
                if word(arch, 4)? != 0 || found.is_some() { return None; }
                found = Some((at, size));
            }
        }
        found
    }

    struct Image<R> {
        input: R,
        base: u64,
        size: u64,
        commands: Vec<Vec<u8>>,
    }

    impl<R: Read + Seek> Image<R> {
        fn read(&mut self, at: u64, buf: &mut [u8]) -> Option<()> {
            if at.checked_add(buf.len() as u64)? > self.size { return None; }
            self.input.seek(SeekFrom::Start(self.base.checked_add(at)?)).ok()?;
            self.input.read_exact(buf).ok()
        }

        fn parse(mut input: R, kind: u32) -> Option<Self> {
            let len = input.seek(SeekFrom::End(0)).ok()?;
            input.rewind().ok()?;
            let mut prefix = [0; 8 + 16 * 32];
            let n = len.min(prefix.len() as u64) as usize;
            input.read_exact(&mut prefix[..n]).ok()?;
            let (base, size) = arm64(&prefix[..n], len)?;
            let mut image = Self { input, base, size, commands: Vec::new() };
            let mut h = [0; 32];
            image.read(0, &mut h)?;
            if word(&h, 0)? != 0xfeed_facf || word(&h, 4)? != ARM64 || word(&h, 8)? != 0 || word(&h, 12)? != kind { return None; }
            let count = word(&h, 16)?;
            let bytes = word(&h, 20)? as usize;
            if count > 1024 || bytes > 256 * 1024 { return None; }
            let mut table = vec![0; bytes];
            image.read(32, &mut table)?;
            let mut rest = table.as_slice();
            for _ in 0..count {
                let length = word(rest, 4)? as usize;
                if length < 8 || length % 8 != 0 { return None; }
                image.commands.push(rest.get(..length)?.to_vec());
                rest = &rest[length..];
            }
            rest.is_empty().then_some(image)
        }

        fn one(&self, cmd: u32) -> Option<&[u8]> {
            let mut all = self.commands.iter().filter(|c| word(c, 0) == Some(cmd));
            let first = all.next()?;
            all.next().is_none().then_some(first)
        }

        fn section(&self, wanted: &[u8]) -> Option<(u64, u64)> {
            let mut found = None;
            for cmd in self.commands.iter().filter(|c| word(c, 0) == Some(0x19)) { // LC_SEGMENT_64
                if name(cmd, 8)? != b"__TEXT" { continue; }
                let count = word(cmd, 64)? as usize;
                if cmd.len() != 72 + count * 80 { return None; }
                for section in cmd[72..].chunks_exact(80) {
                    if name(section, 0)? != wanted || name(section, 16)? != b"__TEXT" { continue; }
                    let offset = u64::from(word(section, 48)?);
                    let size = wide(section, 40)?;
                    if found.is_some() || offset.checked_add(size)? > self.size { return None; }
                    found = Some((offset, size));
                }
            }
            found
        }

        fn loader(&mut self) -> Option<()> {
            // Require the small two-library Electron entry stub and its actual
            // undefined external _ElectronMain from dylib ordinal one.
            if self.size > 1 << 20 { return None; }
            let rpath = self.one(0x8000_001c)?;
            if name(rpath, word(rpath, 8)? as usize)? != b"@executable_path/../Frameworks" { return None; }
            let mut libs = Vec::new();
            for cmd in &self.commands {
                match word(cmd, 0)? {
                    0xc => libs.push(name(cmd, word(cmd, 8)? as usize)?),
                    0x8000_0018 | 0x8000_001f | 0x20 | 0x8000_0023 | 0x27 => return None,
                    _ => {}
                }
            }
            if libs.as_slice() != [ELECTRON, b"/usr/lib/libSystem.B.dylib".as_slice()] { return None; }
            let (entry, length) = self.section(b"__text")?;
            if !(4..=4096).contains(&length) || wide(self.one(0x8000_0028)?, 8)? != entry { return None; }
            let symtab = self.one(2)?;
            let (symoff, n, stroff, bytes) = (word(symtab, 8)?, word(symtab, 12)?, word(symtab, 16)?, word(symtab, 20)?);
            if n > 1024 || bytes > 65536 { return None; }
            let mut symbols = vec![0; n as usize * 16];
            let mut strings = vec![0; bytes as usize];
            self.read(symoff.into(), &mut symbols)?;
            self.read(stroff.into(), &mut strings)?;
            let mut matches = symbols.chunks_exact(16).filter(|s| name(&strings, word(s, 0).unwrap_or_default() as usize) == Some(b"_ElectronMain"));
            let sym = matches.next()?;
            (sym[4] == 1 && sym[5] == 0 && sym[7] == 1 && matches.next().is_none()).then_some(())
        }

        fn fuse(&mut self) -> Option<bool> {
            let id = self.one(0xd)?; // LC_ID_DYLIB
            if name(id, word(id, 8)? as usize)? != ELECTRON { return None; }
            let (offset, size) = self.section(b"__const")?;
            if size > 32 << 20 { return None; }
            const BLOCK: usize = 128 << 10;
            let mut buf = vec![0; BLOCK + FUSE_SENTINEL.len() - 1];
            let mut found = None;
            for start in (0..size).step_by(BLOCK) {
                let n = (size - start).min(buf.len() as u64) as usize;
                self.read(offset + start, &mut buf[..n])?;
                for (i, mark) in buf[..n].windows(FUSE_SENTINEL.len()).enumerate() {
                    if mark != FUSE_SENTINEL { continue; }
                    if found.is_some() { return None; }
                    found = Some(start + (i + FUSE_SENTINEL.len()) as u64);
                }
            }
            let at = found?;
            if at + 3 > size { return None; }
            let mut wire = [0; 3];
            self.read(offset + at, &mut wire)?;
            if wire[0] != 1 || wire[1] == 0 || at + 2 + u64::from(wire[1]) > size { return None; }
            match wire[2] {
                b'1' => Some(true),
                b'0' | b'r' => Some(false),
                _ => None,
            }
        }
    }

    pub(super) fn app_electron(bundle: &Path) -> Option<(PathBuf, Scan)> {
        if !cfg!(target_arch = "aarch64") || !bundle.is_absolute() || bundle.extension()? != "app" { return None; }
        let contents = bundle.canonicalize().ok()?.join("Contents");
        let executable = string(&plist(&contents.join("Info.plist"))?, c"CFBundleExecutable")?;
        if matches!(executable.as_str(), "" | "." | "..") || executable.contains(['/', '\\']) { return None; }
        let exe = contents.join("MacOS").join(executable);
        if exe.canonicalize().ok()? != exe { return None; }
        let framework = contents.join("Frameworks/Electron Framework.framework");
        let binary = framework.join("Electron Framework").canonicalize().ok()?;
        let info = framework.join("Resources/Info.plist").canonicalize().ok()?;
        if !binary.starts_with(&framework) || info != binary.parent()?.join("Resources/Info.plist") { return None; }
        let meta = plist(&info)?;
        if string(&meta, c"CFBundleExecutable")? != "Electron Framework" { return None; }
        let version = string(&meta, c"CFBundleVersion").filter(|v| valid_version(v));
        let mut run_as_node = Image::parse(regular(&binary)?, DYLIB).and_then(|mut image| image.fuse());
        if run_as_node == Some(true) {
            let loader = regular(&exe)?;
            if version.is_none() || loader.metadata().ok()?.permissions().mode() & 0o111 == 0
                || Image::parse(loader, EXECUTE).and_then(|mut image| image.loader()).is_none() {
                run_as_node = None;
            }
        }
        Some((exe, Scan { version, run_as_node }))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::Cursor;

        fn put(buf: &mut [u8], at: usize, n: u32) {
            buf[at..at + 4].copy_from_slice(&n.to_le_bytes());
        }

        fn command(kind: u32, length: usize) -> Vec<u8> {
            let mut out = vec![0; length];
            put(&mut out, 0, kind);
            put(&mut out, 4, length as u32);
            out
        }

        fn named(kind: u32, text: &[u8]) -> Vec<u8> {
            let mut out = command(kind, (25 + text.len()).next_multiple_of(8));
            put(&mut out, 8, 24);
            out[24..24 + text.len()].copy_from_slice(text);
            out
        }

        fn image(kind: u32, section: &[u8], data: &[u8], commands: Vec<Vec<u8>>) -> Vec<u8> {
            let mut segment = command(0x19, 152);
            segment[8..14].copy_from_slice(b"__TEXT");
            put(&mut segment, 64, 1);
            segment[72..72 + section.len()].copy_from_slice(section);
            segment[88..94].copy_from_slice(b"__TEXT");
            put(&mut segment, 112, data.len() as u32);
            put(&mut segment, 120, 1024);
            let mut out = vec![0; 32];
            put(&mut out, 0, 0xfeed_facf);
            put(&mut out, 4, ARM64);
            put(&mut out, 12, kind);
            put(&mut out, 16, commands.len() as u32 + 1);
            out.extend(segment);
            out.extend(commands.into_iter().flatten());
            let bytes = (out.len() - 32) as u32;
            put(&mut out, 20, bytes);
            out.resize(1024, 0);
            out.extend_from_slice(data);
            out
        }

        fn framework(data: &[u8]) -> Vec<u8> {
            image(DYLIB, b"__const", data, vec![named(0xd, ELECTRON)])
        }

        fn fuse(bytes: &[u8]) -> Option<bool> {
            Image::parse(Cursor::new(bytes), DYLIB)?.fuse()
        }

        #[test]
        fn a_single_complete_v1_fuse_wire_is_required() {
            let wire = |tail: &[u8]| [FUSE_SENTINEL, tail].concat();
            let enabled = wire(&[1, 1, b'1']);
            let mut boundary = vec![0; (128 << 10) - 7];
            boundary.extend_from_slice(&enabled);
            assert_eq!(fuse(&framework(&boundary)), Some(true));
            boundary.extend_from_slice(&enabled);
            assert_eq!(fuse(&framework(&boundary)), None);
            for off in [b'0', b'r'] {
                assert_eq!(fuse(&framework(&wire(&[1, 1, off]))), Some(false));
            }
            for bad in [[2, 1, b'1'], [1, 0, b'1'], [1, 8, b'1'], [1, 1, b'?']] {
                assert_eq!(fuse(&framework(&wire(&bad))), None);
            }
            assert_eq!(fuse(&framework(FUSE_SENTINEL)), None);
            assert_eq!(fuse(&framework(&[])), None);
        }

        #[test]
        fn a_universal_framework_uses_only_the_arm64_slice() {
            let intel = 0x0100_0007;
            let mut x64 = framework(&[FUSE_SENTINEL, &[1, 1, b'1']].concat());
            put(&mut x64, 4, intel);
            assert_eq!(fuse(&x64), None);
            let arm = framework(&[FUSE_SENTINEL, &[1, 1, b'0']].concat());
            let mut fat = vec![0; 48];
            put(&mut fat, 0, 0xcafe_babe_u32.swap_bytes());
            put(&mut fat, 4, 2u32.swap_bytes());
            for (at, cpu, slice) in [(8, intel, x64), (28, ARM64, arm)] {
                let start = fat.len() as u32;
                put(&mut fat, at, cpu.swap_bytes());
                put(&mut fat, at + 8, start.swap_bytes());
                put(&mut fat, at + 12, (slice.len() as u32).swap_bytes());
                fat.extend(slice);
            }
            assert_eq!(fuse(&fat), Some(false));
            put(&mut fat, 8, ARM64.swap_bytes());
            assert_eq!(fuse(&fat), None, "two arm64 entries");
            put(&mut fat, 8, intel.swap_bytes());
            fat.pop();
            assert_eq!(fuse(&fat), None, "truncated slice");
        }

        #[test]
        fn the_launcher_must_import_electron_main_from_the_matched_framework() {
            let mut main = command(0x8000_0028, 24);
            put(&mut main, 8, 1024);
            let mut symtab = command(2, 24);
            put(&mut symtab, 8, 1028);
            put(&mut symtab, 12, 1);
            put(&mut symtab, 16, 1044);
            put(&mut symtab, 20, 15);
            let mut commands = vec![
                named(0x8000_001c, b"@executable_path/../Frameworks"),
                named(0xc, ELECTRON),
                named(0xc, b"/usr/lib/libSystem.B.dylib"),
                main,
                symtab,
            ];
            let mut data = vec![0; 20];
            data[4] = 1;
            data[8] = 1;
            data[11] = 1;
            data.extend_from_slice(b"\0_ElectronMain\0");
            let accepted = |commands: &[Vec<u8>], data: &[u8]| {
                let file = image(EXECUTE, b"__text", data, commands.to_vec());
                Image::parse(Cursor::new(file), EXECUTE).and_then(|mut image| image.loader()).is_some()
            };
            assert!(accepted(&commands, &data));
            data[11] = 2;
            assert!(!accepted(&commands, &data), "wrong import ordinal");
            data[11] = 1;
            commands.push(named(0x8000_001c, b"/elsewhere"));
            assert!(!accepted(&commands, &data), "ambiguous RPATH");
            commands.pop();
            commands[1] = named(0xc, b"@rpath/Other");
            assert!(!accepted(&commands, &data), "wrong framework");
        }
    }
}

/// The executable declared by the bundle and its framework's runtime information.
#[cfg(target_os = "macos")]
pub fn app_electron(bundle: &Path) -> Option<(PathBuf, Scan)> {
    macos::app_electron(bundle)
}

/// The app's Electron executable in `bundle` (a Windows `.exe` beside `resources` or a Linux executable
/// without extension): the first large file with a fuse wire or an Electron version.
#[cfg(not(target_os = "macos"))]
pub fn app_electron(bundle: &Path) -> Option<(PathBuf, Scan)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for dir in [bundle.to_path_buf(), bundle.join("Contents").join("MacOS")] {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for file in files {
            let extension = file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
            let fits = matches!(extension.as_deref(), Some("exe") | None);
            // (An Electron is tens of MB: a small file is a helper, not worth reading.)
            if fits && std::fs::metadata(&file).map(|m| m.len() > (8 << 20)).unwrap_or(false) {
                candidates.push(file);
            }
        }
    }
    candidates.into_iter().find_map(|file| match scan_exe(&file) {
        Ok(scan) if scan.run_as_node.is_some() || scan.version.is_some() => Some((file, scan)),
        _ => None,
    })
}

/// The folder of the cached Electrons: UNBOUND_ELECTRON_RUNTIMES, else `%LOCALAPPDATA%\unbound-electron\electron`,
/// `~/Library/Caches/unbound-electron/electron`, `$XDG_CACHE_HOME` or `~/.cache` then `unbound-electron/electron`.
pub fn runtimes_dir() -> Option<PathBuf> {
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("UNBOUND_ELECTRON_RUNTIMES") {
        return Some(dir);
    }
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library").join("Caches")
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache")))?
    };
    Some(base.join("unbound-electron").join("electron"))
}

/// The executable of an Electron unpacked in `dir`.
pub fn runtime_exe(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("electron.exe")
    } else if cfg!(target_os = "macos") {
        dir.join("Electron.app").join("Contents").join("MacOS").join("Electron")
    } else {
        dir.join("electron")
    }
}

/// The cached Electron `version`'s executable, if it is installed.
pub fn cached_runtime(version: &str) -> Option<PathBuf> {
    if cfg!(target_os = "macos") || !valid_version(version) {
        return None;
    }
    let exe = runtime_exe(&runtimes_dir()?.join(version));
    exe.is_file().then_some(exe)
}

/// The release asset of `version` for this machine: `electron-v<version>-<platform>-<arch>.zip`.
pub fn asset_name(version: &str) -> Option<String> {
    let platform = if cfg!(windows) {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        return None;
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        _ => return None,
    };
    valid_version(version).then(|| format!("electron-v{version}-{platform}-{arch}.zip"))
}

/// Where `asset` of `version` is fetched from.
pub fn asset_url(version: &str, asset: &str) -> String {
    format!("{RELEASES}/v{version}/{asset}")
}

/// What runs the app's main process.
#[derive(Debug, Clone, PartialEq)]
pub enum Runner {
    /// The app's own executable as a plain Node.
    App(PathBuf),
    /// The cached official Electron of the app's version.
    Cached(PathBuf),
    /// The official Electron of this version would load its native modules, and is not installed.
    Missing(String),
    /// The host's Node: the app's executable is not an Electron this could read, or names no version.
    Node,
}

/// What runs `bundle`'s main process, and the app's Electron as found.
pub fn choose(bundle: &Path) -> (Runner, Option<(PathBuf, Scan)>) {
    let found = app_electron(bundle);
    let runner = match &found {
        Some((exe, scan)) if scan.run_as_node == Some(true) => Runner::App(exe.clone()),
        _ if cfg!(target_os = "macos") => Runner::Node,
        Some((_, Scan { version: Some(version), .. })) => match cached_runtime(version) {
            Some(exe) => Runner::Cached(exe),
            None if asset_name(version).is_some() => Runner::Missing(version.clone()),
            None => Runner::Node,
        },
        _ => Runner::Node,
    };
    (runner, found)
}

fn quote(text: &str) -> String {
    crate::json::stringify(&crate::json::Json::String(text.to_owned()))
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The probe's `runtime`: `{runner: "app"|"cached"|"missing"|"node", electron, exe, runAsNode, install}` where
/// `install` (for "missing") is `{version, url, dir, approxMb}`: what `start` with `install: true` fetches.
pub fn runtime_json(bundle: &Path) -> String {
    let (runner, found) = choose(bundle);
    describe(&runner, &found)
}

/// Describe the same selection that will start, without reading the bundle again.
pub fn describe(runner: &Runner, found: &Option<(PathBuf, Scan)>) -> String {
    let (exe, version, fuse) = match found {
        Some((exe, scan)) => (
            quote(&shown(exe)),
            scan.version.as_deref().map(quote).unwrap_or_else(|| "null".to_owned()),
            match scan.run_as_node {
                Some(on) => on.to_string(),
                None => "null".to_owned(),
            },
        ),
        None => ("null".to_owned(), "null".to_owned(), "null".to_owned()),
    };
    let (kind, install) = match runner {
        Runner::App(_) => ("app", "null".to_owned()),
        Runner::Cached(_) => ("cached", "null".to_owned()),
        Runner::Node => ("node", "null".to_owned()),
        Runner::Missing(v) => {
            let asset = asset_name(v).unwrap_or_default();
            let dir = runtimes_dir().map(|d| shown(&d.join(v))).unwrap_or_default();
            ("missing", format!(
                "{{\"version\":{},\"url\":{},\"dir\":{},\"approxMb\":{APPROX_MB}}}",
                quote(v),
                quote(&asset_url(v, &asset)),
                quote(&dir)
            ))
        }
    };
    format!(
        "{{\"runner\":{},\"electron\":{version},\"exe\":{exe},\"runAsNode\":{fuse},\"install\":{install}}}",
        quote(kind)
    )
}

/// A system tool, by its full path where the system keeps it (Windows' own curl and tar, not Git's GNU tar, which reads
/// no zip), else by name.
fn system_tool(name: &str) -> PathBuf {
    if cfg!(windows) {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let exe = PathBuf::from(root).join("System32").join(format!("{name}.exe"));
            if exe.is_file() {
                return exe;
            }
        }
    }
    PathBuf::from(name)
}

fn hidden(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Fetches `url` to `to` with curl, saying how far it got every few seconds; Err when stopped or failed.
fn fetch(url: &str, to: &Path, say: &dyn Fn(String), stopped: &dyn Fn() -> bool, approx: Option<u64>) -> Result<(), String> {
    let mut command = Command::new(system_tool("curl"));
    command
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--proto", "=https", "--output"])
        .arg(to)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    hidden(&mut command);
    let mut child = command.spawn().map_err(|e| format!("curl did not start: {e}"))?;
    let mut last = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            let mut error = String::new();
            if let Some(mut err) = child.stderr.take() {
                let _ = err.read_to_string(&mut error);
            }
            return Err(format!("fetching {url} failed: {}", error.trim()));
        }
        if stopped() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".to_owned());
        }
        if let Some(total) = approx {
            if last.elapsed() >= Duration::from_secs(3) {
                last = std::time::Instant::now();
                let got = std::fs::metadata(to).map(|m| m.len()).unwrap_or(0);
                say(format!("downloading: {} of about {total} MB", got / (1 << 20)));
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The SHA-256 SHASUMS256.txt gives `asset` (lines `<hex> *<name>` or `<hex>  <name>`).
pub fn sum_of(shasums: &str, asset: &str) -> Option<String> {
    shasums.lines().find_map(|line| {
        let (hex, name) = line.trim().split_once(' ')?;
        let name = name.trim_start().trim_start_matches('*');
        (name == asset && hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hex.to_ascii_lowercase())
    })
}

/// Installs the official Electron `version` into the cache (once: an installed one is returned as it is), and returns
/// its executable. `say` tells the run's log what it does.
pub fn install(version: &str, say: &dyn Fn(String), stopped: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    if cfg!(target_os = "macos") {
        return Err("selecting a downloaded Electron is disabled on macOS".to_owned());
    }
    let asset = asset_name(version).ok_or_else(|| format!("no official Electron {version} for this system"))?;
    let root = runtimes_dir().ok_or("no folder for the cached Electrons (LOCALAPPDATA, HOME)")?;
    let dir = root.join(version);
    let exe = runtime_exe(&dir);
    if exe.is_file() {
        return Ok(exe);
    }
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let partial = root.join(format!("{version}.partial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;
    let result = (|| {
        let sums_file = partial.join("SHASUMS256.txt");
        fetch(&asset_url(version, "SHASUMS256.txt"), &sums_file, say, stopped, None)?;
        let sums = std::fs::read_to_string(&sums_file).map_err(|e| e.to_string())?;
        let expected = sum_of(&sums, &asset).ok_or_else(|| format!("SHASUMS256.txt of Electron {version} names no {asset}"))?;
        let url = asset_url(version, &asset);
        say(format!("downloading {url} (about {APPROX_MB} MB) into {}", dir.display()));
        let zip = partial.join(&asset);
        fetch(&url, &zip, say, stopped, Some(APPROX_MB))?;
        let actual = sha256_file(&zip).map_err(|e| e.to_string())?;
        if actual != expected {
            return Err(format!("{asset}: its SHA-256 is {actual}, the release says {expected}: not used"));
        }
        say(format!("{asset}: SHA-256 checked, unpacking"));
        let out = partial.join("electron");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let mut command = if cfg!(target_os = "linux") {
            let mut c = Command::new("unzip");
            c.arg("-q").arg(&zip).arg("-d").arg(&out);
            c
        } else {
            let mut c = Command::new(system_tool("tar"));
            c.arg("-xf").arg(&zip).arg("-C").arg(&out);
            c
        };
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        hidden(&mut command);
        let status = command.status().map_err(|e| format!("unpacking did not start: {e}"))?;
        if !status.success() || !runtime_exe(&out).is_file() {
            return Err(format!("unpacking {asset} failed"));
        }
        if stopped() {
            return Err("stopped".to_owned());
        }
        std::fs::rename(&out, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&partial);
    result?;
    say(format!("Electron {version} installed in {}", dir.display()));
    Ok(exe)
}

// ---- SHA-256 (FIPS 180-4), for the release's checksum ----

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01,
    0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc,
    0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08,
    0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buffer: Vec<u8>,
    length: u64,
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            state: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19],
            buffer: Vec::with_capacity(64),
            length: 0,
        }
    }

    fn block(&mut self, block: &[u8]) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length += data.len() as u64;
        if !self.buffer.is_empty() {
            let take = (64 - self.buffer.len()).min(data.len());
            self.buffer.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buffer.len() == 64 {
                let full = std::mem::take(&mut self.buffer);
                self.block(&full);
            }
        }
        let mut blocks = data.chunks_exact(64);
        for block in &mut blocks {
            self.block(block);
        }
        self.buffer.extend_from_slice(blocks.remainder());
    }

    fn hex(mut self) -> String {
        let bits = self.length.wrapping_mul(8);
        let mut tail = std::mem::take(&mut self.buffer);
        tail.push(0x80);
        while tail.len() % 64 != 56 {
            tail.push(0);
        }
        tail.extend_from_slice(&bits.to_be_bytes());
        for block in tail.chunks_exact(64) {
            self.block(block);
        }
        self.state.iter().map(|w| format!("{w:08x}")).collect()
    }
}

/// The SHA-256 of `bytes`, in lower-case hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    // At startup a dynamic page may have to fingerprint several large font
    // tables on the UI thread. Use the system one-shot digest when it fits
    // CommonCrypto's CC_LONG. Keep the same bytes and lower-case archive keys.
    #[cfg(target_os = "macos")]
    if let Ok(len) = u32::try_from(bytes.len()) {
        unsafe extern "C" {
            fn CC_SHA256(data: *const std::ffi::c_void, len: u32, digest: *mut u8) -> *mut u8;
        }
        let mut digest = [0u8; 32];
        // SAFETY: the length fits exactly, both slices live through the call.
        if !unsafe { CC_SHA256(bytes.as_ptr().cast(), len, digest.as_mut_ptr()) }.is_null() {
            use std::fmt::Write;
            let mut out = String::with_capacity(64);
            for byte in digest {
                write!(out, "{byte:02x}").unwrap();
            }
            return out;
        }
    }
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.hex()
}

/// The SHA-256 of the file `path`, in lower-case hexadecimal.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut input = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let read = input.read(&mut chunk)?;
        if read == 0 {
            return Ok(hash.hex());
        }
        hash.update(&chunk[..read]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lilyframe-runtime-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(sha256_hex(&million), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        // Fed in uneven pieces, the same.
        let mut hash = Sha256::new();
        for piece in million.chunks(997) {
            hash.update(piece);
        }
        assert_eq!(hash.hex(), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn versions_are_checked_before_naming_a_folder_or_a_url() {
        for good in ["44.12.1", "1.0.0", "45.0.0-beta.3"] {
            assert!(valid_version(good), "{good}");
        }
        for bad in ["44.12", "44.12.1.2", "../1.2.3", "1.2.3/x", "1.2.3-", "1.2.3-beta", "1.2.3-Beta.1", "", "a.b.c"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    fn electron_like(fuses: &[u8], version: &str, before: usize) -> Vec<u8> {
        let mut bytes = vec![b'x'; before];
        bytes.extend_from_slice(b"Mozilla/5.0 Chrome/140.0.0.0 Electron/%s Safari Electron/");
        bytes.extend_from_slice(version.as_bytes());
        bytes.extend_from_slice(b" Safari/537.36\0");
        bytes.extend_from_slice(&vec![b'y'; before]);
        bytes.extend_from_slice(FUSE_SENTINEL);
        bytes.push(1);
        bytes.push(fuses.len() as u8);
        bytes.extend_from_slice(fuses);
        bytes.extend_from_slice(&[0u8; 32]);
        bytes
    }

    #[test]
    fn scan_reads_the_fuse_and_the_version_even_across_chunks() {
        let dir = folder("scan");
        let on = dir.join("on.exe");
        std::fs::write(&on, electron_like(b"101111011", "43.8.3", 100)).unwrap();
        assert_eq!(scan_exe(&on).unwrap(), Scan { run_as_node: Some(true), version: Some("43.8.3".to_owned()) });
        let off = dir.join("off.exe");
        // The marks straddle the 4 MB reads.
        std::fs::write(&off, electron_like(b"001000011", "44.12.1", (4 << 20) - 30)).unwrap();
        assert_eq!(scan_exe(&off).unwrap(), Scan { run_as_node: Some(false), version: Some("44.12.1".to_owned()) });
        let end = dir.join("end.exe");
        let mut bytes = vec![b'x'; (4 << 20) - 10];
        bytes.extend_from_slice(FUSE_SENTINEL);
        bytes.extend_from_slice(&[1, 9, b'1']);
        std::fs::write(&end, bytes).unwrap();
        assert_eq!(scan_exe(&end).unwrap(), Scan { run_as_node: Some(true), version: None });
        let none = dir.join("none.exe");
        std::fs::write(&none, vec![b'x'; 1000]).unwrap();
        assert_eq!(scan_exe(&none).unwrap(), Scan::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_checksum_of_the_asset_is_found_in_shasums() {
        let sums = "aa  other.zip\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789ABCDEF *electron-v44.12.1-win32-x64.zip\n";
        assert_eq!(
            sum_of(sums, "electron-v44.12.1-win32-x64.zip").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(sum_of(sums, "electron-v44.12.1-win32-arm64.zip"), None);
        assert_eq!(sum_of("aa *electron-v1.0.0-win32-x64.zip", "electron-v1.0.0-win32-x64.zip"), None);
    }

    #[test]
    fn the_asset_is_named_for_this_machine_and_fetched_from_electrons_releases() {
        let asset = asset_name("44.12.1").unwrap();
        assert!(asset.starts_with("electron-v44.12.1-") && asset.ends_with(".zip"), "{asset}");
        assert_eq!(
            asset_url("44.12.1", &asset),
            format!("https://github.com/electron/electron/releases/download/v44.12.1/{asset}")
        );
        assert_eq!(asset_name("../x"), None);
    }
}
