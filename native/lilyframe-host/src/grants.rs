//! What a host grants a page's world beyond the DOM: refused by default, granted explicitly, never inferred from where
//! the page came from (a folder of this computer, a bundle, a manifest beside it).
//!
//! # The trust model
//!
//! - A page is content: opening a folder, a bundle or a page someone else made must not run a program of theirs, nor
//!   read or change the user's files. Whatever path it came by (`--site`, a bundle, an iframe), its scripts get the
//!   emulated DOM, its own site's files (`script.load`, `fetch` of the site's addresses) and nothing else.
//! - A capability is granted by the host alone, on a decision of the user's: an option on the command line
//!   (FrogLight's `--grant fs=<folder>,pty`), or the manifest of an application the user installed and approved at its
//!   first start. A manifest found beside the content is a request, never a grant.
//! - Nothing is inherited: an iframe's world (its srcdoc, a file of the site, `sandbox` or not) and a worker get none.
//! - Each capability is checked where the operation is done (here, for the host's operations: files, shells, the
//!   clipboard, the system's opener), whatever the page's scripts made of the JS bridge, and the bridge checks the same
//!   names natively (its `caps.rs`): a page that subverts one layer meets the other.
//!
//! # The capabilities (all refused by default)
//!
//! | Name | What it grants |
//! |---|---|
//! | `fs` | `lilyframe.fs` and `fetch` of `file:` addresses, in the folders granted only (links, junctions and short names resolved; never a share or a device path) |
//! | `fs-read` | the same, to read only: folders the page reads and never changes (an application's own code: VsCompiled's site) |
//! | `pty` | `lilyframe.pty`: programs started on pseudo-terminals (an application's integrated terminal), the process's environment |
//! | `node` | `lilyframe.node`: Node programs (an application's back-end) on isolates of the JS bridge in this process (`node.rs`); they do what the user can, as `pty`'s programs |
//! | `clipboard-read` | a script reads the clipboard (`navigator.clipboard.readText`, `execCommand('paste')`) during the user's gesture; the user's own paste (Ctrl+V) needs no capability |
//! | `clipboard-write` | a script writes the clipboard during the user's gesture; the user's own copy (Ctrl+C) needs none |
//! | `trusted-bytecode` | the content's precompiled QuickJS bytecode (a bundle's, the site's `.lily/bytecode`) is run; without it the sources are compiled (the bridge's own sealed code cache is another thing) |
//! | `froglet-native` | the page's logic in Froglet (`<script type="application/froglet">`) runs from the native library its site was built with (`.lily/froglet`, `froglet.rs`); without it none of that logic runs. Native code is the user's to trust, never inferred from the library sitting beside the content (the host's alone: the JS bridge is not told) |
//! | `system` | the page's Froglet logic reads the machine's processes, their memory and its own small settings (std.system, `froglet/process.rs`: Scalpel), read-only: it never starts, stops or changes another process. FrogLight's `--grant system` alone, for an app launched with `--app` (Scalpel): never a manifest's, never an embedder's declaration |
//! | `project` | the page's Froglet logic runs the one frog executable FrogLight was launched with (`--project-frog`), with a fixed list of invocations (`config schema|list|apply`, `new --from-json|--catalog`, `extension list|search|inspect|install|update|enable|disable|remove`, `search --json`, `info --json`, `add`, all in froglet/project.rs), validated arguments, no shell, in the folder FrogLight was given (std.project, `froglet/project.rs`: frog's project window). FrogLight's `--grant project` alone, for an app launched with `--app`: never a manifest's, never an embedder's declaration. It restricts what the bridge runs, not what the app's own native code could do |
//! | `unbound` | the page's Froglet logic starts an Electron app's code on unbound-electron: the one launcher FrogLight was launched with (`--unbound-launcher`, run by `--unbound-node` or the `node` on PATH), no shell, the app's code read from the bundle the page names (its `app.asar` unpacked in a scratch folder, or its `app` folder), a home folder and an environment of its own (std.unbound, `froglet/unbound.rs`: Scalpel). FrogLight's `--grant unbound` alone, for an app launched with `--app`: never a manifest's, never an embedder's declaration. The app's code runs with the user's rights |
//! | `web-views` | the page's Froglet logic stands pages of the web in its window (`web_sites.rs`, FrogLight on macOS arm64): each a process of its own behind a wall, given nothing of the page's nor of this machine |
//! | `open-external` | a page has the system open a web or mail address (`location`, `window.open`) without the user's gesture; with a gesture none is needed; only http, https and mailto ever (`external`) |
//!
//! The bridge's `net` (its own network) is declared the same way and stays the bridge's (`caps.rs`).
//!
//! Whatever the grant, `fs` never changes what is loaded as code at the next start (`files::loaded_as_code`: the
//! site's own folder, FrogLight's and its libraries', a project's `.frog` packages and its `froglet.fletproj`, native
//! libraries; the counter-check of 2026-11-25, R2 and R3), nor LilyFrame's own folders (`files::protected`).

use std::path::{Path, PathBuf};

/// The capabilities' names, as `--grant`, manifests and the JS bridge write them.
pub const FS: &str = "fs";
pub const FS_READ: &str = "fs-read";
pub const PTY: &str = "pty";
pub const CLIPBOARD_READ: &str = "clipboard-read";
pub const CLIPBOARD_WRITE: &str = "clipboard-write";
pub const TRUSTED_BYTECODE: &str = "trusted-bytecode";
pub const OPEN_EXTERNAL: &str = "open-external";
pub const PLUGIN: &str = "plugin";
pub const NODE: &str = "node";
pub const FROGLET_NATIVE: &str = "froglet-native";
pub const SYSTEM: &str = "system";
pub const PROJECT: &str = "project";
pub const UNBOUND: &str = "unbound";
pub const WEB_VIEWS: &str = "web-views";
/// The JS bridge's `scripts` (its memory.rs): `capability scripts memory=<size>`. Not one of this host's trust
/// capabilities (`NAMES`): a resource, asked in a manifest and approved with it, declared to the bridge.
pub const SCRIPTS: &str = "scripts";
pub const NAMES: [&str; 14] = [FS, FS_READ, PTY, NODE, CLIPBOARD_READ, CLIPBOARD_WRITE, TRUSTED_BYTECODE, OPEN_EXTERNAL, PLUGIN, FROGLET_NATIVE, SYSTEM, PROJECT, UNBOUND, WEB_VIEWS];

/// How much of the user's own folders a page's `fs` reaches (FrogLight's `--folder-access`), besides the folders granted
/// by name (`--grant fs=…`) and those the user chooses in the system's dialogs (`desktop.rs`, always the page's):
///
/// | Mode | What `fs` reaches |
/// |---|---|
/// | `limited` (the default) | the folders granted and the ones the user picks: a sandboxed Mac app's model (an app opening another folder asks for it through the system's dialog) |
/// | `user` | the user's whole folder (their home) besides: desktop VS Code's, an Electron app's (going to a definition in a JDK or `~/.m2`, a terminal's file links, extensions' own folders) |
///
/// Neither ever changes what `fs-read` grants nor what is loaded as code (`files::loaded_as_code`), nor reaches
/// LilyFrame's own folders (`files::protected`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FolderAccess {
    #[default]
    Limited,
    User,
}

impl FolderAccess {
    /// `user` or `limited`.
    pub fn parse(text: &str) -> Result<FolderAccess, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "limited" => Ok(FolderAccess::Limited),
            "user" => Ok(FolderAccess::User),
            other => Err(format!("--folder-access: '{other}' is neither 'user' (the user's whole folder) nor 'limited' (the folders granted and chosen)")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FolderAccess::Limited => "limited",
            FolderAccess::User => "user",
        }
    }
}

/// The user's own folder: USERPROFILE on Windows (a HOME there is a Unix tool's, often not the user's profile), HOME
/// elsewhere, each the other's fallback.
pub fn user_folder() -> Option<PathBuf> {
    let order: [&str; 2] = if cfg!(windows) { ["USERPROFILE", "HOME"] } else { ["HOME", "USERPROFILE"] };
    order.iter().find_map(|v| std::env::var_os(v).filter(|p| !p.is_empty())).map(PathBuf::from)
}

/// What the host granted one world. `Default` is nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grants {
    /// `fs`: the folders its operations stay in (each resolved as the system names it); None: not granted.
    pub fs: Option<Vec<PathBuf>>,
    /// `fs-read`: folders read and never changed (the bridge is told `fs`: the host refuses their changes).
    pub fs_read: Vec<PathBuf>,
    pub pty: bool,
    /// `node`: Node programs on the bridge's isolates (`lilyframe.node`).
    pub node: bool,
    pub clipboard_read: bool,
    pub clipboard_write: bool,
    pub trusted_bytecode: bool,
    pub open_external: bool,
    pub plugin: bool,
    /// `froglet-native`: the page's Froglet logic runs from its site's native library (`froglet.rs`).
    pub froglet_native: bool,
    /// `system`: the page's Froglet logic reads the machine's processes and their memory (std.system,
    /// `froglet/process.rs`), read-only.
    pub system: bool,
    /// `project`: the page's Froglet logic runs the one frog executable FrogLight was given, with a fixed list of
    /// invocations only (std.project, `froglet/project.rs`: frog's project window). App-only, never a manifest's.
    pub project: bool,
    /// `unbound`: the page's Froglet logic starts Electron apps' code on unbound-electron, through the one launcher
    /// FrogLight was given (std.unbound, `froglet/unbound.rs`: Scalpel). App-only, never a manifest's.
    pub unbound: bool,
    /// `web-views`: the page's Froglet logic stands pages of the web in its window (`web_sites.rs`), each in a process of its
    /// own behind a wall, given nothing of the page's. App-only, never a manifest's.
    pub web_views: bool,
    /// The JS bridge's `net` (its own network, caps.rs) as an approved manifest asks for it: its words (origins,
    /// `key=value` members), `localNetwork` never among them (a manifest never grants the local network; FrogLight's
    /// `--net` does). None: not asked.
    pub net: Option<Vec<String>>,
    /// The JS bridge's `scripts` as an approved manifest asks for it: the memory its page's world and workers may use
    /// together (`capability scripts memory=384M`: the bridge's memory.rs takes at most 512 MB and never less than the
    /// host's 64 MB), the size as written. Its iframes' worlds get the same line and no other capability
    /// (`frame_lines`). None: not asked.
    pub scripts_memory: Option<String>,
}

impl Grants {
    /// Nothing granted: an iframe's world, a page opened without a decision of the user's.
    pub fn none() -> Grants {
        Grants::default()
    }

    /// Whether the page has a power beyond a web page's: it then shares its world with none of its iframes, however much
    /// they are of its origin (`family.rs`), as they would reach it through `parent` and an iframe inherits none (C3, audit
    /// 2026-11-25). Not one: the memory its scripts may use (theirs too, `frame_lines`), the network, and `plugin` where
    /// no library was loaded as one (`libraries`: it is then the channel of an Electron page's preload, which no script of
    /// the page has). A grant added here is one until this says otherwise.
    pub fn powers(&self, libraries: bool) -> bool {
        let common = Grants { scripts_memory: self.scripts_memory.clone(), net: self.net.clone(), plugin: self.plugin && !libraries, ..Grants::default() };
        *self != common
    }

    /// Whether nothing is granted.
    pub fn is_empty(&self) -> bool {
        *self == Grants::default()
    }

    /// A command line's `--grant`: names separated by commas, `fs=<folder>[;<folder>…]` with its folders (`|` also
    /// separates them). Each folder must exist; a share or a device path is refused (a page must not reach the network
    /// through a file's name). Err names what is wrong: nothing is granted then.
    pub fn parse_option(text: &str) -> Result<Grants, String> {
        let mut g = Grants::default();
        for item in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let (name, value) = item.split_once('=').map_or((item, None), |(n, v)| (n.trim(), Some(v.trim())));
            match name.to_ascii_lowercase().as_str() {
                FS => {
                    let folders: Vec<&str> = value.unwrap_or("").split([';', '|']).map(str::trim).filter(|f| !f.is_empty()).collect();
                    if folders.is_empty() {
                        return Err("--grant fs needs its folders: fs=<folder>[;<folder>…]".into());
                    }
                    let mut roots = g.fs.take().unwrap_or_default();
                    for f in folders {
                        roots.push(root(Path::new(f))?);
                    }
                    g.fs = Some(roots);
                }
                FS_READ => {
                    let folders: Vec<&str> = value.unwrap_or("").split([';', '|']).map(str::trim).filter(|f| !f.is_empty()).collect();
                    if folders.is_empty() {
                        return Err("--grant fs-read needs its folders: fs-read=<folder>[;<folder>…]".into());
                    }
                    for f in folders {
                        g.fs_read.push(root(Path::new(f))?);
                    }
                }
                PTY => g.pty = true,
                NODE => g.node = true,
                CLIPBOARD_READ => g.clipboard_read = true,
                CLIPBOARD_WRITE => g.clipboard_write = true,
                TRUSTED_BYTECODE => g.trusted_bytecode = true,
                OPEN_EXTERNAL => g.open_external = true,
                PLUGIN => g.plugin = true,
                FROGLET_NATIVE => g.froglet_native = true,
                SYSTEM => g.system = true,
                PROJECT => g.project = true,
                UNBOUND => g.unbound = true,
                WEB_VIEWS => g.web_views = true,
                other => return Err(format!("--grant: no capability '{other}' (known: {})", NAMES.join(", "))),
            }
        }
        Ok(g)
    }

    /// A manifest's requests (`capability <name> [<folder>…]` lines, as the JS bridge reads them; `fs`'s folders relative
    /// to the manifest's folder `base`, words in double quotes when they hold a space). What the user is asked to
    /// approve; granted only once approved. `net`'s words are kept for the bridge but `localNetwork` (the audit of the network, 2026-11-25: a
    /// manifest in Downloads gave a page localhost and the local network). Other names are ignored.
    pub fn requested_by_manifest(text: &str, base: &Path) -> Result<Grants, String> {
        let mut g = Grants::default();
        for raw in text.split('\n') {
            let line = raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim();
            let words = words(line);
            if words.first().map(String::as_str) != Some("capability") {
                continue;
            }
            let Some(name) = words.get(1) else { continue };
            let off = words.len() == 3 && words[2] == "off";
            match name.as_str() {
                FS => {
                    if off {
                        g.fs = None;
                        continue;
                    }
                    let mut roots = Vec::new();
                    for w in &words[2..] {
                        let p = Path::new(w);
                        roots.push(root(&if p.is_absolute() { p.to_path_buf() } else { base.join(p) })?);
                    }
                    if roots.is_empty() {
                        roots.push(root(base)?);
                    }
                    g.fs = Some(roots);
                }
                FS_READ => {
                    g.fs_read.clear();
                    if off {
                        continue;
                    }
                    for w in &words[2..] {
                        let p = Path::new(w);
                        g.fs_read.push(root(&if p.is_absolute() { p.to_path_buf() } else { base.join(p) })?);
                    }
                    if g.fs_read.is_empty() {
                        g.fs_read.push(root(base)?);
                    }
                }
                PTY => g.pty = !off,
                NODE => g.node = !off,
                CLIPBOARD_READ => g.clipboard_read = !off,
                CLIPBOARD_WRITE => g.clipboard_write = !off,
                TRUSTED_BYTECODE => g.trusted_bytecode = !off,
                OPEN_EXTERNAL => g.open_external = !off,
                FROGLET_NATIVE => g.froglet_native = !off,
                // (Reading the machine is FrogLight's `--grant system` alone, for the app launched with it: never a
                // manifest's, approved or not.)
                SYSTEM => {}
                // (Running frog is FrogLight's `--grant project` alone, for frog's own project window.)
                PROJECT => {}
                // (Starting an Electron app's code is FrogLight's `--grant unbound` alone, for Scalpel.)
                UNBOUND => {}
                // (Pages of the web in its window: the maker's `--grant web-views` alone.)
                WEB_VIEWS => {}
                "net" => {
                    g.net = (!off).then(|| {
                        words[2..].iter().filter(|w| !w.split('=').next().unwrap_or("").eq_ignore_ascii_case("localNetwork")).cloned().collect()
                    });
                }
                SCRIPTS => g.scripts_memory = if off { None } else { scripts_memory(&words[2..]) },
                _ => {}
            }
        }
        Ok(g)
    }

    /// Both grants: `other`'s capabilities added, its folders after these.
    /// The folders `access` adds to `fs`: none for `limited`, the user's folder for `user` (granted `fs` then, even
    /// when nothing else was). Err when the user's folder cannot be granted (none, LilyFrame's own).
    pub fn with_folder_access(&mut self, access: FolderAccess) -> Result<(), String> {
        if access == FolderAccess::Limited {
            return Ok(());
        }
        let home = user_folder().ok_or("--folder-access user: the user's folder is unknown (no HOME)")?;
        let home = root(&home)?;
        let roots = self.fs.get_or_insert_with(Vec::new);
        if !roots.contains(&home) {
            roots.push(home);
        }
        Ok(())
    }

    pub fn merge(&mut self, other: &Grants) {
        if let Some(more) = &other.fs {
            let roots = self.fs.get_or_insert_with(Vec::new);
            for r in more {
                if !roots.contains(r) {
                    roots.push(r.clone());
                }
            }
        }
        for r in &other.fs_read {
            if !self.fs_read.contains(r) {
                self.fs_read.push(r.clone());
            }
        }
        self.pty |= other.pty;
        self.node |= other.node;
        self.clipboard_read |= other.clipboard_read;
        self.clipboard_write |= other.clipboard_write;
        self.trusted_bytecode |= other.trusted_bytecode;
        self.open_external |= other.open_external;
        self.plugin |= other.plugin;
        self.froglet_native |= other.froglet_native;
        self.system |= other.system;
        self.project |= other.project;
        self.unbound |= other.unbound;
        self.web_views |= other.web_views;
        if other.net.is_some() {
            self.net = other.net.clone();
        }
        if other.scripts_memory.is_some() {
            self.scripts_memory = other.scripts_memory.clone();
        }
    }

    /// The names granted.
    pub fn names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        // (`fs-read` is `fs` to the bridge: the host refuses the changes.)
        for (on, name) in [
            (self.fs.is_some() || !self.fs_read.is_empty(), FS),
            (self.pty, PTY),
            (self.node, NODE),
            (self.clipboard_read, CLIPBOARD_READ),
            (self.clipboard_write, CLIPBOARD_WRITE),
            (self.trusted_bytecode, TRUSTED_BYTECODE),
            (self.open_external, OPEN_EXTERNAL),
            (self.plugin, PLUGIN),
            (self.froglet_native, FROGLET_NATIVE),
            (self.system, SYSTEM),
            (self.project, PROJECT),
            (self.unbound, UNBOUND),
            (self.web_views, WEB_VIEWS),
        ] {
            if on {
                out.push(name);
            }
        }
        out
    }

    /// The JS bridge's declaration of these (its `capability` lines, `lfjs_set_capabilities`): the bridge checks the same
    /// names natively and its DOM shows only what is granted. (`fs`'s folders stay the host's: it does the operations.)
    pub fn bridge_lines(&self) -> String {
        // (`froglet-native`, `system`, `project`, `unbound` and `web-views` are the host's alone: no script of the bridge's runs
        // that logic.)
        let mut out: String = self.names().iter().filter(|n| **n != FROGLET_NATIVE && **n != SYSTEM && **n != PROJECT && **n != UNBOUND && **n != WEB_VIEWS).map(|n| format!("capability {n}\n")).collect();
        // The network as the approved manifest asked for it (its words, never `localNetwork`): rebuilt here, the
        // manifest's own text never passed to the bridge.
        if let Some(words) = &self.net {
            let words: Vec<String> = words
                .iter()
                .map(|w| w.replace([' ', '\t', '\r', '\n', '#', ';'], ""))
                .filter(|w| !w.is_empty() && w != "off" && !w.split('=').next().unwrap_or("").eq_ignore_ascii_case("localNetwork"))
                .collect();
            out.push_str(&if words.is_empty() { "capability net\n".to_string() } else { format!("capability net {}\n", words.join(" ")) });
        }
        // The scripts' memory as the manifest asked for it (the bridge brings it within its bounds).
        if let Some(size) = &self.scripts_memory {
            out.push_str(&format!("capability {SCRIPTS} memory={size}\n"));
        }
        out
    }

    /// What each capability lets the page do, in words, for the user to approve.
    pub fn describe(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(roots) = &self.fs {
            let shown: Vec<String> = roots.iter().map(|r| display(r)).collect();
            out.push(format!("read, change and delete the files in {}", shown.join(", ")));
        }
        if !self.fs_read.is_empty() {
            let shown: Vec<String> = self.fs_read.iter().map(|r| display(r)).collect();
            out.push(format!("read the files in {}", shown.join(", ")));
        }
        if self.pty {
            out.push("run programs on this computer (terminals), and read its environment".into());
        }
        if self.node {
            out.push("run its own Node programs on this computer, which can do what you can (files, programs, the network)".into());
        }
        if self.clipboard_read {
            out.push("read the clipboard when you click or type in it".into());
        }
        if self.clipboard_write {
            out.push("write the clipboard when you click or type in it".into());
        }
        if self.trusted_bytecode {
            out.push("run the precompiled code it comes with".into());
        }
        if self.froglet_native {
            out.push("run its Froglet logic as native code on this computer, which can do what you can".into());
        }
        if self.system {
            out.push("read the processes running on this computer and what memory each holds (not change them)".into());
        }
        if self.project {
            out.push("run frog to read, create and change Froglet projects (a fixed list of its commands)".into());
        }
        if self.unbound {
            out.push("start Electron apps' code on unbound-electron (Node, with the user's rights)".into());
        }
        if self.web_views {
            out.push("show pages of the web in its window (each closed in, given nothing of the page's)".into());
        }
        if self.open_external {
            out.push("open web and mail addresses in other applications without asking".into());
        }
        if let Some(words) = &self.net {
            out.push(format!("reach the network: {}", if words.is_empty() { "any site (not this computer's network)".to_string() } else { words.join(", ") }));
        }
        if let Some(size) = &self.scripts_memory {
            out.push(format!("use up to {size} of memory for its scripts, its page and their workers together (512M at most)"));
        }
        out
    }
}

/// What a `capability scripts` line asks: its `memory=<size>` word's size (digits, then K, M or G or nothing; the
/// bridge reads it, memory.rs), None when it has none that reads so.
fn scripts_memory(words: &[String]) -> Option<String> {
    words.iter().find_map(|w| {
        let (k, v) = w.split_once('=')?;
        let digits = v.trim_end_matches(['K', 'M', 'G', 'k', 'm', 'g']);
        let one_unit = v.len() <= digits.len() + 1;
        (k.eq_ignore_ascii_case("memory") && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && one_unit).then(|| v.to_string())
    })
}

/// The lines of a page's declaration (`bridge_lines`, `declared`'s) its iframes' worlds get: its `scripts` lines alone,
/// so that an iframe's page (an opaque origin's among them) has the page's memory, never more, and no other capability
/// (C3: an iframe inherits none).
pub fn frame_lines(declaration: &str) -> String {
    declaration
        .split('\n')
        .map(|raw| raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim())
        .filter(|line| {
            let words = words(line);
            words.first().map(String::as_str) == Some("capability") && words.get(1).map(String::as_str) == Some(SCRIPTS)
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

/// The most a host's declaration holds (a manifest is a few lines; a megabyte is no declaration).
pub const MAX_DECLARATION: usize = 1 << 20;

/// What a host declares for a page's world through the C ABI (`lfh_site_options.capabilities`): the JS bridge's manifest
/// lines (`capability <name> [<word>…]`, a later line for a name replacing an earlier one, `capability <name> off`
/// taking it away; other lines, a manifest's `dependency`, ignored as the bridge ignores them). Nothing is implied: not
/// by the site's path, not by a manifest's folder.
///
/// - This host's capabilities (`NAMES`) are granted and checked here: `fs` needs its folders, each absolute and an
///   existing folder (never a share or a device path: a page must not reach the network through a file's name); the
///   others take no word.
/// - `net` is kept in the grants as a manifest's is (its words, `localNetwork` never) and declared by `bridge_lines`.
/// - The bridge's other ones (`storage`, the next ones) go to it rebuilt from their words, cleaned as `net`'s are.
///
/// Returns the grants and the bridge's declaration: the other capabilities' lines, then `bridge_lines` (the names this
/// host granted, without `fs`'s folders, which stay the host's, and the network). The host's own text never reaches the
/// bridge. Err names what is wrong: nothing is granted then. JSON is not taken here (the bridge's other form): one form,
/// whose every line this host reads.
pub fn declared(text: &str) -> Result<(Grants, String), String> {
    if text.len() > MAX_DECLARATION {
        return Err(format!("capabilities: {} bytes (at most {MAX_DECLARATION})", text.len()));
    }
    let text = text.trim_start_matches('\u{feff}');
    if text.trim_start().starts_with('{') {
        return Err("capabilities: the manifest's lines (`capability <name> …`), not JSON".into());
    }
    let mut g = Grants::default();
    let mut bridge = String::new();
    for raw in text.split('\n') {
        let line = raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim();
        let words = words(line);
        if words.first().map(String::as_str) != Some("capability") {
            continue;
        }
        let Some(name) = words.get(1) else { return Err(format!("capabilities: '{line}' names no capability")) };
        let off = words.len() == 3 && words[2] == "off";
        let flag = |rest: &[String]| -> Result<bool, String> {
            if off {
                return Ok(false);
            }
            if !rest.is_empty() {
                return Err(format!("capabilities: '{line}': {name} takes no word"));
            }
            Ok(true)
        };
        match name.as_str() {
            FS => {
                if off {
                    g.fs = None;
                    continue;
                }
                if words.len() < 3 {
                    return Err("capabilities: 'capability fs' needs its folders, absolute (none is implied)".into());
                }
                let mut roots = Vec::new();
                for w in &words[2..] {
                    let p = Path::new(w);
                    if !p.is_absolute() {
                        return Err(format!("capabilities: fs: {w} is not an absolute folder"));
                    }
                    let r = root(p)?;
                    if !roots.contains(&r) {
                        roots.push(r);
                    }
                }
                g.fs = Some(roots);
            }
            PTY => g.pty = flag(&words[2..])?,
            NODE => g.node = flag(&words[2..])?,
            CLIPBOARD_READ => g.clipboard_read = flag(&words[2..])?,
            CLIPBOARD_WRITE => g.clipboard_write = flag(&words[2..])?,
            TRUSTED_BYTECODE => g.trusted_bytecode = flag(&words[2..])?,
            OPEN_EXTERNAL => g.open_external = flag(&words[2..])?,
            FROGLET_NATIVE => g.froglet_native = flag(&words[2..])?,
            SYSTEM => return Err("capabilities: `system` is granted by FrogLight's --grant alone, never declared".into()),
            PROJECT => return Err("capabilities: `project` is granted by FrogLight's --grant alone, never declared".into()),
            UNBOUND => return Err("capabilities: `unbound` is granted by FrogLight's --grant alone, never declared".into()),
            WEB_VIEWS => return Err("capabilities: `web-views` is granted by FrogLight's --grant alone, never declared".into()),
            "net" => {
                g.net = if off {
                    None
                } else {
                    Some(words[2..].iter().filter(|w| !w.split('=').next().unwrap_or("").eq_ignore_ascii_case("localNetwork")).cloned().collect())
                };
            }
            other => {
                if !other.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    return Err(format!("capabilities: '{other}' is no capability's name"));
                }
                let clean: Vec<String> =
                    words[2..].iter().map(|w| w.replace([' ', '\t', '\r', '\n', '#', ';'], "")).filter(|w| !w.is_empty()).collect();
                bridge.push_str(&format!("capability {other}{}{}\n", if clean.is_empty() { "" } else { " " }, clean.join(" ")));
            }
        }
    }
    bridge.push_str(&g.bridge_lines());
    Ok((g, bridge))
}

/// A folder as the system names it (links, junctions and short names resolved), when it is one: a granted folder.
fn root(path: &Path) -> Result<PathBuf, String> {
    let text = path.to_string_lossy();
    if text.starts_with("\\\\") || text.starts_with("//") {
        return Err(format!("fs: {text}: a share or a device path is not granted"));
    }
    let resolved = std::fs::canonicalize(path).map_err(|e| format!("fs: {text}: {e}"))?;
    if crate::files::protected(&resolved) {
        return Err(format!("fs: {text}: LilyFrame's own folder (its code cache, its decisions) is never granted"));
    }
    if !resolved.is_dir() {
        return Err(format!("fs: {text} is not a folder"));
    }
    Ok(resolved)
}

/// A folder as the user reads it (without Windows' `\\?\`).
pub fn display(path: &Path) -> String {
    let s = path.to_string_lossy();
    s.strip_prefix(r"\\?\").map(str::to_owned).unwrap_or_else(|| s.into_owned())
}

/// A manifest line's words: split by spaces and tabs, a word in double quotes kept whole.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '\t' {
            chars.next();
            continue;
        }
        let mut word = String::new();
        if c == '"' {
            chars.next();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                word.push(c);
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ' ' || c == '\t' {
                    break;
                }
                word.push(c);
                chars.next();
            }
        }
        out.push(word);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lf-grants-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn nothing_is_granted_by_default_and_an_option_grants_what_it_names() {
        assert!(Grants::default().is_empty());
        assert_eq!(Grants::none().bridge_lines(), "");
        let a = folder("a");
        let b = folder("b");
        let g = Grants::parse_option(&format!("fs={};{},pty,clipboard-read", a.display(), b.display())).unwrap();
        assert_eq!(g.fs.as_ref().map(Vec::len), Some(2));
        assert!(g.pty && g.clipboard_read && !g.clipboard_write && !g.trusted_bytecode && !g.open_external);
        assert_eq!(g.bridge_lines(), "capability fs\ncapability pty\ncapability clipboard-read\n");
        // fs-read: read only, `fs` to the bridge (the host refuses the changes).
        let r = Grants::parse_option(&format!("fs-read={}", a.display())).unwrap();
        assert_eq!((r.fs.is_none(), r.fs_read.len()), (true, 1));
        assert_eq!(r.bridge_lines(), "capability fs\n");
        assert!(Grants::parse_option("fs-read").is_err(), "fs-read without its folders");
        assert!(Grants::parse_option("fs").is_err(), "fs without its folders");
        assert!(Grants::parse_option("everything").is_err());
        // Each is a power that keeps the page's iframes out of its world, but what an Electron page's preload alone has.
        for one in ["pty", "node", "clipboard-read", "clipboard-write", "trusted-bytecode", "open-external", "froglet-native"] {
            assert!(Grants::parse_option(one).unwrap().powers(false), "{one}");
        }
        assert!(g.powers(false) && r.powers(false));
        let (plugin, net) = (Grants { plugin: true, ..Grants::none() }, Grants { net: Some(vec!["*".into()]), scripts_memory: Some("384M".into()), ..Grants::none() });
        assert_eq!([plugin.powers(true), plugin.powers(false), net.powers(true), Grants::none().powers(true)], [true, false, false, false]);
        assert!(Grants::parse_option(r"fs=\\server\share").is_err(), "a share");
        assert!(Grants::parse_option(&format!("fs={}", a.join("missing").display())).is_err());
    }

    #[test]
    fn a_manifest_only_requests_and_its_folders_stay_its_own() {
        let base = folder("manifest");
        std::fs::create_dir_all(base.join("data dir")).unwrap();
        let g = Grants::requested_by_manifest("dependency lilyframe_jsbridge 1\ncapability net *\ncapability fs \"data dir\"\ncapability pty\ncapability pty off\n", &base).unwrap();
        assert_eq!(g.fs.as_ref().unwrap()[0], std::fs::canonicalize(base.join("data dir")).unwrap());
        assert!(!g.pty);
        assert_eq!(g.names(), vec![FS]);
        assert_eq!(g.bridge_lines(), "capability fs\ncapability net *\n");
    }

    /// `node` (`lilyframe.node`): granted by its name, asked by a manifest, declared by a host, merged, described.
    #[test]
    fn node_is_granted_by_its_name_and_told_to_the_user() {
        let g = Grants::parse_option("node").unwrap();
        assert!(g.node && !g.pty, "node is not pty");
        assert_eq!(g.names(), vec![NODE]);
        assert_eq!(g.bridge_lines(), "capability node\n");
        assert!(g.describe().iter().any(|d| d.contains("Node programs")), "{:?}", g.describe());
        let base = folder("node-manifest");
        assert!(Grants::requested_by_manifest("capability node\n", &base).unwrap().node);
        assert!(!Grants::requested_by_manifest("capability node\ncapability node off\n", &base).unwrap().node);
        let (declared, bridge) = declared("capability node\n").unwrap();
        assert!(declared.node);
        assert_eq!(bridge, "capability node\n", "the bridge checks it again, natively");
        let mut merged = Grants::parse_option("pty").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![PTY, NODE]);
    }

    /// The network audit's C1 (2026-11-25): a manifest asking for the local network gets the network it names, never the
    /// local network; and what the bridge is declared is rebuilt, never the manifest's text.
    #[test]
    fn a_manifest_never_grants_the_local_network() {
        let base = folder("localnet");
        let g = Grants::requested_by_manifest("capability net * localNetwork=true LOCALNETWORK=1 idleTimeoutMs=5000\n# capability pty\n", &base).unwrap();
        assert_eq!(g.net.as_deref(), Some(&["*".to_string(), "idleTimeoutMs=5000".to_string()][..]));
        assert_eq!(g.bridge_lines(), "capability net * idleTimeoutMs=5000\n");
        assert!(!g.pty, "a comment asks nothing");
        let g = Grants::requested_by_manifest("capability net https://a.test\ncapability net off\n", &base).unwrap();
        assert_eq!(g.net, None);
    }

    /// A manifest's `capability scripts memory=<size>`: asked, told to the user, declared to the bridge rebuilt from its
    /// size (which the bridge brings within its bounds); a word that is no size asks nothing. Its iframes' worlds get that
    /// line alone (`frame_lines`), never the page's other capabilities.
    #[test]
    fn a_manifest_asks_for_its_scripts_memory_and_iframes_get_that_alone() {
        let base = folder("scripts-memory");
        let g = Grants::requested_by_manifest("capability scripts memory=384M\ncapability pty\n", &base).unwrap();
        assert_eq!(g.scripts_memory.as_deref(), Some("384M"));
        assert!(g.bridge_lines().ends_with("capability scripts memory=384M\n"), "{}", g.bridge_lines());
        assert!(g.describe().iter().any(|d| d.contains("384M of memory for its scripts")), "{:?}", g.describe());
        for no_size in ["memory=lots", "memory=1.5G", "memory=384MB", "memory=", "size=384M", ""] {
            let g = Grants::requested_by_manifest(&format!("capability scripts {no_size}\n"), &base).unwrap();
            assert_eq!(g.scripts_memory, None, "{no_size}");
        }
        let g = Grants::requested_by_manifest("capability scripts memory=384M\ncapability scripts off\n", &base).unwrap();
        assert_eq!(g.scripts_memory, None);
        let mut merged = Grants::parse_option("pty").unwrap();
        merged.merge(&Grants::requested_by_manifest("capability scripts memory=1G\n", &base).unwrap());
        assert_eq!(merged.scripts_memory.as_deref(), Some("1G"));
        // The page's declaration, and what its iframes are declared.
        let page = "capability pty\ncapability net *\ncapability storage app=x\ncapability scripts memory=384M\n";
        assert_eq!(frame_lines(page), "capability scripts memory=384M\n");
        assert_eq!(frame_lines("capability pty\ncapability net *\n"), "", "no grant: the host's limit");
        // (Never storage, however it is declared: an iframe's world, an opaque origin's among them, has none.)
        assert_eq!(frame_lines("capability storage\ncapability storage app=x quota=1\n"), "");
        assert_eq!(frame_lines(r#"{"storage": {"memory": true}, "scripts": {"memory": 402653184}}"#), "", "JSON: no line, the host's limit");
        assert_eq!(frame_lines("# capability scripts memory=1G\ncapability   scripts memory=2G ; \n"), "capability   scripts memory=2G\n");
        // A host's own declaration (the C ABI's) passes it to the bridge as any of the bridge's capabilities.
        let (_, bridge) = declared("capability scripts memory=384M\n").unwrap();
        assert_eq!(frame_lines(&bridge), "capability scripts memory=384M\n");
    }

    /// `--folder-access`: `limited` adds nothing, `user` the user's folder (with `fs` granted then), once; anything else
    /// is refused by name.
    #[test]
    fn folder_access_user_grants_the_users_folder_and_limited_nothing() {
        let mut limited = Grants::parse_option("pty").unwrap();
        limited.with_folder_access(FolderAccess::Limited).unwrap();
        assert_eq!(limited.fs, None, "limited grants no folder of its own");
        let opened = folder("access-opened");
        let mut user = Grants::parse_option(&format!("fs={}", opened.display())).unwrap();
        user.with_folder_access(FolderAccess::User).unwrap();
        user.with_folder_access(FolderAccess::User).unwrap();
        let home = std::fs::canonicalize(user_folder().unwrap()).unwrap();
        let roots = user.fs.clone().unwrap();
        assert_eq!(roots.iter().filter(|r| **r == home).count(), 1, "{roots:?}");
        assert!(roots.contains(&std::fs::canonicalize(&opened).unwrap()), "the opened folder kept");
        let mut bare = Grants::none();
        bare.with_folder_access(FolderAccess::User).unwrap();
        assert_eq!(bare.fs, Some(vec![home]));
        assert_eq!(FolderAccess::parse(" User "), Ok(FolderAccess::User));
        assert_eq!(FolderAccess::parse("limited"), Ok(FolderAccess::Limited));
        assert!(FolderAccess::parse("everything").is_err());
    }

    /// `froglet-native` (a page's Froglet logic as native code, froglet.rs): granted only by its name, a manifest the
    /// user approved or a host's declaration; told to the user in words; never declared to the JS bridge.
    #[test]
    fn system_is_granted_by_name_only_and_kept_from_the_bridge() {
        assert!(!Grants::default().system, "reading the machine is never granted by default");
        let g = Grants::parse_option("system").unwrap();
        assert!(g.system && !g.froglet_native && !g.pty && g.fs.is_none());
        assert_eq!(g.names(), vec![SYSTEM]);
        assert_eq!(g.bridge_lines(), "", "the bridge is not told");
        assert!(g.describe().iter().any(|d| d.contains("processes")));
        let base = std::env::temp_dir();
        // (Never from a manifest, approved or not, nor from an embedder's declaration: the command line's alone.)
        assert!(!Grants::requested_by_manifest("capability system\n", &base).unwrap().system);
        assert!(!Grants::requested_by_manifest("capability froglet-native\ncapability system\n", &base).unwrap().system);
        assert!(declared("capability system\n").is_err());
        let mut merged = Grants::parse_option("froglet-native").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![FROGLET_NATIVE, SYSTEM]);
        assert!(Grants::parse_option("systems").is_err());
    }

    #[test]
    fn project_is_granted_by_name_only_and_kept_from_the_bridge() {
        assert!(!Grants::default().project, "running frog is never granted by default");
        let g = Grants::parse_option("project").unwrap();
        assert!(g.project && !g.system && !g.froglet_native && !g.pty && g.fs.is_none());
        assert_eq!(g.names(), vec![PROJECT]);
        assert_eq!(g.bridge_lines(), "", "the bridge is not told");
        assert!(g.describe().iter().any(|d| d.contains("frog")));
        let base = std::env::temp_dir();
        assert!(!Grants::requested_by_manifest("capability project\n", &base).unwrap().project);
        assert!(declared("capability project\n").is_err());
        let mut merged = Grants::parse_option("froglet-native").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![FROGLET_NATIVE, PROJECT]);
        assert!(Grants::parse_option("projects").is_err());
    }

    #[test]
    fn web_views_are_granted_by_name_only_and_kept_from_the_bridge() {
        assert!(!Grants::default().web_views, "pages of the web are never granted by default");
        let g = Grants::parse_option("web-views").unwrap();
        assert_eq!((g.names(), g.bridge_lines()), (vec![WEB_VIEWS], String::new()));
        assert!(!Grants::requested_by_manifest("capability web-views\n", &std::env::temp_dir()).unwrap().web_views);
        assert!(declared("capability web-views\n").is_err());
        let mut merged = Grants::parse_option("froglet-native").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![FROGLET_NATIVE, WEB_VIEWS]);
    }

    #[test]
    fn unbound_is_granted_by_name_only_and_kept_from_the_bridge() {
        assert!(!Grants::default().unbound, "starting an app's code is never granted by default");
        let g = Grants::parse_option("unbound").unwrap();
        assert!(g.unbound && !g.project && !g.system && !g.froglet_native && !g.pty && !g.node && g.fs.is_none());
        assert_eq!(g.names(), vec![UNBOUND]);
        assert_eq!(g.bridge_lines(), "", "the bridge is not told");
        assert!(g.describe().iter().any(|d| d.contains("unbound-electron")));
        let base = std::env::temp_dir();
        assert!(!Grants::requested_by_manifest("capability unbound\n", &base).unwrap().unbound);
        assert!(declared("capability unbound\n").is_err());
        let mut merged = Grants::parse_option("froglet-native,system").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![FROGLET_NATIVE, SYSTEM, UNBOUND]);
        assert!(Grants::parse_option("unbounds").is_err());
    }

    #[test]
    fn froglet_native_is_granted_by_name_only_and_kept_from_the_bridge() {
        assert!(!Grants::default().froglet_native, "native code is never granted by default");
        let g = Grants::parse_option("froglet-native").unwrap();
        assert!(g.froglet_native && !g.trusted_bytecode && !g.pty);
        assert_eq!(g.names(), vec![FROGLET_NATIVE]);
        assert_eq!(g.bridge_lines(), "", "the bridge is not told");
        assert!(g.describe().iter().any(|d| d.contains("native code")), "{:?}", g.describe());
        assert!(Grants::parse_option("froglet").is_err());
        let base = folder("froglet-manifest");
        assert!(Grants::requested_by_manifest("capability froglet-native\n", &base).unwrap().froglet_native);
        assert!(!Grants::requested_by_manifest("capability froglet-native\ncapability froglet-native off\n", &base).unwrap().froglet_native);
        let (declared, bridge) = declared("capability froglet-native\ncapability pty\n").unwrap();
        assert!(declared.froglet_native && declared.pty);
        assert_eq!(bridge, "capability pty\n");
        assert!(super::declared("capability froglet-native yes\n").is_err(), "it takes no word");
        assert!(!super::declared("capability froglet-native off\n").unwrap().0.froglet_native, "off is off");
        let mut merged = Grants::parse_option("pty").unwrap();
        merged.merge(&g);
        assert_eq!(merged.names(), vec![PTY, FROGLET_NATIVE]);
    }
}
