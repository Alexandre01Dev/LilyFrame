//! A page or a script of the application's own, opened by its file or its folder: a `.fletx` page with its `.moss` styles, a
//! `.flet` script, or an HTML page. Froglet's are built by `frog embed` when their files changed (development), and opened as
//! they were built where no frog is (a release).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::describe::{Description, Stamp};
use crate::error::{Answer, Failure, Status};
use crate::json;
use crate::library::{self, Folder};

/// A build that takes longer than this is stopped; the first native one compiles Froglet's own runtime too.
const LONGEST: Duration = Duration::from_secs(180);
const LONGEST_NATIVE: Duration = Duration::from_secs(300);
const MAX_WATCHED: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Html,
    Page,
    Script,
}

#[derive(Debug, PartialEq)]
pub struct Own {
    pub kind: Kind,
    pub folder: PathBuf,
    /// Its file's name, and the same without its extension.
    pub file: String,
    pub name: String,
    /// The folder its files, given as texts, were written in.
    kept: Option<Folder>,
}

impl Own {
    /// What the application opens by `path`: a file, or the folder of an application's page.
    pub fn find(path: &Path) -> Answer<Own> {
        let there = |folder: &Path, file: &str| -> Option<Own> {
            let (name, extension) = file.rsplit_once('.')?;
            let kind = match extension.to_ascii_lowercase().as_str() {
                "fletx" => Kind::Page,
                "flet" => Kind::Script,
                "html" | "htm" => Kind::Html,
                _ => return None,
            };
            let built = kind != Kind::Html && Description::place(folder, name).is_file();
            (built || folder.join(file).is_file()).then(|| Own {
                kind,
                folder: folder.to_owned(),
                file: file.to_owned(),
                name: name.to_owned(),
                kept: None,
            })
        };
        if path.is_dir() {
            let known = ["app.fletx", "index.fletx", "index.html", "main.flet"];
            return known
                .iter()
                .find_map(|f| there(path, f))
                .ok_or_else(|| Failure::new(Status::LoadFailed, format!("{} has none of {}", path.display(), known.join(", "))));
        }
        let (Some(folder), Some(file)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
            return Err(Failure::argument(format!("{} names no file", path.display())));
        };
        if file.contains(['?', '#']) {
            return Err(Failure::argument(format!("{file}: a page's file name has no ? and no #")));
        }
        there(folder, file).ok_or_else(|| match path.extension().and_then(|e| e.to_str()) {
            Some("fletx" | "flet" | "html" | "htm") => {
                Failure::new(Status::LoadFailed, format!("{} is not there", path.display()))
            }
            _ => Failure::argument(format!("{}: a page is a .fletx or an .html file, a script a .flet file", path.display())),
        })
    }

    /// The same with its files given as texts, the first one the page or the script.
    pub fn written(view: u64, files: &[(&str, &str)]) -> Answer<Own> {
        let failed = |e: std::io::Error| Failure::argument(format!("the page's texts could not be kept for the engine: {e}"));
        let folder = Folder::new(view).map_err(failed)?;
        for (name, text) in files {
            let path = Path::new(name);
            if name.is_empty() || name.len() > 255 || !path.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
                return Err(Failure::argument(format!("{name:?} is not the name of a file: \"hud.fletx\", \"icons/sword.svg\"")));
            }
            let place = folder.path().join(path);
            if let Some(above) = place.parent() {
                std::fs::create_dir_all(above).map_err(failed)?;
            }
            std::fs::write(&place, text).map_err(failed)?;
        }
        let first = files.first().map(|f| f.0).ok_or_else(|| Failure::argument("no file is given"))?;
        let mut own = Own::find(&folder.path().join(first))?;
        own.kept = Some(folder);
        Ok(own)
    }

    /// What it gives, when it is built and its files have not changed since.
    pub fn ready(&self) -> Option<Arc<Description>> {
        self.built().ok().filter(|d| !d.stale() && !self.wants_native(d)).map(Arc::new)
    }

    /// Whether it is built as bytecode alone, nothing here runs bytecode, and there is a frog to make it native.
    fn wants_native(&self, d: &Description) -> bool {
        d.native.is_none() && d.bytecode.is_some() && library::machine().is_err() && library::frog().is_some()
    }

    pub fn built(&self) -> Result<Description, String> {
        let d = Description::load(&self.folder, &self.name)?;
        if d.page.is_some() != (self.kind == Kind::Page) {
            return Err(format!("{} was built from another kind of file", self.name));
        }
        // (Somebody may have swept away what it names, and left it: it is to be built again.)
        let there = |f: &Option<PathBuf>| f.as_ref().is_some_and(|f| f.is_file());
        if d.page.as_ref().is_some_and(|page| !self.folder.join(page).is_file())
            || (d.bytecode.is_some() || d.native.is_some()) && !there(&d.bytecode) && !there(&d.native)
        {
            return Err(format!("what {} was built into is gone", self.file));
        }
        Ok(d)
    }

    /// The files whose change loads it again.
    pub fn watched(&self, description: Option<&Description>) -> Vec<Stamp> {
        if let Some(d) = description {
            return d.sources.clone();
        }
        let wanted: &[&str] = if self.kind == Kind::Html {
            &["html", "htm", "css", "js", "mjs", "svg"]
        } else {
            &["fletx", "moss", "flet", "css", "html"]
        };
        let (mut found, mut folders) = (Vec::new(), vec![(self.folder.clone(), 0)]);
        while let Some((folder, depth)) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let (name, kind) = (entry.file_name(), entry.file_type());
                let name = name.to_string_lossy();
                if name.starts_with('.') || name == "node_modules" || found.len() >= MAX_WATCHED {
                    continue;
                }
                if kind.as_ref().is_ok_and(|k| k.is_dir()) && depth < 4 {
                    folders.push((entry.path(), depth + 1));
                } else if name.rsplit_once('.').is_some_and(|(_, e)| wanted.contains(&e)) {
                    found.extend(Stamp::now(entry.path()));
                }
            }
        }
        found
    }
}

/// Something a build says of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// As frog wrote it: severity, code, message, file, line, column, help.
    pub json: String,
    pub error: bool,
    /// `file:line:column: CODE message`.
    pub sentence: String,
}

impl Problem {
    fn read(json: &str) -> Option<Problem> {
        let members = json::members(json)?;
        let raw = |name: &str| members.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
        let text = |name: &str| raw(name).and_then(json::string).unwrap_or_default();
        let number = |name: &str| raw(name).filter(|v| v.bytes().all(|b| b.is_ascii_digit()) && *v != "0");
        let mut sentence = text("file");
        for part in [number("line"), number("column")].into_iter().flatten() {
            sentence = format!("{sentence}:{part}");
        }
        if !sentence.is_empty() {
            sentence += ": ";
        }
        sentence = format!("{sentence}{} {}", text("code"), text("message"));
        let help = text("help");
        if !help.is_empty() {
            sentence = format!("{sentence} ({help})");
        }
        Some(Problem { json: json::compact(json)?, error: text("severity") == "error", sentence })
    }

    fn plain(why: String) -> Problem {
        Problem {
            json: format!(
                "{{\"severity\":\"error\",\"code\":\"\",\"message\":{},\"file\":\"\",\"line\":0,\"column\":0}}",
                json::quote(&why)
            ),
            error: true,
            sentence: why,
        }
    }
}

/// The errors in one text, for a load that failed.
pub fn sentences(problems: &[Problem]) -> String {
    let all: Vec<&str> = problems.iter().filter(|p| p.error).map(|p| p.sentence.as_str()).collect();
    if all.is_empty() { "the build failed without a word".to_owned() } else { all.join("\n") }
}

/// What a build gives.
#[derive(Debug)]
pub struct Made {
    pub description: Arc<Description>,
    /// Its warnings.
    pub problems: Vec<Problem>,
    /// What the application is told of the build itself, on the console.
    pub said: Option<String>,
}

pub type Built = Result<Made, Vec<Problem>>;

/// A build asked for; dropped, nobody waits for it any more.
pub struct Asked {
    told: Receiver<Built>,
    unwanted: Arc<AtomicBool>,
}

impl Asked {
    /// What it gave, once it has ended.
    pub fn ended(&self) -> Result<Built, TryRecvError> {
        self.told.try_recv()
    }
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.unwanted.store(true, Ordering::Relaxed);
    }
}

/// The pages frog is building now, whoever asked: one build at a time writes a page's files.
static UNDER_WAY: (Mutex<Vec<PathBuf>>, Condvar) = (Mutex::new(Vec::new()), Condvar::new());

struct UnderWay(PathBuf);

impl UnderWay {
    /// Waits for the end of the build of `file` that is under way. True: there was one.
    fn take(file: &Path) -> (UnderWay, bool) {
        let mut all = UNDER_WAY.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut waited = false;
        while all.iter().any(|f| f == file) {
            waited = true;
            all = UNDER_WAY.1.wait(all).unwrap_or_else(PoisonError::into_inner);
        }
        all.push(file.to_owned());
        (UnderWay(file.to_owned()), waited)
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        UNDER_WAY.0.lock().unwrap_or_else(PoisonError::into_inner).retain(|f| *f != self.0);
        UNDER_WAY.1.notify_all();
    }
}

/// Builds it on a thread of its own, then wakes the view. (The page there, if any, goes on meanwhile.) Files saved during a
/// build are for the next one, which starts once that one has ended: one, however many times they were saved.
pub fn build(own: Arc<Own>, view: u64) -> Asked {
    let (tell, told) = channel();
    let unwanted = Arc::new(AtomicBool::new(false));
    let work = {
        let (own, tell, unwanted) = (own.clone(), tell.clone(), unwanted.clone());
        move || {
            let (_mine, waited) = UnderWay::take(&own.folder.join(&own.file));
            if unwanted.load(Ordering::Relaxed) {
                return;
            }
            // (The build that was waited for may have read what was saved.)
            let ready = if waited { own.ready() } else { None };
            let _ = tell.send(match ready {
                Some(description) => Ok(Made { description, problems: Vec::new(), said: None }),
                None => run(&own),
            });
            if let Ok(shared) = crate::view::find(view) {
                shared.news();
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("lilyframe build".into()).spawn(work) {
        let _ = tell.send(Err(vec![Problem::plain(format!("no thread to build {}: {e}", own.file))]));
    }
    Asked { told, unwanted }
}

/// Said once in the program's life: why a page takes seconds to come, and that the next save will too.
static SAID_NATIVE: AtomicBool = AtomicBool::new(false);

fn made_native(file: &str, took: Duration) -> Option<String> {
    (!SAID_NATIVE.swap(true, Ordering::Relaxed)).then(|| {
        format!(
            "{file} was made native code in {:.1} s, because this frog comes without the library that runs a page as it is written ({}). It will be at each save: the first one is the longest. Native code has no limits: a loop without an end is not stopped",
            took.as_secs_f64(),
            library::library_name("fletvm_dom")[0]
        )
    })
}

fn run(own: &Own) -> Built {
    let one = |why: String| Err(vec![Problem::plain(why)]);
    let file = own.folder.join(&own.file);
    let Some(frog) = library::frog() else {
        return match own.built() {
            // (A source newer than its build, and nothing to build it with: the build is what there is.)
            Ok(d) => {
                let said = || Problem {
                    error: false,
                    ..Problem::plain(format!(
                        "{} changed since it was built, and there is no frog here to build it again: the older build runs",
                        own.file
                    ))
                };
                let problems = if d.resized() { vec![said()] } else { Vec::new() };
                Ok(Made { description: Arc::new(d), problems, said: None })
            }
            Err(_) => one(format!(
                "{} is not built, and there is no frog here to build it: name Froglet's compiler in lfe_library_options.frog or $LILYFRAME_FROG, or run `frog embed {}` before",
                file.display(),
                own.file
            )),
        };
    };
    // (Where nothing runs bytecode, the page's program is made native.)
    let native = library::machine().is_err();
    let began = Instant::now();
    let mut child = match Command::new(&frog)
        .args(["embed", "--json"])
        .args(native.then_some("--release"))
        .arg(&file)
        .current_dir(&own.folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return one(format!("{} does not start: {e}", frog.display())),
    };
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let read = |from: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(from) = from {
                let _ = std::io::Read::read_to_end(&mut std::io::Read::take(from, 16 << 20), &mut text);
            }
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let (out, err) = (read(out.map(|o| Box::new(o) as _)), read(err.map(|e| Box::new(e) as _)));
    let longest = if native { LONGEST_NATIVE } else { LONGEST };
    let end = Instant::now() + longest;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(2)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return one(format!("building {} took more than {} s: it was stopped", own.file, longest.as_secs()));
            }
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    let answer = out.lines().rev().find_map(|l| json::members(l.trim()).filter(|m| m.iter().any(|(n, _)| n == "ok")));
    let Some(answer) = answer else {
        let said: String = err.trim().chars().chain(out.trim().chars()).take(2000).collect();
        return one(format!(
            "{} does not know `embed` or failed (status {}): {said}",
            frog.display(),
            status.code().unwrap_or(-1)
        ));
    };
    let part = |name: &str| answer.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
    let mut problems: Vec<Problem> =
        part("diagnostics").and_then(json::items).unwrap_or_default().into_iter().filter_map(Problem::read).collect();
    if part("ok") != Some("true") {
        // (That a native library could not be made is frog's word; why is clang's, beside it.)
        let clang: String = err.trim().chars().take(2000).collect();
        if native && !clang.is_empty() && problems.iter().any(|p| p.error) {
            problems.push(Problem::plain(clang));
        }
        return Err(if problems.iter().any(|p| p.error) {
            problems
        } else {
            vec![Problem::plain(format!("{} was not built: {}", own.file, err.trim()))]
        });
    }
    match own.built() {
        Ok(d) => {
            let said = if native { made_native(&own.file, began.elapsed()) } else { None };
            Ok(Made { description: Arc::new(d), problems, said })
        }
        Err(why) => one(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::describe::tests::HUD;

    #[test]
    fn a_page_whose_built_files_are_gone_is_built_again() {
        let folder = std::env::temp_dir().join(format!("lilyframe-swept-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(".lily/embed")).unwrap();
        std::fs::create_dir_all(folder.join(".lily/froglet")).unwrap();
        let source = folder.join("hud.fletx");
        std::fs::write(&source, "x").unwrap();
        let own = Own::find(&source).unwrap();
        assert!(own.ready().is_none());
        std::fs::write(
            folder.join(".lily/embed/hud.json"),
            HUD.replace(r#""sources":[{"path":"hud.fletx","size":1,"modified":2}]"#, r#""sources":[]"#),
        )
        .unwrap();
        let (page, code) = (folder.join("hud.html"), folder.join(".lily/froglet/hud_embed.fletbc"));
        std::fs::write(&code, "x").unwrap();
        assert_eq!(own.built().err().as_deref(), Some("what hud.fletx was built into is gone"));
        std::fs::write(&page, "x").unwrap();
        // (It is bytecode alone: made native where there is a frog and nothing to run that.)
        assert_eq!(own.ready().is_some(), library::machine().is_ok() || library::frog().is_none());
        std::fs::remove_file(&code).unwrap();
        assert!(own.ready().is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
