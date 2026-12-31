//! Where the two halves of a page of the web meet: `host`, `link`, `view` and `surface` run and show it, `net`, `cookies`,
//! `files` and `answer` give it what it asks. Each half is built and tried without the other: only std here.

use std::any::Any;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// There is something to take where there was nothing. Called on any thread, never under a lock of the caller's.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// A document the network gave, written and ready to be shown.
pub struct Document {
    /// Which one of its view: 1 is the first. What a document says is dropped when another one is there.
    pub number: u64,
    /// The last address, redirects followed.
    pub address: String,
    pub place: Arc<Place>,
    /// froglight's `--site` (a folder in `place.given()`), and the file in it, with `?` and `#`, which `init` says.
    pub root: PathBuf,
    pub page: String,
    /// The members of INIT that are the document's, in JSON, without the braces around them.
    pub init: String,
    pub answers: Arc<dyn Answers>,
    /// `web::Came`.
    pub sound: bool,
    pub bound: bool,
    /// `steps::Step::home`.
    pub home: bool,
    /// Its server lets it be kept, and nothing was posted for it.
    pub may_keep: bool,
    /// froglight's `--keep-compiled` (`kept::Kept::give`).
    pub kept: Option<String>,
}

/// Who answers a document: one for each, which knows whose it is. Called on the thread that reads the main link, one call at
/// a time: it returns at once, and works on threads of its own. A text is UTF-8, no longer than its limit, not yet read.
pub trait Answers: Send + Sync {
    /// REQUEST. It always has an answer, by `Sends`, unless it is forgotten first: the page's thread may wait for it.
    fn asked(&self, to: &Arc<dyn Sends>, id: u64, text: &str);
    /// FORGET.
    fn forgotten(&self, id: u64);
    /// FROM_PAGE.
    fn said(&self, to: &Arc<dyn Sends>, text: &str);
    /// EVENT: `frame-loaded`, `frame-gone` and `held` only; the others are the other half's.
    fn event(&self, name: &str, text: &str);
    /// The link is closed, for good: what is under way for it is given up. Called once.
    fn over(&self);
}

/// The way back to the page host. Any thread but the application's and the page's: a call may wait for the socket, ten
/// seconds at most, then the page host is ended. After the end they do nothing.
pub trait Sends: Send + Sync {
    /// REPLY.
    fn reply(&self, id: u64, text: &str);
    /// REPLY_BYTES: the head in JSON, then the body as it is.
    fn reply_bytes(&self, id: u64, head: &str, body: &[u8]);
    /// The page host did what none does by itself: it is ended, and `why` is told (LFE_EVENT_LOAD_FAILED).
    fn end(&self, why: &str);
}

/// The folder of one document, in three parts: `given`, which the library writes and the page host reads; `own`, where the
/// page host makes its socket and, by the wall, nothing else; `fonts`, where its engine writes what it makes of a variable
/// font, and the library reads and writes nothing. So no link is planted where the library writes.
/// Gone with its last holder: whoever writes in it, or the thread that saw the page host end.
pub struct Place {
    /// Every link followed: the wall compares these.
    real: PathBuf,
    /// As it was made (/var is a link): shorter, for the sockets, whose names have 103 bytes.
    short: PathBuf,
    _kept: Box<dyn Any + Send + Sync>,
}

impl Place {
    /// `folder` is there, empty, this user's alone; `kept` takes it away when dropped (`library::Folder`).
    pub fn new(folder: &Path, kept: Box<dyn Any + Send + Sync>) -> Result<Place, String> {
        let wrong = |e: std::io::Error| format!("the folder of a page of the web could not be made: {e}");
        let place = Place { real: folder.canonicalize().map_err(wrong)?, short: folder.to_owned(), _kept: kept };
        // (The engine's folder in `fonts` is made here: the wall lets it make none.)
        for part in [place.given(), place.own(), place.fonts(), place.made_fonts()] {
            std::fs::DirBuilder::new().mode(0o700).create(part).map_err(wrong)?;
        }
        let longest = place.view_socket().as_os_str().len();
        if longest > 103 {
            return Err(format!(
                "the temporary folder's name is too long for a socket: {longest} bytes of 103 ({})",
                folder.display()
            ));
        }
        Ok(place)
    }

    pub fn given(&self) -> PathBuf {
        self.real.join("r")
    }

    pub fn own(&self) -> PathBuf {
        self.real.join("o")
    }

    /// The document's folder as the engine is told it: it puts nothing there but `made_fonts`.
    pub fn fonts(&self) -> PathBuf {
        self.real.join("f")
    }

    /// Where the engine writes the fonts it makes (lilyframe-compiler's `keep::own_fonts`).
    pub fn made_fonts(&self) -> PathBuf {
        self.real.join("f/.fonts")
    }

    /// The whole folder, for the names the wall is given.
    pub fn real(&self) -> &Path {
        &self.real
    }

    /// The main link's: the library listens there.
    pub fn main_socket(&self) -> PathBuf {
        self.short.join("m")
    }

    /// Where froglight says the addresses it would open in the user's browser.
    pub fn opened_socket(&self) -> PathBuf {
        self.short.join("p")
    }

    /// The view link's: the page host listens there.
    pub fn view_socket(&self) -> PathBuf {
        self.short.join("o/v")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_has_its_parts_and_short_names() {
        let folder = std::env::temp_dir().join(format!("meet-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let place = Place::new(&folder, Box::new(Gone(folder.clone()))).unwrap();
        assert!(place.given().is_dir() && place.own().is_dir() && place.given().starts_with(folder.canonicalize().unwrap()));
        assert!(place.made_fonts().is_dir() && place.made_fonts() == place.fonts().join(".fonts"));
        assert!(place.view_socket().starts_with(&folder) && place.view_socket().parent().unwrap().is_dir());
        drop(place);
        assert!(!folder.exists());
        let long = std::env::temp_dir().join(format!("meet-{}-{}", std::process::id(), "x".repeat(80)));
        std::fs::create_dir(&long).unwrap();
        assert!(Place::new(&long, Box::new(Gone(long.clone()))).err().unwrap().contains("too long"));
    }
}
