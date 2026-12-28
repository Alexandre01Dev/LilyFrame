//! Files in memory. Read only, but for `write` and what goes with it: what the engine would keep on a disk (a font unpacked
//! from a woff2) is kept here for as long as the page is open.

pub use ::std::fs::{DirBuilder, Permissions, TryLockError};

use ::std::collections::BTreeMap;
use ::std::ffi::OsString;
use ::std::io::{self, Error, ErrorKind, Read, Seek, SeekFrom, Write};
use ::std::path::{Component, Path, PathBuf};
use ::std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::time::SystemTime;

type Files = BTreeMap<String, Kept>;

struct Kept {
    bytes: Arc<Vec<u8>>,
    at: SystemTime,
}

static FILES: Mutex<Files> = Mutex::new(BTreeMap::new());

fn files() -> MutexGuard<'static, Files> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A path as the files are named: `/`, no `.` nor `..`.
fn name(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
            Component::ParentDir => drop(parts.pop()),
            _ => {}
        }
    }
    format!("/{}", parts.join("/"))
}

fn missing() -> Error {
    ErrorKind::NotFound.into()
}

fn refused() -> Error {
    ErrorKind::Unsupported.into()
}

/// Puts a file there: the page's own, before it is opened.
pub fn put(path: &str, bytes: Vec<u8>) {
    files().insert(name(Path::new(path)), Kept { bytes: Arc::new(bytes), at: SystemTime::now() });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileType(bool);

impl FileType {
    pub fn is_file(&self) -> bool {
        self.0
    }

    pub fn is_dir(&self) -> bool {
        !self.0
    }

    pub fn is_symlink(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug)]
pub struct Metadata {
    length: u64,
    file: bool,
    at: SystemTime,
}

impl Metadata {
    pub fn len(&self) -> u64 {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn is_file(&self) -> bool {
        self.file
    }

    pub fn is_dir(&self) -> bool {
        !self.file
    }

    pub fn is_symlink(&self) -> bool {
        false
    }

    pub fn file_type(&self) -> FileType {
        FileType(self.file)
    }

    pub fn modified(&self) -> io::Result<SystemTime> {
        Ok(self.at)
    }

    pub fn accessed(&self) -> io::Result<SystemTime> {
        Ok(self.at)
    }

    pub fn created(&self) -> io::Result<SystemTime> {
        Ok(self.at)
    }
}

pub fn metadata<P: AsRef<Path>>(path: P) -> io::Result<Metadata> {
    let (name, files) = (name(path.as_ref()), files());
    if let Some(k) = files.get(&name) {
        return Ok(Metadata { length: k.bytes.len() as u64, file: true, at: k.at });
    }
    let folder = if name == "/" { name } else { name + "/" };
    let inside = files.range(folder.clone()..).next().is_some_and(|(n, _)| n.starts_with(&folder));
    if inside { Ok(Metadata { length: 0, file: false, at: crate::time::UNIX_EPOCH }) } else { Err(missing()) }
}

pub fn symlink_metadata<P: AsRef<Path>>(path: P) -> io::Result<Metadata> {
    metadata(path)
}

pub fn exists<P: AsRef<Path>>(path: P) -> io::Result<bool> {
    Ok(metadata(path).is_ok())
}

pub fn canonicalize<P: AsRef<Path>>(path: P) -> io::Result<PathBuf> {
    metadata(path.as_ref())?;
    Ok(PathBuf::from(name(path.as_ref())))
}

pub fn read_link<P: AsRef<Path>>(_: P) -> io::Result<PathBuf> {
    Err(ErrorKind::InvalidInput.into())
}

pub fn read<P: AsRef<Path>>(path: P) -> io::Result<Vec<u8>> {
    files().get(&name(path.as_ref())).map(|k| k.bytes.to_vec()).ok_or_else(missing)
}

pub fn read_to_string<P: AsRef<Path>>(path: P) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|_| ErrorKind::InvalidData.into())
}

pub fn write<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, bytes: C) -> io::Result<()> {
    files().insert(name(path.as_ref()), Kept { bytes: Arc::new(bytes.as_ref().to_vec()), at: SystemTime::now() });
    Ok(())
}

pub fn remove_file<P: AsRef<Path>>(path: P) -> io::Result<()> {
    files().remove(&name(path.as_ref())).map(drop).ok_or_else(missing)
}

pub fn rename<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<()> {
    let mut files = files();
    let kept = files.remove(&name(from.as_ref())).ok_or_else(missing)?;
    files.insert(name(to.as_ref()), kept);
    Ok(())
}

pub fn copy<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<u64> {
    let bytes = read(from)?;
    write(to, &bytes)?;
    Ok(bytes.len() as u64)
}

pub fn hard_link<P: AsRef<Path>, Q: AsRef<Path>>(from: P, to: Q) -> io::Result<()> {
    copy(from, to).map(drop)
}

/// (A folder is there when a file is in it.)
pub fn create_dir<P: AsRef<Path>>(_: P) -> io::Result<()> {
    Ok(())
}

pub fn create_dir_all<P: AsRef<Path>>(_: P) -> io::Result<()> {
    Ok(())
}

pub fn remove_dir<P: AsRef<Path>>(_: P) -> io::Result<()> {
    Ok(())
}

pub fn remove_dir_all<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let folder = name(path.as_ref()) + "/";
    files().retain(|n, _| !n.starts_with(&folder));
    Ok(())
}

pub fn set_permissions<P: AsRef<Path>>(_: P, _: Permissions) -> io::Result<()> {
    Ok(())
}

pub struct DirEntry(PathBuf, Metadata);

impl DirEntry {
    pub fn path(&self) -> PathBuf {
        self.0.clone()
    }

    pub fn file_name(&self) -> OsString {
        self.0.file_name().unwrap_or_default().to_owned()
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        Ok(self.1.clone())
    }

    pub fn file_type(&self) -> io::Result<FileType> {
        Ok(self.1.file_type())
    }
}

pub struct ReadDir(::std::vec::IntoIter<DirEntry>);

impl Iterator for ReadDir {
    type Item = io::Result<DirEntry>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(Ok)
    }
}

pub fn read_dir<P: AsRef<Path>>(path: P) -> io::Result<ReadDir> {
    let folder = name(path.as_ref()).trim_end_matches('/').to_owned() + "/";
    let mut names: Vec<String> = files()
        .range(folder.clone()..)
        .take_while(|(n, _)| n.starts_with(&folder))
        .map(|(n, _)| n[folder.len()..].split('/').next().unwrap_or_default().to_owned())
        .collect();
    names.dedup();
    if names.is_empty() {
        return Err(missing());
    }
    let entries: Vec<DirEntry> =
        names.iter().filter_map(|n| metadata(format!("{folder}{n}")).ok().map(|m| DirEntry(PathBuf::from(format!("{folder}{n}")), m))).collect();
    Ok(ReadDir(entries.into_iter()))
}

/// (A file here keeps only when it was written.)
#[derive(Clone, Copy, Debug, Default)]
pub struct FileTimes;

impl FileTimes {
    pub fn new() -> FileTimes {
        FileTimes
    }

    pub fn set_accessed(self, _: SystemTime) -> FileTimes {
        self
    }

    pub fn set_modified(self, _: SystemTime) -> FileTimes {
        self
    }
}

/// A file opened: read from what it was then; what is written goes in it at each `write`.
#[derive(Debug)]
pub struct File {
    name: String,
    bytes: Arc<Vec<u8>>,
    place: Mutex<u64>,
    writes: bool,
}

impl File {
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<File> {
        let name = name(path.as_ref());
        let bytes = files().get(&name).map(|k| k.bytes.clone()).ok_or_else(missing)?;
        Ok(File { name, bytes, place: Mutex::new(0), writes: false })
    }

    pub fn create<P: AsRef<Path>>(path: P) -> io::Result<File> {
        write(path.as_ref(), [])?;
        Ok(File { writes: true, ..File::open(path)? })
    }

    pub fn create_new<P: AsRef<Path>>(path: P) -> io::Result<File> {
        if metadata(path.as_ref()).is_ok() { Err(ErrorKind::AlreadyExists.into()) } else { File::create(path) }
    }

    pub fn options() -> OpenOptions {
        OpenOptions::new()
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        metadata(&self.name)
    }

    pub fn set_len(&self, _: u64) -> io::Result<()> {
        Err(refused())
    }

    pub fn set_modified(&self, _: SystemTime) -> io::Result<()> {
        Ok(())
    }

    pub fn set_times(&self, _: FileTimes) -> io::Result<()> {
        Ok(())
    }

    pub fn sync_all(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn try_clone(&self) -> io::Result<File> {
        Ok(File { name: self.name.clone(), bytes: self.bytes.clone(), place: Mutex::new(self.place()), writes: self.writes })
    }

    fn place(&self) -> u64 {
        *self.place.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn go(&self, to: u64) {
        *self.place.lock().unwrap_or_else(PoisonError::into_inner) = to;
    }
}

impl Read for &File {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let from = (self.place() as usize).min(self.bytes.len());
        let count = into.len().min(self.bytes.len() - from);
        into[..count].copy_from_slice(&self.bytes[from..from + count]);
        self.go((from + count) as u64);
        Ok(count)
    }
}

impl Read for File {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        (&*self).read(into)
    }
}

impl Seek for &File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.bytes.len() as i64 + n,
            SeekFrom::Current(n) => self.place() as i64 + n,
        };
        let to = u64::try_from(to).map_err(|_| Error::from(ErrorKind::InvalidInput))?;
        self.go(to);
        Ok(to)
    }
}

impl Seek for File {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        (&*self).seek(to)
    }
}

impl Write for &File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.writes {
            return Err(refused());
        }
        let mut files = files();
        let kept = files.get_mut(&self.name).ok_or_else(missing)?;
        Arc::make_mut(&mut kept.bytes).extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Write for File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    write: bool,
    create: bool,
    create_new: bool,
    truncate: bool,
}

impl OpenOptions {
    pub fn new() -> OpenOptions {
        OpenOptions::default()
    }

    pub fn read(&mut self, _: bool) -> &mut OpenOptions {
        self
    }

    pub fn append(&mut self, on: bool) -> &mut OpenOptions {
        self.write = on;
        self
    }

    pub fn write(&mut self, on: bool) -> &mut OpenOptions {
        self.write = on;
        self
    }

    pub fn create(&mut self, on: bool) -> &mut OpenOptions {
        self.create = on;
        self
    }

    pub fn create_new(&mut self, on: bool) -> &mut OpenOptions {
        self.create_new = on;
        self
    }

    pub fn truncate(&mut self, on: bool) -> &mut OpenOptions {
        self.truncate = on;
        self
    }

    pub fn open<P: AsRef<Path>>(&self, path: P) -> io::Result<File> {
        let path = path.as_ref();
        let there = metadata(path).is_ok();
        if self.create_new && there {
            return Err(ErrorKind::AlreadyExists.into());
        }
        if self.write && (self.truncate || !there) && (there || self.create || self.create_new) {
            return File::create(path);
        }
        Ok(File { writes: self.write, ..File::open(path)? })
    }
}
