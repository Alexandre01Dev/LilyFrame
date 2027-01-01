//! The window's side of LilyFrame's Electron-compatible runtime (`native/unbound-electron`, `docs/electron-compat.md`).
//!
//! An Electron app's main process runs in Node with LilyFrame's `electron` module; each of its `BrowserWindow`s is a
//! FrogLight window started by it with `--electron <endpoint>`. This module is that window's link to the main process:
//!
//! - **The connection**: a Unix domain socket on macOS and Linux (`unix:<path>`), loopback TCP on Windows
//!   (`tcp:127.0.0.1:<port>`), opened by the main process for its windows only. The window says who it is first (the
//!   one-time token the main process gave it in `UNBOUND_ELECTRON_TOKEN`, its window id), and the main process answers with
//!   what the page needs before its first script: the preload.
//! - **Frames**: `u32` little-endian length of what follows, one byte of kind, the body. The page's messages pass through
//!   as the JSON text the page wrote (this module never parses them); window commands and events are small JSON objects.
//! - **The page's surface**: the built-in plugin `electron` (`plugins::BuiltinPlugin`), reached by the preload runtime
//!   through `lilyframe.plugins.electron` (the `plugin` grant, the page's realm only): `send` (to the main process),
//!   `sendSync` (an answer awaited, as Electron's `ipcRenderer.sendSync` blocks the renderer), `window` (a command for
//!   this window from the page, such as webFrame's zoom), and the main process's messages as its events.
//! - **The host's surface**: `take_commands` (what the main process asks of the window: title, bounds, show, zoom, the
//!   menu bar, dialogs…), `send_event` (what happened to it: the user's close, a resize, focus, a menu item chosen).
//!
//! - **The pages of its WebContentsViews**: a view's page is drawn in the window its view is in (`view_pages.rs`), and it
//!   has a webContents of its own, so a link of its own (`connect_page`): one more connection, said to be its page
//!   host's (`HELLO` with that window id), carrying its preload, its messages, its requests and its commands as the
//!   window's own link carries the window's page's. The calls made for a page are made in `with_page(id, …)`: the
//!   functions below then use that page's link (its `INIT`, its scheme files, its queue), each page apart.
//!
//! Nothing here trusts the page more than its grants do: the preload runtime runs in the page's realm (LilyFrame has no
//! isolated worlds yet), takes `lilyframe` before the page's own scripts and keeps it to itself; what it gives the page
//! is what the app's preload exposes with `contextBridge`.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use lilyframe_compiler::keep;
use lilyframe_compiler::node::{ANSWERS_POLICY, REFERRER_POLICIES};
use lilyframe_compiler::site::{IMAGE, IMAGE_COOKIES, IMAGE_CORS, PictureAnswer, asked_as, said};

/// Frame kinds, main process to window.
pub const TO_PAGE: u8 = 1;
pub const COMMAND: u8 = 2;
pub const REPLY: u8 = 3;
/// An answer whose body follows its text as it is (the id, the text's length in 4 bytes, the text, the body): only for a
/// request that asked for it (`protocol_fetch_raw_later`).
pub const REPLY_BYTES: u8 = 5;
/// The same in pieces, as the network brings it: its start (the id, the text's length and the body's as far as it is
/// known, 0 otherwise, 4 bytes each, the text), its pieces (the id, bytes), its end (the id, 1, or 0 for a body that
/// failed midway: the whole request then did).
pub const REPLY_START: u8 = 6;
pub const REPLY_PIECE: u8 = 7;
pub const REPLY_END: u8 = 8;
pub const INIT: u8 = 4;
/// A file the next answer names (or INIT), before it is on the disk: a number (4 bytes), its path's length (4 bytes), its
/// path, its bytes. Read here from then on; from the disk once `WRITTEN` says it is there, by its number. A window says
/// it takes them in HELLO (`files`).
pub const FILE: u8 = 9;
/// Files of `FILE` the main process has written: `[[path, number], ...]`.
pub const WRITTEN: u8 = 10;
/// Whether the page's session listens to requests of the web (one byte, 0 or 1): said again when that changes (`Link::filtered`).
pub const FILTERED: u8 = 11;
/// Frame kinds, window to main process.
pub const HELLO: u8 = 0;
pub const FROM_PAGE: u8 = 1;
pub const EVENT: u8 = 2;
pub const REQUEST: u8 = 3;
/// A request that asked for its body as bytes, whose asker went before its answer (its id): the main process stops it.
pub const FORGET: u8 = 4;

/// The longest frame either side accepts (a message carrying a file's bytes, base64).
pub const MAX_FRAME: usize = 512 * 1024 * 1024;
/// How long a synchronous request (sendSync, a custom scheme's file) waits for the main process.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest body an answer may have beside its text (transport.cjs's MAX_BYTES).
const MAX_BODY: usize = 384 * 1024 * 1024;

/// What the main process said about this window when it connected (`INIT`).
#[derive(Clone, Debug, Default)]
pub struct Init {
    /// The whole JSON text.
    pub text: String,
    /// The preload runtime and the app's preload, one script (`unbound-electron/renderer`), run before the page's scripts.
    pub preload: Option<String>,
    /// The address the window was asked to load (`win.loadURL`), with its query and fragment.
    pub url: Option<String>,
    /// The schemes the app registered as privileged and `standard` (`protocol.registerSchemesAsPrivileged`), lower-case:
    /// their addresses have an origin of their own in the page (`app://host`), as Chromium gives them.
    pub standard_schemes: Vec<String>,
    /// The schemes registered as privileged and `secure`, lower-case: a page of one is a secure context.
    pub secure_schemes: Vec<String>,
    /// The page's zoom (`webContents.getZoomFactor()`), when it is one.
    pub zoom: Option<f32>,
    /// The page is from the web (`loadURL('https://…')`): the main process is its network, as Chromium's network service
    /// is a renderer's. Its other files, its fetches and its cookies are asked of it (`answers`, `cookie`), so that they go
    /// through the window's session: its webRequest listeners, its interception, its cookies.
    pub network: bool,
    /// The app turned its window's web security off (`webPreferences.webSecurity: false`): no CORS for its page.
    pub no_web_security: bool,
    /// Its session listens to requests of the web, as it starts (`Link::filtered`).
    pub filtered: bool,
    /// The page's user agent (its webContents' as the main process says it: the one set on it, its session's, or
    /// `app.userAgentFallback`), navigator's in the page; none from an older main process.
    pub user_agent: Option<String>,
    /// What the request of a page from the web said it came from (its Referer): its `document.referrer`.
    pub referrer: String,
    /// How much of its address that page lets go by its answer's Referrer-Policy (`node::REFERRER_POLICIES`, from 1; 0: it says
    /// none).
    pub policy: u8,
    /// Its answer's Content-Security-Policy, as its header says it; '' for none (`page_policies`).
    pub policies: String,
    /// The app's locale (`app.getLocale()`), navigator's language in the page; none from an older main process.
    pub locale: Option<String>,
    /// The page's site's folder, as the compiler names it: what it may leave on the disk is known by it (keep.rs).
    pub root: String,
}

/// How a request takes its answer's body: in its text, as bytes beside it once all are there, or as they come (`Later::take_piece`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Text,
    Bytes,
    Pieces,
}

/// A body asked for in pieces: what came since the last time, and whether it is over (false: it failed midway).
#[derive(Default)]
struct Arriving {
    bytes: Vec<u8>,
    over: Option<bool>,
}

#[derive(Default)]
struct State {
    /// The page's messages from the main process, each a JSON value as the main process wrote it.
    to_page: Vec<String>,
    /// Commands for the window, each a JSON object.
    commands: VecDeque<String>,
    /// Answers to synchronous requests, by id, and to requests answered later (`Later`) until they are taken.
    replies: HashMap<u64, String>,
    /// The bodies of the answers that came as bytes, whole, by id, beside their texts in `replies`.
    bodies: HashMap<u64, Vec<u8>>,
    /// The requests sent and not answered yet (to its end, for one in pieces), by id, and how each takes its body: an answer to none of
    /// them is dropped as it comes.
    waiting: HashMap<u64, Takes>,
    /// What came and was not taken of the bodies asked for in pieces (`Takes::Pieces`), by id, from their start to their end.
    arriving: HashMap<u64, Arriving>,
    /// Requests answered later whose asker went before their answer (`Later` dropped): their answers are dropped as
    /// they come, never kept.
    abandoned: HashSet<u64>,
    /// Those of them that asked for an iframe's document (`ComingFrame`): the frame each answer names is told gone.
    abandoned_frames: HashSet<u64>,
    /// The requests for pictures a page was built without (`picture_file`), by id, until their answers come.
    pictures: HashSet<u64>,
    /// The connection ended (the main process went): the window closes.
    closed: bool,
}

struct Link {
    writer: Mutex<Box<dyn Write + Send>>,
    state: Mutex<State>,
    answered: Condvar,
    init: Init,
    next_request: AtomicU64,
    /// The files of the app's own schemes the main process named for this page, by address (`scheme_file`).
    files: Mutex<HashMap<String, Option<String>>>,
    /// The requests for such files sent before the page asked for them (`scheme_file_ahead`), by address: their ids.
    ahead: Mutex<HashMap<String, u64>>,
    /// The addresses a thread waits for the file of (`scheme_file`): another one, reading the same page beside it, takes
    /// its answer rather than ask again. Whether a view waits for one as a picture (`picture_file`). Held, before `files`
    /// and `ahead`, by whoever looks whether an address was asked and asks it: two that look at once are not both first.
    asking: Mutex<HashMap<String, bool>>,
    asked: Condvar,
    /// What the main process said of the pictures among `files`, when there was something to say (`picture_told`).
    told: Mutex<HashMap<String, PictureTold>>,
    /// What its page says of itself to what it asks for (`Says::now`).
    says: AtomicU8,
    /// Its page paints no canvas where it has no background (`set_clear_page`).
    clear: AtomicBool,
    /// Its session listens to requests of the web (webRequest, `protocol.handle('https')`): every one of its page is the main process's,
    /// which lets it go, cancels it or changes it.
    filtered: AtomicBool,
    /// Ends the connection (a page's, when the window drops the page); None for streams that cannot say.
    closer: Option<Closer>,
}

/// What the main process says with a picture of the web.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct PictureTold {
    /// The page's scripts may read it: CORS let them, or no other origin had a part in it. Not said, it is only shown.
    pub readable: bool,
    /// Its server says not to store it: no other img has it once none of the page has it any more.
    pub passing: bool,
}

type Closer = Box<dyn Fn() + Send + Sync>;

/// The window's own link (its page's).
static LINK: OnceLock<Arc<Link>> = OnceLock::new();
/// The links of the WebContentsViews' pages the window draws (`connect_page`), by their page host's window id.
static PAGES: Mutex<Vec<(u64, Arc<Link>)>> = Mutex::new(Vec::new());
/// Where the main process listens and the token it gave the window: a page's link is opened with them.
static ENDPOINT: OnceLock<(String, String)> = OnceLock::new();
static REGISTERED: AtomicBool = AtomicBool::new(false);
/// How long a page's link waits for its `INIT` (the main process answers at once; a page host it no longer knows is
/// refused, the connection closed).
const PAGE_INIT_TIMEOUT: Duration = Duration::from_secs(10);

thread_local! {
    /// The page the calls of this thread are for (`with_page`); 0 for the window's own.
    static CURRENT: Cell<u64> = const { Cell::new(0) };
}

fn pages() -> std::sync::MutexGuard<'static, Vec<(u64, Arc<Link>)>> {
    PAGES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The link the calls of this thread are for: a page's inside `with_page` (none once it was dropped: a page's messages
/// never go as the window's own), the window's otherwise.
fn link() -> Option<Arc<Link>> {
    match CURRENT.with(Cell::get) {
        0 => LINK.get().cloned(),
        id => pages().iter().find(|(p, _)| *p == id).map(|(_, l)| l.clone()),
    }
}

/// Runs `f` with this thread's calls for the link of page `id` (`connect_page`; 0 is the window's own page): its
/// scripts' messages and requests, its files, its commands, as each webContents has its own connection to the main
/// process. Nested calls restore the page before them.
pub fn with_page<R>(id: u64, f: impl FnOnce() -> R) -> R {
    struct Restore(u64, u64);
    impl Drop for Restore {
        fn drop(&mut self) {
            CURRENT.with(|c| c.set(self.0));
            lilyframe_compiler::site::set_page(self.1);
        }
    }
    let _restore = Restore(CURRENT.with(|c| c.replace(id)), lilyframe_compiler::site::set_page(id));
    f()
}

/// The page this thread's calls are for (`with_page`), 0 for the window's own.
pub fn current_page() -> u64 {
    CURRENT.with(Cell::get)
}

/// An iframe of a page from the web whose document the main process loaded (`ask_frame`), as Chromium's network
/// service loads a subframe's: its id there (its `WebFrameMain`'s routing id) and its address, the one it ended at.
/// Its page's requests, files and cookies are asked of the main process as that frame's (`in_frame`): the frame's
/// address is their initiator and what their root-relative names are read against, its origin their cookies'.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebFrame {
    pub id: u64,
    pub url: String,
    /// The folder that stands for its origin, as the compiler names it (`Init::root`).
    pub root: String,
    /// What its answer's Referrer-Policy says (`Init::policy`).
    pub policy: u8,
    /// Its answer's Content-Security-Policy (`Init::policies`).
    pub policies: String,
}

/// Who a page asks the main process as: the iframe it is the document of (`frame`; None: the window's page, its main
/// frame), and whether its origin is opaque although that frame's is not (`apart`). Such a page has no frame of its own
/// there: a sandboxed srcdoc's, a data: URL's, a srcdoc within one. It asks as the frame around it, which is where it
/// is, but from no origin: before, what a site put in a sandboxed srcdoc to keep it apart (another's mail, an
/// advertisement) read that site with its user's cookies, as the page around it does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asker {
    pub frame: Option<WebFrame>,
    pub apart: bool,
    /// What it says of itself to what it asks for; None: the window's page (`Link::says`).
    pub says: Option<Rc<Says>>,
}

/// How much of a page's address goes with what it asks for, by its `<meta name=referrer>` (`node::REFERRER_POLICIES`, from 1; 0:
/// none says). The answer it came with has the first word, which the main process has; for one without an answer of its own,
/// a srcdoc's, the page it is in as it was made (`first`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Says {
    first: Cell<u8>,
    now: Cell<u8>,
}

impl Says {
    /// For a page without an answer of its own, made in the page this thread's calls are for: it says what that one does.
    pub fn within() -> Rc<Says> {
        Rc::new(Says { first: Cell::new(policy_of(None)), now: Cell::new(0) })
    }
}

thread_local! {
    /// The iframe the calls of this thread are for (`in_frame`); None for the page's own (its main frame).
    static FRAME: std::cell::RefCell<Option<WebFrame>> = const { std::cell::RefCell::new(None) };
    /// Whether they are for a page of an opaque origin within it (`Asker::apart`).
    static APART: Cell<bool> = const { Cell::new(false) };
    /// What the page they are for says of itself (`Asker::says`).
    static PAGE_SAYS: std::cell::RefCell<Option<Rc<Says>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with this thread's calls for the page `asker` says, whatever they were for. Nested calls restore the one
/// before them.
pub fn asked_by<R>(asker: &Asker, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<WebFrame>, bool, Option<Rc<Says>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            FRAME.with(|c| *c.borrow_mut() = before);
            APART.with(|c| c.set(self.1));
            PAGE_SAYS.with(|c| c.replace(self.2.take()));
        }
    }
    let says = PAGE_SAYS.with(|c| c.replace(asker.says.clone()));
    let _restore = Restore(FRAME.with(|c| c.replace(asker.frame.clone())), APART.with(|c| c.replace(asker.apart)), says);
    f()
}

/// Runs `f` with this thread's calls for the iframe `frame` of the page (None: as they were, the main frame's outside
/// any), as each of a page's frames asks its network as itself in Chromium (a request's initiator, its
/// `details.frame`). A page's own calls are made by `asked_by`: this is for a document that has no view yet.
pub fn in_frame<R>(frame: Option<&WebFrame>, f: impl FnOnce() -> R) -> R {
    let Some(frame) = frame else { return f() };
    let same = current_frame().is_some_and(|f| f.id == frame.id);
    let says = same.then(|| PAGE_SAYS.with(|c| c.borrow().clone())).flatten().unwrap_or_default();
    asked_by(&Asker { frame: Some(frame.clone()), apart: false, says: Some(says) }, f)
}

/// Runs `f` with this thread's calls for the same page, but from no origin: a data: URL's worker's, whatever its page's.
pub fn from_no_origin<R>(f: impl FnOnce() -> R) -> R {
    asked_by(&Asker { frame: current_frame(), apart: true, says: PAGE_SAYS.with(|c| c.borrow().clone()) }, f)
}

/// Whether this thread's calls are from no origin (`Asker::apart`).
pub fn apart() -> bool {
    APART.with(Cell::get)
}

/// The iframe this thread's calls are for (`in_frame`), None for the page's main frame.
pub fn current_frame() -> Option<WebFrame> {
    FRAME.with(|c| c.borrow().clone())
}

/// The page this thread's calls are for says `policy` of itself from now on (`Says`): its last `<meta name=referrer>`; 0 as it
/// is read from its start.
pub fn set_page_policy(policy: u8) {
    PAGE_SAYS.with(|c| match &*c.borrow() {
        Some(says) => says.now.set(policy),
        // (The window's page: the main process is told too, for a navigation it is not told the policy of.)
        None => link().into_iter().filter(|l| l.says.swap(policy, Ordering::Relaxed) != policy).for_each(|l| {
            let word = REFERRER_POLICIES.get(usize::from(policy).wrapping_sub(1)).copied().unwrap_or_default();
            send_on(&l, EVENT, format!("{{\"ev\":\"referrer-policy\",\"policy\":\"{word}\"}}").as_bytes());
        }),
    });
}

/// What a request of this thread's page lets say of it: `own`, its own word (`site::saying`), else the page's now; 0 for its
/// answer's, which the main process has.
fn policy_of(own: Option<u8>) -> u8 {
    let (first, now) = PAGE_SAYS.with(|c| match &*c.borrow() {
        Some(says) => (says.first.get(), says.now.get()),
        None => (0, link().map_or(0, |l| l.says.load(Ordering::Relaxed))),
    });
    match own {
        Some(ANSWERS_POLICY) => first,
        Some(own) => own,
        None if now == 0 => first,
        None => now,
    }
}

/// The policy a request of this thread's page goes by where the main process does not judge it, the bridge's own network (its
/// net/cors.rs): `policy_of`, else what the page's answer said; "" for none.
pub fn policy_said(own: Option<u8>) -> &'static str {
    let policy = match policy_of(own) {
        0 => current_frame().map_or_else(|| link().map_or(0, |l| l.init.policy), |f| f.policy),
        policy => policy,
    };
    REFERRER_POLICIES.get(usize::from(policy).wrapping_sub(1)).copied().unwrap_or_default()
}

/// What the main process says a page's answer did (`referrerPolicy`: the word its network.cjs read from its headers).
fn answers_policy(json: &crate::json::Json) -> u8 {
    json.get("referrerPolicy").and_then(|p| p.str()).map_or(0, lilyframe_compiler::node::referrer_policy)
}

/// The Content-Security-Policy the main process says a page's answer came with (`policies`; not said while policies are only
/// traced there).
fn answers_policies(json: &crate::json::Json) -> String {
    json.get("policies").and_then(|p| p.str()).unwrap_or_default().to_owned()
}

/// The policy a request of this thread's page goes by, by its own word (`own`) or its page's (`policy_of`): a name of
/// `REFERRER_POLICIES`; "" when neither says one: its page's answer's, which the main process has.
pub(crate) fn page_word(own: Option<u8>) -> &'static str {
    REFERRER_POLICIES.get(usize::from(policy_of(own)).wrapping_sub(1)).copied().unwrap_or_default()
}

/// `page_word` of what an iframe shows, by its own `referrerpolicy` (`node::Iframe::referrer_policy`; 0 for none).
fn word_of(iframe: u8) -> &'static str {
    page_word(Some(iframe).filter(|&p| p != 0))
}

/// `,"policy":"origin"` for a request that says so: the main process judges what goes out by it (network.cjs, `policyFor`),
/// alone.
fn says_policy(word: &str) -> String {
    if word.is_empty() { String::new() } else { format!(",\"policy\":\"{word}\"") }
}

fn policy_member(own: Option<u8>) -> String {
    says_policy(page_word(own))
}

/// `,"frame":<id>` for a request made for an iframe (`in_frame`), empty for the main frame's; `,"opaque":true` after it for
/// a page of an opaque origin there (`Asker::apart`).
fn frame_member() -> String {
    let frame = current_frame().map(|f| format!(",\"frame\":{}", f.id)).unwrap_or_default();
    if apart() { frame + ",\"opaque\":true" } else { frame }
}

/// What the main process's answer for `name` is kept under (`Link`'s `files`, `ahead`, `asking`): the name alone for the
/// window's page, with who asks after it for a page in an iframe. The same address is not the same answer for each: CORS
/// lets one read what it keeps from another, whose script took the text of a module the page around it had asked for.
fn kept_as(name: &str) -> std::borrow::Cow<'_, str> {
    let who = frame_member();
    if who.is_empty() { name.into() } else { format!("{name}\n{who}").into() }
}

/// An iframe's document as the main process loaded it (`ask_frame`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedFrame {
    /// The frame, at the address its document ended at (after redirects), its query and fragment kept.
    pub frame: WebFrame,
    /// The file the document's bytes were kept in, in the folder that stands for its origin (`root`, for `base`).
    pub file: String,
    pub root: String,
    pub base: String,
    /// The answer's HTTP status.
    pub status: u16,
    /// What its request said of the page it is in (its Referer), its `document.referrer`.
    pub referrer: String,
    /// Whether a form's body brought it, to the address it ended at.
    pub posted: bool,
}

/// The document of an iframe at `url` (an address of the web) of a page from the web, named `name`, loaded by the main
/// process as Chromium loads a subframe's: through the window's session (its `webRequest` listeners see a request of
/// type `subFrame`, its cookies go with it), its redirects followed, the frame made in its frame tree (its
/// `frame-created`, `did-start-navigation`, `did-frame-navigate`). The frame it is in is `in_frame`'s (the page's main
/// frame outside it). `opaque`: its origin is opaque (a `sandbox` without `allow-same-origin`, frames.rs's `opaque`),
/// which the main process keeps for the frame: no cookie of its address read or set by its script, and its requests
/// made from the origin `null`, as Chromium makes a sandboxed frame's. The page that has the iframe may itself be of an opaque
/// origin the main process has no frame for (`apart`), which counts among the pages around it (X-Frame-Options,
/// frame-ancestors). Err with why it shows nothing (the network's error, a refusal, or no main process).
///
/// It is asked for, and comes later (`ComingFrame::take`), the page around it shown and running meanwhile, as Chromium's
/// is: waited for, an advertisement's server kept the whole of Le Monde's front page from the screen for 230 ms.
pub fn ask_frame(url: &str, name: &str, opaque: bool, policy: u8) -> Result<ComingFrame, String> {
    if !network_page() {
        return Err("not a page from the web".into());
    }
    let parent = current_frame().map_or(0, |f| f.id);
    let link = link().ok_or("no main process")?;
    let id = send_request(&link, &frame_load_request(url, name, parent, opaque, apart(), word_of(policy)), Takes::Text).ok_or("the main process is gone")?;
    Ok(ComingFrame { link, id, taken: false })
}

/// `ask_frame` for an iframe that goes elsewhere (`goes::Go`): `into` is the frame it leaves (0: none of the main
/// process's), which goes on until the answer is shown. The request is made as the document that asks makes one: its
/// address the referrer and the initiator, its site what its cookies are judged by.
pub(crate) fn send_frame(url: &str, name: &str, opaque: bool, policy: u8, into: u64, go: &crate::goes::Go) -> Result<ComingFrame, String> {
    if !network_page() {
        return Err("not a page from the web".into());
    }
    let parent = current_frame().map_or(0, |f| f.id);
    let link = link().ok_or("no main process")?;
    let mut ask = frame_load_request(url, name, parent, opaque, apart(), if go.record { word_of(policy) } else { "" });
    ask.pop();
    ask.push_str(&format!(",\"into\":{into}{}}}", going_fields(go)));
    let id = send_request(&link, &ask, Takes::Text).ok_or("the main process is gone")?;
    Ok(ComingFrame { link, id, taken: false })
}

/// Whether the app lets the page of an iframe, still read, go where it sends itself: its listeners are asked before the
/// page is told it goes, as the window's page's are (`navigate`). It does when nobody says otherwise.
pub(crate) fn may_go(go: &crate::goes::Go) -> bool {
    !network_page() || !web_address(&go.url) || request(&format!("{{\"t\":\"frame-asks\",\"url\":{}{}}}", crate::json::quote(&go.url), going_fields(go))).as_deref() != Some("stays")
}

/// What the main process is told of a page asked to go elsewhere, but its address: who asks (`by`: its frame, 0 the
/// window's; `byOpaque`: it has no origin; `policy`: what it says of its address, `page_word`), how, and with what.
fn going_fields(go: &crate::goes::Go) -> String {
    let by = go.asker.frame.as_ref().map_or(0, |f| f.id);
    let mut out = format!(",\"by\":{by}");
    if go.asker.apart || go.origin.is_empty() {
        out.push_str(",\"byOpaque\":true");
    }
    for (is, name) in [(go.user, "user"), (go.reload, "reload"), (go.step, "step"), (go.told, "told")] {
        if is {
            out.push_str(&format!(",\"{name}\":true"));
        }
    }
    if !go.policy.is_empty() {
        out.push_str(&format!(",\"policy\":{}", crate::json::quote(&go.policy)));
    }
    if let Some((kind, body)) = &go.post {
        out.push_str(&format!(",\"post\":{{\"type\":{},\"body\":{}}}", crate::json::quote(kind), crate::json::quote(body)));
    }
    out
}

/// An iframe of the window's page (or one further in) sends it elsewhere, which it may (`goes::may_go`): the main
/// process's to do, as `navigate`, the iframe its initiator.
pub(crate) fn navigate_top(go: &crate::goes::Go) -> bool {
    let request = format!("{{\"url\":{},\"replace\":{}{}}}", crate::json::quote(&go.url), go.replace, going_fields(go));
    navigate_saying(&request, &go.policy).is_some()
}

/// An iframe's document asked of the main process (`ask_frame`), its answer not taken yet. The answer wakes the host's
/// loop. Dropped before (its iframe gone), the frame made for it in the main process is told gone as its answer comes.
pub struct ComingFrame {
    link: Arc<Link>,
    id: u64,
    taken: bool,
}

impl ComingFrame {
    /// Whether its answer came, or never will.
    pub fn came(&self) -> bool {
        let state = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        self.taken || state.closed || state.replies.contains_key(&self.id)
    }

    /// Its answer once it came (taken: once), None while it has not come.
    pub fn take(&mut self) -> Option<Result<LoadedFrame, String>> {
        if self.taken {
            return Some(Err("its answer was taken".into()));
        }
        let mut state = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        let answer = match state.replies.remove(&self.id) {
            Some(answer) => {
                drop(state);
                self.read(&answer)
            }
            None if state.closed => Err("the main process did not answer".into()),
            None => return None,
        };
        self.taken = true;
        Some(answer)
    }

    /// Its answer, waited for, as `request` waits for its own.
    pub fn wait(mut self) -> Result<LoadedFrame, String> {
        let Some(answer) = wait_reply(&self.link, self.id) else { return Err("the main process did not answer".into()) };
        self.taken = true;
        self.read(&answer)
    }

    fn read(&self, answer: &str) -> Result<LoadedFrame, String> {
        file_of(&self.link, "file", answer);
        loaded_frame(answer)
    }
}

impl Drop for ComingFrame {
    fn drop(&mut self) {
        if self.taken {
            return;
        }
        let mut state = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = state.replies.remove(&self.id) {
            drop(state);
            unwanted_frame(&self.link, &answer);
        } else if !state.closed {
            state.abandoned.insert(self.id);
            state.abandoned_frames.insert(self.id);
        }
    }
}

/// The answer to an iframe's document nobody waits for any more: the frame the main process made for it told gone.
fn unwanted_frame(link: &Link, answer: &str) {
    if let Ok(loaded) = loaded_frame(answer) {
        send_on(link, EVENT, frame_gone_event(loaded.frame.id).as_bytes());
    }
}

fn frame_gone_event(id: u64) -> String {
    format!("{{\"ev\":\"frame-gone\",\"frame\":{id}}}")
}

/// What `ask_frame` asks of the main process.
/// `apart`: the page it is in is of an opaque origin its frame does not say (`Asker::apart`), so another site's to it.
/// `policy`: what the request may say of that page, as `page_word` has it ("": what the page's answer said).
fn frame_load_request(url: &str, name: &str, parent: u64, opaque: bool, apart: bool, policy: &str) -> String {
    format!(
        "{{\"t\":\"frame-load\",\"url\":{},\"name\":{},\"parent\":{parent}{}{}{}}}",
        crate::json::quote(url),
        crate::json::quote(name),
        if opaque { ",\"opaque\":true" } else { "" },
        if apart { ",\"apart\":true" } else { "" },
        says_policy(policy)
    )
}

/// The main process's answer to `frame-load` read: `{frame, url, file, root, base, files, status}` (`files`: the folder of
/// its other files, its origin's as `root` is), or `{error}`.
fn loaded_frame(answer: &str) -> Result<LoadedFrame, String> {
    let json = crate::json::parse(answer).ok_or("the main process's answer is not JSON")?;
    if let Some(error) = json.get("error").and_then(|e| e.str()) {
        return Err(error.to_owned());
    }
    let text = |key: &str| json.get(key).and_then(|v| v.str()).filter(|v| !v.is_empty()).map(str::to_owned).ok_or(format!("no {key} in the answer"));
    let id = json.get("frame").and_then(|v| v.num()).filter(|n| *n >= 1.0).ok_or("no frame in the answer")? as u64;
    let status = json.get("status").and_then(|v| v.num()).unwrap_or(200.0) as u16;
    if let Some(files) = json.get("files").and_then(|v| v.str()) {
        lilyframe_compiler::site::set_scheme_site(files, &text("base")?);
    }
    let frame = WebFrame { id, url: text("url")?, root: page_on_disk(json.get("disk"), true), policy: answers_policy(&json), policies: answers_policies(&json) };
    Ok(LoadedFrame { frame, file: text("file")?, root: text("root")?, base: text("base")?, status, referrer: json.get("referrer").and_then(|v| v.str()).unwrap_or_default().to_owned(), posted: json.get("posted").and_then(|v| v.boolean()) == Some(true) })
}

/// An iframe the main process loaded (`ask_frame`) has its document up, its scripts run: Electron's
/// `did-frame-finish-load` for it.
pub fn frame_loaded(id: u64) {
    send_event(&format!("{{\"ev\":\"frame-loaded\",\"frame\":{id}}}"));
}

/// An iframe the main process loaded is gone (taken out of its page, or its page with it): its `WebFrameMain` detached.
pub fn frame_gone(id: u64) {
    send_event(&frame_gone_event(id));
}

/// Whether this window belongs to an Electron app's main process.
pub fn active() -> bool {
    LINK.get().is_some()
}

/// What the main process said when the window (or the page `with_page` names) connected.
pub fn init() -> Option<Init> {
    link().map(|l| l.init.clone())
}

/// `document.referrer` of this window's page (or the page `with_page` names), as the main process said it.
pub fn page_referrer() -> String {
    link().map(|l| l.init.referrer.clone()).unwrap_or_default()
}

/// The preload the main process gave this window (or the page `with_page` names), if any.
pub fn preload() -> Option<String> {
    link().and_then(|l| l.init.preload.clone())
}

/// The zoom the main process gave this window's page (or the page `with_page` names) as it connected.
pub fn zoom_factor() -> Option<f32> {
    link().and_then(|l| l.init.zoom)
}

/// Whether the connection to the main process ended (the window's own, or the page's in `with_page`: true for a page
/// whose link was dropped).
pub fn closed() -> bool {
    match CURRENT.with(Cell::get) {
        0 => LINK.get().is_some_and(|l| l.state.lock().unwrap_or_else(|e| e.into_inner()).closed),
        _ => link().is_none_or(|l| l.state.lock().unwrap_or_else(|e| e.into_inner()).closed),
    }
}

/// Writes one frame.
pub fn write_frame(out: &mut dyn Write, kind: u8, body: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(body.len() + 1).map_err(|_| std::io::Error::other("frame too long"))?;
    let mut head = [0u8; 5];
    head[..4].copy_from_slice(&len.to_le_bytes());
    head[4] = kind;
    out.write_all(&head)?;
    out.write_all(body)?;
    out.flush()
}

/// Reads one frame: its kind and body; None at the end of the stream.
pub fn read_frame(input: &mut dyn Read) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let Some((kind, length)) = read_head(input)? else { return Ok(None) };
    let mut body = vec![0u8; length];
    input.read_exact(&mut body)?;
    Ok(Some((kind, body)))
}

/// A frame's kind and the length of its body, still to be read; None at the end of the stream.
fn read_head(input: &mut dyn Read) -> std::io::Result<Option<(u8, usize)>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(std::io::Error::other(format!("electron: a frame of {len} bytes")));
    }
    let mut kind = [0u8; 1];
    input.read_exact(&mut kind)?;
    Ok(Some((kind[0], len - 1)))
}

/// Connects this window to its main process at `endpoint` (`unix:<path>` or `tcp:<host>:<port>`), says who it is
/// (`token`, `window`), and waits for its `INIT`. Afterwards the page's `electron` plugin is registered and frames are
/// read on a thread of their own.
pub fn connect(endpoint: &str, token: &str, window: u64) -> Result<Init, String> {
    if LINK.get().is_some() {
        return Err("electron: this window is already connected".into());
    }
    let opened = open(endpoint)?;
    let _ = ENDPOINT.set((endpoint.to_owned(), token.to_owned()));
    let init = connect_streams(opened.reader, opened.writer, token, window)?;
    LEAVES.store(true, Ordering::Relaxed);
    Ok(init)
}

/// This process is its main process's (`connect`): it leaves with it.
static LEAVES: AtomicBool = AtomicBool::new(false);

/// How long the window's loop has to close it once the main process went. Past it the process ends as it is: a page whose
/// script never gives its thread back would go on for good, a whole core of the machine for nobody (Chromium's renderers
/// leave at once when their channel closes).
const LEAVES_WITHIN: Duration = Duration::from_secs(3);

fn leave() -> ! {
    std::thread::sleep(LEAVES_WITHIN);
    // (Nothing run on the way out: the page's thread may be anywhere, the scripts' heap in its hands.)
    #[cfg(unix)]
    // SAFETY: ends the process.
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(unix))]
    std::process::exit(0)
}

/// `connect` over streams already open (tests use a pair of sockets).
pub fn connect_streams(
    mut reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    token: &str,
    window: u64,
) -> Result<Init, String> {
    let link = handshake(&mut *reader, writer, token, window, None)?;
    LINK.set(link.clone()).map_err(|_| "electron: this window is already connected".to_string())?;
    let init = link.init.clone();
    listen(link, reader)?;
    Ok(init)
}

/// Opens the link of a WebContentsView's page the window draws (the main process's `viewPage` command): a connection
/// of its own to the endpoint the window was given, said to be the page host `id`'s (the window its webContents
/// belongs to in the main process), its `INIT` waited for (its preload, its address, its schemes). A link already
/// open for `id` is dropped first. The page's calls are then made in `with_page(id, …)`.
pub fn connect_page(id: u64) -> Result<Init, String> {
    let (endpoint, token) = ENDPOINT.get().ok_or("electron: this window is no Electron app's")?.clone();
    let opened = open(&endpoint)?;
    (opened.timeout)(Some(PAGE_INIT_TIMEOUT));
    let timeout = opened.timeout;
    let init = connect_page_streams(id, opened.reader, opened.writer, &token, Some(opened.closer))?;
    timeout(None);
    Ok(init)
}

/// `connect_page` over streams already open (tests use pairs of sockets), `closer` ending the connection when the
/// page is dropped.
pub fn connect_page_streams(
    id: u64,
    mut reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    token: &str,
    closer: Option<Closer>,
) -> Result<Init, String> {
    if id == 0 {
        return Err("electron: a page's link is never the window's (0)".into());
    }
    drop_page(id);
    let link = handshake(&mut *reader, writer, token, id, closer)?;
    pages().push((id, link.clone()));
    let init = link.init.clone();
    listen(link, reader)?;
    Ok(init)
}

/// The link of a page the window no longer draws, closed: the main process sees its page host's connection end.
pub fn drop_page(id: u64) {
    let gone = {
        let mut list = pages();
        list.iter().position(|(p, _)| *p == id).map(|i| list.remove(i).1)
    };
    if let Some(link) = gone {
        if let Some(close) = &link.closer {
            close();
        }
        let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
        state.closed = true;
        link.answered.notify_all();
    }
}

/// The pages whose link is open, by id.
pub fn page_ids() -> Vec<u64> {
    pages().iter().map(|(id, _)| *id).collect()
}

/// Says who the window (or page) is, and reads the main process's `INIT`.
fn handshake(reader: &mut dyn Read, mut writer: Box<dyn Write + Send>, token: &str, window: u64, closer: Option<Closer>) -> Result<Arc<Link>, String> {
    let hello = format!("{{\"token\":{},\"window\":{window},\"pid\":{},\"files\":true}}", crate::json::quote(token), std::process::id());
    write_frame(&mut *writer, HELLO, hello.as_bytes()).map_err(|e| format!("electron: hello: {e}"))?;
    let init = loop {
        match read_frame(&mut *reader).map_err(|e| format!("electron: {e}"))? {
            Some((INIT, body)) => {
                let text = String::from_utf8(body).map_err(|_| "electron: INIT is not UTF-8")?;
                let json = crate::json::parse(&text).ok_or("electron: INIT is not JSON")?;
                let preload = json.get("preload").and_then(|p| p.str()).map(str::to_owned);
                let url = json.get("url").and_then(|p| p.str()).map(str::to_owned);
                // (A page of the app's own scheme that its handler answered with bytes: the folder the main process
                // keeps them in stands for the scheme's site, so that the page's other files are asked of it too.)
                if let Some(site) = json.get("schemeSite") {
                    if let (Some(root), Some(base)) = (site.get("root").and_then(|r| r.str()), site.get("base").and_then(|b| b.str())) {
                        if site.get("answerFolders").and_then(|v| v.boolean()) == Some(true) {
                            lilyframe_compiler::site::set_answer_site(root, base);
                        } else {
                            lilyframe_compiler::site::set_scheme_site(root, base);
                        }
                        // (Bytes of a server or a handler: never a site a page's native logic runs from.)
                        crate::froglet::mark_mirror(std::path::Path::new(root));
                        // (A document of the web has a folder of its own: its other files are in the mirror all share.)
                        if let Some(files) = site.get("files").and_then(|f| f.str()) {
                            lilyframe_compiler::site::set_scheme_site(files, base);
                            crate::froglet::mark_mirror(std::path::Path::new(files));
                        }
                    }
                }
                // (Its document, of a private page or sent `no-store`: as `file_of`'s.)
                if let Some(file) = json.get("hold").and_then(|h| h.str())
                    && crate::cold::hold(file)
                {
                    write_frame(&mut *writer, EVENT, held_event(file).as_bytes()).map_err(|e| format!("electron: {e}"))?;
                }
                let schemes = |key: &str| -> Vec<String> {
                    json.get(key).map_or(&[][..], |a| a.array()).iter().filter_map(|s| s.str()).map(str::to_ascii_lowercase).collect()
                };
                let (standard_schemes, secure_schemes) = (schemes("standardSchemes"), schemes("secureSchemes"));
                let zoom = json.get("zoomFactor").and_then(|z| z.num()).map(|z| z as f32).filter(|z| z.is_finite() && *z > 0.0);
                let network = json.get("network").and_then(|n| n.boolean()).unwrap_or(false);
                if network {
                    // (A page from the web, its folder whatever the main process could keep it in: no native logic.)
                    crate::froglet::mark_network_page();
                    lilyframe_compiler::site::web_page();
                }
                let root = page_on_disk(json.get("disk"), network);
                let no_web_security = json.get("noWebSecurity").and_then(|n| n.boolean()).unwrap_or(false);
                let filtered = json.get("filtered").and_then(|n| n.boolean()).unwrap_or(false);
                let referrer = json.get("referrer").and_then(|r| r.str()).unwrap_or_default().to_owned();
                let policy = answers_policy(&json);
                let policies = answers_policies(&json);
                let user_agent = json.get("userAgent").and_then(|u| u.str()).filter(|u| !u.trim().is_empty()).map(str::to_owned);
                let locale = json.get("locale").and_then(|l| l.str()).and_then(crate::language::tag);
                // (The app's `nativeTheme.themeSource`, when it is not the system's.)
                if let Some(dark) = json.get("colorScheme").and_then(|s| s.str()).and_then(color_scheme) {
                    crate::set_color_scheme(dark);
                }
                break Init { text, preload, url, standard_schemes, secure_schemes, zoom, network, no_web_security, filtered, user_agent, referrer, policy, policies, locale, root };
            }
            Some((FILE, body)) => file_came(body),
            Some((kind, _)) => return Err(format!("electron: frame of kind {kind} before INIT")),
            None => return Err("electron: the main process closed the connection before INIT".into()),
        }
    };
    Ok(Arc::new(Link {
        writer: Mutex::new(writer),
        state: Mutex::new(State::default()),
        answered: Condvar::new(),
        filtered: AtomicBool::new(init.filtered),
        init,
        next_request: AtomicU64::new(1),
        files: Mutex::new(HashMap::new()),
        ahead: Mutex::new(HashMap::new()),
        told: Mutex::new(HashMap::new()),
        says: AtomicU8::new(0),
        clear: AtomicBool::new(false),
        asking: Mutex::default(),
        asked: Condvar::new(),
        closer,
    }))
}

/// Reads the link's frames on a thread of its own; the page's `electron` plugin registered with the first link.
fn listen(link: Arc<Link>, reader: Box<dyn Read + Send>) -> Result<(), String> {
    std::thread::Builder::new()
        .name("unbound-electron".into())
        .spawn(move || read_loop(link, reader))
        .map_err(|e| format!("electron: {e}"))?;
    if !REGISTERED.swap(true, Ordering::SeqCst) {
        crate::plugins::register_builtin("electron", &PAGE_PLUGIN)?;
        lilyframe_compiler::site::set_scheme_files(scheme_file);
        lilyframe_compiler::site::set_scheme_files_ahead(scheme_file_ahead);
        lilyframe_compiler::site::set_scheme_pictures(picture_file);
        lilyframe_compiler::site::set_page_says(set_page_policy);
    }
    Ok(())
}

/// Schemes the page itself, the host or the network answers: never asked of the main process.
const WEB_SCHEMES: &[&str] = &["http", "https", "ws", "wss", "file", "data", "blob", "about", "javascript", "mailto", "lily"];

/// What the page is told of the app's privileged schemes as it loads at `href` (part of `__lily_load`'s JSON, each
/// member led by a comma; empty outside an Electron app): the standard schemes, whose addresses have an origin of their
/// own there (`standardSchemes`), and `secureContext` for a page of a secure scheme, as Chromium makes one
/// (Fluxer's `fluxer-app:` is both: its React router replaces `/channels/@me` by `/login`, and it uses crypto.subtle).
pub fn page_schemes(href: &str) -> String {
    let Some(link) = link() else { return String::new() };
    page_schemes_of(&link.init, href) + &page_policies(&link.init, current_frame().as_ref(), href)
}

/// The Content-Security-Policy a page from the web is held to as it loads at `href`, for what its bridge asks over its own network
/// (part of `__lily_load`'s JSON, as `page_schemes`): its answer's, said when there is none too; a srcdoc's or a data: URL's
/// page, which has no answer, is held to that of the page it is in, whose address 'self' is.
fn page_policies(init: &Init, frame: Option<&WebFrame>, href: &str) -> String {
    let web = web_address(href);
    let within = ["about:", "data:"].iter().any(|s| href.get(..s.len()).is_some_and(|h| h.eq_ignore_ascii_case(s)));
    if !init.network || !(web || within) {
        return String::new();
    }
    let (policies, of) = frame.map_or((&init.policies, init.url.as_deref()), |f| (&f.policies, Some(f.url.as_str())));
    let mut out = format!(",\"policies\":{}", crate::json::quote(policies));
    if let Some(of) = of.filter(|_| within) {
        out.push_str(&format!(",\"policiesOf\":{}", crate::json::quote(of)));
    }
    out
}

/// The theme an app names (`nativeTheme.themeSource`): dark or not, `Some(None)` the system's; None for another word.
pub fn color_scheme(name: &str) -> Option<Option<bool>> {
    match name {
        "light" => Some(Some(false)),
        "dark" => Some(Some(true)),
        "system" => Some(None),
        _ => None,
    }
}

/// The language of the window's page (navigator's): the app's locale as its main process says it, else the system's.
pub fn page_language() -> String {
    link().and_then(|l| l.init.locale.clone()).unwrap_or_else(|| crate::language::system().to_owned())
}

fn page_schemes_of(init: &Init, href: &str) -> String {
    let mut out = String::new();
    if !init.standard_schemes.is_empty() {
        let list: Vec<String> = init.standard_schemes.iter().map(|s| crate::json::quote(s)).collect();
        out.push_str(&format!(",\"standardSchemes\":[{}]", list.join(",")));
    }
    let scheme = href.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    if scheme.as_ref().is_some_and(|s| own_scheme(href) && init.secure_schemes.contains(s)) {
        out.push_str(",\"secureContext\":true");
    }
    // (A page from the web: its navigations and its document.cookie are the main process's, as its network.)
    if init.network && web_address(href) {
        out.push_str(",\"network\":true");
        if init.no_web_security {
            out.push_str(",\"noWebSecurity\":true");
        }
    } else if init.network && scheme.is_some_and(|s| matches!(s.as_str(), "about" | "data")) {
        // (A srcdoc's or a data: URL's document in it: what it names is asked of the main process too, in the same words.)
        out.push_str(",\"ofNetwork\":true");
    } else if !init.no_web_security && own_scheme(href) {
        // (A page of the app's own scheme is held to CORS as one of the web is; Chromium holds a file to none, in an Electron app.)
        out.push_str(&format!(",\"corsOrigin\":{}", crate::json::quote(&own_origin(init, href))));
    }
    // (Its webContents' user agent, navigator's: a Chromium renderer takes its frame's at commit, an iframe's included.)
    if let Some(agent) = &init.user_agent {
        out.push_str(&format!(",\"userAgent\":{}", crate::json::quote(agent)));
    }
    out
}

/// Whether `url` is an address of the web (http or https), which the main process answers for a page from the web.
pub(crate) fn web_address(url: &str) -> bool {
    url.trim().split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"))
}

/// Whether the window's page is from the web and the main process its network (`Init::network`).
pub fn network_page() -> bool {
    link().is_some_and(|l| l.init.network)
}

/// `network_page`, None where the page the calls are for has no link (dropped, or never connected).
pub(crate) fn known_network_page() -> Option<bool> {
    link().map(|l| l.init.network)
}

/// The page the calls are for paints no canvas where it has no background: what is under its view shows (a view of
/// `setBackgroundColor('#00000000')` loaded with FROG_WINDOW_EFFECT=transparent, a card over the web page).
pub(crate) fn set_clear_page() {
    if let Some(l) = link() {
        l.clear.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn clear_page() -> bool {
    link().is_some_and(|l| l.clear.load(Ordering::Relaxed))
}

/// Before the address of a file asked as a module, or as a script with a `crossorigin` attribute (`scheme_file`, and what is asked ahead): the main process asks it as
/// Chromium does, another origin's CORS's to let through, without its cookies; with them after `MODULE_COOKIES`, for a
/// script whose element says crossorigin="use-credentials".
pub const MODULE: &str = "module\n";
pub const MODULE_COOKIES: &str = "module+\n";

/// The mark a module's name has (`MODULE`, `MODULE_COOKIES`; None: not a module's), and the name without it.
pub fn module_of(name: &str) -> (Option<&'static str>, &str) {
    let marked = [MODULE, MODULE_COOKIES].into_iter().find_map(|mark| Some((Some(mark), name.strip_prefix(mark)?)));
    marked.unwrap_or((None, name))
}

/// `module_of` of a file asked as a module or as a picture (`site::IMAGE` and the two others).
pub(crate) fn mark_of(name: &str) -> (Option<&'static str>, &str) {
    let marks = [MODULE, MODULE_COOKIES, IMAGE, IMAGE_CORS, IMAGE_COOKIES];
    marks.into_iter().find_map(|mark| Some((Some(mark), name.strip_prefix(mark)?))).unwrap_or((None, name))
}

/// The name a file is asked by. A picture of the web by its address's own form (`web_name`), as the page's markup and its
/// script write it each their way; one of an application's own scheme by its address alone, which its handler answers the
/// same however it is asked for.
fn asked_name(name: &str) -> Cow<'_, str> {
    match mark_of(name) {
        (Some(IMAGE | IMAGE_CORS | IMAGE_COOKIES), url) if !web_address(url) => url.into(),
        (Some(mark @ (IMAGE | IMAGE_CORS | IMAGE_COOKIES)), url) => match crate::web_name::own_form(url) {
            Cow::Borrowed(_) => name.into(),
            Cow::Owned(url) => format!("{mark}{url}").into(),
        },
        _ => name.into(),
    }
}

/// The origin of an address of the app's own scheme: `app://host` for a standard one, opaque (`null`) for any other.
fn own_origin(init: &Init, href: &str) -> String {
    let (scheme, rest) = href.trim().split_once(':').unwrap_or_default();
    let scheme = scheme.to_ascii_lowercase();
    let host = rest.trim_start_matches('/').split(['/', '?', '#']).next().unwrap_or_default();
    if init.standard_schemes.contains(&scheme) && !host.is_empty() { format!("{scheme}://{}", host.to_ascii_lowercase()) } else { "null".into() }
}

/// Whether the page's session listens to requests of the web (`FILTERED`).
pub fn filtered() -> bool {
    link().is_some_and(|l| l.filtered.load(Ordering::SeqCst))
}

/// Whether what the page itself asks of `url` (its scripts, its pictures, its films; not its iframes) is the main process's to answer:
/// what `answers` says, and an address of the web where its session listens, or where its page is of the app's own scheme, under CORS.
pub fn asked(url: &str) -> bool {
    answers(url)
        || web_address(url)
            && current_frame().is_none()
            && link().is_some_and(|l| l.filtered.load(Ordering::SeqCst) || !l.init.no_web_security && l.init.url.as_deref().is_some_and(own_scheme))
}

/// Whether the main process answers `url` for this window: an address of the app's own scheme, and, for a page from
/// the web, an address of the web.
pub fn answers(url: &str) -> bool {
    let (_, url) = mark_of(url);
    link().is_some_and(|l| own_scheme(url) || (l.init.network && web_address(url)))
}

/// The address of the web a page from the web names by `name` (a path from its origin's root, `/a/b.js`; a
/// scheme-relative address, `//cdn.example.com/x.js`; an address of the web itself), which the main process answers;
/// None for anything else, and outside a page from the web.
pub fn network_address(name: &str) -> Option<String> {
    let link = link()?;
    if !link.init.network {
        return None;
    }
    let name = name.trim();
    if web_address(name) {
        return Some(name.to_owned());
    }
    // (An iframe's page names its files from its own origin, as its own document's address is read.)
    if let Some(frame) = current_frame() {
        return network_address_from(&frame.url, name);
    }
    let page = link.init.url.as_deref()?;
    network_address_from(page, name)
}

/// The address of the page from the web this thread's calls are for: its iframe's (`in_frame`), else the window's.
pub fn page_address() -> Option<String> {
    let link = link().filter(|l| l.init.network)?;
    current_frame().map(|f| f.url).or_else(|| link.init.url.clone())
}

fn network_address_from(page: &str, name: &str) -> Option<String> {
    let (scheme, rest) = page.split_once("://")?;
    if let Some(after) = name.strip_prefix("//") {
        return (!after.is_empty()).then(|| format!("{scheme}:{name}"));
    }
    if !name.starts_with('/') {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    Some(format!("{scheme}://{authority}{name}"))
}

/// A page from the web's `document.cookie` (`set` None) or a cookie its script sets (`set` Some): its session's cookies
/// for the page's address, as the main process keeps them with the ones its servers set (HttpOnly ones neither read
/// nor replaced). An iframe's (`in_frame`) are its own origin's. None outside a page from the web, and when the main
/// process does not answer.
pub fn cookie(url: &str, set: Option<&str>) -> Option<String> {
    if !network_page() {
        return None;
    }
    let frame = frame_member();
    match set {
        None => {
            let answer = request(&format!("{{\"t\":\"cookie-get\",\"url\":{}{frame}}}", crate::json::quote(url)))?;
            crate::json::parse(&answer).and_then(|j| j.str().map(str::to_owned))
        }
        Some(line) => request(&format!("{{\"t\":\"cookie-set\",\"url\":{},\"cookie\":{}{frame}}}", crate::json::quote(url), crate::json::quote(line))),
    }
}

/// What the page at `url` keeps in its localStorage or its sessionStorage (`kind`: `local` or `session`), as the main
/// process has it: its items (`[[key, value]]`). None outside an Electron window, for a page the main process keeps
/// nothing for (an opaque origin), and from an older one.
pub fn storage(kind: &str, url: &str) -> Option<String> {
    let (kind, url) = (crate::json::quote(kind), crate::json::quote(url));
    let answer = request(&format!("{{\"t\":\"storage-get\",\"kind\":{kind},\"url\":{url}{}}}", frame_member()))?;
    storage_items(&answer).map(str::to_owned)
}

/// The items in the main process's answer to `storage`, as it wrote them; None for a refusal.
fn storage_items(answer: &str) -> Option<&str> {
    answer.strip_prefix("{\"items\":")?.strip_suffix('}')
}

/// A change the page made to its storage (`{kind, url, key, value}`, the bridge's), sent to the main process, the page
/// not waiting: what it sends after it (a navigation, a request) comes after it. Whether it was sent.
pub fn storage_set(change: &str) -> bool {
    send_from_page(&format!("{{\"t\":\"storage-set\",\"change\":{change}{}}}", frame_member()))
}

/// The window's page asked to go elsewhere (`{url, replace}` or `{url, reload}`, the bridge's): the main process's to
/// do, as Electron's will-navigate and loadURL, the window started again on the new page. Whether the page goes: the app's
/// listeners were asked, and may keep it. None when the main process did not answer.
pub fn navigate(request_json: &str) -> Option<bool> {
    navigate_saying(request_json, page_word(said()))
}

/// `navigate` for who says `policy` of its address (`page_word`).
fn navigate_saying(request_json: &str, policy: &str) -> Option<bool> {
    let answer = request(&format!("{{\"t\":\"navigate\",\"request\":{request_json}{}}}", says_policy(policy)))?;
    Some(answer == "goes")
}

/// Whether `url` is of a scheme of the app's own (`vscode-file:`), which its main process's protocol handlers answer.
pub fn own_scheme(url: &str) -> bool {
    let Some((scheme, _)) = url.trim().split_once(':') else { return false };
    // (A scheme of one letter is a Windows drive, `C:\a\b.js`: a path, never the app's.)
    scheme.len() >= 2
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        && !WEB_SCHEMES.iter().any(|w| w.eq_ignore_ascii_case(scheme))
}

/// The file an address of the app's own scheme is, as its main process's handler says (`protocol.registerFileProtocol`,
/// `protocol.handle` answering with a file): the main process is the authority on its schemes, as in Electron, so the
/// file may be anywhere it allows. Each address asked once (a module graph names thousands); None for a web scheme, a
/// file the handler does not give, and when the main process does not answer.
pub fn scheme_file(url: &str) -> Option<String> {
    if !answers(url) {
        return None;
    }
    let url = &*asked_name(url);
    // (Its query and fragment are the handler's to read; the cache keeps the address as asked. Each page's own: a
    // view's page may be of another session, its handlers other.)
    let link = link()?;
    let kept = kept_as(url);
    let _asking = match link.ask(&kept) {
        Ok(asking) => asking,
        Err(known) => return known,
    };
    // (Asked ahead: its answer, come or under way. Else asked now.)
    let ahead = link.ahead.lock().unwrap_or_else(|e| e.into_inner()).remove(&*kept);
    let answer = match ahead {
        Some(id) => wait_reply(&link, id)?,
        None => wait_reply(&link, send_request(&link, &protocol_request(url), Takes::Text)?)?,
    };
    let file = file_for(&link, &kept, &answer);
    remember_file(&link, &kept, file.clone());
    file
}

/// What this thread's page read the files of so far (`scheme_file`), and those files (not its iframes', `kept_as`, nor its
/// modules).
pub fn files_read() -> Vec<(String, Option<String>)> {
    let Some(link) = link() else { return Vec::new() };
    let mut files: Vec<_> = link.files.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(name, _)| !name.contains("\n,") && module_of(name).0.is_none()).map(|(url, file)| (url.clone(), file.clone())).collect();
    files.sort_unstable();
    files
}

/// What the main process answered this thread's page for `url`: its file, or none; None for an address it was not asked for.
/// (Asked as several things, a script and a module: the answer that was a file.)
pub fn file_answered(url: &str) -> Option<Option<String>> {
    let link = link()?;
    let files = link.files.lock().unwrap_or_else(|e| e.into_inner());
    let mut answers = files.iter().filter(|(name, _)| address_of(name) == url).map(|(_, file)| file);
    let first = answers.next()?;
    Some(first.clone().or_else(|| answers.find_map(Clone::clone)))
}

/// An address this thread asks the file of: the others that want it wait until this goes.
struct Asking<'a> {
    link: &'a Link,
    url: &'a str,
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        let awaited = self.link.asking.lock().unwrap_or_else(|e| e.into_inner()).remove(self.url);
        self.link.asked.notify_all();
        if awaited == Some(true) {
            PICTURES_COME.fetch_add(1, Ordering::Relaxed);
            crate::plugins::wake();
        }
    }
}

impl Link {
    /// This thread asks the file of `url`; or the file, known, once no other thread is asking for it.
    fn ask<'a>(&'a self, url: &'a str) -> Result<Asking<'a>, Option<String>> {
        let mut asking = self.asking.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(known) = self.files.lock().unwrap_or_else(|e| e.into_inner()).get(url) {
                return Err(known.clone());
            }
            if !asking.contains_key(url) {
                asking.insert(url.to_owned(), false);
                return Ok(Asking { link: self, url });
            }
            asking = self.asked.wait(asking).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The request for the file an address of the app's own scheme is (`scheme_file`), as the page's (or its frame's), with
/// what it is for (`site::asking`).
fn protocol_request(url: &str) -> String {
    let (mark, url) = mark_of(url);
    let kind = match mark {
        Some(MODULE) => ",\"module\":\"same-origin\"",
        Some(MODULE_COOKIES) => ",\"module\":\"include\"",
        Some(IMAGE) => ",\"image\":\"no-cors\"",
        Some(IMAGE_CORS) => ",\"image\":\"same-origin\"",
        Some(IMAGE_COOKIES) => ",\"image\":\"include\"",
        // (What it is for, by what asks: `site::asking`.)
        _ => &asked_as().map(|what| format!(",\"for\":\"{}\"", what.word())).unwrap_or_default(),
    };
    format!("{{\"t\":\"protocol\",\"url\":{}{}{kind}{}}}", crate::json::quote(url), frame_member(), policy_member(said()))
}

/// The file of an iframe's document at `url`, of the page's own origin (`script.load`'s `document`). Asked each time, its
/// answer kept under no address: the main process judges what the document says of the pages around it (X-Frame-Options,
/// frame-ancestors) for the frame that asks, and the same address may be refused in another. None for one refused, and as
/// `scheme_file`.
pub fn document_file(url: &str) -> Option<String> {
    if !answers(url) {
        return None;
    }
    let answer = request(&format!("{{\"t\":\"protocol\",\"url\":{},\"document\":true{}{}}}", crate::json::quote(url), frame_member(), policy_member(said())))?;
    file_for(&*link()?, url, &answer)
}

/// What a page may leave on the disk as the main process says it, INIT's or an iframe's answer's `disk`: `{root, folder,
/// keeps, site, file}` (its site's folder; the one removed with it; whether its session keeps anything; whose entries of the
/// caches are its own; its document's file, when that one's answer may be kept). `web`: a page of the web, which has none
/// when its site is not said. Its root is given back.
fn page_on_disk(disk: Option<&crate::json::Json>, web: bool) -> String {
    let text = |key: &str| disk.and_then(|d| d.get(key)).and_then(|v| v.str()).filter(|v| !v.is_empty());
    let root = text("root").map(lilyframe_compiler::site::full_path).unwrap_or_default();
    let private = disk.and_then(|d| d.get("keeps")).and_then(|k| k.boolean()) == Some(false);
    let site = text("site").map_or((!web).then_some(keep::EVERY), keep::site_named);
    keep::set_page(&root, keep::Page { private, folder: text("folder").map(str::to_owned), site });
    if let Some(file) = text("file") {
        keep::answered(file, file, true);
    }
    root
}

/// The address of what is kept as `kept` (`kept_as`), without who asked nor what as.
fn address_of(kept: &str) -> &str {
    mark_of(kept.split("\n,").next().unwrap_or(kept)).1
}

/// The file the main process's answer to `protocol_request` names, for what is kept as `kept` (`kept_as`); None for none.
/// Whether what it holds may be kept is the answer's to say (`keep`, a boolean): not when it does not.
fn file_for(link: &Link, kept: &str, answer: &str) -> Option<String> {
    let file = file_of(link, "path", answer)?;
    let parsed = crate::json::parse(answer);
    let says = |member: &str| parsed.as_ref().and_then(|a| a.get(member)?.boolean()).unwrap_or(false);
    keep::answered(address_of(kept), &file, says("keep"));
    let told = PictureTold { readable: says("readable"), passing: says("passing") };
    let mut all = link.told.lock().unwrap_or_else(|e| e.into_inner());
    if told != PictureTold::default() {
        all.insert(kept.to_owned(), told);
    } else {
        all.remove(kept);
    }
    Some(file)
}

/// Whose entries of the shared caches the scripts of the page, or of the iframe, this thread's calls are for have (the JS
/// bridge's `lfjs_keep_rule`); None when they have none.
pub fn scripts_site() -> Option<keep::Site> {
    let root = current_frame().map(|frame| frame.root).or_else(|| Some(link()?.init.root.clone())).unwrap_or_default();
    let page = keep::page(&root);
    page.site.filter(|_| !page.private)
}

/// Whether what the script of this name holds may be kept there: `name` is the address it was asked by, or what an inline
/// one is called. As the answer to it said; when nothing was said, for a page of this disk or of an app's scheme alone.
pub fn keeps_script(name: &str) -> bool {
    let name = module_of(name.trim()).1;
    let said = match network_address(name) {
        // (Named by the page's own address, an inline module is no answer's.)
        Some(_) if name.contains("#inline-module-") => None,
        Some(address) => keep::said(&address),
        None => keep::said(name),
    };
    said.unwrap_or(!network_page() && !lilyframe_compiler::site::is_web_page())
}

/// The file the main process's answer names, by its member `key` (`path`: `protocol_request`'s); None for none. One it
/// says to `hold` is held, and the main process told, which takes its name away.
fn file_of(link: &Link, key: &str, answer: &str) -> Option<String> {
    let answer = crate::json::parse(answer)?;
    let file = answer.get(key)?.str()?;
    if answer.get("hold").and_then(|h| h.boolean()) == Some(true) && crate::cold::hold(file) {
        send_on(link, EVENT, held_event(file).as_bytes());
    }
    Some(file.to_owned())
}

fn held_event(file: &str) -> String {
    format!("{{\"ev\":\"held\",\"file\":{}}}", crate::json::quote(file))
}

/// The answer for what is kept as `kept` (`kept_as`), kept.
fn remember_file(link: &Link, kept: &str, file: Option<String>) {
    let url = address_of(kept);
    if crate::images::trace_images() && !not_a_picture(url) {
        let frame = current_frame().map_or_else(|| "the page".to_owned(), |f| format!("frame {}", f.id));
        match &file {
            Some(f) => crate::images::trace_image!("answered", url, "{url}: the main process answered a file for {frame}: {}", crate::images::traced(f)),
            None => crate::images::trace_image!("answered", url, "{url}: the main process answered no file for {frame} (not found, refused, or not its)"),
        }
    }
    let mut cache = link.files.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 65536 {
        cache.clear();
    }
    cache.insert(kept.to_owned(), file);
}

/// Whether an address names a script, a style sheet, a font or data (by its path's extension): what the image trace
/// (`images::trace_images`) leaves out of the files the main process answers.
fn not_a_picture(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    [".js", ".mjs", ".cjs", ".css", ".woff", ".woff2", ".ttf", ".otf", ".json", ".map", ".wasm", ".html", ".htm"]
        .iter()
        .any(|e| path.ends_with(e))
}

/// The most requests for files sent ahead (`scheme_file_ahead`) whose answer was not taken yet, for a page. (Discord's
/// page links 275 style sheets and 311 scripts.)
const AHEAD_MOST: usize = 2048;

/// Asks the main process now for the file an address of the app's own scheme is, its answer taken when the page asks
/// for it (`scheme_file`, which waits then only for what has not come): what the page will ask for soon (a module's
/// imports, a `<link rel=modulepreload>`), sent at the same time rather than each when it is needed, as Chromium
/// fetches a module graph and a page's preloads at once. Before, each waited for the one before it: Claude's sign-in
/// page fetched its 174 modules one at a time (7 s of a white window), and 137 more later, its challenge's frame (on the
/// same thread) frozen meanwhile. Nothing for an address known or under way already, one the main process does not
/// answer, and past `AHEAD_MOST` under way.
pub fn scheme_file_ahead(url: &str) {
    if !answers(url) {
        return;
    }
    // (A page of an application's own scheme asks for a module by its address alone.)
    let url = &*if network_page() { asked_name(url) } else { mark_of(url).1.into() };
    let Some(link) = link() else { return };
    let kept = kept_as(url);
    let kept = kept.as_ref();
    // (Kept until it is asked: another thread, its own request sent between, would take that one from `ahead`, and this
    // one would find none and ask again.)
    let asking = link.asking.lock().unwrap_or_else(|e| e.into_inner());
    if asking.contains_key(kept) || link.files.lock().unwrap_or_else(|e| e.into_inner()).contains_key(kept) {
        return;
    }
    let mut ahead = link.ahead.lock().unwrap_or_else(|e| e.into_inner());
    if ahead.contains_key(kept) {
        return;
    }
    if ahead.len() >= AHEAD_MOST {
        settle_ahead(&link, &mut ahead);
        if ahead.len() >= AHEAD_MOST {
            return;
        }
    }
    if let Some(id) = send_request(&link, &protocol_request(url), Takes::Text) {
        ahead.insert(kept.to_owned(), id);
    }
}

/// Whether a page from the web is shown before its pictures (`show_before_pictures`).
static BEFORE_PICTURES: AtomicBool = AtomicBool::new(false);
/// How many answers came for pictures a page was built without (`picture_file`).
static PICTURES_COME: AtomicU64 = AtomicU64::new(0);

/// Shows the pages of this process before their pictures, each brought in as it comes, as a browser does. (Not for one
/// captured or measured at its first frame, which waits for them.)
pub fn show_before_pictures() {
    BEFORE_PICTURES.store(true, Ordering::Relaxed);
}

/// How many answers came for pictures a page was built without: what a view looks for them at.
pub fn pictures_come() -> u64 {
    PICTURES_COME.load(Ordering::Relaxed)
}

/// The file a picture of the web is, not waited for: asked now unless it was, and to come until the main process has
/// answered. One of an app's own scheme (its handler answers at once), or in a process that shows its pages with their
/// pictures, waited for (`scheme_file`).
pub fn picture_file(url: &str) -> PictureAnswer {
    if !BEFORE_PICTURES.load(Ordering::Relaxed) {
        return PictureAnswer::Known(scheme_file(url));
    }
    picture_ahead(url)
}

/// `picture_file`, never waited for when it is of the web: for a script, whose page goes on.
pub fn picture_ahead(url: &str) -> PictureAnswer {
    if !web_address(mark_of(url).1) || !answers(url) {
        return PictureAnswer::Known(scheme_file(url));
    }
    let Some(link) = link() else { return PictureAnswer::Known(None) };
    picture_of(&link, url)
}

/// What the main process said of the picture kept as `name`.
pub fn picture_told(name: &str) -> PictureTold {
    link().and_then(|l| l.told.lock().unwrap_or_else(|e| e.into_inner()).get(&*kept_as(&asked_name(name))).copied()).unwrap_or_default()
}

/// The file kept as `name`, when it was asked for and has come; nothing is asked for.
pub fn file_kept(name: &str) -> Option<String> {
    link()?.files.lock().unwrap_or_else(|e| e.into_inner()).get(&*kept_as(&asked_name(name)))?.clone()
}

/// The answer kept as `name` is kept no more: whoever asks for it next asks the main process again. (One on its way stays.)
pub fn forget_file(name: &str) {
    if let Some(link) = link() {
        let name = asked_name(name);
        let kept = kept_as(&name);
        link.files.lock().unwrap_or_else(|e| e.into_inner()).remove(&*kept);
        link.told.lock().unwrap_or_else(|e| e.into_inner()).remove(&*kept);
    }
}

/// `picture_file` of an address the main process answers, on `link`.
fn picture_of(link: &Link, url: &str) -> PictureAnswer {
    let url = &*asked_name(url);
    let kept = kept_as(url);
    let kept = kept.as_ref();
    // (Kept to the end, as in `scheme_file_ahead`: an answer taken is known before another thread looks for it.)
    let mut asking = link.asking.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = link.files.lock().unwrap_or_else(|e| e.into_inner()).get(kept) {
        return PictureAnswer::Known(known.clone());
    }
    if let Some(awaited) = asking.get_mut(kept) {
        *awaited = true;
        return PictureAnswer::Coming;
    }
    let mut ahead = link.ahead.lock().unwrap_or_else(|e| e.into_inner());
    let id = match ahead.get(kept) {
        Some(&id) => id,
        None => {
            let Some(id) = send_request(link, &protocol_request(url), Takes::Text) else { return PictureAnswer::Known(None) };
            ahead.insert(kept.to_owned(), id);
            id
        }
    };
    let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
    let Some(answer) = state.replies.remove(&id) else {
        if state.closed {
            return PictureAnswer::Known(None);
        }
        state.pictures.insert(id);
        return PictureAnswer::Coming;
    };
    drop(state);
    ahead.remove(kept);
    drop(ahead);
    let file = file_for(link, kept, &answer);
    remember_file(link, kept, file.clone());
    PictureAnswer::Known(file)
}

/// Whether the main process answered for a picture a page was built without (`picture_file`) or a file asked ahead
/// (`scheme_file_ahead`), or will not any more.
pub fn picture_come(url: &str) -> bool {
    let Some(link) = link() else { return true };
    let url = asked_name(url);
    let kept = kept_as(&url);
    let kept = kept.as_ref();
    let asking = link.asking.lock().unwrap_or_else(|e| e.into_inner());
    if asking.contains_key(kept) {
        return false;
    }
    if link.files.lock().unwrap_or_else(|e| e.into_inner()).contains_key(kept) {
        return true;
    }
    let Some(id) = link.ahead.lock().unwrap_or_else(|e| e.into_inner()).get(kept).copied() else { return true };
    let state = link.state.lock().unwrap_or_else(|e| e.into_inner());
    state.closed || state.replies.contains_key(&id)
}

/// The answers come of the requests sent ahead, kept as the files they name (a page that never asks for one does not
/// keep its answer waiting, nor its place among the `AHEAD_MOST`).
fn settle_ahead(link: &Link, ahead: &mut HashMap<String, u64>) {
    let mut come = Vec::new();
    {
        let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
        ahead.retain(|url, id| match state.replies.remove(id) {
            Some(answer) => {
                come.push((url.clone(), answer));
                false
            }
            None => !state.closed,
        });
    }
    for (url, answer) in come {
        remember_file(link, &url, file_for(link, &url, &answer));
    }
}

/// The answer to the request `id` on `link`, waited for: None when the connection ended or the main process did not
/// answer in time.
fn wait_reply(link: &Link, id: u64) -> Option<String> {
    let deadline = std::time::Instant::now() + REQUEST_TIMEOUT;
    let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(answer) = state.replies.remove(&id) {
            return Some(answer);
        }
        if state.closed {
            return None;
        }
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            eprintln!("electron: the main process did not answer request {id} in {} s", REQUEST_TIMEOUT.as_secs());
            state.waiting.remove(&id);
            return None;
        }
        state = link.answered.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The address a page of the app's own scheme has (its `location`), for the file `address` stands for: the one the
/// window was asked to load, query and fragment included, when it is that page (`app://host/` for
/// `app://host/index.html`, the file its handler answered with); else None, and the page is `address` itself.
pub fn initial_address_for(address: &str) -> Option<String> {
    let url = link()?.init.url.clone()?;
    initial_address(&url, address)
}

fn initial_address(url: &str, address: &str) -> Option<String> {
    let bare = url.find(['?', '#']).map_or(url, |i| &url[..i]);
    (bare == address || (bare.ends_with('/') && format!("{bare}index.html") == address)).then(|| url.to_owned())
}

/// A request of the page to an address of the app's own scheme (`fetch`, XMLHttpRequest: the bridge's
/// `{url, method, headers, body}`), answered by the main process's handler as Electron's: the answer as the bridge reads
/// it (`{status, statusText, headers, body64}`), None when the main process does not answer. Not cached: a request may
/// carry a body (an API's POST) and its answer change.
pub fn protocol_fetch(request_json: &str) -> Option<String> {
    request(&format!("{{\"t\":\"protocol-fetch\",\"request\":{request_json}{}{}}}", frame_member(), policy_member(said())))
}

fn read_loop(link: Arc<Link>, mut reader: Box<dyn Read + Send>) {
    let mut coming = HashMap::new();
    loop {
        let read = match read_head(&mut *reader) {
            Ok(None) => break,
            Ok(Some((kind @ (REPLY_BYTES | REPLY_START | REPLY_PIECE | REPLY_END), length))) => {
                read_body_frame(&link, &mut *reader, kind, length, &mut coming).map(|()| None)
            }
            Ok(Some((kind, length))) => {
                let mut body = vec![0u8; length];
                reader.read_exact(&mut body).map(|()| Some((kind, body)))
            }
            Err(e) => Err(e),
        };
        let (kind, body) = match read {
            Ok(Some(f)) => f,
            Ok(None) => continue,
            Err(e) => {
                eprintln!("{e}");
                break;
            }
        };
        match kind {
            TO_PAGE => link.state.lock().unwrap_or_else(|e| e.into_inner()).to_page.push(String::from_utf8_lossy(&body).into_owned()),
            COMMAND => link.state.lock().unwrap_or_else(|e| e.into_inner()).commands.push_back(String::from_utf8_lossy(&body).into_owned()),
            FILE => {
                file_came(body);
                continue;
            }
            WRITTEN => {
                files_written(&body);
                continue;
            }
            FILTERED => {
                link.filtered.store(body.first() != Some(&0), Ordering::SeqCst);
                continue;
            }
            REPLY if body.len() >= 8 => {
                let id = u64::from_le_bytes(body[..8].try_into().unwrap_or_default());
                answered(&link, id, String::from_utf8_lossy(&body[8..]).into_owned(), None);
                continue;
            }
            other => eprintln!("electron: frame of kind {other} ignored"),
        }
        crate::plugins::wake();
    }
    let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
    state.closed = true;
    link.answered.notify_all();
    drop(state);
    crate::plugins::wake();
    if LEAVES.load(Ordering::Relaxed) && LINK.get().is_some_and(|l| Arc::ptr_eq(l, &link)) {
        leave();
    }
}

/// A frame of `FILE`: its file read here from now on.
fn file_came(mut frame: Vec<u8>) {
    let number = |at: usize| Some(u32::from_le_bytes(frame.get(at..at + 4)?.try_into().ok()?));
    let (Some(file), Some(length)) = (number(0), number(4)) else { return };
    let from = 8usize.saturating_add(length as usize);
    let Some(path) = frame.get(8..from).and_then(|p| std::str::from_utf8(p).ok()).map(str::to_owned) else { return };
    frame.drain(..from);
    frame.shrink_to_fit();
    lilyframe_compiler::held::hold_until_written(&path, Arc::new(frame), std::time::SystemTime::now(), file);
}

/// A frame of `WRITTEN`: its files are the disk's.
fn files_written(frame: &[u8]) {
    let Some(files) = std::str::from_utf8(frame).ok().and_then(crate::json::parse) else { return };
    for file in files.array() {
        if let [path, number] = file.array()
            && let (Some(path), Some(number)) = (path.str(), number.num())
        {
            lilyframe_compiler::held::written(path, number as u32);
        }
    }
}

/// The answer to request `id`, for its asker, which it wakes; one to no request under way is dropped.
fn answered(link: &Link, id: u64, text: String, body: Option<Vec<u8>>) {
    let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
    if state.waiting.remove(&id).is_none() {
        eprintln!("electron: an answer to request {id}, which waits for none, ignored");
        return;
    }
    if state.pictures.remove(&id) {
        PICTURES_COME.fetch_add(1, Ordering::Relaxed);
    }
    // (A request answered later whose asker went: its answer is nobody's.)
    let mut unwanted = None;
    if state.abandoned.remove(&id) {
        unwanted = state.abandoned_frames.remove(&id).then_some(text);
    } else {
        state.replies.insert(id, text);
        if let Some(body) = body {
            state.bodies.insert(id, body);
        }
    }
    link.answered.notify_all();
    drop(state);
    if let Some(answer) = unwanted {
        unwanted_frame(link, &answer);
    }
    crate::plugins::wake();
}

/// The answers whose bodies are on their way (`REPLY_START`), the reading thread's own until they are whole: their texts
/// and what came of their bodies.
type Coming = HashMap<u64, (String, Vec<u8>)>;

/// Reads a frame of an answer whose body is bytes, `length` bytes after its kind, the body straight to where it stays (a
/// frame read whole, then its body moved to its start twice, had it copied three times here). Nothing of it is believed:
/// what comes for a number no request under way has, or one that did not ask for bytes, or with a length past the frame's
/// end or past what a body may have, is read over, and the request fails (`null`) when there is one. An error is the
/// connection's.
fn read_body_frame(link: &Link, input: &mut dyn Read, kind: u8, length: usize, coming: &mut Coming) -> std::io::Result<()> {
    let mut frame = input.take(length as u64);
    take_body_frame(link, &mut frame, kind, coming)?;
    std::io::copy(&mut frame, &mut std::io::sink())?;
    if frame.limit() > 0 { Err(std::io::ErrorKind::UnexpectedEof.into()) } else { Ok(()) }
}

fn take_body_frame(link: &Link, frame: &mut std::io::Take<&mut dyn Read>, kind: u8, coming: &mut Coming) -> std::io::Result<()> {
    let Some(id) = number(frame, 8)? else { return Ok(()) };
    let (asked, forgotten) = {
        let state = link.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.waiting.get(&id).copied(), state.abandoned.contains(&id))
    };
    if asked == Some(Takes::Pieces) && kind != REPLY_BYTES {
        return if forgotten && kind != REPLY_END { Ok(()) } else { take_piece_frame(link, frame, kind, id) };
    }
    let failed = |coming: &mut Coming| {
        coming.remove(&id);
        answered(link, id, "null".into(), None);
        Ok(())
    };
    if matches!(kind, REPLY_START | REPLY_BYTES) {
        let length = number(frame, 4)?;
        let expected = if kind == REPLY_START { number(frame, 4)? } else { Some(0) };
        let (Some(length), Some(expected)) = (length, expected) else { return failed(coming) };
        if !matches!(asked, Some(Takes::Bytes | Takes::Pieces)) || length > frame.limit() || coming.contains_key(&id) {
            return failed(coming);
        }
        let mut text = vec![0u8; length as usize];
        frame.read_exact(&mut text)?;
        let mut bytes = Vec::new();
        // (Set aside at once when its length is known: grown piece by piece, a long body is moved again and again.)
        if bytes.try_reserve_exact(expected.min(MAX_BODY as u64).max(frame.limit()) as usize).is_err() {
            return failed(coming);
        }
        coming.insert(id, (String::from_utf8_lossy(&text).into_owned(), bytes));
    }
    if forgotten {
        // (Its asker went: what came of it is let go of now, the rest read over.)
        coming.remove(&id);
    }
    if matches!(kind, REPLY_PIECE | REPLY_BYTES)
        && let Some((_, bytes)) = coming.get_mut(&id)
    {
        let (at, more) = (bytes.len(), frame.limit() as usize);
        if at + more > MAX_BODY || bytes.try_reserve(more).is_err() {
            return failed(coming);
        }
        bytes.resize(at + more, 0);
        frame.read_exact(&mut bytes[at..])?;
    }
    if matches!(kind, REPLY_END | REPLY_BYTES) {
        let whole = kind == REPLY_BYTES || number(frame, 1)? == Some(1);
        match coming.remove(&id).filter(|_| whole) {
            Some((text, bytes)) => answered(link, id, text, Some(bytes)),
            // (Nothing more to say of one that failed before its end.)
            None if asked.is_some() => return failed(coming),
            None => {}
        }
    }
    Ok(())
}

/// A frame of an answer whose asker takes the body as it comes: its text at once, then each piece, which it is woken for.
fn take_piece_frame(link: &Link, frame: &mut std::io::Take<&mut dyn Read>, kind: u8, id: u64) -> std::io::Result<()> {
    let locked = || link.state.lock().unwrap_or_else(|e| e.into_inner());
    match kind {
        REPLY_START => {
            let (length, _) = (number(frame, 4)?, number(frame, 4)?);
            let Some(length) = length.filter(|n| *n <= frame.limit() && !locked().arriving.contains_key(&id)) else {
                locked().arriving.remove(&id);
                answered(link, id, "null".into(), None);
                return Ok(());
            };
            let mut text = vec![0u8; length as usize];
            frame.read_exact(&mut text)?;
            let mut state = locked();
            state.arriving.insert(id, Arriving::default());
            state.replies.insert(id, String::from_utf8_lossy(&text).into_owned());
        }
        REPLY_PIECE => {
            let size = frame.limit() as usize;
            let room = locked().arriving.get(&id).is_some_and(|a| a.over.is_none() && a.bytes.len() + size <= MAX_BODY);
            let mut bytes = Vec::new();
            let read = room && bytes.try_reserve_exact(size).is_ok();
            if read {
                bytes.resize(size, 0);
                frame.read_exact(&mut bytes)?;
            }
            let mut state = locked();
            let Some(arriving) = state.arriving.get_mut(&id) else { return Ok(()) };
            if !read {
                arriving.over = Some(false);
            } else if arriving.bytes.is_empty() {
                arriving.bytes = bytes;
            } else {
                arriving.bytes.append(&mut bytes);
            }
        }
        _ => {
            let whole = number(frame, 1)? == Some(1);
            let mut state = locked();
            let Some(arriving) = state.arriving.get_mut(&id) else {
                drop(state);
                answered(link, id, "null".into(), None);
                return Ok(());
            };
            arriving.over = arriving.over.or(Some(whole));
            state.waiting.remove(&id);
        }
    }
    link.answered.notify_all();
    crate::plugins::wake();
    Ok(())
}

/// The next `size` bytes of a frame (8 at most) as a number, the lowest first; None for a frame that ends before.
fn number(frame: &mut std::io::Take<&mut dyn Read>, size: usize) -> std::io::Result<Option<u64>> {
    if frame.limit() < size as u64 {
        return Ok(None);
    }
    let mut bytes = [0u8; 8];
    frame.read_exact(&mut bytes[..size])?;
    Ok(Some(u64::from_le_bytes(bytes)))
}

fn send(kind: u8, body: &[u8]) -> bool {
    link().is_some_and(|link| send_on(&link, kind, body))
}

fn send_on(link: &Link, kind: u8, body: &[u8]) -> bool {
    let mut w = link.writer.lock().unwrap_or_else(|e| e.into_inner());
    write_frame(&mut **w, kind, body).is_ok()
}

/// A message from the page to the main process (its JSON text, passed through).
pub fn send_from_page(json: &str) -> bool {
    send(FROM_PAGE, json.as_bytes())
}

/// How long the scripts of a page that is left have for its last events, all its documents together. (A page and two iframes
/// took 1 to 7 ms, and more than 100 on a machine at a load of 110, where the last iframes then had none. The main process
/// gives a second, LAST_EVENTS in unbound-electron's windows.cjs: the time to come to them is in it.)
pub const LAST_EVENTS: std::time::Duration = std::time::Duration::from_millis(500);

/// Something that happened to the window, for the main process (`{"ev":"close"}`, `{"ev":"resize",…}`).
pub fn send_event(json: &str) -> bool {
    send(EVENT, json.as_bytes())
}

/// A request the main process answers before the window goes on (sendSync, a custom scheme's file): the answer's text,
/// None when the connection ended or the main process did not answer in time.
pub fn request(json: &str) -> Option<String> {
    let link = link()?;
    let id = send_request(&link, json, Takes::Text)?;
    wait_reply(&link, id)
}

/// Sends the request `json` on `link`: its id, None when it could not be sent.
fn send_request(link: &Link, json: &str, takes: Takes) -> Option<u64> {
    let id = link.next_request.fetch_add(1, Ordering::Relaxed);
    let mut body = Vec::with_capacity(8 + json.len());
    body.extend_from_slice(&id.to_le_bytes());
    body.extend_from_slice(json.as_bytes());
    // (Before it is sent: its answer may come before this thread goes on.)
    let waiting = |f: &dyn Fn(&mut State)| f(&mut link.state.lock().unwrap_or_else(|e| e.into_inner()));
    waiting(&|state| drop(state.waiting.insert(id, takes)));
    if !send_on(link, REQUEST, &body) {
        waiting(&|state| drop(state.waiting.remove(&id)));
        return None;
    }
    Some(id)
}

/// A request to the main process whose answer is taken later (`take`), the window's thread going on meanwhile (its
/// timers, its input, its drawing), as Chromium's network service answers a renderer that keeps running: a page's
/// fetch of the web (`protocol_fetch_later`). Its answer comes in a frame of the link, which wakes the host's loop and
/// its pages' scripts (`plugins::wake`). Dropped before its answer came, that answer is dropped as it comes.
pub struct Later {
    link: Arc<Link>,
    id: u64,
    taken: bool,
    /// How it asked for its body.
    takes: Takes,
    /// The address asked, kept when tracing images (`images::trace_images`) for the answer's line.
    pub traced: Option<String>,
    /// The address an image's bytes are kept under for the page (`images::keep_answered_image`), its script told its size
    /// alone.
    pub keep: Option<String>,
    /// The address asked, of an image's request (`destination`): what comes is an image or nothing.
    pub image: Option<String>,
}

impl Later {
    /// Its answer once it came (taken: once), `Some(None)` when it never will be (the main process went, or it was
    /// taken already), None while it has not come.
    pub fn take(&mut self) -> Option<Option<String>> {
        self.take_raw().map(|answer| answer.map(|(text, _)| text))
    }

    /// `take`, with its body when it came beside its text (`protocol_fetch_raw_later`).
    pub fn take_raw(&mut self) -> Option<Option<(String, Option<Vec<u8>>)>> {
        if self.taken {
            return Some(None);
        }
        let mut state = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        let answer = match state.replies.remove(&self.id) {
            Some(answer) => Some(Some((answer, state.bodies.remove(&self.id)))),
            None if state.closed => Some(None),
            None => None,
        };
        self.taken = answer.is_some();
        answer
    }
}

/// What came of an answer taken as it comes since the last time.
pub struct Piece {
    /// The answer's text, the first time: none when it never will come.
    pub head: Option<Option<String>>,
    pub bytes: Vec<u8>,
    /// Its body is over: whole, or it failed midway.
    pub over: Option<bool>,
}

impl Later {
    /// Whether its body is taken as it comes (`protocol_fetch_pieces_later`).
    pub fn in_pieces(&self) -> bool {
        self.takes == Takes::Pieces
    }

    /// What came of it since the last time, None for nothing: its text, then its body as it comes, to its end.
    pub fn take_piece(&mut self) -> Option<Piece> {
        if self.taken {
            return None;
        }
        let mut locked = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        let state = &mut *locked;
        let closed = state.closed;
        let text = state.replies.remove(&self.id);
        let piece = match state.arriving.get_mut(&self.id) {
            Some(arriving) => Piece { head: text.map(Some), bytes: std::mem::take(&mut arriving.bytes), over: arriving.over },
            // (Answered without a body, or with all of it at once.)
            None if text.is_some() => Piece { head: Some(text), bytes: state.bodies.remove(&self.id).unwrap_or_default(), over: Some(true) },
            None if closed => Piece { head: Some(None), bytes: Vec::new(), over: Some(false) },
            None => return None,
        };
        let over = piece.over.or(closed.then_some(false));
        if over.is_some() {
            state.arriving.remove(&self.id);
            self.taken = true;
            // (Over here before its end came, larger than is kept: the rest is nobody's.)
            if !closed && state.waiting.contains_key(&self.id) {
                state.abandoned.insert(self.id);
                drop(locked);
                send_on(&self.link, FORGET, &self.id.to_le_bytes());
            }
        } else if piece.head.is_none() && piece.bytes.is_empty() {
            return None;
        }
        Some(Piece { over, ..piece })
    }
}

impl Drop for Later {
    fn drop(&mut self) {
        if self.taken {
            return;
        }
        let mut state = self.link.state.lock().unwrap_or_else(|e| e.into_inner());
        state.bodies.remove(&self.id);
        state.arriving.remove(&self.id);
        state.replies.remove(&self.id);
        if state.waiting.contains_key(&self.id) && !state.closed {
            state.abandoned.insert(self.id);
            drop(state);
            // (Aborted, as a renderer's: the rest of a long download is not asked of the network for nobody.)
            if self.takes != Takes::Text {
                send_on(&self.link, FORGET, &self.id.to_le_bytes());
            }
        }
    }
}

/// `protocol_fetch`, its answer taken later (`Later::take`): the request sent at once, the window's thread never
/// waiting for the network. A page's `fetch` and `XMLHttpRequest`, and its images of another origin, waited for each
/// answer, the whole window with them: Claude's sign-in challenge (an iframe from the web, its pictures fetched one at a
/// time) took a click 5 to 10 s later. None when it could not be sent (no link; the connection gone).
pub fn protocol_fetch_later(request_json: &str) -> Option<Later> {
    later(request_json, Takes::Text)
}

/// `protocol_fetch_later`, the answer's body given as it is (`Later::take_raw`), not in base64 inside its text: a film's
/// pieces, 12 MB for 20 s of 1080p, cost some 50 instructions a byte in each of the two processes. (An answer without a
/// body, or one of an older main process, comes as any other's.)
pub fn protocol_fetch_raw_later(request_json: &str) -> Option<Later> {
    later(request_json, Takes::Bytes)
}

/// `protocol_fetch_raw_later`, its body taken as it comes (`Later::take_piece`): a page reads what is written to it as it is written.
pub fn protocol_fetch_pieces_later(request_json: &str) -> Option<Later> {
    later(request_json, Takes::Pieces)
}

fn later(request_json: &str, takes: Takes) -> Option<Later> {
    let link = link()?;
    let how = if takes != Takes::Text { "\"raw\":true," } else { "" };
    let id = send_request(&link, &format!("{{\"t\":\"protocol-fetch\",{how}\"request\":{request_json}{}{}}}", frame_member(), policy_member(said())), takes)?;
    Some(Later { link, id, taken: false, takes, traced: None, keep: None, image: None })
}

/// The main process's commands for the window (or the page `with_page` names) since the last call, in order.
pub fn take_commands() -> Vec<String> {
    let Some(link) = link() else { return Vec::new() };
    link.state.lock().unwrap_or_else(|e| e.into_inner()).commands.drain(..).collect()
}

/// Whether the main process sent anything the window or one of its pages has not taken.
pub fn pending() -> bool {
    let waiting = |l: &Link| {
        let s = l.state.lock().unwrap_or_else(|e| e.into_inner());
        !s.commands.is_empty() || !s.to_page.is_empty() || s.closed
    };
    LINK.get().is_some_and(|l| waiting(l)) || pages().iter().any(|(_, l)| waiting(l))
}

/// The page's `electron` plugin: `lilyframe.plugins.electron`.
struct PagePlugin;

static PAGE_PLUGIN: PagePlugin = PagePlugin;

/// Whether a page may ask this of its window. The inspector is not its to open or to serve: those commands are the main
/// process's alone.
fn page_may(arg: &str) -> bool {
    let op = crate::json::parse(arg).and_then(|c| c.get("op").and_then(crate::json::Json::str).map(str::to_owned)).unwrap_or_default();
    !op.starts_with("inspector") && !op.ends_with("DevTools")
}

/// What the page asked of its window (`window` op): applied by the host's loop with the main process's commands.
fn page_command(arg: &str) {
    if !page_may(arg) {
        return;
    }
    if let Some(link) = link() {
        link.state.lock().unwrap_or_else(|e| e.into_inner()).commands.push_back(arg.to_owned());
        crate::plugins::wake();
    }
}

impl crate::plugins::BuiltinPlugin for PagePlugin {
    fn call(&self, op: &str, arg: &str) -> String {
        match op {
            "send" => (if send_from_page(arg) { "1" } else { "0" }).into(),
            "sendSync" => request(arg).unwrap_or_else(|| "{\"error\":\"the main process did not answer\"}".into()),
            "window" => {
                page_command(arg);
                String::new()
            }
            "init" => init().map(|i| i.text).unwrap_or_default(),
            _ => "{\"e\":\"ENOTSUP\"}".into(),
        }
    }

    fn poll(&self) -> Option<String> {
        let link = link()?;
        let mut state = link.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.to_page.is_empty() {
            return None;
        }
        let messages = std::mem::take(&mut state.to_page);
        Some(format!("[{}]", messages.join(",")))
    }

    /// Messages wait for a page (the window's or a view's): its turn takes only its own, so another page's must keep
    /// the loop awake.
    fn pending(&self) -> bool {
        let waiting = |l: &Link| !l.state.lock().unwrap_or_else(|e| e.into_inner()).to_page.is_empty();
        LINK.get().is_some_and(|l| waiting(l)) || pages().iter().any(|(_, l)| waiting(l))
    }
}

/// A connection to the main process: its two halves, how to end it, and how long a read may wait.
struct Opened {
    reader: Box<dyn Read + Send>,
    writer: Box<dyn Write + Send>,
    closer: Closer,
    timeout: Box<dyn Fn(Option<Duration>) + Send + Sync>,
}

fn open(endpoint: &str) -> Result<Opened, String> {
    if let Some(path) = endpoint.strip_prefix("unix:") {
        #[cfg(unix)]
        {
            let stream = std::os::unix::net::UnixStream::connect(path).map_err(|e| format!("electron: {path}: {e}"))?;
            let reader = stream.try_clone().map_err(|e| format!("electron: {e}"))?;
            let (closing, timing) = (stream.try_clone().map_err(|e| format!("electron: {e}"))?, stream.try_clone().map_err(|e| format!("electron: {e}"))?);
            return Ok(Opened {
                reader: Box::new(reader),
                writer: Box::new(stream),
                closer: Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both))),
                timeout: Box::new(move |t| drop(timing.set_read_timeout(t))),
            });
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            return Err("electron: unix sockets are not available here (tcp:<host>:<port>)".into());
        }
    }
    if let Some(address) = endpoint.strip_prefix("tcp:") {
        // Loopback only: the main process listens on this machine for its own windows.
        let parsed: std::net::SocketAddr = address.parse().map_err(|_| format!("electron: {address} is no address"))?;
        if !parsed.ip().is_loopback() {
            return Err(format!("electron: {address} is not a loopback address"));
        }
        let stream = std::net::TcpStream::connect(parsed).map_err(|e| format!("electron: {address}: {e}"))?;
        let _ = stream.set_nodelay(true);
        let reader = stream.try_clone().map_err(|e| format!("electron: {e}"))?;
        let (closing, timing) = (stream.try_clone().map_err(|e| format!("electron: {e}"))?, stream.try_clone().map_err(|e| format!("electron: {e}"))?);
        return Ok(Opened {
            reader: Box::new(reader),
            writer: Box::new(stream),
            closer: Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both))),
            timeout: Box::new(move |t| drop(timing.set_read_timeout(t))),
        });
    }
    Err(format!("electron: {endpoint}: an endpoint is unix:<path> or tcp:<host>:<port>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_cannot_command_the_inspector() {
        for op in ["openDevTools", "closeDevTools", "toggleDevTools", "inspectorAccess", "inspectorPages", "inspectorConnect", "inspectorServe"] {
            assert!(!page_may(&format!(r#"{{"op":"{op}"}}"#)), "{op}");
            assert!(!page_may(&format!(r#"{{"op":"\u00{:x}{}"}}"#, op.as_bytes()[0], &op[1..])), "{op}, escaped");
        }
        assert!(page_may(r#"{"op":"close"}"#));
    }

    /// The page's storage as the main process answers it: the items as they are written, nothing of a refusal.
    #[test]
    fn a_pages_storage_is_the_items_of_the_answer() {
        assert_eq!(super::storage_items(r#"{"items":[["a","}"]]}"#), Some(r#"[["a","}"]]"#));
        assert_eq!(super::storage_items(r#"{"items":[]}"#), Some("[]"));
        assert_eq!(super::storage_items(r#"{"error":"no storage"}"#), None);
    }

    #[test]
    fn frames_round_trip() {
        let mut out = Vec::new();
        write_frame(&mut out, COMMAND, b"{\"op\":\"show\"}").unwrap();
        write_frame(&mut out, TO_PAGE, b"[1,2]").unwrap();
        let mut input = std::io::Cursor::new(out);
        assert_eq!(read_frame(&mut input).unwrap(), Some((COMMAND, b"{\"op\":\"show\"}".to_vec())));
        assert_eq!(read_frame(&mut input).unwrap(), Some((TO_PAGE, b"[1,2]".to_vec())));
        assert_eq!(read_frame(&mut input).unwrap(), None);
    }

    #[test]
    fn a_frame_too_long_or_empty_is_refused() {
        let mut input = std::io::Cursor::new(0u32.to_le_bytes().to_vec());
        assert!(read_frame(&mut input).is_err());
        let mut input = std::io::Cursor::new(((MAX_FRAME + 1) as u32).to_le_bytes().to_vec());
        assert!(read_frame(&mut input).is_err());
    }

    /// A sandboxed iframe's page (an opaque origin) is loaded as one: the main process is told, and keeps it for the
    /// frame's cookies and requests (unbound-electron's windows.cjs).
    #[test]
    fn a_frame_load_says_when_the_frames_origin_is_opaque() {
        assert_eq!(
            frame_load_request("https://other.example/f?a=\"b\"", "challenge", 7, true, false, ""),
            r#"{"t":"frame-load","url":"https://other.example/f?a=\"b\"","name":"challenge","parent":7,"opaque":true}"#
        );
        assert_eq!(frame_load_request("https://other.example/", "", 0, false, false, ""), r#"{"t":"frame-load","url":"https://other.example/","name":"","parent":0}"#);
        assert_eq!(frame_load_request("https://other.example/", "", 0, false, true, ""), r#"{"t":"frame-load","url":"https://other.example/","name":"","parent":0,"apart":true}"#);
        let policy = lilyframe_compiler::node::referrer_policy("Same-Origin");
        assert_eq!(frame_load_request("https://other.example/", "", 0, false, false, word_of(policy)), r#"{"t":"frame-load","url":"https://other.example/","name":"","parent":0,"policy":"same-origin"}"#);
        assert!(crate::frames::is_opaque(Some(true)) && crate::frames::is_opaque(None), "a record that does not say: opaque");
        assert!(!crate::frames::is_opaque(Some(false)));
    }

    /// Each page asks as itself, whatever page's turn it is asked in: a sandboxed srcdoc's within another site's iframe as
    /// that iframe, from no origin; what the main process answered it is kept for it alone.
    #[test]
    fn a_page_asks_as_itself_and_its_answers_are_its_own() {
        let frame = |id| Some(WebFrame { id, url: "https://other.example/".into(), root: String::new(), policy: 0, policies: String::new() });
        let told = || (frame_member(), kept_as("https://a.example/x.js").into_owned());
        let plain = (String::new(), "https://a.example/x.js".to_owned());
        assert_eq!(told(), plain);
        asked_by(&Asker { frame: frame(7), apart: true, says: None }, || {
            assert_eq!(told(), (r#","frame":7,"opaque":true"#.into(), "https://a.example/x.js\n,\"frame\":7,\"opaque\":true".into()));
            asked_by(&Asker::default(), || assert_eq!(told(), plain, "the window's page, in the turn of a page in it"));
            in_frame(frame(9).as_ref(), || assert_eq!(frame_member(), r#","frame":9"#, "a frame of its own says its origin itself"));
            in_frame(None, || assert_eq!(frame_member(), r#","frame":7,"opaque":true"#));
        });
        // (A data: URL's worker, whatever its page's origin; a worker of another kind as its page.)
        use crate::scripts::{REALM_WORKER, REALM_WORKER_APART, with_calling_realm};
        with_calling_realm(REALM_WORKER_APART, || assert_eq!(told(), (r#","opaque":true"#.into(), "https://a.example/x.js\n,\"opaque\":true".into())));
        in_frame(frame(9).as_ref(), || {
            with_calling_realm(REALM_WORKER_APART, || assert_eq!(frame_member(), r#","frame":9,"opaque":true"#));
            with_calling_realm(REALM_WORKER, || assert_eq!(frame_member(), r#","frame":9"#));
        });
        assert_eq!(told(), plain);
        assert_eq!(protocol_request("https://a.example/x.js"), r#"{"t":"protocol","url":"https://a.example/x.js"}"#);
        assert_eq!(protocol_request("module\nhttps://a.example/x.js"), r#"{"t":"protocol","url":"https://a.example/x.js","module":"same-origin"}"#);
        assert_eq!(protocol_request("module+\nhttps://a.example/x.js"), r#"{"t":"protocol","url":"https://a.example/x.js","module":"include"}"#);
    }

    #[test]
    fn the_apps_own_schemes() {
        for own in ["vscode-file://vscode-app/a/b.js", "app://x", "my.app+v2:thing"] {
            assert!(own_scheme(own), "{own}");
        }
        for web in ["https://x", "HTTP://x", "file:///a", "data:,x", "blob:x", "about:blank", "lily://x", "/a/b.js", "a.js", ":x", "a b:x", "C:\\a\\b.js", "c:/a/b.js", "1x:y"] {
            assert!(!own_scheme(web), "{web}");
        }
    }

    /// A page of the app's scheme that its handler answered with bytes keeps the address it was loaded by (query and
    /// fragment too) when the file is that page; another file of the folder is its own address.
    #[test]
    fn a_scheme_page_keeps_the_address_it_was_loaded_by() {
        assert_eq!(initial_address("app://h/", "app://h/index.html").as_deref(), Some("app://h/"));
        assert_eq!(initial_address("app://h/?x=1#y", "app://h/index.html").as_deref(), Some("app://h/?x=1#y"));
        assert_eq!(initial_address("app://h/a.html?x", "app://h/a.html").as_deref(), Some("app://h/a.html?x"));
        assert_eq!(initial_address("app://h/", "app://h/other.html"), None);
        assert_eq!(initial_address("app://h/a.html", "app://h/index.html"), None);
    }

    /// The page is told the app's standard schemes, and that it is a secure context when its address is of a secure one
    /// (Fluxer's `fluxer-app:`, registered standard and secure, replaces its address's path through the history API and
    /// uses crypto.subtle); nothing when the app registered none, and no secure context for a page of another scheme.
    #[test]
    fn a_page_is_told_the_privileged_schemes() {
        // (Without web security, which would say their origins too: `a_page_of_an_own_scheme_is_told_its_origin`.)
        let apart = Init { no_web_security: true, ..Init::default() };
        let init = Init { standard_schemes: vec!["app-std".into()], secure_schemes: vec!["app-std".into(), "app-sec".into()], ..apart.clone() };
        assert_eq!(page_schemes_of(&init, "app-std://app/channels/me"), r#","standardSchemes":["app-std"],"secureContext":true"#);
        assert_eq!(page_schemes_of(&init, "APP-SEC://x/"), r#","standardSchemes":["app-std"],"secureContext":true"#);
        assert_eq!(page_schemes_of(&init, "app-other://x/"), r#","standardSchemes":["app-std"]"#);
        assert_eq!(page_schemes_of(&init, "http://app-std/"), r#","standardSchemes":["app-std"]"#);
        assert_eq!(page_schemes_of(&apart, "app-std://app/"), "");
    }

    /// The page is told its webContents' user agent (INIT's `userAgent`), navigator's, whatever its address (an iframe's
    /// document too, as Chromium's renderer takes its frame's at commit); nothing from a main process that gives none or
    /// an empty one.
    #[test]
    fn a_page_is_told_its_web_contents_user_agent() {
        let read = |init: &str| {
            let mut frames = Vec::new();
            write_frame(&mut frames, INIT, init.as_bytes()).unwrap();
            handshake(&mut std::io::Cursor::new(frames), Box::new(std::io::sink()), "t", 1, None).unwrap().init.clone()
        };
        let init = read(r#"{"preload":"","userAgent":"Example/2.0 (Test) \"q\""}"#);
        assert_eq!(init.user_agent.as_deref(), Some(r#"Example/2.0 (Test) "q""#));
        assert_eq!(page_schemes_of(&init, "https://claude.ai/"), r#","userAgent":"Example/2.0 (Test) \"q\"""#);
        assert_eq!(page_schemes_of(&init, "about:blank"), r#","userAgent":"Example/2.0 (Test) \"q\"""#);
        assert_eq!(read(r#"{"userAgent":"  "}"#).user_agent, None);
        assert_eq!(page_schemes_of(&read("{}"), "https://claude.ai/"), "");
    }

    /// A page from the web is told so (its navigations and document.cookie are the main process's), for an address of
    /// the web only; a page of the app's scheme or of a file is not.
    #[test]
    fn a_page_from_the_web_is_told_its_network_is_the_main_processs() {
        let init = Init { network: true, ..Init::default() };
        assert_eq!(page_schemes_of(&init, "https://claude.ai/new"), r#","network":true"#);
        assert_eq!(page_schemes_of(&init, "HTTP://127.0.0.1:8080/"), r#","network":true"#);
        assert_eq!(page_schemes_of(&init, "file:///a/app.html"), "");
        assert_eq!(page_schemes_of(&Init::default(), "https://claude.ai/"), "");
        let init = Init { no_web_security: true, ..init };
        assert_eq!(page_schemes_of(&init, "https://claude.ai/new"), r#","network":true,"noWebSecurity":true"#);
        assert_eq!(page_schemes_of(&init, "app-x://h/"), "");
        assert!(web_address(" https://x/") && web_address("http:x") && !web_address("app://x") && !web_address("/a.js") && !web_address("httpx://y"));
    }

    /// A page of the app's own scheme is held to CORS, its origin its host's where the scheme is standard; a file is not, nor any page of a
    /// window without web security. What the page asks of the web is then the main process's, as where its session listens.
    #[test]
    fn a_page_of_an_own_scheme_is_told_its_origin() {
        let init = Init { standard_schemes: vec!["app-x".into()], ..Init::default() };
        assert_eq!(page_schemes_of(&init, "App-X://Host/a?b#c"), r#","standardSchemes":["app-x"],"corsOrigin":"app-x://host""#);
        assert_eq!(page_schemes_of(&init, "app-x:host"), r#","standardSchemes":["app-x"],"corsOrigin":"app-x://host""#);
        assert_eq!(page_schemes_of(&init, "app-y://host/"), r#","standardSchemes":["app-x"],"corsOrigin":"null""#);
        assert_eq!(page_schemes_of(&init, "file:///a/b.html"), r#","standardSchemes":["app-x"]"#);
        assert_eq!(page_schemes_of(&Init { no_web_security: true, ..init }, "app-x://host/"), r#","standardSchemes":["app-x"]"#);
        let asks = |said: &str| {
            let mut frames = Vec::new();
            write_frame(&mut frames, INIT, said.as_bytes()).unwrap();
            let link = handshake(&mut std::io::Cursor::new(frames), Box::new(std::io::sink()), "t", 1, None).unwrap();
            pages().push((9401, link));
            let asks = with_page(9401, || (asked("https://api.test/"), asked("file:///a"), answers("https://api.test/"), filtered()));
            drop_page(9401);
            asks
        };
        assert_eq!(asks(r#"{"url":"file:///a/b.html"}"#), (false, false, false, false));
        assert_eq!(asks(r#"{"url":"file:///a/b.html","filtered":true}"#), (true, false, false, true));
        assert_eq!(asks(r#"{"url":"app-x://host/"}"#), (true, false, false, false));
        assert_eq!(asks(r#"{"url":"app-x://host/","noWebSecurity":true}"#), (false, false, false, false));
        assert_eq!(asks(r#"{"url":"https://a.test/","network":true}"#), (true, false, true, false));
    }

    /// A page from the web is told what it is held to: its answer's policies, an iframe's its own answer's; a page with no answer
    /// the policies of the page it is in, and whose they are.
    #[test]
    fn a_page_is_told_the_policies_of_its_answer() {
        let init = Init { network: true, url: Some("https://a.test/x".into()), policies: "img-src 'self'".into(), ..Init::default() };
        let frame = WebFrame { id: 7, url: "https://b.test/y".into(), root: String::new(), policy: 0, policies: String::new() };
        assert_eq!(page_policies(&init, None, "https://a.test/x"), r##","policies":"img-src 'self'""##);
        assert_eq!(page_policies(&init, None, "about:srcdoc"), r##","policies":"img-src 'self'","policiesOf":"https://a.test/x""##);
        assert_eq!(page_policies(&init, Some(&frame), "https://b.test/y"), r##","policies":"""##);
        assert_eq!(page_policies(&init, Some(&frame), "data:text/html,x"), r##","policies":"","policiesOf":"https://b.test/y""##);
        assert_eq!(page_policies(&init, None, "app-x://h/"), "");
        assert_eq!(page_policies(&Init::default(), None, "https://a.test/x"), "");
        assert_eq!(answers_policies(&crate::json::parse(r##"{"policies":"connect-src 'self'"}"##).unwrap()), "connect-src 'self'");
    }

    /// The addresses a page from the web names its files by: a path from its origin's root, a scheme-relative address;
    /// anything else (a relative name, the bridge reads it against the page itself) is not one.
    #[test]
    fn a_page_from_the_webs_names_for_its_files() {
        let page = "https://app.test:8443/chat/new?x=1#top";
        assert_eq!(network_address_from(page, "/assets/a.js?v=2").as_deref(), Some("https://app.test:8443/assets/a.js?v=2"));
        assert_eq!(network_address_from(page, "//cdn.test/x.css").as_deref(), Some("https://cdn.test/x.css"));
        assert_eq!(network_address_from("http://127.0.0.1:5000", "/a").as_deref(), Some("http://127.0.0.1:5000/a"));
        assert_eq!(network_address_from(page, "a.js"), None);
        assert_eq!(network_address_from(page, "//"), None);
        assert_eq!(network_address_from("not an address", "/a.js"), None);
    }

    #[test]
    fn only_loopback_tcp_endpoints() {
        assert!(open("tcp:10.0.0.1:80").err().unwrap().contains("loopback"));
        assert!(open("ws://x").err().unwrap().contains("endpoint"));
        assert!(connect_page_streams(0, Box::new(std::io::empty()), Box::new(std::io::sink()), "", None).is_err(), "a page is never the window");
    }

    /// The whole link over a pair of sockets, the test playing the main process: HELLO with the token, INIT with the
    /// preload, a message to the page (the `electron` plugin's poll), a command for the window, a message from the page,
    /// an event, a request answered, and the end of the connection. (The only test that connects: the link is the
    /// process's.)
    #[cfg(unix)]
    #[test]
    fn a_window_and_its_main_process() {
        use crate::plugins::BuiltinPlugin;
        use std::os::unix::net::UnixStream;
        let (window_side, mut main_side) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            let (kind, hello) = read_frame(&mut main_side).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            let hello = crate::json::parse(std::str::from_utf8(&hello).unwrap()).unwrap();
            assert_eq!(hello.get("token").and_then(|t| t.str()), Some("s3cret"));
            assert_eq!(hello.get("window").and_then(|t| t.num()), Some(7.0));
            // (Its page is of the app's scheme, answered with bytes the main process keeps in a folder of its own.)
            let init = r#"{"preload":"globalThis.x = 1","show":false,"url":"app-s://site/?v=2#top","schemeSite":{"root":"/tmp/lfh-scheme-site/app-s/site","base":"app-s://site","files":"/tmp/lfh-scheme-files/app-s/site"}}"#;
            write_frame(&mut main_side, INIT, init.as_bytes()).unwrap();
            write_frame(&mut main_side, TO_PAGE, br#"{"channel":"ping","args":[1]}"#).unwrap();
            write_frame(&mut main_side, COMMAND, br#"{"op":"setTitle","title":"Hi"}"#).unwrap();
            // The page's message, the window's event, then a request to answer.
            let (kind, body) = read_frame(&mut main_side).unwrap().unwrap();
            assert_eq!((kind, body.as_slice()), (FROM_PAGE, br#"{"channel":"pong"}"#.as_slice()));
            let (kind, body) = read_frame(&mut main_side).unwrap().unwrap();
            assert_eq!((kind, body.as_slice()), (EVENT, br#"{"ev":"close"}"#.as_slice()));
            let (kind, body) = read_frame(&mut main_side).unwrap().unwrap();
            assert_eq!(kind, REQUEST);
            assert_eq!(&body[8..], br#"{"channel":"sync"}"#);
            let mut reply = body[..8].to_vec();
            reply.extend_from_slice(br#"{"result":42}"#);
            write_frame(&mut main_side, REPLY, &reply).unwrap();
            // Files of the app's own scheme: each address asked once, one the handler does not give included.
            for (url, answer) in [
                (r#"app-x://host/a.js?v=1"#, r#"{"path":"/srv/app/a.js"}"#),
                (r#"app-x://host/missing.js"#, r#"{"error":"not found"}"#),
            ] {
                let (kind, body) = read_frame(&mut main_side).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                assert_eq!(std::str::from_utf8(&body[8..]).unwrap(), format!(r#"{{"t":"protocol","url":"{url}"}}"#));
                let mut reply = body[..8].to_vec();
                reply.extend_from_slice(answer.as_bytes());
                write_frame(&mut main_side, REPLY, &reply).unwrap();
            }
            // The page's fetch of the scheme, its method and body passed on whole, and the handler's answer passed back.
            let (kind, body) = read_frame(&mut main_side).unwrap().unwrap();
            assert_eq!(kind, REQUEST);
            assert_eq!(
                std::str::from_utf8(&body[8..]).unwrap(),
                r#"{"t":"protocol-fetch","request":{"url":"app-s://site/api/v1","method":"POST","headers":{"content-type":"application/json"},"body":"{\"a\":1}"}}"#
            );
            let mut reply = body[..8].to_vec();
            reply.extend_from_slice(br#"{"status":201,"statusText":"Created","headers":{},"body64":"e30="}"#);
            write_frame(&mut main_side, REPLY, &reply).unwrap();
            main_side
        });
        let reader = window_side.try_clone().unwrap();
        let init = connect_streams(Box::new(reader), Box::new(window_side), "s3cret", 7).unwrap();
        assert_eq!(init.preload.as_deref(), Some("globalThis.x = 1"));
        assert_eq!(preload().as_deref(), Some("globalThis.x = 1"));
        assert!(active());
        // (The reading thread takes the frames in: wait for both.)
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut commands = Vec::new();
        let mut to_page = None;
        while (commands.is_empty() || to_page.is_none()) && std::time::Instant::now() < deadline {
            commands.extend(take_commands());
            if to_page.is_none() {
                to_page = PAGE_PLUGIN.poll();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(commands, vec![r#"{"op":"setTitle","title":"Hi"}"#.to_string()]);
        assert_eq!(to_page.as_deref(), Some(r#"[{"channel":"ping","args":[1]}]"#));
        assert_eq!(PAGE_PLUGIN.call("send", r#"{"channel":"pong"}"#), "1");
        assert!(send_event(r#"{"ev":"close"}"#));
        assert_eq!(PAGE_PLUGIN.call("sendSync", r#"{"channel":"sync"}"#), r#"{"result":42}"#);
        // A web address is never the main process's; the app's own scheme is, through the compiler's hook too (style
        // sheets, images, fonts), and asked once (the main process reads no second request for it).
        assert_eq!(scheme_file("https://example.com/a.js"), None);
        assert_eq!(lilyframe_compiler::site::scheme_file("app-x://host/a.js?v=1"), Some(lilyframe_compiler::site::full_path("/srv/app/a.js")));
        assert_eq!(scheme_file("app-x://host/a.js?v=1").as_deref(), Some("/srv/app/a.js"));
        assert_eq!(scheme_file("app-x://host/missing.js"), None);
        assert_eq!(PAGE_PLUGIN.call("nope", ""), r#"{"e":"ENOTSUP"}"#);
        // The folder that stands for the page's scheme: its files are the scheme's addresses, and its page the address
        // the window was asked to load (its location), so that its relative fetches go to the handler.
        let page = lilyframe_compiler::site::full_path("/tmp/lfh-scheme-site/app-s/site/index.html");
        assert_eq!(init.url.as_deref(), Some("app-s://site/?v=2#top"));
        assert_eq!(lilyframe_compiler::site::scheme_site_address(&page).as_deref(), Some("app-s://site/index.html"));
        // (So does the folder of its other files, when it is another one.)
        let script = lilyframe_compiler::site::full_path("/tmp/lfh-scheme-files/app-s/site/js/a.js");
        assert_eq!(lilyframe_compiler::site::scheme_site_address(&script).as_deref(), Some("app-s://site/js/a.js"));
        // (And no page's native logic runs from them: froglet.rs's locate refuses it.)
        assert!(crate::froglet::is_marked_mirror(std::path::Path::new("/tmp/lfh-scheme-site/app-s/site")));
        assert!(crate::froglet::is_marked_mirror(std::path::Path::new("/tmp/lfh-scheme-files/app-s/site")));
        assert_eq!(crate::live::page_href(&page, ""), "app-s://site/?v=2#top");
        let other = lilyframe_compiler::site::full_path("/tmp/lfh-scheme-site/app-s/site/sub/a b.html");
        assert_eq!(crate::live::page_href(&other, "?q"), "app-s://site/sub/a%20b.html?q");
        assert_eq!(crate::live::page_href("/tmp/elsewhere/index.html", ""), "file:///tmp/elsewhere/index.html");
        let fetched = protocol_fetch(r#"{"url":"app-s://site/api/v1","method":"POST","headers":{"content-type":"application/json"},"body":"{\"a\":1}"}"#);
        assert_eq!(fetched.as_deref(), Some(r#"{"status":201,"statusText":"Created","headers":{},"body64":"e30="}"#));
        // The page's own window commands go with the main process's.
        PAGE_PLUGIN.call("window", r#"{"op":"focus"}"#);
        assert_eq!(take_commands(), vec![r#"{"op":"focus"}"#.to_string()]);
        // The main process ends: the window knows, and a request no longer waits.
        drop(main.join().unwrap());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !closed() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(closed());
        assert_eq!(request("{}"), None);
        assert!(connect("unix:/nonexistent", "", 1).is_err(), "connected once only");
    }

    /// Two WebContentsViews' pages in one window, each on a link of its own (the test plays the main process on two
    /// pairs of sockets): each said to be its page host (HELLO), each given its own INIT (preload), and in
    /// `with_page` each page's messages, commands, sends and requests are its own, never the other's nor the window's;
    /// a page's news keeps the loop awake until that page's turn takes it; a page dropped closes its connection, and
    /// nothing it sends afterwards goes anywhere.
    #[cfg(unix)]
    #[test]
    fn each_view_page_has_a_link_of_its_own() {
        use crate::plugins::BuiltinPlugin;
        use std::os::unix::net::UnixStream;
        let main_side = |id: u64, mut s: UnixStream| {
            std::thread::spawn(move || {
                let (kind, hello) = read_frame(&mut s).unwrap().unwrap();
                assert_eq!(kind, HELLO);
                let hello = crate::json::parse(std::str::from_utf8(&hello).unwrap()).unwrap();
                assert_eq!(hello.get("window").and_then(|t| t.num()), Some(id as f64));
                assert_eq!(hello.get("token").and_then(|t| t.str()), Some("tok"));
                write_frame(&mut s, INIT, format!(r#"{{"preload":"page {id}","url":"app-v://p{id}/"}}"#).as_bytes()).unwrap();
                write_frame(&mut s, TO_PAGE, format!(r#"{{"channel":"to {id}"}}"#).as_bytes()).unwrap();
                write_frame(&mut s, COMMAND, format!(r#"{{"op":"focus","page":{id}}}"#).as_bytes()).unwrap();
                // What the page sends, then a request answered by this page's main side only.
                let (kind, body) = read_frame(&mut s).unwrap().unwrap();
                assert_eq!((kind, String::from_utf8(body).unwrap()), (FROM_PAGE, format!(r#"{{"from":{id}}}"#)));
                let (kind, body) = read_frame(&mut s).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                let mut reply = body[..8].to_vec();
                reply.extend_from_slice(format!(r#"{{"answer":{id}}}"#).as_bytes());
                write_frame(&mut s, REPLY, &reply).unwrap();
                // The window drops the page: the connection ends here.
                assert!(read_frame(&mut s).unwrap().is_none(), "page {id}: its connection closed");
            })
        };
        let mut mains = Vec::new();
        for id in [9101u64, 9102] {
            let (window_side, main) = UnixStream::pair().unwrap();
            mains.push(main_side(id, main));
            let closing = window_side.try_clone().unwrap();
            let init = connect_page_streams(
                id,
                Box::new(window_side.try_clone().unwrap()),
                Box::new(window_side),
                "tok",
                Some(Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both)))),
            )
            .unwrap();
            assert_eq!(init.preload.as_deref(), Some(format!("page {id}").as_str()));
        }
        assert!(page_ids().contains(&9101) && page_ids().contains(&9102));
        // Each page's INIT in its own calls.
        assert_eq!(with_page(9101, preload).as_deref(), Some("page 9101"));
        assert_eq!(with_page(9102, || init().and_then(|i| i.url)).as_deref(), Some("app-v://p9102/"));
        assert_eq!(with_page(9102, current_page), 9102);
        assert_eq!(current_page(), 0, "restored after with_page");
        // Each page's message and command, once the reading threads took them in.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(PAGE_PLUGIN.pending() && with_page(9102, || link().is_some_and(|l| !l.state.lock().unwrap().commands.is_empty())))
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut first = None;
        while first.is_none() && std::time::Instant::now() < deadline {
            first = with_page(9101, || PAGE_PLUGIN.poll());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(first.as_deref(), Some(r#"[{"channel":"to 9101"}]"#));
        // The second page's message still waits, and keeps the loop awake.
        assert!(PAGE_PLUGIN.pending(), "page 9102's message waits for its turn");
        assert!(crate::plugins::pending(), "the host's loop is told");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut second = None;
        while second.is_none() && std::time::Instant::now() < deadline {
            second = with_page(9102, || PAGE_PLUGIN.poll());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(second.as_deref(), Some(r#"[{"channel":"to 9102"}]"#));
        assert_eq!(with_page(9101, take_commands), vec![r#"{"op":"focus","page":9101}"#.to_string()]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut commands = Vec::new();
        while commands.is_empty() && std::time::Instant::now() < deadline {
            commands = with_page(9102, take_commands);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(commands, vec![r#"{"op":"focus","page":9102}"#.to_string()]);
        // Sends and requests on each page's own connection.
        for id in [9102u64, 9101] {
            assert_eq!(with_page(id, || PAGE_PLUGIN.call("send", &format!(r#"{{"from":{id}}}"#))), "1");
            assert_eq!(with_page(id, || PAGE_PLUGIN.call("sendSync", "{}")), format!(r#"{{"answer":{id}}}"#));
        }
        // Dropped: the main side sees the connection end, and the page's calls reach nobody (not the window's link).
        drop_page(9101);
        drop_page(9102);
        for main in mains {
            main.join().unwrap();
        }
        assert!(!page_ids().contains(&9101));
        assert_eq!(with_page(9101, || PAGE_PLUGIN.call("send", "{}")), "0");
        assert!(with_page(9101, closed));
        assert_eq!(with_page(9101, || request("{}")), None);
    }

    /// An iframe's document is asked for and nobody waits: its page is shown before it. One whose iframe went before its
    /// answer has the frame made for it in the main process told gone, whether the answer came after or before.
    #[cfg(unix)]
    #[test]
    fn an_iframes_document_comes_later_and_one_nobody_wants_is_told_gone() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (go, gone) = std::sync::mpsc::channel::<()>();
        let main = std::thread::spawn(move || {
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let mut asked = Vec::new();
            for n in 1..=3 {
                let (kind, body) = read_frame(&mut main).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                let text = String::from_utf8(body[8..].to_vec()).unwrap();
                assert!(text.starts_with(&format!(r#"{{"t":"frame-load","url":"https://other.test/f{n}""#)), "{text}");
                asked.push(body[..8].to_vec());
            }
            gone.recv().unwrap();
            for (n, id) in asked.iter().enumerate() {
                let mut reply = id.clone();
                let n = n + 1;
                let answer = format!(
                    r#"{{"frame":{n},"url":"https://other.test/f{n}","file":"/s/f","root":"/s","base":"https://other.test","status":200}}"#
                );
                reply.extend_from_slice(answer.as_bytes());
                write_frame(&mut main, REPLY, &reply).unwrap();
            }
            // The second's, dropped before its answer; then the third's, dropped after.
            let gone: Vec<(u8, Vec<u8>)> = (0..2).map(|_| read_frame(&mut main).unwrap().unwrap()).collect();
            assert_eq!(gone[0], (EVENT, br#"{"ev":"frame-gone","frame":2}"#.to_vec()));
            assert_eq!(gone[1], (EVENT, br#"{"ev":"frame-gone","frame":3}"#.to_vec()));
        });
        connect_page_streams(9311, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let ask = |n: u32| with_page(9311, || ask_frame(&format!("https://other.test/f{n}"), "", false, 0)).expect("sent");
        let (mut first, second, third) = (ask(1), ask(2), ask(3));
        assert!(!first.came() && first.take().is_none(), "not come yet, and nobody waited");
        drop(second);
        go.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !(first.came() && third.came()) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let loaded = first.take().expect("come").expect("loaded");
        assert_eq!((loaded.frame.id, loaded.frame.url.as_str(), loaded.status), (1, "https://other.test/f1", 200));
        drop(first);
        drop(third);
        main.join().unwrap();
        let link = with_page(9311, link).unwrap();
        let state = link.state.lock().unwrap();
        assert!(state.replies.is_empty() && state.abandoned.is_empty() && state.abandoned_frames.is_empty(), "nothing kept");
    }

    /// Requests answered later (`protocol_fetch_later`): three sent at once, the window waiting for none of them (each
    /// `take` says it has not come, while the main side holds them all); answered in another order than they were
    /// asked, each answer is its own request's; one dropped before its answer never keeps it (nothing left in the
    /// link once it came); taken once only; and one the main process went before answering says it never will be.
    #[cfg(unix)]
    #[test]
    fn a_request_answered_later_leaves_the_window_free() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (go, gone) = std::sync::mpsc::channel::<()>();
        let main = std::thread::spawn(move || {
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let mut asked = Vec::new();
            for _ in 0..3 {
                let (kind, body) = read_frame(&mut main).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                let text = String::from_utf8(body[8..].to_vec()).unwrap();
                assert!(text.starts_with(r#"{"t":"protocol-fetch","request":{"url":"https://api.test/"#), "{text}");
                asked.push((body[..8].to_vec(), text));
            }
            // (Held until the window has seen that none of them has come.)
            gone.recv().unwrap();
            for i in [2usize, 0, 1] {
                let (id, text) = &asked[i];
                let mut reply = id.clone();
                let name = &text.split("api.test/").nth(1).unwrap()[..2];
                reply.extend_from_slice(format!(r#"{{"status":200,"for":"{name}"}}"#).as_bytes());
                write_frame(&mut main, REPLY, &reply).unwrap();
            }
            // A fourth, never answered: the main process goes.
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, REQUEST);
        });
        connect_page_streams(9301, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let ask = |n: u32| with_page(9301, || protocol_fetch_later(&format!(r#"{{"url":"https://api.test/r{n}"}}"#))).expect("sent");
        let (mut first, second, mut third) = (ask(1), ask(2), ask(3));
        assert_eq!((first.take(), third.take()), (None, None), "not come yet, and nobody waited");
        let link = with_page(9301, link).unwrap();
        // The second's asker goes before its answer.
        drop(second);
        assert_eq!(link.state.lock().unwrap().abandoned.len(), 1);
        go.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let (mut a, mut c) = (None, None);
        while (a.is_none() || c.is_none() || !link.state.lock().unwrap().abandoned.is_empty()) && std::time::Instant::now() < deadline {
            a = a.or_else(|| first.take());
            c = c.or_else(|| third.take());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(a, Some(Some(r#"{"status":200,"for":"r1"}"#.to_string())));
        assert_eq!(c, Some(Some(r#"{"status":200,"for":"r3"}"#.to_string())));
        {
            let state = link.state.lock().unwrap();
            assert!(state.replies.is_empty() && state.abandoned.is_empty(), "the dropped request's answer is nobody's, and is not kept");
        }
        assert_eq!(first.take(), Some(None), "taken once only");
        // The main process goes before answering a fourth.
        let mut fourth = ask(4);
        main.join().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut last = None;
        while last.is_none() && std::time::Instant::now() < deadline {
            last = fourth.take();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(last, Some(None), "never answered: said so, nobody waiting for ever");
        drop(fourth);
        assert!(link.state.lock().unwrap().abandoned.is_empty(), "nothing kept for a request of a link that closed");
        drop_page(9301);
    }

    /// An answer whose body comes beside its text (`protocol_fetch_raw_later`): asked for in the request, given as it is,
    /// whatever its bytes; a frame cut short is a request that failed; one nobody wants any more, or of a number never
    /// asked, leaves nothing.
    #[cfg(unix)]
    #[test]
    fn a_body_comes_as_it_is_when_asked_so() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let all: Vec<u8> = (0..=255).collect();
        let sent = all.clone();
        let main = std::thread::spawn(move || {
            read_frame(&mut main).unwrap().unwrap();
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let mut ids = Vec::new();
            while ids.len() < 5 {
                let (kind, body) = read_frame(&mut main).unwrap().unwrap();
                // (The fourth's asker went: said, before the fifth is asked.)
                if kind == FORGET {
                    assert_eq!((ids.len(), &body), (4, &ids[3]));
                    continue;
                }
                assert!(body[8..].starts_with(br#"{"t":"protocol-fetch","raw":true,"request":{"url""#), "{}", String::from_utf8_lossy(&body[8..]));
                ids.push(body[..8].to_vec());
            }
            let text = br#"{"status":206}"#;
            let whole = [&ids[0][..], &14u32.to_le_bytes(), text, &sent].concat();
            // (The fourth first: its asker went; a number nobody asked; then one whose text would go past its end, one
            // without a length, one without a body.)
            write_frame(&mut main, REPLY_BYTES, &[&ids[3][..], &whole[8..]].concat()).unwrap();
            write_frame(&mut main, REPLY_BYTES, &[&u64::MAX.to_le_bytes()[..], &whole[8..]].concat()).unwrap();
            write_frame(&mut main, REPLY, &[&(u64::MAX - 1).to_le_bytes()[..], text].concat()).unwrap();
            write_frame(&mut main, REPLY_BYTES, &[&ids[1][..], &u32::MAX.to_le_bytes(), text].concat()).unwrap();
            write_frame(&mut main, REPLY_BYTES, &[&ids[2][..], &[1, 0]].concat()).unwrap();
            write_frame(&mut main, REPLY_BYTES, &[&ids[4][..], &14u32.to_le_bytes(), text].concat()).unwrap();
            write_frame(&mut main, REPLY_BYTES, &whole).unwrap();
            main
        });
        connect_page_streams(9304, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let ask = |n: u32| with_page(9304, || protocol_fetch_raw_later(&format!(r#"{{"url":"https://api.test/{n}"}}"#))).expect("sent");
        let mut asked: Vec<Later> = (0..4).map(ask).collect();
        let link = with_page(9304, link).unwrap();
        drop(asked.pop());
        let mut empty = ask(4);
        let _main = main.join().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut came = None;
        while came.is_none() && std::time::Instant::now() < deadline {
            came = asked[0].take_raw();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(came, Some(Some((r#"{"status":206}"#.to_string(), Some(all)))));
        assert_eq!(asked[1].take(), Some(Some("null".to_string())));
        assert_eq!(asked[2].take_raw(), Some(Some(("null".to_string(), None))));
        assert_eq!(empty.take_raw(), Some(Some((r#"{"status":206}"#.to_string(), Some(Vec::new())))));
        let state = link.state.lock().unwrap();
        assert!(state.replies.is_empty() && state.bodies.is_empty() && state.abandoned.is_empty(), "nothing kept");
        drop(state);
        drop_page(9304);
    }

    /// A body its asker takes as it comes (`protocol_fetch_pieces_later`): its text once it starts, each piece as it is there, its end, which
    /// says whether it is whole; one answered at once, or not at all. One its asker left half way is said to the main process, and leaves nothing.
    #[cfg(unix)]
    #[test]
    fn a_body_is_taken_as_it_comes() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (next, told) = std::sync::mpsc::channel::<()>();
        let main = std::thread::spawn(move || {
            read_frame(&mut main).unwrap().unwrap();
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let ids: Vec<Vec<u8>> = (0..5).map(|_| read_frame(&mut main).unwrap().unwrap().1[..8].to_vec()).collect();
            let say = |main: &mut UnixStream, kind: u8, id: &[u8], rest: &[u8]| write_frame(main, kind, &[id, rest].concat()).unwrap();
            let start = [&2u32.to_le_bytes()[..], &0u32.to_le_bytes(), b"{}"].concat();
            say(&mut main, REPLY_START, &ids[0], &start);
            told.recv().unwrap();
            say(&mut main, REPLY_PIECE, &ids[0], b"one");
            told.recv().unwrap();
            say(&mut main, REPLY_PIECE, &ids[0], b"two");
            say(&mut main, REPLY_PIECE, &ids[0], b"three");
            say(&mut main, REPLY_END, &ids[0], &[1]);
            // One whole at once, one refused, one that fails midway, one its asker leaves.
            say(&mut main, REPLY_BYTES, &ids[1], &[&2u32.to_le_bytes()[..], b"{}all"].concat());
            say(&mut main, REPLY, &ids[2], b"null");
            for id in [&ids[3], &ids[4]] {
                say(&mut main, REPLY_START, id, &start);
                say(&mut main, REPLY_PIECE, id, b"half");
            }
            say(&mut main, REPLY_END, &ids[3], &[0]);
            let (kind, left) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!((kind, &left), (FORGET, &ids[4]));
            say(&mut main, REPLY_PIECE, &ids[4], b"more");
            say(&mut main, REPLY_END, &ids[4], &[0]);
            write_frame(&mut main, COMMAND, b"{}").unwrap();
            main
        });
        connect_page_streams(9305, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let mut asked: Vec<Later> =
            (0..5).map(|n| with_page(9305, || protocol_fetch_pieces_later(&format!(r#"{{"url":"https://api.test/{n}"}}"#))).expect("sent")).collect();
        let link = with_page(9305, link).unwrap();
        // (What came since the last time, once something has.)
        fn came(later: &mut Later) -> (Option<Option<String>>, String, Option<bool>) {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                if let Some(p) = later.take_piece() {
                    return (p.head, String::from_utf8(p.bytes).unwrap(), p.over);
                }
                assert!(std::time::Instant::now() < deadline, "nothing came");
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        // To its end: the texts given, its bytes, how it ended.
        fn all(later: &mut Later) -> (Vec<Option<String>>, String, bool) {
            let (mut heads, mut bytes) = (Vec::new(), String::new());
            loop {
                let (head, more, over) = came(later);
                heads.extend(head);
                bytes += &more;
                if let Some(whole) = over {
                    assert!(later.take_piece().is_none(), "nothing after its end");
                    return (heads, bytes, whole);
                }
            }
        }
        let text = || Some("{}".to_string());
        assert_eq!(came(&mut asked[0]), (Some(text()), String::new(), None), "its text, before any of its body");
        assert!(asked[0].take_piece().is_none(), "nothing more yet");
        next.send(()).unwrap();
        assert_eq!(came(&mut asked[0]), (None, "one".into(), None), "what is there, its end not waited for");
        next.send(()).unwrap();
        assert_eq!(all(&mut asked[0]), (vec![], "twothree".into(), true));
        assert_eq!(came(&mut asked[1]), (Some(text()), "all".into(), Some(true)));
        assert_eq!(came(&mut asked[2]), (Some(Some("null".into())), String::new(), Some(true)));
        assert_eq!(all(&mut asked[3]), (vec![text()], "half".into(), false));
        assert_eq!(came(&mut asked[4]).0, Some(text()));
        drop(asked.pop());
        let _main = main.join().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while with_page(9305, take_commands).is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let state = link.state.lock().unwrap();
        assert!(state.replies.is_empty() && state.bodies.is_empty() && state.arriving.is_empty() && state.abandoned.is_empty() && state.waiting.is_empty(), "nothing kept");
        drop(state);
        drop_page(9305);
    }

    /// A body in pieces is whole however they are cut and mixed with another's; what is not as it should be fails its own
    /// request alone, and leaves nothing: a piece before its start or after its end, two starts, a start cut short, a body
    /// longer than one may be, an end that says it failed. One its asker left is said to the main process (`FORGET`), its
    /// pieces read over.
    #[cfg(unix)]
    #[test]
    fn a_body_comes_in_pieces() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let all: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
        let sent = all.clone();
        let (left, was_left) = std::sync::mpsc::channel::<()>();
        let main = std::thread::spawn(move || {
            read_frame(&mut main).unwrap().unwrap();
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let ids: Vec<Vec<u8>> = (0..7).map(|_| read_frame(&mut main).unwrap().unwrap().1[..8].to_vec()).collect();
            let mut say = |kind: u8, id: &[u8], rest: &[&[u8]]| write_frame(&mut main, kind, &[id, &rest.concat()].concat()).unwrap();
            let start = |length: u32| [&2u32.to_le_bytes()[..], &length.to_le_bytes(), b"{}"].concat();
            say(REPLY_START, &ids[0], &[&start(sent.len() as u32)]);
            say(REPLY_START, &ids[1], &[&start(0)]);
            // A piece for a request that has no start; its answer comes after all.
            say(REPLY_PIECE, &ids[2], &[b"early"]);
            // Two starts; a start whose text ends past it; a length no body may have, said and then reached.
            say(REPLY_START, &ids[3], &[&start(9)]);
            say(REPLY_START, &ids[3], &[&start(9)]);
            say(REPLY_START, &ids[4], &[&u32::MAX.to_le_bytes(), &[0; 6]]);
            say(REPLY_START, &ids[5], &[&start(u32::MAX)]);
            for piece in sent.chunks(99_991) {
                for id in [&ids[0], &ids[3], &ids[1], &u64::MAX.to_le_bytes().to_vec()] {
                    say(REPLY_PIECE, id, &[piece]);
                }
            }
            say(REPLY_PIECE, &ids[6], &[b"before"]);
            say(REPLY_START, &ids[6], &[&start(4)]);
            say(REPLY_PIECE, &ids[6], &[b"half"]);
            for id in [&ids[1], &ids[0], &ids[0]] {
                say(REPLY_END, id, &[&[1]]);
            }
            say(REPLY_PIECE, &ids[0], &[b"late"]);
            say(REPLY_END, &ids[2], &[&[1]]);
            say(REPLY_END, &ids[5], &[]);
            // The last one's asker goes: said, then what still comes of it is nobody's.
            left.send(()).unwrap();
            let (kind, forgotten) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!((kind, &forgotten), (FORGET, &ids[6]));
            for (kind, rest) in [(REPLY_PIECE, &b"more"[..]), (REPLY_END, &[0u8][..])] {
                write_frame(&mut main, kind, &[&ids[6], rest].concat()).unwrap();
            }
            write_frame(&mut main, COMMAND, b"{}").unwrap();
            main
        });
        connect_page_streams(9303, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let mut asked: Vec<Later> =
            (0..7).map(|n| with_page(9303, || protocol_fetch_raw_later(&format!(r#"{{"url":"https://api.test/{n}"}}"#))).expect("sent")).collect();
        was_left.recv().unwrap();
        drop(asked.pop());
        let _main = main.join().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while with_page(9303, take_commands).is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let mut came = asked.iter_mut().map(|a| a.take_raw().flatten());
        assert!(came.next().unwrap() == Some(("{}".to_string(), Some(all.clone()))) && came.next().unwrap() == Some(("{}".to_string(), Some(all))));
        assert_eq!(came.collect::<Vec<_>>(), vec![Some(("null".to_string(), None)); 4]);
        let link = with_page(9303, link).unwrap();
        let state = link.state.lock().unwrap();
        assert!(state.replies.is_empty() && state.bodies.is_empty() && state.abandoned.is_empty() && state.waiting.is_empty(), "nothing kept");
        drop(state);
        drop_page(9303);
    }

    /// The files a page will ask for soon (a module's imports, its modulepreload links) are asked of the main process
    /// at the same time (`scheme_file_ahead`), each answer taken when the page asks for its file (`scheme_file`), which
    /// then waits only for what has not come, and sends nothing again: the main side holds all three requests before
    /// any answer, as Chromium fetches a module graph. Each address is asked once (ahead twice, or ahead then known);
    /// an answer come while nobody asked yet is kept as the file it names (`settle_ahead`), the page's place among the
    /// `AHEAD_MOST` freed. Before, `scheme_file` asked for one file at a time, each when it was needed: Claude's
    /// sign-in page fetched its 174 modules one after the other.
    #[cfg(unix)]
    #[test]
    fn files_asked_ahead_are_under_way_at_once() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            let (kind, _) = read_frame(&mut main).unwrap().unwrap();
            assert_eq!(kind, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let mut asked = Vec::new();
            for _ in 0..3 {
                let (kind, body) = read_frame(&mut main).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                let text = String::from_utf8(body[8..].to_vec()).unwrap();
                assert!(text.starts_with(r#"{"t":"protocol","url":"https://page.test/m"#), "{text}");
                asked.push((body[..8].to_vec(), text));
            }
            // All three under way before any answer; answered in another order.
            for i in [2usize, 0, 1] {
                let (id, text) = &asked[i];
                let name = &text.split("page.test/").nth(1).unwrap()[..2];
                let mut reply = id.clone();
                reply.extend_from_slice(format!(r#"{{"path":"/spool/{name}.js"}}"#).as_bytes());
                write_frame(&mut main, REPLY, &reply).unwrap();
            }
            // (Anything sent again would come within the test's next steps.)
            main.set_read_timeout(Some(std::time::Duration::from_secs(1))).unwrap();
            asked.len() + read_frame(&mut main).ok().flatten().map_or(0, |_| 1)
        });
        connect_page_streams(9302, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let (one, two) = with_page(9302, || {
            for n in [1, 2, 3, 1] {
                scheme_file_ahead(&format!("https://page.test/m{n}.js"));
            }
            let link = link().unwrap();
            assert_eq!(link.ahead.lock().unwrap().len(), 3, "each address asked once");
            // The second's answer, waited for: the page asked for it.
            let two = scheme_file("https://page.test/m2.js");
            // The others came meanwhile (the main process answered them first): kept as their files.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while link.state.lock().unwrap().replies.len() < 2 && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            settle_ahead(&link, &mut link.ahead.lock().unwrap());
            assert!(link.ahead.lock().unwrap().is_empty() && link.state.lock().unwrap().replies.is_empty(), "nothing left waiting");
            scheme_file_ahead("https://page.test/m3.js");
            assert!(link.ahead.lock().unwrap().is_empty(), "a file known is not asked again");
            (scheme_file("https://page.test/m1.js"), two)
        });
        assert_eq!(two.as_deref(), Some("/spool/m2.js"));
        assert_eq!(one.as_deref(), Some("/spool/m1.js"));
        assert_eq!(with_page(9302, || scheme_file("https://page.test/m3.js")).as_deref(), Some("/spool/m3.js"));
        drop_page(9302);
        assert_eq!(main.join().unwrap(), 3, "three requests in all: none sent again when the page asked");
    }

    /// Two threads that read one page (its top and the whole of it) ask once for a file both want, and both have it,
    /// whichever waits for it; a file refused is asked again by neither. Forty more they ask at the same moment, one of
    /// them ahead while another takes the answer.
    #[cfg(unix)]
    #[test]
    fn two_threads_ask_once_for_the_same_file() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            let mut asked = 0;
            main.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            while let Ok(Some((kind, body))) = read_frame(&mut main) {
                assert_eq!(kind, REQUEST);
                asked += 1;
                let text = String::from_utf8(body[8..].to_vec()).unwrap();
                // (Time for the other threads to want it too, on a machine that is busy with something else.)
                if !text.contains("/m") {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
                let mut reply = body[..8].to_vec();
                reply.extend_from_slice(if text.contains("a.css") { br#"{"path":"/spool/a.css"}"# } else { b"{}" });
                write_frame(&mut main, REPLY, &reply).unwrap();
            }
            asked
        });
        connect_page_streams(9305, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let together = std::sync::Barrier::new(4);
        let read = || {
            with_page(9305, || {
                for n in 0..40 {
                    together.wait();
                    let url = format!("https://page.test/m{n}.js");
                    scheme_file_ahead(&url);
                    assert_eq!(scheme_file(&url), None);
                }
                scheme_file_ahead("https://page.test/a.css");
                (scheme_file("https://page.test/a.css"), scheme_file("https://page.test/none.css"))
            })
        };
        let files: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..4).map(|_| scope.spawn(read)).collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        for (sheet, none) in files {
            assert_eq!((sheet.as_deref(), none), (Some("/spool/a.css"), None));
        }
        assert_eq!(main.join().unwrap(), 42, "each file asked once");
        drop_page(9305);
    }

    /// A picture another thread asks the file of is not asked again for the view that shows its page before its pictures:
    /// it is to come, and the view is told once it has.
    #[cfg(unix)]
    #[test]
    fn a_picture_another_thread_asks_for_is_awaited() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let (seen, answer) = (std::sync::Barrier::new(2), std::sync::Barrier::new(2));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
                write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            });
            connect_page_streams(9306, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        });
        std::thread::scope(|scope| {
            let main = scope.spawn(|| {
                let (kind, body) = read_frame(&mut main).unwrap().unwrap();
                assert_eq!(kind, REQUEST);
                seen.wait();
                answer.wait();
                write_frame(&mut main, REPLY, &[&body[..8], br#"{"path":"/spool/p.png"}"#].concat()).unwrap();
                main.set_read_timeout(Some(std::time::Duration::from_millis(500))).unwrap();
                read_frame(&mut main).ok().flatten().is_none()
            });
            let url = "https://page.test/p.png";
            let other = scope.spawn(|| with_page(9306, || scheme_file(url)));
            with_page(9306, || {
                seen.wait();
                let link = link().unwrap();
                assert!(picture_of(&link, url) == PictureAnswer::Coming && !picture_come(url));
                let told = pictures_come();
                answer.wait();
                assert_eq!(other.join().unwrap().as_deref(), Some("/spool/p.png"));
                assert!(picture_come(url) && pictures_come() > told);
                assert!(picture_of(&link, url) == PictureAnswer::Known(Some("/spool/p.png".into())));
            });
            assert!(main.join().unwrap(), "asked once");
        });
        drop_page(9306);
    }

    /// A file the main process says to hold loses its name (the main process takes it away once told), and is read as
    /// before at its path: a picture's size and bytes, a sheet; one that is not there is not
    /// said to be held.
    #[cfg(unix)]
    #[test]
    fn a_file_held_is_read_without_its_name() {
        use lilyframe_compiler::site;
        use std::os::unix::net::UnixStream;
        let folder = std::env::temp_dir().join(format!("lilyframe-host-held-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("p.gif"), b"GIF89a\x07\x00\x05\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x07\x00\x05\x00").unwrap();
        std::fs::write(folder.join("a.css"), b"p { color: red }").unwrap();
        std::fs::write(folder.join("empty.css"), b"").unwrap();
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let of = folder.clone();
        let main = std::thread::spawn(move || {
            assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            main.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut held = Vec::new();
            while let Ok(Some((kind, body))) = read_frame(&mut main) {
                if kind == EVENT {
                    let event = crate::json::parse(std::str::from_utf8(&body).unwrap()).unwrap();
                    assert_eq!(event.get("ev").and_then(|e| e.str()), Some("held"));
                    let file = std::path::PathBuf::from(event.get("file").and_then(|f| f.str()).unwrap());
                    std::fs::remove_file(&file).unwrap();
                    held.push(file.file_name().unwrap().to_string_lossy().into_owned());
                    continue;
                }
                let asked = crate::json::parse(std::str::from_utf8(&body[8..]).unwrap()).unwrap();
                let name = asked.get("url").and_then(|u| u.str()).unwrap().rsplit('/').next().unwrap().to_owned();
                let answer = format!("{{\"path\":{},\"hold\":true}}", crate::json::quote(&of.join(name).to_string_lossy()));
                write_frame(&mut main, REPLY, &[&body[..8], answer.as_bytes()].concat()).unwrap();
            }
            held
        });
        connect_page_streams(9307, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        let ask = |name: &str| with_page(9307, || scheme_file(&format!("https://page.test/{name}"))).unwrap();
        let files = ["p.gif", "a.css", "empty.css", "none.gif"].map(ask);
        let held = main.join().unwrap();
        drop_page(9307);
        assert_eq!(held, ["p.gif", "a.css", "empty.css"]);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "no name is left");
        assert_eq!(site::image_size(&files[0]), Some((7.0, 5.0)));
        assert_eq!(crate::images::file_image_size(std::path::Path::new(&files[0])).as_deref(), Some("[7,5]"));
        assert_eq!(site::read_image(&files[0]).map(|b| b.len()), Some(22));
        assert!(crate::files::fetch_path(&files[1]).contains("text/css"), "{}", crate::files::fetch_path(&files[1]));
        assert_eq!(lilyframe_compiler::held::read(&files[2]).unwrap(), b"");
        assert_eq!(site::image_size(&files[3]), None);
        std::fs::remove_dir(&folder).unwrap();
    }

    /// What a script leaves on the disk is its own answer's to say: kept when it may be, not when it may not nor when
    /// nothing is said, whatever way the page names it.
    #[cfg(unix)]
    #[test]
    fn a_script_is_kept_by_its_own_answer() {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://kept.test/page","disk":{"root":"/spool/kept","folder":"/spool","keeps":true,"site":"5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a"}}"#).unwrap();
            main.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            while let Ok(Some((_, body))) = read_frame(&mut main) {
                let text = String::from_utf8(body[8..].to_vec()).unwrap();
                let answer: &[u8] = match () {
                    _ if text.contains("may.js") => br#"{"path":"/spool/may.js","keep":true}"#,
                    _ if text.contains("secret.js") => br#"{"path":"/spool/secret.js","keep":false}"#,
                    _ => br#"{"path":"/spool/unsaid.js"}"#,
                };
                write_frame(&mut main, REPLY, &[&body[..8], answer].concat()).unwrap();
            }
        });
        connect_page_streams(9308, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        with_page(9308, || {
            for name in ["may.js", "secret.js", "unsaid.js"] {
                assert!(!keeps_script(&format!("https://kept.test/{name}")), "not asked yet");
                assert!(scheme_file(&format!("https://kept.test/{name}")).is_some());
            }
            for name in ["https://kept.test/may.js", "/may.js", "https://kept.test/may.js#top"] {
                assert!(keeps_script(name), "{name}");
            }
            for name in ["https://kept.test/secret.js", "/secret.js", "/unsaid.js", "may.js", "<script>", "https://kept.test/page (inline script)", "https://kept.test/may.js#inline-module-1", "blob:https://kept.test/1"] {
                assert!(!keeps_script(name), "{name}");
            }
            // Whose entries: its site's, an iframe's its own; none for one whose session keeps nothing, or not said.
            assert_eq!(scripts_site(), Some([0x5a; 16]));
            let frame = |disk: &str| {
                let answer = format!(r#"{{"frame":3,"url":"https://in.test/","file":"/spool/in/a.html","root":"/spool/in","base":"https://in.test","disk":{disk}}}"#);
                in_frame(Some(&loaded_frame(&answer).unwrap().frame), scripts_site)
            };
            assert_eq!(frame(r#"{"root":"/spool/in","keeps":true,"site":"5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b"}"#), Some([0x5b; 16]));
            assert_eq!(frame(r#"{"root":"/spool/in","keeps":false,"site":"5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b5b"}"#), None);
            assert_eq!((frame(r#"{"root":"/spool/in"}"#), frame("null")), (None, None));
            assert_eq!(scripts_site(), Some([0x5a; 16]));
        });
        drop_page(9308);
        main.join().unwrap();
    }

    /// A picture is the page's scripts' to read when the answer to its own request says so, and to that way of asking for it:
    /// one that says nothing of it is only shown. Its address is one however it is written.
    #[cfg(unix)]
    #[test]
    fn a_picture_is_read_when_its_answer_says_so() {
        use lilyframe_compiler::site::{IMAGE, IMAGE_COOKIES, IMAGE_CORS};
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            main.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut asked = Vec::new();
            while let Ok(Some((_, body))) = read_frame(&mut main) {
                let ask = crate::json::parse(std::str::from_utf8(&body[8..]).unwrap()).unwrap();
                let says = |member: &str| ask.get(member).and_then(|m| m.str()).unwrap_or("nothing").to_owned();
                let answer: &[u8] = match says("image").as_str() {
                    "same-origin" => br#"{"path":"/spool/a.png","readable":true}"#,
                    "include" => br#"{"path":"/spool/a.png","passing":true}"#,
                    _ => br#"{"path":"/spool/a.png"}"#,
                };
                asked.push(format!("{} {}", says("url"), says("image")));
                write_frame(&mut main, REPLY, &[&body[..8], answer].concat()).unwrap();
            }
            asked
        });
        connect_page_streams(9312, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        with_page(9312, || {
            let told = |mark: &str, url: &str| {
                assert_eq!(scheme_file(&format!("{mark}{url}")).as_deref(), Some("/spool/a.png"));
                let told = picture_told(&format!("{mark}{url}"));
                (told.readable, told.passing)
            };
            for url in ["https://other.test/a.png", "HTTPS://other.test/x/../a.png#top"] {
                assert_eq!([IMAGE, IMAGE_CORS, IMAGE_COOKIES].map(|mark| told(mark, url)), [(false, false), (true, false), (false, true)], "{url}");
            }
            // Asked for by its address alone, as a script or a sheet is: nothing is said of it as a picture.
            assert!(scheme_file("https://other.test/a.png").is_some());
            assert!(!picture_told("https://other.test/never.png").readable);
            forget_file(&format!("{IMAGE_CORS}https://other.test/a.png"));
            assert!(!picture_told(&format!("{IMAGE_CORS}https://other.test/a.png")).readable, "let go of with its file");
        });
        drop_page(9312);
        assert_eq!(main.join().unwrap(), ["no-cors", "same-origin", "include", "nothing"].map(|mode| format!("https://other.test/a.png {mode}")));
    }

    /// What `page`, a window's of the web, asks of the main process as `f` runs: each request's or event's name, and its policy.
    #[cfg(unix)]
    fn asked_of_main(page: u64, f: impl FnOnce()) -> Vec<String> {
        use std::os::unix::net::UnixStream;
        let (window_side, mut main) = UnixStream::pair().unwrap();
        let main = std::thread::spawn(move || {
            assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
            write_frame(&mut main, INIT, br#"{"network":true,"url":"https://page.test/"}"#).unwrap();
            main.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut asked = Vec::new();
            while let Ok(Some((kind, body))) = read_frame(&mut main) {
                // (An event is its text alone; a request's number is before it.)
                let ask = crate::json::parse(std::str::from_utf8(if kind == EVENT { &body } else { &body[8..] }).unwrap()).unwrap();
                let says = |member: &str| ask.get(member).and_then(|m| m.str()).unwrap_or("nothing").to_owned();
                asked.push(format!("{} {}", says(if kind == EVENT { "ev" } else { "t" }), says("policy")));
                if kind == REQUEST {
                    write_frame(&mut main, REPLY, &[&body[..8], br#"{"path":"/spool/a.png"}"# as &[u8]].concat()).unwrap();
                }
            }
            asked
        });
        connect_page_streams(page, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "t", None).unwrap();
        with_page(page, f);
        drop_page(page);
        main.join().unwrap().into_iter().filter(|a| !a.starts_with("nothing")).collect()
    }

    /// What a page says of itself (`Says`) goes with each of its requests, whichever way they are made, unless the element that
    /// asks has its own word; nothing goes when neither says anything, the main process having the page's answer.
    #[cfg(unix)]
    #[test]
    fn what_a_page_says_of_itself_goes_with_all_it_asks_for() {
        use lilyframe_compiler::node::referrer_policy;
        use lilyframe_compiler::site::saying;
        let asked = asked_of_main(9313, || {
            let ask = |n: &str| {
                scheme_file(&format!("https://other.test/{n}.js"));
                scheme_file_ahead(&format!("https://other.test/{n}-ahead.js"));
                document_file(&format!("https://page.test/{n}.html"));
                protocol_fetch("{}");
                drop(protocol_fetch_later("{}"));
                navigate("{}");
                ask_frame("https://other.test/", "", false, 0).unwrap().wait().unwrap_err();
            };
            ask("a");
            set_page_policy(referrer_policy("origin"));
            ask("b");
            saying(Some(referrer_policy("no-referrer")), || ask("c"));
            saying(Some(ANSWERS_POLICY), || scheme_file("https://other.test/before.js"));
            // (The same file, whatever is said with it: asked for once.)
            saying(Some(referrer_policy("unsafe-url")), || ask_frame("https://other.test/", "", false, referrer_policy("same-origin"))).unwrap().wait().unwrap_err();
            saying(Some(referrer_policy("unsafe-url")), || scheme_file("https://other.test/a.js"));
            set_page_policy(0);
            scheme_file("https://other.test/again.js");
        });
        let all = |says: &str, frame: &str| ["protocol", "protocol", "protocol", "protocol-fetch", "protocol-fetch", "navigate"].map(|t| format!("{t} {says}")).into_iter().chain([format!("frame-load {frame}")]).collect::<Vec<_>>();
        // (The main process hears of the page's word as it changes, for what it is asked without it.)
        let last = ["protocol nothing", "frame-load same-origin", "referrer-policy ", "protocol nothing"].map(String::from).to_vec();
        let expected = [all("nothing", "nothing"), vec!["referrer-policy origin".into()], all("origin", "origin"), all("no-referrer", "origin"), last].concat();
        assert_eq!(asked, expected);
    }

    /// An iframe or the window sent elsewhere goes by what the document that sends it says, never by what the page around does,
    /// but for the `src` that page writes: its iframe's own word, then its own.
    #[cfg(unix)]
    #[test]
    fn a_page_sent_elsewhere_goes_by_the_word_of_who_sends_it() {
        use crate::goes::Go;
        use lilyframe_compiler::node::referrer_policy;
        let asked = asked_of_main(9315, || {
            set_page_policy(referrer_policy("origin"));
            let go = |policy: &str, record: bool| Go { url: "https://other.test/".into(), policy: policy.into(), record, ..Default::default() };
            let send = |go: Go, iframe: &str| drop(send_frame("https://other.test/", "", false, referrer_policy(iframe), 0, &go).unwrap().wait());
            send(go("no-referrer", false), "");
            send(go("", false), "");
            send(go("", true), "");
            send(go("", true), "same-origin");
            for policy in ["unsafe-url", ""] {
                may_go(&go(policy, false));
                navigate_top(&go(policy, false));
            }
        });
        let expected = ["referrer-policy origin", "frame-load no-referrer", "frame-load nothing", "frame-load origin", "frame-load same-origin", "frame-asks unsafe-url", "navigate unsafe-url", "frame-asks nothing", "navigate nothing"];
        assert_eq!(asked, expected);
    }

    /// A file is asked for as what asks for it says (`site::asking`), a picture and a module by the mark of their names.
    #[test]
    fn a_request_says_what_its_file_is_for() {
        use lilyframe_compiler::site::{AskedAs, asking};
        let asked = |name: &str| protocol_request(name).replace(r#"{"t":"protocol","url":"https://a.example/x.png""#, "");
        for what in [AskedAs::Style, AskedAs::Script, AskedAs::Worker, AskedAs::Imported, AskedAs::Font, AskedAs::Video, AskedAs::Audio] {
            assert_eq!(asking(what, || asked("https://a.example/x.png")), format!(r#","for":"{}"}}"#, what.word()));
            assert_eq!(asking(what, || asked("image\nhttps://a.example/x.png")), r#","image":"no-cors"}"#);
        }
        assert_eq!(asking(AskedAs::Style, || asking(AskedAs::Font, || asked("https://a.example/x.png"))), r#","for":"font"}"#, "the one that asks, not the one around it");
        assert_eq!(asking(AskedAs::Script, || asked("module\nhttps://a.example/x.png")), r#","module":"same-origin"}"#);
        assert_eq!(asked("https://a.example/x.png"), "}");
    }

    /// Each page of an iframe says it of itself alone: one with an answer of its own from nothing, one without (a srcdoc's)
    /// from what the page around it says as it is made.
    #[test]
    fn each_page_says_it_of_itself() {
        use lilyframe_compiler::node::referrer_policy;
        let frame = |id| Some(WebFrame { id, url: "https://other.example/".into(), root: String::new(), policy: 0, policies: String::new() });
        let says = || REFERRER_POLICIES.get(usize::from(policy_of(None)).wrapping_sub(1)).copied().unwrap_or("nothing");
        let outer = Asker { frame: frame(7), apart: false, says: Some(Default::default()) };
        asked_by(&outer, || {
            assert_eq!((says(), policy_member(None)), ("nothing", String::new()));
            set_page_policy(referrer_policy("origin"));
            in_frame(frame(7).as_ref(), || assert_eq!(says(), "origin", "the same page"));
            in_frame(frame(8).as_ref(), || {
                assert_eq!(says(), "nothing", "another's");
                set_page_policy(referrer_policy("unsafe-url"));
            });
            assert_eq!(says(), "origin");
            let srcdoc = Asker { says: Some(Says::within()), ..outer.clone() };
            asked_by(&srcdoc, || {
                assert_eq!(says(), "origin");
                set_page_policy(referrer_policy("no-referrer"));
                assert_eq!((says(), policy_of(Some(ANSWERS_POLICY))), ("no-referrer", referrer_policy("origin")));
                from_no_origin(|| assert_eq!(says(), "no-referrer"));
                set_page_policy(0);
                assert_eq!(says(), "origin", "read again from its start");
            });
            asked_by(&srcdoc, || set_page_policy(referrer_policy("no-referrer")));
            assert_eq!(says(), "origin");
            assert_eq!(protocol_request("module\nhttps://a.example/x.js"), r#"{"t":"protocol","url":"https://a.example/x.js","frame":7,"module":"same-origin","policy":"origin"}"#);
        });
        // (Asked again in a later turn, it says so still.)
        asked_by(&outer, || assert_eq!(says(), "origin"));
        assert_eq!(says(), "nothing");
    }
}
