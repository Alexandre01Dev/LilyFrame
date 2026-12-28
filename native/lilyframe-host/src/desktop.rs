//! What the desktop around an app's window does for its page, shared by every host: the system's own file dialogs
//! (`lilyframe.dialog`), showing a file in the system's file manager (`lilyframe.shell.reveal`), and on macOS the menu
//! bar (`lilyframe.menu`, and until a page gives its own the menu every app gets, as Electron's and Tauri's default
//! menus). Nothing here is an application's: VsCompiled reaches it through its page, as any app does.
//!
//! The dialogs are the system's own on each system, without a crate: AppKit's NSOpenPanel and NSSavePanel through the
//! Objective-C runtime on macOS, the Common Item Dialog (IFileOpenDialog, IFileSaveDialog) through COM on Windows,
//! zenity's or kdialog's on Linux (`dialogs_available` false where neither is installed: the page keeps its own). The
//! menu bar is macOS's only: an app on Windows or Linux draws its menus in its window.
//!
//! # The menu bar (macOS)
//!
//! A template as Electron's `Menu.buildFromTemplate` takes it: items with `label`, `role`, `type` (`normal`,
//! `separator`, `checkbox`, `radio`, `submenu`), `accelerator` (`CmdOrCtrl+Shift+N`), `id`, `enabled`, `checked`,
//! `visible`, `registerAccelerator` and `submenu`. A role is the system's: the app menu's (`about`, `hide`,
//! `hideOthers`, `unhide`, `quit`, `services`), the window's (`minimize`, `zoom`, `front`, `togglefullscreen`,
//! `close`), the editing keys (`undo`, `redo`, `cut`, `copy`, `paste`, `pasteAndMatchStyle`, `delete`, `selectAll`) and
//! the zoom's (`resetZoom`, `zoomIn`, `zoomOut`); a top-level `appMenu`, `fileMenu`, `editMenu`, `viewMenu`,
//! `windowMenu` or `help` is Electron's whole menu of that name.
//!
//! An editing or zoom role does what its keys do, through the page: from the keyboard the key goes on to the window as
//! if there were no menu (the page's keydown, then the host's own copy, paste, zoom...), from the mouse the same keys
//! are pressed for it. An item of the page's comes back to the page (`take_clicks`); from the keyboard its key goes to
//! the page instead when `registerAccelerator` is false (an app whose page has its own keybindings, as VS Code's
//! desktop menu has it), else the key is the item's.

use std::path::{Path, PathBuf};

/// What a page asks of the system's open dialog (`lilyframe.dialog.open`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenOptions {
    /// Files may be chosen (the default when neither is asked).
    pub files: bool,
    /// Folders may be chosen.
    pub folders: bool,
    pub multiple: bool,
    /// The dialog's message (macOS shows no title on an open panel).
    pub title: Option<String>,
    /// The default button's label ("Open" by default).
    pub button: Option<String>,
    /// The folder it opens in.
    pub default_path: Option<String>,
}

/// The longest label or path a page gives a dialog or a menu item.
const MAX_TEXT: usize = 4096;

impl OpenOptions {
    /// `{"files":bool,"folders":bool,"multiple":bool,"title":s,"button":s,"defaultPath":s}`; None when it is no object.
    pub fn parse(arg: &str) -> Option<OpenOptions> {
        let json = crate::json::parse(arg)?;
        if !matches!(json, crate::json::Json::Object(_)) {
            return None;
        }
        let flag = |k: &str| json.get(k).and_then(|v| v.boolean()).unwrap_or(false);
        let text = |k: &str| json.get(k).and_then(|v| v.str()).filter(|s| !s.is_empty() && s.len() <= MAX_TEXT).map(str::to_owned);
        let (files, folders) = (flag("files"), flag("folders"));
        Some(OpenOptions {
            files: files || !folders,
            folders,
            multiple: flag("multiple"),
            title: text("title"),
            button: text("button"),
            default_path: text("defaultPath"),
        })
    }
}

/// What a page asks of the system's save dialog (`lilyframe.dialog.save`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaveOptions {
    pub title: Option<String>,
    pub button: Option<String>,
    /// The folder it opens in, or a file's path (its folder, its name proposed).
    pub default_path: Option<String>,
}

impl SaveOptions {
    pub fn parse(arg: &str) -> Option<SaveOptions> {
        let o = OpenOptions::parse(arg)?;
        Some(SaveOptions { title: o.title, button: o.button, default_path: o.default_path })
    }
}

/// Whether this system's own file dialogs are here (macOS, Windows; Linux with zenity or kdialog).
pub fn dialogs_available() -> bool {
    #[cfg(any(target_os = "macos", windows))]
    {
        true
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        linux::tool().is_some()
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

/// The system's open dialog, run modally on the main thread: the paths chosen (none when cancelled); None when there is
/// no system dialog here (none installed, not the main thread on macOS).
pub fn open_dialog(options: &OpenOptions) -> Option<Vec<PathBuf>> {
    choose(options, &[])
}

/// `open_dialog` for files of these kinds, as a file input's `accept` names them (`.png`, `image/png`, `image/*`): all kinds
/// when there is none, or one is not known.
pub fn choose(options: &OpenOptions, accept: &[String]) -> Option<Vec<PathBuf>> {
    if unattended() {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        mac::open_dialog(options, accept)
    }
    #[cfg(windows)]
    {
        win::dialog(false, options.clone(), extensions_of(accept))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        linux::dialog(false, options, &extensions_of(accept))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (options, accept);
        None
    }
}

/// The media types of files, by their extensions (Chromium's: net/base/mime_util.cc, and those its systems add).
const MEDIA_TYPES: &[(&str, &str)] = &[
    ("application/epub+zip", "epub"),
    ("application/gzip", "gz tgz"),
    ("application/json", "json"),
    ("application/msword", "doc dot"),
    ("application/pdf", "pdf"),
    ("application/postscript", "ps eps ai"),
    ("application/rtf", "rtf"),
    ("application/vnd.ms-excel", "xls xlt"),
    ("application/vnd.ms-powerpoint", "ppt pot"),
    ("application/vnd.oasis.opendocument.spreadsheet", "ods"),
    ("application/vnd.oasis.opendocument.text", "odt"),
    ("application/vnd.openxmlformats-officedocument.presentationml.presentation", "pptx"),
    ("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "xlsx"),
    ("application/vnd.openxmlformats-officedocument.wordprocessingml.document", "docx"),
    ("application/wasm", "wasm"),
    ("application/xhtml+xml", "xhtml xht xhtm"),
    ("application/zip", "zip"),
    ("audio/aac", "aac"),
    ("audio/flac", "flac"),
    ("audio/midi", "mid midi"),
    ("audio/mpeg", "mp3"),
    ("audio/ogg", "ogg oga opus"),
    ("audio/wav", "wav"),
    ("audio/x-m4a", "m4a"),
    ("font/otf", "otf"),
    ("font/ttf", "ttf"),
    ("font/woff", "woff"),
    ("font/woff2", "woff2"),
    ("image/apng", "apng"),
    ("image/avif", "avif"),
    ("image/bmp", "bmp"),
    ("image/gif", "gif"),
    ("image/heic", "heic"),
    ("image/heif", "heif"),
    ("image/jpeg", "jpg jpeg jfif pjpeg pjp"),
    ("image/png", "png"),
    ("image/svg+xml", "svg svgz"),
    ("image/tiff", "tif tiff"),
    ("image/webp", "webp"),
    ("image/x-icon", "ico"),
    ("text/calendar", "ics"),
    ("text/css", "css"),
    ("text/csv", "csv"),
    ("text/html", "html htm shtml shtm"),
    ("text/javascript", "js mjs"),
    ("text/markdown", "md markdown"),
    ("text/plain", "txt text log"),
    ("text/xml", "xml"),
    ("video/mp4", "mp4 m4v"),
    ("video/mpeg", "mpeg mpg"),
    ("video/ogg", "ogv ogm"),
    ("video/quicktime", "mov qt"),
    ("video/webm", "webm"),
    ("video/x-matroska", "mkv"),
];

/// A file's media type by its name, "" for one not known, as a browser gives a chosen file's.
pub fn media_type_of(path: &Path) -> &'static str {
    let Some(extension) = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()) else { return "" };
    MEDIA_TYPES.iter().find(|(_, all)| all.split(' ').any(|e| e == extension)).map_or("", |(kind, _)| kind)
}

/// The extensions of the files an `accept` names; none when one of its kinds is not known, for all files then.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn extensions_of(accept: &[String]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for kind in accept {
        if let Some(extension) = kind.strip_prefix('.') {
            // (A name of a page's own goes to the system's dialog as a pattern.)
            if !extension.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '+')) {
                return Vec::new();
            }
            all.push(extension.to_owned());
            continue;
        }
        let known = all.len();
        for (name, extensions) in MEDIA_TYPES {
            if name == kind || kind.strip_suffix('*').is_some_and(|of| of.len() > 1 && of.ends_with('/') && name.starts_with(of)) {
                all.extend(extensions.split(' ').map(str::to_owned));
            }
        }
        if all.len() == known {
            return Vec::new();
        }
    }
    all.dedup();
    all
}

/// The system's save dialog: the path chosen (None inside when cancelled); None when there is no system dialog here.
/// `LILYFRAME_DIALOG_ANSWER` answers it, as it does the pages' dialogs.
pub fn save_dialog(options: &SaveOptions) -> Option<Option<PathBuf>> {
    if let Some(answer) = std::env::var_os("LILYFRAME_DIALOG_ANSWER") {
        return Some(std::env::split_paths(&answer).find(|p| !p.as_os_str().is_empty()));
    }
    if unattended() {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        mac::save_dialog(options)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let o = OpenOptions { files: true, folders: false, multiple: false, title: options.title.clone(), button: options.button.clone(), default_path: options.default_path.clone() };
        #[cfg(windows)]
        let chosen = win::dialog(true, o, Vec::new());
        #[cfg(all(unix, not(target_os = "macos")))]
        let chosen = linux::dialog(true, &o, &[]);
        #[cfg(not(any(unix, windows)))]
        let chosen: Option<Vec<PathBuf>> = { let _ = o; None };
        chosen.map(|paths| paths.into_iter().next())
    }
}

/// The buttons of a box on macOS, the first the default, and the one Escape presses: AppKit gives Escape by itself only to a
/// button named Cancel.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, PartialEq)]
struct Buttons<'a> {
    labels: Vec<&'a str>,
    escape: Option<usize>,
}

#[cfg(any(target_os = "macos", test))]
impl<'a> Buttons<'a> {
    /// `ask_to_allow`'s. Escape answers nothing: an answer is kept, and leaving a box is none.
    fn to_allow() -> Buttons<'static> {
        Buttons { labels: vec!["Don\u{2019}t Allow", "Allow", "Not Now"], escape: Some(2) }
    }

    fn allowed(pressed: usize) -> Option<bool> {
        [Some(false), Some(true)].get(pressed).copied().flatten()
    }

    /// A script's box's: Escape cancels.
    fn of_message(m: &'a Message) -> Buttons<'a> {
        Buttons { labels: std::iter::once("OK").chain(m.cancel.as_deref()).collect(), escape: m.cancel.is_some().then_some(1) }
    }
}

/// Asks the user whether to allow something, in a box of the system's own, refused by default: what they answered. None when
/// they left it without an answer, and when nobody was asked: no such box here (Linux without zenity or kdialog, or without a
/// screen), or not the main thread on macOS.
pub fn ask_to_allow(title: &str, text: &str) -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        mac::message(title, text, &Buttons::to_allow(), None).and_then(|(pressed, _)| Buttons::allowed(pressed))
    }
    #[cfg(windows)]
    {
        win::ask_to_allow(title, text)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        linux::ask_to_allow(title, text)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (title, text);
        None
    }
}

/// What a page's script says or asks in a box of the system's (`alert`, `confirm`, `prompt`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// The second button's label, in the page's language: none for a box that only says something.
    pub cancel: Option<String>,
    /// The text proposed in the box's field, for one that has a field.
    pub value: Option<String>,
}

static UNATTENDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Nobody is there to answer a page's box or dialog (a capture, a test, a measure): none is shown from now on, the run would
/// wait for ever.
pub fn leave_unattended() {
    UNATTENDED.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn unattended() -> bool {
    UNATTENDED.load(std::sync::atomic::Ordering::Relaxed)
}

/// A script's box, waited for: what the user typed (empty in a box without a field), None inside when they closed it; None when
/// nobody was asked: nobody there (`leave_unattended`), no such box here (Linux without zenity or kdialog), or not the main
/// thread on macOS. `LILYFRAME_DIALOG_ANSWER` answers it as it does the file dialogs: its text is typed, empty closes the box.
pub fn show_message(m: &Message) -> Option<Option<String>> {
    if let Some(answer) = std::env::var_os("LILYFRAME_DIALOG_ANSWER") {
        let answer = answer.to_string_lossy();
        eprintln!("message {m:?}: answered {answer:?} (LILYFRAME_DIALOG_ANSWER)");
        let typed = if m.value.is_some() { answer.to_string() } else { String::new() };
        return Some((m.cancel.is_none() || !answer.is_empty()).then_some(typed));
    }
    if unattended() {
        return None;
    }
    let m = &Message { title: shortened(&m.title, 1, 100), text: shortened(&m.text, 30, 2000), ..m.clone() };
    #[cfg(target_os = "macos")]
    {
        mac::message(&m.title, &m.text, &Buttons::of_message(m), m.value.as_deref()).map(|(pressed, typed)| (pressed == 0).then_some(typed))
    }
    #[cfg(windows)]
    {
        win::show_message(m)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        linux::show_message(m)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = m;
        None
    }
}

/// A box keeps its buttons on the screen, however long what a page says.
fn shortened(text: &str, lines: usize, letters: usize) -> String {
    let end = text.match_indices('\n').nth(lines - 1).map_or(text.len(), |(at, _)| at);
    let end = text.char_indices().nth(letters).map_or(end, |(at, _)| at.min(end));
    if end < text.len() { format!("{}\u{2026}", &text[..end]) } else { text.to_owned() }
}

/// What the user chose in the system's dialogs since the process started and the page was granted for it (a page with
/// `fs`: a folder outside its folders opened from the dialog), as the system names it: kept for the next FrogLight
/// started on another page of the app (`navigate`, another window), which grants the folders again. A page without
/// `fs` notes nothing: what it was handed is a path, not a grant to carry.
pub fn chosen() -> Vec<PathBuf> {
    CHOSEN.lock().map(|c| c.clone()).unwrap_or_default()
}

/// A path the user chose in a system dialog, kept (`chosen`), and for the app's next start once the host named the app
/// (`remembered::keep_for`).
pub fn note_chosen(path: &Path) {
    if let Ok(mut c) = CHOSEN.lock()
        && !c.iter().any(|p| p == path)
    {
        c.push(path.to_path_buf());
    }
    crate::remembered::remember(path);
}

static CHOSEN: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Shows a file or a folder in the system's file manager, selected (Finder's "Reveal", Explorer's /select, the file
/// manager's folder on Linux). The caller checks the path is the page's to show.
pub fn reveal(path: &Path) -> std::io::Result<()> {
    use std::process::Command;
    if !path.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no such file"));
    }
    #[cfg(target_os = "macos")]
    let child = Command::new("/usr/bin/open").arg("-R").arg(path).spawn()?;
    #[cfg(windows)]
    let child = {
        use std::os::windows::process::CommandExt;
        // Explorer reads its own command line: /select,"<path>" (a path holds no double quote on Windows).
        Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", crate::grants::display(path))).spawn()?
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let child = Command::new("xdg-open").arg(if path.is_dir() { path } else { path.parent().unwrap_or(path) }).spawn()?;
    // (Reaped off the loop: `open -R` ends at once, Explorer stays.)
    let mut child = child;
    std::thread::spawn(move || drop(child.wait()));
    Ok(())
}

/// What a double click on a window's title bar does, as the user set it (macOS: Desktop & Dock, "Double-click a window's
/// title bar to"): zoom, minimise or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleDoubleClick {
    Zoom,
    Minimize,
    Nothing,
}

/// The user's title bar double click (zoom where the system says nothing).
pub fn title_double_click() -> TitleDoubleClick {
    #[cfg(target_os = "macos")]
    {
        match mac::default_string("AppleActionOnDoubleClick").as_deref() {
            Some("Minimize") => TitleDoubleClick::Minimize,
            Some("None") => TitleDoubleClick::Nothing,
            Some(_) => TitleDoubleClick::Zoom,
            None if mac::default_bool("AppleMiniaturizeOnDoubleClick") => TitleDoubleClick::Minimize,
            None => TitleDoubleClick::Zoom,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        TitleDoubleClick::Zoom
    }
}

/// How far apart two clicks are a double click, in seconds (the system's setting; 0.5 where it says none).
pub fn double_click_seconds() -> f64 {
    #[cfg(target_os = "macos")]
    {
        mac::double_click_interval().filter(|s| *s > 0.0 && *s < 5.0).unwrap_or(0.5)
    }
    #[cfg(not(target_os = "macos"))]
    {
        0.5
    }
}

/// Whether the system has a menu bar for the app (macOS).
pub fn menu_available() -> bool {
    cfg!(target_os = "macos")
}

/// Whether the page may set the app's menu (`lilyframe.menu`): an app's window (FrogLight's `--app`), never a page
/// browsed to.
pub fn page_menus() -> bool {
    PAGE_MENUS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn allow_page_menus(allowed: bool) {
    PAGE_MENUS.store(allowed, std::sync::atomic::Ordering::Relaxed);
}

static PAGE_MENUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The menu every app's window gets until its page gives its own: Electron's default menu on macOS.
pub const DEFAULT_MENU: &str =
    r#"[{"role":"appMenu"},{"role":"fileMenu"},{"role":"editMenu"},{"role":"viewMenu"},{"role":"windowMenu"},{"role":"help"}]"#;

/// The app's name in its menu ("About VsCompiled", "Quit VsCompiled"), the system's menu bar showing the process's.
pub fn set_app_name(name: &str) {
    if let Ok(mut n) = APP_NAME.lock() {
        *n = crate::app_window::window_title(name).chars().take(64).collect();
    }
}

fn app_name() -> String {
    APP_NAME.lock().ok().map(|n| n.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "FrogLight".into())
}

static APP_NAME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The menu bar from a template (JSON, Electron's shape): put in place now on the main thread, else at the host's next
/// `apply_pending_menu`. Err says what is wrong with the template (nothing changes then).
pub fn set_menu(template: &str) -> Result<(), String> {
    let items = parse_template(template)?;
    #[cfg(target_os = "macos")]
    {
        if mac::on_main_thread() {
            mac::set_menu(&items, &app_name());
        } else if let Ok(mut p) = PENDING.lock() {
            *p = Some(items);
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = items;
        Err("no menu bar on this system".into())
    }
}

/// A template set from another thread, put in place (the host calls it on the main thread at each frame).
pub fn apply_pending_menu() {
    #[cfg(target_os = "macos")]
    if let Some(items) = PENDING.lock().ok().and_then(|mut p| p.take()) {
        mac::set_menu(&items, &app_name());
    }
}

#[cfg(target_os = "macos")]
static PENDING: std::sync::Mutex<Option<Vec<MenuItem>>> = std::sync::Mutex::new(None);

/// Whether an item of the page's was chosen in the menu bar and the page has not been told yet (the host draws a frame).
pub fn clicks_pending() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::clicks_pending()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// The page's items chosen from the menu bar since the last call (their `id`s), in order.
pub fn take_clicks() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        mac::take_clicks()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

/// The menu bar as the system has it, one item a line (submenus indented, `---` a separator, the item's key after a
/// tab, `(off)` when it is disabled): for checking it without a person (FrogLight's `FROGLIGHT_TRACE_MENU`). Empty off
/// macOS. On the main thread.
pub fn menu_outline() -> String {
    #[cfg(target_os = "macos")]
    {
        mac::menu_outline()
    }
    #[cfg(not(target_os = "macos"))]
    {
        String::new()
    }
}

/// Chooses the menu bar's item at this path of titles, `>` between them (`File>Open...`), as a click on it would (its
/// action, its validation first): for checking a menu without a person (FrogLight's `--menu`). False when there is no
/// such item, it is disabled, or off macOS. On the main thread.
pub fn choose_menu_item(path: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::choose_menu_item(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// One item of a menu template (Electron's MenuItemConstructorOptions, the part a menu bar shows).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub role: Option<String>,
    pub kind: ItemKind,
    pub accelerator: Option<Accelerator>,
    pub id: Option<String>,
    pub enabled: bool,
    pub checked: bool,
    pub register_accelerator: bool,
    pub submenu: Vec<MenuItem>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemKind {
    #[default]
    Normal,
    Separator,
    Checkbox,
    Radio,
    Submenu,
}

/// A key and its modifiers, as a menu item shows and answers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accelerator {
    /// The key: a character (lower case), or a named key (`F5`, `Up`, `Enter`...).
    pub key: String,
    pub command: bool,
    pub control: bool,
    pub option: bool,
    pub shift: bool,
}

/// The most items a template has (all its menus), and how deep its submenus go.
const MAX_ITEMS: usize = 4096;
const MAX_DEPTH: u32 = 8;

/// A template's items; Err names what is wrong.
pub fn parse_template(text: &str) -> Result<Vec<MenuItem>, String> {
    let json = crate::json::parse_limited(text, 2 * MAX_DEPTH + 4).ok_or("the menu is no JSON (or nests too deep)")?;
    let mut count = 0;
    let items = parse_items(&json, 0, &mut count)?;
    if items.is_empty() {
        return Err("the menu has no item".into());
    }
    Ok(items)
}

fn parse_items(json: &crate::json::Json, depth: u32, count: &mut usize) -> Result<Vec<MenuItem>, String> {
    if !matches!(json, crate::json::Json::Array(_)) {
        return Err("a menu is an array of items".into());
    }
    if depth > MAX_DEPTH {
        return Err("the menu's submenus nest too deep".into());
    }
    let mut out = Vec::new();
    for item in json.array() {
        *count += 1;
        if *count > MAX_ITEMS {
            return Err(format!("the menu has over {MAX_ITEMS} items"));
        }
        if !matches!(item, crate::json::Json::Object(_)) {
            return Err("a menu item is an object".into());
        }
        if item.get("visible").and_then(|v| v.boolean()) == Some(false) {
            continue;
        }
        let text = |k: &str| item.get(k).and_then(|v| v.str()).map(|s| s.chars().take(MAX_TEXT).collect::<String>());
        let submenu = match item.get("submenu") {
            Some(s) => parse_items(s, depth + 1, count)?,
            None => Vec::new(),
        };
        let kind = match text("type").as_deref() {
            Some("separator") => ItemKind::Separator,
            Some("checkbox") => ItemKind::Checkbox,
            Some("radio") => ItemKind::Radio,
            Some("submenu") => ItemKind::Submenu,
            _ if !submenu.is_empty() => ItemKind::Submenu,
            _ => ItemKind::Normal,
        };
        out.push(MenuItem {
            label: crate::app_window::window_title(&text("label").unwrap_or_default()),
            role: text("role").map(|r| r.to_ascii_lowercase()),
            kind,
            accelerator: text("accelerator").and_then(|a| parse_accelerator(&a)),
            id: text("id").filter(|i| !i.is_empty()),
            enabled: item.get("enabled").and_then(|v| v.boolean()).unwrap_or(true),
            checked: item.get("checked").and_then(|v| v.boolean()).unwrap_or(false),
            register_accelerator: item.get("registerAccelerator").and_then(|v| v.boolean()).unwrap_or(true),
            submenu,
        });
    }
    Ok(out)
}

/// An accelerator as Electron writes it (`CmdOrCtrl+Shift+N`, `Alt+Cmd+I`, `F5`, `Ctrl+\``, `Cmd+Plus`): None when it
/// names no key.
pub fn parse_accelerator(text: &str) -> Option<Accelerator> {
    let mut a = Accelerator::default();
    // "Cmd++" (a plus as the key) as Electron reads it.
    let text = text.trim();
    let (mods, key) = match text.strip_suffix("++") {
        Some(rest) => (rest, "+"),
        None => match text.rsplit_once('+') {
            Some((m, k)) => (m, k),
            None => ("", text),
        },
    };
    for m in mods.split('+').map(str::trim).filter(|m| !m.is_empty()) {
        match m.to_ascii_lowercase().as_str() {
            "command" | "cmd" | "commandorcontrol" | "cmdorctrl" | "super" | "meta" => a.command = true,
            "control" | "ctrl" => a.control = true,
            "alt" | "option" | "altgr" => a.option = true,
            "shift" => a.shift = true,
            _ => return None,
        }
    }
    let key = key.trim();
    let lower = key.to_ascii_lowercase();
    a.key = match lower.as_str() {
        "" => return None,
        "plus" => "+".into(),
        "space" => " ".into(),
        "tab" | "backspace" | "delete" | "insert" | "return" | "enter" | "esc" | "escape" | "up" | "down" | "left" | "right"
        | "home" | "end" | "pageup" | "pagedown" => lower,
        f if f.len() >= 2 && f.starts_with('f') && f[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => lower,
        _ if key.chars().count() == 1 => lower,
        _ => return None,
    };
    Some(a)
}

/// The keys of a menu's items where no system hears them for it (off macOS): each item's id, its key (GLFW's, by the
/// character it is on the user's keyboard, `keyboard::shortcut_key`) and its modifiers.
#[derive(Debug, Default)]
pub struct MenuKeys(Vec<(String, i32, i32)>);

impl MenuKeys {
    /// Those of `template` (`parse_template`'s): of the items that say their key, and of the roles that have one of their
    /// own there. (The editing roles' are the page's already; the digits' and the zoom's signs too, which an app's
    /// page hears by their place.)
    pub fn of(template: &str) -> Result<MenuKeys, String> {
        fn add(items: &[MenuItem], to: &mut Vec<(String, i32, i32)>) {
            for item in items {
                add(&item.submenu, to);
                let own = match item.role.as_deref() {
                    Some("togglefullscreen") => parse_accelerator("F11"),
                    Some("close") => parse_accelerator("Ctrl+W"),
                    Some(_) => continue,
                    None => None,
                };
                if let (Some(id), Some(a), true, true) = (&item.id, item.accelerator.clone().or(own), item.enabled, item.register_accelerator)
                    && let Some((key, mods)) = key_of(&a)
                {
                    to.push((id.clone(), key, mods));
                }
            }
        }
        let mut all = Vec::new();
        add(&parse_template(template)?, &mut all);
        Ok(MenuKeys(all))
    }

    /// The item of a key pressed (`mods` GLFW's).
    pub fn item(&self, key: i32, mods: i32) -> Option<&str> {
        use crate::input::keys::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_SUPER};
        let mods = mods & (MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_SUPER);
        let key = crate::keyboard::shortcut_key(key, mods);
        self.0.iter().find(|m| (m.1, m.2) == (key, mods)).map(|m| &*m.0)
    }
}

/// An accelerator as GLFW's key and modifiers, Command being Control there; None for one a page hears itself.
fn key_of(a: &Accelerator) -> Option<(i32, i32)> {
    use crate::input::keys::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
    let key = match a.key.as_str() {
        "enter" | "return" => 257,
        "tab" => 258,
        "backspace" => 259,
        "insert" => 260,
        "delete" => 261,
        "right" => 262,
        "left" => 263,
        "down" => 264,
        "up" => 265,
        "pageup" => 266,
        "pagedown" => 267,
        "home" => 268,
        "end" => 269,
        "," => 44,
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_lowercase() => i32::from(k.as_bytes()[0].to_ascii_uppercase()),
        k => 289 + k.strip_prefix('f').filter(|n| !n.is_empty())?.parse::<i32>().ok().filter(|n| (1..=24).contains(n))?,
    };
    let bit = |on: bool, bit: i32| if on { bit } else { 0 };
    let mods = bit(a.command || a.control, MOD_CONTROL) | bit(a.option, MOD_ALT) | bit(a.shift, MOD_SHIFT);
    // (A letter alone is what the user types.)
    (mods & (MOD_CONTROL | MOD_ALT) != 0 || key >= 290).then_some((key, mods))
}

#[cfg(windows)]
mod win {
    //! The Common Item Dialog (IFileOpenDialog, IFileSaveDialog), through COM's vtables (as decode.rs calls WIC): in the
    //! window's thread's single-threaded apartment, owned by the active window (modal to it); where that thread is in
    //! the multithreaded apartment (the dialog needs a single-threaded one), on a thread of its own, owned by no window.

    use super::OpenOptions;
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    const CLSID_FILE_OPEN_DIALOG: Guid = Guid(0xDC1C_5A9C, 0xE88A, 0x4DDE, [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7]);
    const IID_IFILE_OPEN_DIALOG: Guid = Guid(0xD57C_7288, 0xD4AD, 0x4768, [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60]);
    const CLSID_FILE_SAVE_DIALOG: Guid = Guid(0xC0B4_E2F3, 0xBA21, 0x4773, [0x8D, 0xBA, 0x33, 0x5E, 0xC9, 0x46, 0xEB, 0x8B]);
    const IID_IFILE_SAVE_DIALOG: Guid = Guid(0x84BC_CD23, 0x5FDE, 0x4CDB, [0xAE, 0xA4, 0xAF, 0x64, 0xB8, 0x3D, 0x78, 0xAB]);
    const IID_ISHELL_ITEM: Guid = Guid(0x4382_6D1E, 0xE718, 0x42EE, [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE]);

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106_u32 as i32;
    const CLSCTX_INPROC_SERVER: u32 = 1;
    const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
    const FOS_OVERWRITEPROMPT: u32 = 0x2;
    const FOS_PICKFOLDERS: u32 = 0x20;
    const FOS_FORCEFILESYSTEM: u32 = 0x40;
    const FOS_ALLOWMULTISELECT: u32 = 0x200;
    const FOS_PATHMUSTEXIST: u32 = 0x800;
    const FOS_FILEMUSTEXIST: u32 = 0x1000;

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, model: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, context: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
        fn CoTaskMemFree(p: *mut c_void);
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHCreateItemFromParsingName(path: *const u16, context: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetActiveWindow() -> *mut c_void;
    }

    type GetFlags = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type SetFlags = unsafe extern "system" fn(*mut c_void, u32) -> i32;
    type SetText = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
    /// A COMDLG_FILTERSPEC: the kinds' name, then their patterns.
    type SetFileTypes = unsafe extern "system" fn(*mut c_void, u32, *const [*const u16; 2]) -> i32;
    type SetItem = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    type Show = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    type GetItem = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    type DisplayName = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;
    type Count = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type ItemAt = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;

    /// A COM object owned (released when dropped).
    struct Com(*mut c_void);
    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: IUnknown::Release of an object this holds one reference to.
                unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(self.0, 2)(self.0) };
            }
        }
    }

    /// The method at `index` of a COM object's vtable, as the type `F` its interface gives it.
    unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
        // SAFETY: the caller names a method its interface has at that index, of that type.
        unsafe {
            let vtable = *(object as *const *const *const c_void);
            std::mem::transmute_copy(&*vtable.add(index))
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// A yes-or-no box, No by default. None when it could not be shown.
    pub fn ask_to_allow(title: &str, text: &str) -> Option<bool> {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(window: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        const MB_YESNO: u32 = 0x4;
        const MB_ICONWARNING: u32 = 0x30;
        const MB_DEFBUTTON2: u32 = 0x100;
        const MB_SETFOREGROUND: u32 = 0x10000;
        const IDYES: i32 = 6;
        const IDNO: i32 = 7;
        let (t, c) = (wide(text), wide(title));
        // SAFETY: two NUL-terminated strings alive through the call; no owner window.
        match unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND) } {
            IDYES => Some(true),
            IDNO => Some(false),
            _ => None,
        }
    }

    /// A script's box: MessageBoxW's, or its own dialog for one with a field. The window it is about waits behind it.
    pub fn show_message(m: &super::Message) -> Option<Option<String>> {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(window: *mut c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
            fn GetActiveWindow() -> *mut c_void;
            fn DialogBoxIndirectParamW(program: *mut c_void, template: *const u32, window: *mut c_void, procedure: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize, param: isize) -> isize;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        }
        const MB_OKCANCEL: u32 = 0x1;
        const MB_TASKMODAL: u32 = 0x2000;
        const MB_SETFOREGROUND: u32 = 0x10000;
        // SAFETY: this thread's own active window, or none.
        let window = unsafe { GetActiveWindow() };
        if let Some(value) = &m.value {
            let template = super::prompt_dialog::template(m);
            let mut field = wide(value);
            // SAFETY: the template and what the field holds live through the call, which ends with the dialog.
            let ended = unsafe { DialogBoxIndirectParamW(GetModuleHandleW(std::ptr::null()), template.as_ptr(), window, prompt_procedure, &mut field as *mut Vec<u16> as isize) };
            return match ended {
                1 => Some(Some(String::from_utf16_lossy(&field))),
                2 => Some(None),
                _ => None,
            };
        }
        let (t, c) = (wide(&m.text), wide(&m.title));
        let kind = if m.cancel.is_some() { MB_OKCANCEL } else { 0 } | if window.is_null() { MB_TASKMODAL } else { 0 } | MB_SETFOREGROUND;
        // SAFETY: two NUL-terminated strings alive through the call.
        match unsafe { MessageBoxW(window, t.as_ptr(), c.as_ptr(), kind) } {
            1 => Some(Some(String::new())),
            2 => Some(None),
            _ => None,
        }
    }

    /// The dialog of `prompt`: its parameter is the field's text (a `Vec<u16>`), read back as the user agrees.
    unsafe extern "system" fn prompt_procedure(dialog: *mut c_void, message: u32, w: usize, l: isize) -> isize {
        use super::prompt_dialog::{CANCEL, FIELD, OK};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
            fn GetWindowLongPtrW(window: *mut c_void, index: i32) -> isize;
            fn GetDlgItem(dialog: *mut c_void, id: i32) -> *mut c_void;
            fn SetWindowTextW(window: *mut c_void, text: *const u16) -> i32;
            fn GetWindowTextLengthW(window: *mut c_void) -> i32;
            fn GetWindowTextW(window: *mut c_void, text: *mut u16, room: i32) -> i32;
            fn SendMessageW(window: *mut c_void, message: u32, w: usize, l: isize) -> isize;
            fn SetFocus(window: *mut c_void) -> *mut c_void;
            fn EndDialog(dialog: *mut c_void, result: isize) -> i32;
        }
        const WM_INITDIALOG: u32 = 0x110;
        const WM_COMMAND: u32 = 0x111;
        const EM_SETSEL: u32 = 0xB1;
        const GWLP_USERDATA: i32 = -21;
        // SAFETY: called by DialogBoxIndirectParamW alone, on its thread, while its parameter lives.
        unsafe {
            let field = GetDlgItem(dialog, FIELD as i32);
            match message {
                WM_INITDIALOG => {
                    SetWindowLongPtrW(dialog, GWLP_USERDATA, l);
                    SetWindowTextW(field, (*(l as *const Vec<u16>)).as_ptr());
                    SendMessageW(field, EM_SETSEL, 0, -1);
                    SetFocus(field);
                    // (The focus is set: not the dialog's first item.)
                    0
                }
                WM_COMMAND if [OK, CANCEL].contains(&(w as u16)) => {
                    let value = GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Vec<u16>;
                    if w as u16 == OK && !value.is_null() {
                        let mut typed = vec![0u16; GetWindowTextLengthW(field).max(0) as usize + 1];
                        let n = GetWindowTextW(field, typed.as_mut_ptr(), typed.len() as i32);
                        typed.truncate(n.max(0) as usize);
                        *value = typed;
                    }
                    EndDialog(dialog, w as u16 as isize);
                    1
                }
                _ => 0,
            }
        }
    }

    /// The dialog in a single-threaded apartment: this thread's, else a thread of its own.
    pub fn dialog(save: bool, o: OpenOptions, extensions: Vec<String>) -> Option<Vec<PathBuf>> {
        // SAFETY: COM entered here and left here when this entered it.
        let entered = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if entered >= 0 {
            let chosen = unsafe { show(save, &o, &extensions, GetActiveWindow()) };
            unsafe { CoUninitialize() };
            return chosen;
        }
        if entered != RPC_E_CHANGED_MODE {
            return None;
        }
        std::thread::spawn(move || {
            // SAFETY: as above, on this thread.
            if unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) } < 0 {
                return None;
            }
            let chosen = unsafe { show(save, &o, &extensions, std::ptr::null_mut()) };
            unsafe { CoUninitialize() };
            chosen
        })
        .join()
        .ok()
        .flatten()
    }

    /// The dialog shown: what the user chose (none when cancelled); None when it could not be made.
    unsafe fn show(save: bool, o: &OpenOptions, extensions: &[String], owner: *mut c_void) -> Option<Vec<PathBuf>> {
        // SAFETY: IFileDialog's methods by their vtable order (IUnknown 0-2, IModalWindow::Show 3, IFileDialog 4-26:
        // SetFileTypes 4, GetOptions 10, SetOptions 9, SetFolder 12, SetFileName 15, SetTitle 17, SetOkButtonLabel 18, GetResult 20;
        // IFileOpenDialog::GetResults 27), IShellItem::GetDisplayName 5, IShellItemArray::GetCount 7 and GetItemAt 8.
        unsafe {
            let (clsid, iid) = if save { (&CLSID_FILE_SAVE_DIALOG, &IID_IFILE_SAVE_DIALOG) } else { (&CLSID_FILE_OPEN_DIALOG, &IID_IFILE_OPEN_DIALOG) };
            let mut made = std::ptr::null_mut();
            if CoCreateInstance(clsid, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, iid, &mut made) < 0 || made.is_null() {
                return None;
            }
            let dialog = Com(made);
            let d = dialog.0;
            let mut flags = 0u32;
            method::<GetFlags>(d, 10)(d, &mut flags);
            flags |= FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
            if save {
                flags |= FOS_OVERWRITEPROMPT;
            } else {
                // (Windows picks folders or files, not both: folders when they are asked.)
                flags |= if o.folders { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST };
                if o.multiple {
                    flags |= FOS_ALLOWMULTISELECT;
                }
            }
            method::<SetFlags>(d, 9)(d, flags);
            if !extensions.is_empty() && !o.folders {
                let patterns = wide(&extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"));
                let all = wide("*.*");
                let kinds = [[patterns.as_ptr(); 2], [all.as_ptr(); 2]];
                method::<SetFileTypes>(d, 4)(d, kinds.len() as u32, kinds.as_ptr());
            }
            if let Some(t) = &o.title {
                method::<SetText>(d, 17)(d, wide(t).as_ptr());
            }
            if let Some(b) = &o.button {
                method::<SetText>(d, 18)(d, wide(b).as_ptr());
            }
            if let Some(default) = &o.default_path {
                let path = Path::new(default);
                let (folder, name) = if save && !path.is_dir() { (path.parent(), path.file_name()) } else { (Some(path), None) };
                if let Some(folder) = folder.filter(|f| f.is_dir()) {
                    let mut item = std::ptr::null_mut();
                    if SHCreateItemFromParsingName(wide(&folder.to_string_lossy()).as_ptr(), std::ptr::null_mut(), &IID_ISHELL_ITEM, &mut item) >= 0 {
                        let item = Com(item);
                        method::<SetItem>(d, 12)(d, item.0);
                    }
                }
                if let Some(name) = name {
                    method::<SetText>(d, 15)(d, wide(&name.to_string_lossy()).as_ptr());
                }
            }
            // (Cancelled: ERROR_CANCELLED as an HRESULT; a failure is a dialog that chose nothing too.)
            if method::<Show>(d, 3)(d, owner) < 0 {
                return Some(Vec::new());
            }
            let path_of = |item: *mut c_void| -> Option<PathBuf> {
                let mut name: *mut u16 = std::ptr::null_mut();
                if method::<DisplayName>(item, 5)(item, SIGDN_FILESYSPATH, &mut name) < 0 || name.is_null() {
                    return None;
                }
                let mut length = 0;
                while *name.add(length) != 0 {
                    length += 1;
                }
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, length));
                CoTaskMemFree(name.cast());
                Some(PathBuf::from(text))
            };
            if save || !o.multiple {
                let mut item = std::ptr::null_mut();
                if method::<GetItem>(d, 20)(d, &mut item) < 0 {
                    return Some(Vec::new());
                }
                let item = Com(item);
                return Some(path_of(item.0).into_iter().collect());
            }
            let mut items = std::ptr::null_mut();
            if method::<GetItem>(d, 27)(d, &mut items) < 0 {
                return Some(Vec::new());
            }
            let items = Com(items);
            let mut count = 0u32;
            method::<Count>(items.0, 7)(items.0, &mut count);
            let mut out = Vec::new();
            for i in 0..count {
                let mut item = std::ptr::null_mut();
                if method::<ItemAt>(items.0, 8)(items.0, i, &mut item) >= 0 {
                    let item = Com(item);
                    out.extend(path_of(item.0));
                }
            }
            Some(out)
        }
    }
}

/// The dialog of a script's `prompt` on Windows, whose own box has no field: a DLGTEMPLATE and its items (the text, the field,
/// the two buttons), in the dialog's units (a quarter of a letter across, an eighth of a line down).
#[cfg(any(windows, test))]
#[cfg_attr(all(test, not(windows)), allow(dead_code))]
mod prompt_dialog {
    use super::Message;

    pub const FIELD: u16 = 100;
    pub const OK: u16 = 1;
    pub const CANCEL: u16 = 2;
    const WIDTH: i16 = 240;
    const MARGIN: i16 = 9;

    struct Words(Vec<u16>);
    impl Words {
        fn long(&mut self, v: u32) {
            self.0.extend([v as u16, (v >> 16) as u16]);
        }
        fn text(&mut self, s: &str) {
            self.0.extend(s.encode_utf16().filter(|&u| u != 0).chain(Some(0)));
        }
        fn place(&mut self, place: [i16; 4]) {
            self.0.extend(place.map(|v| v as u16));
        }
        /// Each item starts at a multiple of four bytes.
        fn item(&mut self, class: u16, id: u16, style: u32, place: [i16; 4], text: &str) {
            const WS_CHILD_VISIBLE: u32 = 0x5000_0000;
            if self.0.len() % 2 == 1 {
                self.0.push(0);
            }
            self.long(WS_CHILD_VISIBLE | style);
            self.long(0);
            self.place(place);
            self.0.extend([id, 0xFFFF, class]);
            self.text(text);
            self.0.push(0);
        }
    }

    pub fn template(m: &Message) -> Vec<u32> {
        const BUTTON: u16 = 0x80;
        const EDIT: u16 = 0x81;
        const STATIC: u16 = 0x82;
        const WS_TABSTOP: u32 = 0x1_0000;
        const WS_BORDER: u32 = 0x80_0000;
        const ES_AUTOHSCROLL: u32 = 0x80;
        const SS_NOPREFIX: u32 = 0x80;
        const BS_DEFPUSHBUTTON: u32 = 1;
        // WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_CENTER | DS_SETFOREGROUND | DS_MODALFRAME | DS_SETFONT
        const STYLE: u32 = 0x80C8_0AC0;
        let inside = WIDTH - 2 * MARGIN;
        let lines: usize = m.text.split('\n').map(|l| l.chars().count().div_ceil(50).max(1)).sum();
        let text = lines as i16 * 9;
        let field = MARGIN + text + 4;
        let buttons = field + 14 + 9;
        let mut w = Words(Vec::new());
        w.long(STYLE);
        w.long(0);
        w.0.push(4);
        w.place([0, 0, WIDTH, buttons + 14 + MARGIN]);
        // No menu, the dialogs' own class, its title, its font.
        w.0.extend([0, 0]);
        w.text(&m.title);
        w.0.push(9);
        w.text("Segoe UI");
        w.item(STATIC, 0xFFFF, SS_NOPREFIX, [MARGIN, MARGIN, inside, text], &m.text);
        w.item(EDIT, FIELD, WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL, [MARGIN, field, inside, 14], "");
        w.item(BUTTON, OK, WS_TABSTOP | BS_DEFPUSHBUTTON, [WIDTH - MARGIN - 104, buttons, 50, 14], "OK");
        w.item(BUTTON, CANCEL, WS_TABSTOP, [WIDTH - MARGIN - 50, buttons, 50, 14], m.cancel.as_deref().unwrap_or("Cancel"));
        w.0.chunks(2).map(|pair| pair[0] as u32 | (pair.get(1).copied().unwrap_or(0) as u32) << 16).collect()
    }
}

// (Compiled in tests everywhere: type-checked on a Mac too.)
#[cfg(any(all(unix, not(target_os = "macos")), test))]
#[cfg_attr(test, allow(dead_code))]
mod linux {
    //! The desktop's own dialog through the program it gives for it: zenity (GNOME's, and most desktops have it), else
    //! kdialog (KDE's), started with its arguments (no shell), waited for.

    use super::{Message, OpenOptions};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    pub fn tool() -> Option<&'static str> {
        let path = std::env::var_os("PATH")?;
        ["zenity", "kdialog"].into_iter().find(|t| std::env::split_paths(&path).any(|d| d.join(t).is_file()))
    }

    /// How a box closed without a button ends, for zenity told so (its own way is 1, as its cancel button's); kdialog's
    /// third button, which Escape presses there, ends so by itself.
    pub const LEFT: i32 = 2;

    /// The arguments of a yes-or-no box, No by default.
    pub fn allow_arguments(tool: &str, title: &str, text: &str) -> Vec<String> {
        let words: &[&str] = if tool == "zenity" {
            &["--question", "--no-markup", "--default-cancel", "--icon-name=dialog-warning", "--ok-label=Allow", "--cancel-label=Don\u{2019}t Allow"]
        } else {
            &["--yes-label", "Allow", "--no-label", "Don\u{2019}t Allow", "--cancel-label", "Not Now"]
        };
        let mut all: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        all.extend(if tool == "zenity" { vec![format!("--title={title}"), format!("--text={text}")] } else { vec!["--title".into(), title.into(), "--warningyesnocancel".into(), text.into()] });
        all
    }

    /// What a box's end says: 0 is yes and 1 is no; but a tool that could not reach the screen ends with 1 too, and says so.
    /// Any other end (`LEFT`, killed, another failure) is nobody's answer.
    pub fn allowed(code: Option<i32>, complaint: &str) -> Option<bool> {
        match code {
            Some(0) => Some(true),
            Some(1) if !complaint.to_ascii_lowercase().contains("display") => Some(false),
            _ => None,
        }
    }

    pub fn allow_command(tool: &str, title: &str, text: &str) -> Command {
        let mut c = Command::new(tool);
        c.args(allow_arguments(tool, title, text)).env("ZENITY_ESC", LEFT.to_string());
        c
    }

    pub fn ask_to_allow(title: &str, text: &str) -> Option<bool> {
        let out = on_screen(allow_command(tool()?, title, text))?;
        allowed(out.status.code(), &String::from_utf8_lossy(&out.stderr))
    }

    /// The patterns of these extensions, in small letters and capitals: the desktops' dialogs tell them apart.
    pub fn patterns(extensions: &[String]) -> String {
        extensions.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())]).collect::<Vec<_>>().join(" ")
    }

    /// The arguments of a script's box.
    pub fn message_arguments(tool: &str, m: &Message) -> Vec<String> {
        let zenity = tool == "zenity";
        // (zenity reads `\n` and the like in what it shows.)
        let text = if zenity { m.text.replace('\\', "\\\\") } else { m.text.clone() };
        let mut all: Vec<String> = Vec::new();
        if zenity {
            all.push(if m.value.is_some() { "--entry" } else if m.cancel.is_some() { "--question" } else { "--info" }.into());
            all.extend(m.value.is_none().then(|| "--no-markup".into()));
            all.extend([format!("--title={}", m.title), format!("--text={text}"), "--ok-label=OK".into()]);
            all.extend(m.cancel.as_ref().map(|c| format!("--cancel-label={c}")));
            all.extend(m.value.as_ref().map(|v| format!("--entry-text={v}")));
        } else {
            all.extend(["--title".into(), m.title.clone()]);
            match (&m.value, &m.cancel) {
                (Some(value), _) => all.extend(["--inputbox".into(), text, value.clone()]),
                (None, Some(cancel)) => all.extend(["--yes-label".into(), "OK".into(), "--no-label".into(), cancel.clone(), "--yesno".into(), text]),
                (None, None) => all.extend(["--msgbox".into(), text]),
            }
        }
        all
    }

    pub fn show_message(m: &Message) -> Option<Option<String>> {
        let tool = tool()?;
        let mut c = Command::new(tool);
        c.args(message_arguments(tool, m));
        let out = on_screen(c)?;
        let agreed = allowed(out.status.code(), &String::from_utf8_lossy(&out.stderr))?;
        // (The line ends with a new line of the tool's.)
        Some(agreed.then(|| String::from_utf8_lossy(&out.stdout).trim_end_matches('\n').to_owned()))
    }

    /// The tool run; None without a screen.
    fn on_screen(mut tool: Command) -> Option<std::process::Output> {
        if !["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty())) {
            return None;
        }
        tool.output().ok()
    }

    pub fn dialog(save: bool, o: &OpenOptions, extensions: &[String]) -> Option<Vec<PathBuf>> {
        let tool = tool()?;
        let kinds = patterns(extensions);
        let mut c = Command::new(tool);
        let default = o.default_path.as_deref().map(Path::new);
        if tool == "zenity" {
            c.arg("--file-selection");
            if save {
                c.arg("--save");
            } else {
                if o.folders {
                    c.arg("--directory");
                }
                // (A newline between the paths: a file's name can hold a '|', zenity's own separator, not a newline.)
                if o.multiple {
                    c.args(["--multiple", "--separator=\n"]);
                }
                if !kinds.is_empty() {
                    c.args([format!("--file-filter={kinds}"), "--file-filter=*".into()]);
                }
            }
            if let Some(t) = &o.title {
                c.arg(format!("--title={t}"));
            }
            // (A folder's name ends with its separator: zenity opens in it rather than proposing its name.)
            if let Some(d) = default {
                c.arg(format!("--filename={}{}", d.display(), if d.is_dir() { "/" } else { "" }));
            }
        } else {
            // (The options first: the dialog's own takes the folder it opens in as its argument.)
            if let Some(t) = &o.title {
                c.args(["--title", t]);
            }
            if o.multiple && !save && !o.folders {
                c.args(["--multiple", "--separate-output"]);
            }
            c.arg(if save { "--getsavefilename" } else if o.folders { "--getexistingdirectory" } else { "--getopenfilename" });
            c.arg(default.map(|d| d.as_os_str().to_owned()).unwrap_or_else(|| ".".into()));
            if !kinds.is_empty() && !save && !o.folders {
                c.arg(kinds);
            }
        }
        let out = c.output().ok()?;
        // (Cancelled: status 1.)
        if !out.status.success() {
            return Some(Vec::new());
        }
        Some(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect())
    }
}

#[cfg(target_os = "macos")]
#[allow(unused_unsafe)] // (msg! nests: a call's arguments are calls)
mod mac {
    //! AppKit through the Objective-C runtime. Every call here is on the main thread (`on_main_thread` checked by the
    //! callers), inside an autorelease pool.

    use super::{Accelerator, Buttons, ItemKind, MenuItem, OpenOptions, SaveOptions};
    use std::ffi::{CStr, c_char, c_void};
    use std::path::PathBuf;
    use std::sync::Mutex;

    type Id = *mut c_void;
    type Sel = *mut c_void;

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
        fn class_addMethod(class: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
        fn objc_registerClassPair(class: Id);
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }

    unsafe extern "C" {
        fn pthread_main_np() -> i32;
    }

    /// `[obj sel args…]` with the argument and result types given: objc_msgSend called as the method's own type, as
    /// arm64 requires (no variadic call).
    macro_rules! msg {
        ($ret:ty; $obj:expr, $sel:literal $(, $arg:expr => $t:ty)*) => {{
            let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $ret =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            unsafe { f($obj, sel_registerName(concat!($sel, "\0").as_ptr().cast()) $(, $arg)*) }
        }};
    }

    macro_rules! class {
        ($name:literal) => {
            unsafe { objc_getClass(concat!($name, "\0").as_ptr().cast()) }
        };
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    struct Pool(*mut c_void);
    impl Pool {
        fn new() -> Pool {
            Pool(unsafe { objc_autoreleasePoolPush() })
        }
    }
    impl Drop for Pool {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0) }
        }
    }

    pub fn on_main_thread() -> bool {
        unsafe { pthread_main_np() != 0 }
    }

    /// An autoreleased NSString.
    fn ns_string(s: &str) -> Id {
        let alloc = msg![Id; class!("NSString"), "alloc"];
        let s = msg![Id; alloc, "initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4usize => usize];
        msg![Id; s, "autorelease"]
    }

    fn rust_string(ns: Id) -> Option<String> {
        if ns.is_null() {
            return None;
        }
        let p = msg![*const c_char; ns, "UTF8String"];
        (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }

    fn app() -> Id {
        msg![Id; class!("NSApplication"), "sharedApplication"]
    }

    /// The user's global setting `key` as a string (NSGlobalDomain), if set.
    pub fn default_string(key: &str) -> Option<String> {
        let _pool = Pool::new();
        let defaults = msg![Id; class!("NSUserDefaults"), "standardUserDefaults"];
        rust_string(msg![Id; defaults, "stringForKey:", ns_string(key) => Id])
    }

    pub fn default_bool(key: &str) -> bool {
        let _pool = Pool::new();
        let defaults = msg![Id; class!("NSUserDefaults"), "standardUserDefaults"];
        msg![bool; defaults, "boolForKey:", ns_string(key) => Id]
    }

    pub fn double_click_interval() -> Option<f64> {
        Some(msg![f64; class!("NSEvent"), "doubleClickInterval"])
    }

    fn file_url(path: &str) -> Id {
        msg![Id; class!("NSURL"), "fileURLWithPath:", ns_string(path) => Id]
    }

    /// A box of the system's with these buttons, and a field with this text in it if any: the index of the one pressed, and
    /// what the field holds. (Shown before any window of the program's: it is an application with a place
    /// in the Dock from then on, in front.)
    pub fn message(title: &str, text: &str, buttons: &Buttons, field: Option<&str>) -> Option<(usize, String)> {
        if !on_main_thread() {
            return None;
        }
        let _pool = Pool::new();
        // (NSApplicationActivationPolicyProhibited: a program that has shown nothing yet. An Electron app's page host stays out
        // of the Dock.)
        if msg![isize; app(), "activationPolicy"] == 2 {
            msg![bool; app(), "setActivationPolicy:", crate::electron::active() as isize => isize];
        }
        msg![(); app(), "activateIgnoringOtherApps:", true => bool];
        let alert = msg![Id; msg![Id; class!("NSAlert"), "alloc"], "init"];
        if alert.is_null() {
            return None;
        }
        msg![Id; alert, "autorelease"];
        msg![(); alert, "setMessageText:", ns_string(title) => Id];
        msg![(); alert, "setInformativeText:", ns_string(text) => Id];
        for (i, label) in buttons.labels.iter().enumerate() {
            let button = msg![Id; alert, "addButtonWithTitle:", ns_string(label) => Id];
            if buttons.escape == Some(i) {
                msg![(); button, "setKeyEquivalent:", ns_string("\u{1b}") => Id];
            }
        }
        let input = field.map(|value| {
            let size = Rect { x: 0.0, y: 0.0, w: 260.0, h: 24.0 };
            let input = msg![Id; msg![Id; class!("NSTextField"), "alloc"], "initWithFrame:", size => Rect];
            msg![Id; input, "autorelease"];
            msg![(); input, "setStringValue:", ns_string(value) => Id];
            msg![(); alert, "setAccessoryView:", input => Id];
            msg![(); msg![Id; alert, "window"], "setInitialFirstResponder:", input => Id];
            input
        });
        let window = msg![Id; app(), "keyWindow"];
        // NSAlertFirstButtonReturn is 1000; a modal session that ended otherwise (the program quitting) is nobody's answer.
        let answer = msg![isize; alert, "runModal"] - 1000;
        if !window.is_null() {
            msg![(); window, "makeKeyAndOrderFront:", std::ptr::null_mut::<c_void>() => Id];
        }
        let typed = input.and_then(|input| rust_string(msg![Id; input, "stringValue"])).unwrap_or_default();
        usize::try_from(answer).ok().filter(|&pressed| pressed < buttons.labels.len()).map(|pressed| (pressed, typed))
    }

    /// The system's type for one of an `accept`'s kinds; null when it knows none.
    fn content_type(kind: &str) -> Id {
        let types = class!("UTType");
        if types.is_null() {
            return types;
        }
        match kind {
            "image/*" => msg![Id; types, "typeWithIdentifier:", ns_string("public.image") => Id],
            "video/*" => msg![Id; types, "typeWithIdentifier:", ns_string("public.movie") => Id],
            "audio/*" => msg![Id; types, "typeWithIdentifier:", ns_string("public.audio") => Id],
            "text/*" => msg![Id; types, "typeWithIdentifier:", ns_string("public.text") => Id],
            _ => match kind.strip_prefix('.') {
                Some(extension) => msg![Id; types, "typeWithFilenameExtension:", ns_string(extension) => Id],
                None => msg![Id; types, "typeWithMIMEType:", ns_string(kind) => Id],
            },
        }
    }

    pub fn open_dialog(o: &OpenOptions, accept: &[String]) -> Option<Vec<PathBuf>> {
        if !on_main_thread() {
            return None;
        }
        let _pool = Pool::new();
        let panel = msg![Id; class!("NSOpenPanel"), "openPanel"];
        if panel.is_null() {
            return None;
        }
        msg![(); panel, "setCanChooseFiles:", o.files => bool];
        msg![(); panel, "setCanChooseDirectories:", o.folders => bool];
        msg![(); panel, "setAllowsMultipleSelection:", o.multiple => bool];
        msg![(); panel, "setCanCreateDirectories:", true => bool];
        msg![(); panel, "setResolvesAliases:", true => bool];
        if let Some(t) = &o.title {
            msg![(); panel, "setMessage:", ns_string(t) => Id];
        }
        if let Some(b) = &o.button {
            msg![(); panel, "setPrompt:", ns_string(b) => Id];
        }
        if let Some(d) = &o.default_path {
            msg![(); panel, "setDirectoryURL:", file_url(d) => Id];
        }
        let types: Vec<Id> = accept.iter().map(|kind| content_type(kind)).collect();
        if !types.is_empty() && !types.iter().any(|t| t.is_null()) {
            let list = msg![Id; class!("NSArray"), "arrayWithObjects:count:", types.as_ptr() => *const Id, types.len() => usize];
            msg![(); panel, "setAllowedContentTypes:", list => Id];
        }
        let window = msg![Id; app(), "keyWindow"];
        let answer = msg![isize; panel, "runModal"];
        if !window.is_null() {
            msg![(); window, "makeKeyAndOrderFront:", std::ptr::null_mut::<c_void>() => Id];
        }
        // NSModalResponseOK.
        if answer != 1 {
            return Some(Vec::new());
        }
        let urls = msg![Id; panel, "URLs"];
        let n = msg![usize; urls, "count"];
        Some((0..n).filter_map(|i| rust_string(msg![Id; msg![Id; urls, "objectAtIndex:", i => usize], "path"])).map(PathBuf::from).collect())
    }

    pub fn save_dialog(o: &SaveOptions) -> Option<Option<PathBuf>> {
        if !on_main_thread() {
            return None;
        }
        let _pool = Pool::new();
        let panel = msg![Id; class!("NSSavePanel"), "savePanel"];
        if panel.is_null() {
            return None;
        }
        msg![(); panel, "setCanCreateDirectories:", true => bool];
        if let Some(t) = &o.title {
            msg![(); panel, "setMessage:", ns_string(t) => Id];
        }
        if let Some(b) = &o.button {
            msg![(); panel, "setPrompt:", ns_string(b) => Id];
        }
        if let Some(d) = &o.default_path {
            let path = std::path::Path::new(d);
            if path.is_dir() {
                msg![(); panel, "setDirectoryURL:", file_url(d) => Id];
            } else {
                if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                    msg![(); panel, "setDirectoryURL:", file_url(&parent.to_string_lossy()) => Id];
                }
                if let Some(name) = path.file_name() {
                    msg![(); panel, "setNameFieldStringValue:", ns_string(&name.to_string_lossy()) => Id];
                }
            }
        }
        let window = msg![Id; app(), "keyWindow"];
        let answer = msg![isize; panel, "runModal"];
        if !window.is_null() {
            msg![(); window, "makeKeyAndOrderFront:", std::ptr::null_mut::<c_void>() => Id];
        }
        if answer != 1 {
            return Some(None);
        }
        let url = msg![Id; panel, "URL"];
        Some(rust_string(msg![Id; url, "path"]).map(PathBuf::from))
    }

    // ── The menu bar ──────────────────────────────────────────────────────────────────────────────────────────────

    /// What an item of ours does (its tag is its index here).
    #[derive(Clone, Debug)]
    enum Action {
        /// The page's item: its id back to the page; from the keyboard, the key to the page when `to_page`.
        Page { id: String, enabled: bool, key_to_page: bool },
        /// Keys pressed for the page (an editing or zoom role): from the keyboard the key itself goes on.
        Keys { code: u16, chars: &'static str, flags: usize, enabled: bool },
        /// The window's close button, as the window's delegate is asked (GLFW's: the window's close callback).
        Close,
    }

    struct Menus {
        actions: Vec<Action>,
        clicks: Vec<String>,
        /// The target object (an instance of our class), as an address.
        target: usize,
    }

    static MENUS: Mutex<Menus> = Mutex::new(Menus { actions: Vec::new(), clicks: Vec::new(), target: 0 });

    pub fn take_clicks() -> Vec<String> {
        MENUS.lock().map(|mut m| std::mem::take(&mut m.clicks)).unwrap_or_default()
    }

    pub fn clicks_pending() -> bool {
        MENUS.lock().is_ok_and(|m| !m.clicks.is_empty())
    }

    const KEY_DOWN: usize = 10;
    const KEY_UP: usize = 11;
    const SHIFT: usize = 1 << 17;
    const CONTROL: usize = 1 << 18;
    const OPTION: usize = 1 << 19;
    const COMMAND: usize = 1 << 20;
    const FUNCTION: usize = 1 << 23;

    /// The window the keys go to: the key window, else the main one.
    fn key_window() -> Id {
        let w = msg![Id; app(), "keyWindow"];
        if w.is_null() { msg![Id; app(), "mainWindow"] } else { w }
    }

    /// A key event the menu took from the keyboard, given to the window's content view as if there were no menu.
    fn forward_key(event: Id) {
        let window = key_window();
        if window.is_null() {
            return;
        }
        let view = msg![Id; window, "contentView"];
        if !view.is_null() {
            msg![(); view, "keyDown:", event => Id];
        }
    }

    /// Keys pressed for the page (an editing role chosen with the mouse): posted to the application's queue, so that
    /// they come back as the keyboard's would (through the menu's key equivalent, then to the window).
    fn press(code: u16, chars: &'static str, flags: usize) {
        let window = key_window();
        if window.is_null() {
            return;
        }
        let number = msg![isize; window, "windowNumber"];
        let time = msg![f64; msg![Id; class!("NSProcessInfo"), "processInfo"], "systemUptime"];
        // (Where the character is on the user's keyboard: `code` is a US one's.)
        let code = chars.chars().next().and_then(crate::keyboard::code_of).unwrap_or(code);
        for kind in [KEY_DOWN, KEY_UP] {
            let event = msg![Id; class!("NSEvent"),
                "keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:",
                kind => usize, Point { x: 0.0, y: 0.0 } => Point, flags => usize, time => f64, number => isize,
                std::ptr::null_mut::<c_void>() => Id, ns_string(chars) => Id, ns_string(chars) => Id, false => bool, code => u16];
            if !event.is_null() {
                msg![(); app(), "postEvent:atStart:", event => Id, false => bool];
            }
        }
    }

    extern "C" fn menu_action(_this: Id, _cmd: Sel, sender: Id) {
        let tag = msg![isize; sender, "tag"];
        let Some(action) = MENUS.lock().ok().and_then(|m| usize::try_from(tag).ok().and_then(|t| m.actions.get(t).cloned())) else {
            return;
        };
        let event = msg![Id; app(), "currentEvent"];
        let from_key = !event.is_null() && msg![usize; event, "type"] == KEY_DOWN;
        match action {
            Action::Page { key_to_page: true, .. } if from_key => forward_key(event),
            Action::Page { id, .. } => {
                if let Ok(mut m) = MENUS.lock() {
                    m.clicks.push(id);
                }
            }
            Action::Keys { .. } if from_key => forward_key(event),
            Action::Keys { code, chars, flags, .. } => press(code, chars, flags),
            Action::Close => {
                let window = key_window();
                if window.is_null() {
                    return;
                }
                let delegate = msg![Id; window, "delegate"];
                let asks = sel_of("windowShouldClose:");
                if !delegate.is_null() && msg![bool; delegate, "respondsToSelector:", asks => Sel] {
                    msg![bool; delegate, "windowShouldClose:", window => Id];
                } else {
                    msg![(); window, "performClose:", std::ptr::null_mut::<c_void>() => Id];
                }
            }
        }
    }

    extern "C" fn validate(_this: Id, _cmd: Sel, item: Id) -> bool {
        let tag = msg![isize; item, "tag"];
        MENUS
            .lock()
            .ok()
            .and_then(|m| {
                usize::try_from(tag).ok().and_then(|t| m.actions.get(t)).map(|a| match a {
                    Action::Page { enabled, .. } | Action::Keys { enabled, .. } => *enabled,
                    Action::Close => !key_window().is_null(),
                })
            })
            .unwrap_or(false)
    }

    fn sel_of(name: &str) -> Sel {
        let c = std::ffi::CString::new(name).unwrap_or_default();
        unsafe { sel_registerName(c.as_ptr()) }
    }

    /// Our target: an object of a class of ours answering the items' action and their validation.
    fn target() -> Id {
        let mut menus = MENUS.lock().unwrap_or_else(|e| e.into_inner());
        if menus.target != 0 {
            return menus.target as Id;
        }
        unsafe {
            let class = objc_allocateClassPair(class!("NSObject"), c"LilyFrameMenuTarget".as_ptr(), 0);
            let class = if class.is_null() { class!("LilyFrameMenuTarget") } else {
                class_addMethod(class, sel_of("lilyMenuAction:"), menu_action as *const c_void, c"v@:@".as_ptr());
                class_addMethod(class, sel_of("validateMenuItem:"), validate as *const c_void, c"B@:@".as_ptr());
                objc_registerClassPair(class);
                class
            };
            let object = msg![Id; msg![Id; class, "alloc"], "init"];
            menus.target = object as usize;
            object
        }
    }

    /// An item's key: the character AppKit shows and answers (its function keys as their private-use characters).
    fn key_equivalent(a: &Accelerator) -> String {
        let named = |c: u32| char::from_u32(c).map(String::from).unwrap_or_default();
        match a.key.as_str() {
            "tab" => "\t".into(),
            "backspace" => "\u{8}".into(),
            "delete" => named(0xF728),
            "insert" => named(0xF727),
            "return" | "enter" => "\r".into(),
            "esc" | "escape" => "\u{1b}".into(),
            "up" => named(0xF700),
            "down" => named(0xF701),
            "left" => named(0xF702),
            "right" => named(0xF703),
            "home" => named(0xF729),
            "end" => named(0xF72B),
            "pageup" => named(0xF72C),
            "pagedown" => named(0xF72D),
            f if f.len() >= 2 && f.starts_with('f') => f[1..].parse::<u32>().map(|n| named(0xF703 + n)).unwrap_or_default(),
            k => k.into(),
        }
    }

    fn flags_of(a: &Accelerator) -> usize {
        (if a.command { COMMAND } else { 0 })
            | (if a.control { CONTROL } else { 0 })
            | (if a.option { OPTION } else { 0 })
            | (if a.shift { SHIFT } else { 0 })
    }

    fn accel(text: &str) -> Option<Accelerator> {
        super::parse_accelerator(text)
    }

    /// The system's own items (the target nil: the responder chain answers), by role.
    fn native(role: &str, app: &str) -> Option<(String, &'static str, Option<Accelerator>)> {
        Some(match role {
            "about" => (format!("About {app}"), "orderFrontStandardAboutPanel:", None),
            "hide" => (format!("Hide {app}"), "hide:", accel("Cmd+H")),
            "hideothers" => ("Hide Others".into(), "hideOtherApplications:", accel("Alt+Cmd+H")),
            "unhide" => ("Show All".into(), "unhideAllApplications:", None),
            "quit" => (format!("Quit {app}"), "terminate:", accel("Cmd+Q")),
            // (miniaturize: and zoom:, not their perform… forms: those beep on a window without the system's buttons.)
            "minimize" => ("Minimize".into(), "miniaturize:", accel("Cmd+M")),
            "zoom" => ("Zoom".into(), "zoom:", None),
            "front" => ("Bring All to Front".into(), "arrangeInFront:", None),
            "togglefullscreen" => ("Toggle Full Screen".into(), "toggleFullScreen:", accel("Ctrl+Cmd+F")),
            _ => return None,
        })
    }

    /// The keys an editing or zoom role presses (macOS virtual key code, characters, flags), its label and its key.
    fn keys(role: &str) -> Option<(&'static str, u16, &'static str, usize, &'static str)> {
        Some(match role {
            "undo" => ("Undo", 6, "z", COMMAND, "Cmd+Z"),
            "redo" => ("Redo", 6, "z", COMMAND | SHIFT, "Shift+Cmd+Z"),
            "cut" => ("Cut", 7, "x", COMMAND, "Cmd+X"),
            "copy" => ("Copy", 8, "c", COMMAND, "Cmd+C"),
            "paste" => ("Paste", 9, "v", COMMAND, "Cmd+V"),
            "pasteandmatchstyle" => ("Paste and Match Style", 9, "v", COMMAND | OPTION | SHIFT, "Alt+Shift+Cmd+V"),
            "delete" => ("Delete", 117, "\u{f728}", 0, ""),
            "selectall" => ("Select All", 0, "a", COMMAND, "Cmd+A"),
            "resetzoom" => ("Actual Size", 29, "0", COMMAND, "Cmd+0"),
            "zoomin" => ("Zoom In", 24, "=", COMMAND, "Cmd+Plus"),
            "zoomout" => ("Zoom Out", 27, "-", COMMAND, "Cmd+-"),
            _ => return None,
        })
    }

    fn item(role: &str) -> MenuItem {
        MenuItem { role: Some(role.into()), enabled: true, register_accelerator: true, ..MenuItem::default() }
    }

    fn separator() -> MenuItem {
        MenuItem { kind: ItemKind::Separator, enabled: true, ..MenuItem::default() }
    }

    fn submenu(label: &str, role: &str, items: Vec<MenuItem>) -> MenuItem {
        MenuItem { label: label.into(), role: Some(role.into()), kind: ItemKind::Submenu, enabled: true, submenu: items, ..MenuItem::default() }
    }

    /// Electron's menus for a top-level role (macOS).
    fn expand(role: &str, app: &str) -> Option<MenuItem> {
        let s = separator;
        Some(match role {
            "appmenu" => submenu(app, "appmenu", vec![
                item("about"), s(), submenu("Services", "services", Vec::new()), s(),
                item("hide"), item("hideothers"), item("unhide"), s(), item("quit"),
            ]),
            "filemenu" => submenu("File", "filemenu", vec![item("close")]),
            "editmenu" => submenu("Edit", "editmenu", vec![
                item("undo"), item("redo"), s(), item("cut"), item("copy"), item("paste"), item("pasteandmatchstyle"),
                item("delete"), item("selectall"),
            ]),
            "viewmenu" => submenu("View", "viewmenu", vec![
                item("resetzoom"), item("zoomin"), item("zoomout"), s(), item("togglefullscreen"),
            ]),
            "windowmenu" => submenu("Window", "window", vec![item("minimize"), item("zoom"), s(), item("front")]),
            "help" => submenu("Help", "help", Vec::new()),
            _ => return None,
        })
    }

    /// Puts the template in the menu bar (replacing the one there).
    pub fn set_menu(items: &[MenuItem], app_name: &str) {
        let _pool = Pool::new();
        let target = target();
        let mut actions = Vec::new();
        let bar = new_menu("");
        for top in items {
            let top = match top.role.as_deref().and_then(|r| (top.submenu.is_empty()).then(|| expand(r, app_name)).flatten()) {
                Some(expanded) => expanded,
                None => top.clone(),
            };
            let entry = new_item(&top.label, None, "");
            let menu = new_menu(&top.label);
            fill(menu, &top.submenu, app_name, target, &mut actions);
            msg![(); entry, "setSubmenu:", menu => Id];
            msg![(); bar, "addItem:", entry => Id];
            match top.role.as_deref() {
                Some("window") | Some("windowmenu") => msg![(); app(), "setWindowsMenu:", menu => Id],
                Some("help") => msg![(); app(), "setHelpMenu:", menu => Id],
                _ => {}
            }
        }
        if let Ok(mut m) = MENUS.lock() {
            m.actions = actions;
        }
        // No "Show Tab Bar" in the View menu: an app's window is one page, never a tab of another.
        msg![(); class!("NSWindow"), "setAllowsAutomaticWindowTabbing:", false => bool];
        msg![(); app(), "setMainMenu:", bar => Id];
    }

    pub fn menu_outline() -> String {
        let _pool = Pool::new();
        let mut out = String::new();
        let bar = msg![Id; app(), "mainMenu"];
        if !bar.is_null() {
            outline(bar, 0, &mut out);
        }
        out
    }

    pub fn choose_menu_item(path: &str) -> bool {
        let _pool = Pool::new();
        let mut menu = msg![Id; app(), "mainMenu"];
        let titles: Vec<&str> = path.split('>').map(str::trim).collect();
        for (depth, wanted) in titles.iter().enumerate() {
            if menu.is_null() {
                return false;
            }
            let index = msg![isize; menu, "indexOfItemWithTitle:", ns_string(wanted) => Id];
            if index < 0 {
                return false;
            }
            if depth + 1 == titles.len() {
                msg![(); menu, "update"];
                let item = msg![Id; menu, "itemAtIndex:", index => isize];
                if item.is_null() || !msg![bool; item, "isEnabled"] {
                    return false;
                }
                msg![(); menu, "performActionForItemAtIndex:", index => isize];
                return true;
            }
            menu = msg![Id; msg![Id; menu, "itemAtIndex:", index => isize], "submenu"];
        }
        false
    }

    fn outline(menu: Id, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        for i in 0..msg![isize; menu, "numberOfItems"] {
            let item = msg![Id; menu, "itemAtIndex:", i => isize];
            if item.is_null() {
                continue;
            }
            if msg![bool; item, "isSeparatorItem"] {
                out.push_str(&format!("{indent}---\n"));
                continue;
            }
            let title = rust_string(msg![Id; item, "title"]).unwrap_or_default();
            let key = rust_string(msg![Id; item, "keyEquivalent"]).unwrap_or_default();
            let mask = msg![usize; item, "keyEquivalentModifierMask"];
            let mut shown = String::new();
            if !key.is_empty() {
                for (flag, sign) in [(FUNCTION, "fn "), (CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")] {
                    if mask & flag != 0 {
                        shown.push_str(sign);
                    }
                }
                shown.push_str(&key.escape_default().to_string());
            }
            let sub = msg![Id; item, "submenu"];
            // (Enabled as the menu would show it now: its target's validation, else the responder chain's.)
            let enabled = msg![bool; item, "isEnabled"];
            // (An alternate shows in its item's place while its modifiers are held; a hidden one never.)
            let hidden = msg![bool; item, "isHidden"];
            let alternate = msg![bool; item, "isAlternate"];
            out.push_str(&format!(
                "{indent}{title}{}{}{}{}\n",
                if shown.is_empty() { String::new() } else { format!("\t{shown}") },
                if enabled { "" } else { " (off)" },
                if alternate { " (alternate)" } else { "" },
                if hidden { " (hidden)" } else { "" }
            ));
            if !sub.is_null() {
                outline(sub, depth + 1, out);
            }
        }
    }

    fn new_menu(title: &str) -> Id {
        let menu = msg![Id; msg![Id; class!("NSMenu"), "alloc"], "initWithTitle:", ns_string(title) => Id];
        msg![Id; menu, "autorelease"]
    }

    fn new_item(title: &str, action: Option<&str>, key: &str) -> Id {
        let alloc = msg![Id; class!("NSMenuItem"), "alloc"];
        let action = action.map(sel_of).unwrap_or(std::ptr::null_mut());
        let item = msg![Id; alloc, "initWithTitle:action:keyEquivalent:", ns_string(title) => Id, action => Sel, ns_string(key) => Id];
        msg![Id; item, "autorelease"]
    }

    fn set_key(item: Id, a: Option<&Accelerator>) {
        if let Some(a) = a {
            msg![(); item, "setKeyEquivalent:", ns_string(&key_equivalent(a)) => Id];
            msg![(); item, "setKeyEquivalentModifierMask:", flags_of(a) => usize];
        }
    }

    fn fill(menu: Id, items: &[MenuItem], app_name: &str, target: Id, actions: &mut Vec<Action>) {
        for it in items {
            if it.kind == ItemKind::Separator {
                msg![(); menu, "addItem:", msg![Id; class!("NSMenuItem"), "separatorItem"] => Id];
                continue;
            }
            let role = it.role.as_deref().unwrap_or("");
            let label = |fallback: String| if it.label.is_empty() { fallback } else { it.label.clone() };
            // A submenu (Services, or the page's).
            if it.kind == ItemKind::Submenu || !it.submenu.is_empty() || role == "services" {
                let entry = new_item(&label(String::new()), None, "");
                let sub = new_menu(&it.label);
                fill(sub, &it.submenu, app_name, target, actions);
                msg![(); entry, "setSubmenu:", sub => Id];
                if role == "services" {
                    msg![(); entry, "setTitle:", ns_string(&label("Services".into())) => Id];
                    msg![(); app(), "setServicesMenu:", sub => Id];
                }
                msg![(); menu, "addItem:", entry => Id];
                continue;
            }
            let entry = if let Some((title, selector, key)) = native(role, app_name) {
                let entry = new_item(&label(title), Some(selector), "");
                set_key(entry, it.accelerator.as_ref().or(key.as_ref()));
                if !it.enabled {
                    // (The responder chain enables it otherwise: a disabled one is ours to answer.)
                    actions.push(Action::Page { id: String::new(), enabled: false, key_to_page: false });
                    msg![(); entry, "setTarget:", target => Id];
                    msg![(); entry, "setAction:", sel_of("lilyMenuAction:") => Sel];
                    msg![(); entry, "setTag:", (actions.len() - 1) as isize => isize];
                }
                entry
            } else {
                let (title, action, key) = if let Some((title, code, chars, flags, key)) = keys(role) {
                    (title.to_owned(), Action::Keys { code, chars, flags, enabled: it.enabled }, accel(key))
                } else if role == "close" {
                    ("Close Window".to_owned(), Action::Close, accel("Cmd+W"))
                } else {
                    let id = it.id.clone().unwrap_or_default();
                    let enabled = it.enabled && !id.is_empty();
                    (String::new(), Action::Page { id, enabled, key_to_page: !it.register_accelerator }, None)
                };
                actions.push(action);
                let entry = new_item(&label(title), Some("lilyMenuAction:"), "");
                msg![(); entry, "setTarget:", target => Id];
                msg![(); entry, "setTag:", (actions.len() - 1) as isize => isize];
                set_key(entry, it.accelerator.as_ref().or(key.as_ref()));
                entry
            };
            if matches!(it.kind, ItemKind::Checkbox | ItemKind::Radio) {
                msg![(); entry, "setState:", isize::from(it.checked) => isize];
            }
            msg![(); menu, "addItem:", entry => Id];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Off macOS the menu's keys are the window's to hear: each item's by its key, but those the page hears itself.
    #[test]
    fn a_menu_s_keys_choose_its_items() {
        use crate::input::keys::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
        let menu = r#"[{"label":"File","submenu":[
            {"id":"t","label":"New tab","accelerator":"CmdOrCtrl+T"},{"id":"again","label":"Again","accelerator":"Shift+CmdOrCtrl+T"},
            {"id":"off","label":"Off","accelerator":"CmdOrCtrl+J","enabled":false},{"id":"own","label":"The page's","accelerator":"CmdOrCtrl+K","registerAccelerator":false},
            {"id":"copy","label":"Copy","role":"copy","accelerator":"CmdOrCtrl+C"},{"id":"plain","label":"A letter","accelerator":"X"},{"id":"zoom","label":"Zoom","accelerator":"CmdOrCtrl+Plus"}]},
            {"label":"View","submenu":[{"id":"all","label":"All","accelerator":"F3"},{"id":"full","label":"Full","role":"togglefullscreen"},{"id":"next","label":"Next","accelerator":"Alt+CmdOrCtrl+Right"}]}]"#;
        let keys = MenuKeys::of(menu).unwrap();
        // (By the letter the key is on this computer's keyboard.)
        let key = |c: char, mods: i32| crate::keyboard::place(c as i32, mods);
        let of = |key: i32, mods: i32| keys.item(key, mods);
        assert_eq!(of(key('T', MOD_CONTROL), MOD_CONTROL), Some("t"));
        assert_eq!(of(key('T', MOD_CONTROL), MOD_CONTROL | MOD_SHIFT), Some("again"));
        assert_eq!((of(292, 0), of(300, 0), of(262, MOD_CONTROL | MOD_ALT)), (Some("all"), Some("full"), Some("next")));
        // (Caps Lock counts for nothing.)
        assert_eq!(of(292, 16), Some("all"));
        for (key, mods) in [(key('T', 0), 0), (key('J', MOD_CONTROL), MOD_CONTROL), (key('K', MOD_CONTROL), MOD_CONTROL), (key('C', MOD_CONTROL), MOD_CONTROL), (key('X', 0), 0), (61, MOD_CONTROL), (292, MOD_SHIFT)] {
            assert_eq!(of(key, mods), None, "{key} {mods}");
        }
        assert!(MenuKeys::of("[]").is_err());
    }

    #[test]
    fn accelerators_read_as_electron_writes_them() {
        let a = parse_accelerator("CmdOrCtrl+Shift+N").unwrap();
        assert_eq!((a.key.as_str(), a.command, a.shift, a.control, a.option), ("n", true, true, false, false));
        let b = parse_accelerator("Alt+Cmd+I").unwrap();
        assert!(b.option && b.command && b.key == "i");
        assert_eq!(parse_accelerator("F5").unwrap().key, "f5");
        assert_eq!(parse_accelerator("Cmd++").unwrap().key, "+");
        assert_eq!(parse_accelerator("Cmd+Plus").unwrap().key, "+");
        assert_eq!(parse_accelerator("Ctrl+`").unwrap().key, "`");
        assert_eq!(parse_accelerator("Cmd+\\").unwrap().key, "\\");
        assert_eq!(parse_accelerator("Ctrl+Shift+PageUp").unwrap().key, "pageup");
        assert!(parse_accelerator("Hyper+K").is_none(), "an unknown modifier");
        assert!(parse_accelerator("Cmd+Banana").is_none(), "an unknown key");
        assert!(parse_accelerator("F25").is_none());
        assert!(parse_accelerator("").is_none());
    }

    #[test]
    fn a_template_keeps_what_a_menu_bar_shows() {
        let items = parse_template(
            r#"[{"role":"appMenu"},{"label":"File","submenu":[
                {"label":"New Window","id":"new","accelerator":"Shift+Cmd+N","registerAccelerator":false},
                {"type":"separator"},
                {"label":"Hidden","visible":false},
                {"label":"Word Wrap","type":"checkbox","checked":true,"id":"wrap","enabled":false}]}]"#,
        )
        .unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].role.as_deref(), Some("appmenu"));
        let file = &items[1];
        assert_eq!((file.label.as_str(), file.kind, file.submenu.len()), ("File", ItemKind::Submenu, 3));
        let new = &file.submenu[0];
        assert_eq!((new.id.as_deref(), new.register_accelerator), (Some("new"), false));
        assert_eq!(new.accelerator.as_ref().map(|a| (a.key.as_str(), a.shift, a.command)), Some(("n", true, true)));
        assert_eq!(file.submenu[1].kind, ItemKind::Separator);
        let wrap = &file.submenu[2];
        assert_eq!((wrap.kind, wrap.checked, wrap.enabled), (ItemKind::Checkbox, true, false));
        assert!(parse_template(DEFAULT_MENU).is_ok());
    }

    #[test]
    fn a_template_that_is_not_one_is_refused() {
        assert!(parse_template("{}").is_err(), "an object");
        assert!(parse_template("[]").is_err(), "no item");
        assert!(parse_template("[1]").is_err(), "an item that is no object");
        assert!(parse_template("not json").is_err());
        let deep = format!("{}[]{}", r#"[{"label":"a","submenu":"#.repeat(12), "}]".repeat(12));
        assert!(parse_template(&deep).is_err(), "nested too deep");
        let many = format!("[{}]", vec![r#"{"label":"x"}"#; MAX_ITEMS + 1].join(","));
        assert!(parse_template(&many).is_err(), "too many items");
    }

    #[test]
    fn a_label_cannot_hide_text_in_direction_controls() {
        let items = parse_template("[{\"label\":\"Open\u{202E}exe.txt\",\"id\":\"x\"}]").unwrap();
        assert_eq!(items[0].label, "Openexe.txt");
    }

    #[test]
    fn a_scripts_box_keeps_its_buttons_on_the_screen() {
        assert_eq!(shortened("a\nb", 2, 9), "a\nb");
        assert_eq!(shortened("a\nb\nc", 2, 9), "a\nb\u{2026}");
        assert_eq!(shortened("h\u{e9}llo", 1, 2), "h\u{e9}\u{2026}");
        assert_eq!(shortened("", 1, 2), "");
    }

    #[test]
    fn an_accept_names_the_extensions_a_dialog_shows() {
        let of = |accept: &str| extensions_of(&accept.split(',').map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(of(".md,image/png"), ["md", "png"]);
        assert_eq!(of("image/jpeg"), ["jpg", "jpeg", "jfif", "pjpeg", "pjp"]);
        assert!(of("image/*").contains(&"webp".to_owned()) && !of("image/*").contains(&"mp4".to_owned()));
        for all in ["", "*/*", "image/png,application/x-unknown", ".*;*", ".a b"] {
            assert_eq!(of(all), [""; 0], "{all}: all files");
        }
        assert_eq!(linux::patterns(&of(".md,image/png")), "*.md *.MD *.png *.PNG");
        assert_eq!(media_type_of(Path::new("/a/Photo.JPG")), "image/jpeg");
        assert_eq!(media_type_of(Path::new("/a/none")), "");
    }

    #[test]
    fn a_scripts_box_is_what_it_asks_on_linux() {
        let m = Message { title: "Notes".into(), text: "Who\\is?".into(), ..Default::default() };
        let said = |tool, m: &Message| linux::message_arguments(tool, m).join("|");
        assert_eq!(said("zenity", &m), "--info|--no-markup|--title=Notes|--text=Who\\\\is?|--ok-label=OK");
        assert_eq!(said("kdialog", &m), "--title|Notes|--msgbox|Who\\is?");
        let m = Message { cancel: Some("Annuler".into()), ..m };
        assert_eq!(said("zenity", &m), "--question|--no-markup|--title=Notes|--text=Who\\\\is?|--ok-label=OK|--cancel-label=Annuler");
        assert_eq!(said("kdialog", &m), "--title|Notes|--yes-label|OK|--no-label|Annuler|--yesno|Who\\is?");
        let m = Message { value: Some("me".into()), ..m };
        assert!(said("zenity", &m).starts_with("--entry|--title=") && said("zenity", &m).ends_with("|--entry-text=me"));
        assert_eq!(said("kdialog", &m), "--title|Notes|--inputbox|Who\\is?|me");
    }

    /// The template of `prompt`'s dialog on Windows, read as the system reads it: four items, each at a multiple of four bytes.
    #[test]
    fn a_prompt_has_its_field_on_windows() {
        let m = Message { title: "Notes".into(), text: "Who?\nYou.".into(), cancel: Some("Annuler".into()), value: Some("me".into()) };
        let words: Vec<u16> = prompt_dialog::template(&m).iter().flat_map(|w| [*w as u16, (w >> 16) as u16]).collect();
        let text = |at: &mut usize| {
            let end = *at + words[*at..].iter().position(|&w| w == 0).unwrap();
            let s = String::from_utf16_lossy(&words[*at..end]);
            *at = end + 1;
            s
        };
        assert_eq!((words[4], words[9], words[10]), (4, 0, 0));
        let mut at = 11;
        assert_eq!((text(&mut at), words[at]), ("Notes".into(), 9));
        at += 1;
        assert_eq!(text(&mut at), "Segoe UI");
        let mut items = Vec::new();
        for _ in 0..4 {
            at = at.next_multiple_of(2);
            let (y, height, id, class) = (words[at + 5], words[at + 7], words[at + 8], [words[at + 9], words[at + 10]]);
            assert!(y + height < words[8], "within the dialog");
            assert_eq!(class[0], 0xFFFF);
            at += 11;
            items.push((id, class[1], text(&mut at)));
            assert_eq!(words[at], 0, "nothing more for it");
            at += 1;
        }
        let said: Vec<(u16, u16, &str)> = items.iter().map(|(id, class, text)| (*id, *class, text.as_str())).collect();
        assert_eq!(said, [(0xFFFF, 0x82, "Who?\nYou."), (100, 0x81, ""), (1, 0x80, "OK"), (2, 0x80, "Annuler")]);
    }

    #[test]
    fn escape_allows_nothing_and_cancels_a_scripts_box() {
        let ask = Buttons::to_allow();
        let escape = ask.escape.unwrap();
        assert_eq!((ask.labels[0], ask.labels[escape]), ("Don\u{2019}t Allow", "Not Now"));
        assert_eq!(Buttons::allowed(escape), None, "no answer: nothing is kept");
        let answers: Vec<Option<bool>> = (0..ask.labels.len()).map(Buttons::allowed).collect();
        assert_eq!(answers, [Some(false), Some(true), None]);
        let alert = Message { title: "Notes".into(), text: "Saved.".into(), ..Default::default() };
        assert_eq!(Buttons::of_message(&alert), Buttons { labels: vec!["OK"], escape: None });
        let confirm = Message { cancel: Some("Annuler".into()), ..alert };
        assert_eq!(Buttons::of_message(&confirm), Buttons { labels: vec!["OK", "Annuler"], escape: Some(1) });
        let prompt = Message { value: Some("me".into()), ..confirm };
        assert_eq!(Buttons::of_message(&prompt).escape, Some(1));
    }

    #[test]
    fn a_box_nobody_saw_is_no_answer() {
        assert_eq!(linux::allowed(Some(0), ""), Some(true));
        assert_eq!(linux::allowed(Some(1), "Gtk-Message: a module is not there"), Some(false));
        assert_eq!(linux::allowed(Some(1), "Gtk-WARNING **: cannot open display: :9"), None);
        assert_eq!((linux::allowed(Some(255), ""), linux::allowed(None, "")), (None, None));
        // (Closed without a button: zenity is told to say so, nothing is kept.)
        assert_eq!(linux::allowed(Some(linux::LEFT), ""), None);
        let asks = linux::allow_command("zenity", "T", "ask");
        let told: Vec<_> = asks.get_envs().filter_map(|(name, value)| Some((name.to_str()?, value?.to_str()?))).collect();
        assert_eq!(told, [("ZENITY_ESC", linux::LEFT.to_string().as_str())]);
        // The page's folder is no option of the tool's.
        let words = linux::allow_arguments("zenity", "T", "--ok-label=No");
        assert!(words.contains(&"--text=--ok-label=No".to_string()) && words.contains(&"--default-cancel".to_string()), "{words:?}");
        let words = linux::allow_arguments("kdialog", "T", "ask");
        assert_eq!(words[words.len() - 2..], ["--warningyesnocancel", "ask"], "a third button, for Escape");
    }

    #[test]
    fn dialog_options_read_files_by_default() {
        assert_eq!(OpenOptions::parse("{}").map(|o| (o.files, o.folders)), Some((true, false)));
        let o = OpenOptions::parse(r#"{"folders":true,"multiple":true,"title":"Open Folder","defaultPath":"/tmp"}"#).unwrap();
        assert_eq!((o.files, o.folders, o.multiple), (false, true, true));
        assert_eq!((o.title.as_deref(), o.default_path.as_deref()), (Some("Open Folder"), Some("/tmp")));
        let both = OpenOptions::parse(r#"{"files":true,"folders":true}"#).unwrap();
        assert!(both.files && both.folders);
        assert!(OpenOptions::parse("[]").is_none());
    }

    #[test]
    fn a_path_is_revealed_only_when_it_is_there() {
        assert!(reveal(Path::new("/no/such/path/anywhere")).is_err());
    }
}
