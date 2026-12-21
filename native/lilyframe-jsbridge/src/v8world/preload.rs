//! Optional single local module hint from the launcher. File I/O, naming and
//! cache verification run beside startup. Only the normal loader can supply
//! code to V8, and a slow or stale hint never holds up an import.
use crate::code_cache as cache;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const MAX_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct Ready {
    pub file: (PathBuf, cache::SourceId),
    pub cached: Option<Vec<u8>>,
    pub hash: u64,
}

pub(super) struct Pending {
    name: String,
    started: Instant,
    result: Receiver<(Vec<u8>, Ready)>,
}

fn read_hint(path: &Path) -> Option<Vec<u8>> {
    if !path.is_absolute() || !matches!(path.extension()?.to_str()?, "js" | "mjs") {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || !(cache::MIN_MAPPED as u64..=MAX_BYTES as u64).contains(&meta.len()) {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(meta.len() + 1).read_to_end(&mut bytes).ok()?;
    // Non-ASCII text may be escaped before compilation, changing the cache key.
    (bytes.len() as u64 == meta.len() && bytes.is_ascii()).then_some(bytes)
}

impl Pending {
    pub fn start(engine: &'static str) -> Option<Self> {
        static CLAIMED: AtomicBool = AtomicBool::new(false);
        let path = PathBuf::from(std::env::var_os("LFJS_PRELOAD_MODULE")?);
        if !path.is_absolute() || CLAIMED.swap(true, Ordering::Relaxed) {
            return None;
        }
        let dir = cache::dir()?;
        let name = path.file_name()?.to_str()?.to_owned();
        let started = Instant::now();
        let (send, result) = mpsc::channel();
        std::thread::Builder::new()
            .name("module cache".into())
            .spawn(move || {
                let Some(bytes) = read_hint(&path) else {
                    return;
                };
                let (path, hash) = cache::file_and_hash_in(&dir, engine, &bytes, true);
                let Some(id) = cache::source_id(&path, &bytes) else {
                    return;
                };
                let cached = cache::load(&path, engine, true, &id);
                let _ = send.send((
                    bytes,
                    Ready {
                        file: (path, id),
                        cached,
                        hash,
                    },
                ));
            })
            .ok()?;
        Some(Self {
            name,
            started,
            result,
        })
    }

    pub fn expired(&self) -> bool {
        self.started.elapsed() > Duration::from_secs(5)
    }

    pub fn take(slot: &mut Option<Self>, name: &str, actual: &[u8]) -> Option<Ready> {
        let pending = slot.as_ref()?;
        if !cache::cacheable(name) || name.rsplit('/').next()? != pending.name {
            return None;
        }
        let (bytes, ready) = slot.take()?.result.try_recv().ok()?;
        if actual != bytes.as_slice() {
            return None;
        }
        if cache::tracing() {
            eprintln!(
                "lfjs code cache: matched preloaded module ({} KB)",
                actual.len() / 1024
            );
        }
        Some(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bounded_plain_ascii_script_can_be_a_hint() {
        let path = std::env::temp_dir().join(format!("lf-preload-{}.mjs", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        use std::io::Write;
        file.write_all(b"export default 1").unwrap();
        assert!(read_hint(&path).is_none());
        file.set_len(cache::MIN_MAPPED as u64).unwrap();
        assert_eq!(read_hint(&path).unwrap().len(), cache::MIN_MAPPED);
        file.write_all("é".as_bytes()).unwrap();
        assert!(read_hint(&path).is_none());
        file.set_len(MAX_BYTES as u64 + 1).unwrap();
        assert!(read_hint(&path).is_none());
        std::fs::remove_file(path).unwrap();
        assert!(read_hint(Path::new("relative.js")).is_none());
    }

    #[test]
    fn a_matching_name_and_length_cannot_replace_the_actual_source() {
        let dir = std::env::temp_dir().join(format!("lf-preload-id-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("entry.bin");
        let src = b"export default 1";
        let id = cache::source_id(&path, src).unwrap();
        let make = || {
            let (send, result) = mpsc::channel();
            let ready = Ready {
                file: (path.clone(), id),
                cached: None,
                hash: cache::fnv1a(src),
            };
            send.send((src.to_vec(), ready)).unwrap();
            Some(Pending {
                name: "app.js".into(),
                started: Instant::now(),
                result,
            })
        };
        assert!(Pending::take(&mut make(), "file:///app.js", b"export default 2").is_none());
        assert_eq!(
            Pending::take(&mut make(), "file:///app.js", src)
                .unwrap()
                .file
                .1,
            id
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unfinished_read_never_blocks_an_import() {
        let (_send, result) = mpsc::channel();
        let mut slot = Some(Pending {
            name: "app.js".into(),
            started: Instant::now(),
            result,
        });
        assert!(Pending::take(&mut slot, "file:///other.js", b"x").is_none());
        assert!(Pending::take(&mut slot, "blob:/app.js", b"x").is_none());
        assert!(slot.is_some());
        assert!(Pending::take(&mut slot, "file:///app.js", b"x").is_none());
        assert!(slot.is_none());
    }
}
