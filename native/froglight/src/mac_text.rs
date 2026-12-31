//! What macOS does with an application's text, for a page's: the definition of a word pressed harder (or with three
//! fingers), the context menu, the user's spelling checker. lilyframe-host says what is under the pointer (text_at.rs) and
//! draws the misspelled words (spelling.rs); nothing there knows macOS, and nothing here knows a page.
//!
//! The menu is the system's own, in its language: that of an `NSTextView` which holds the page's text, its selection where
//! the page draws it, and is never seen nor clicked. What it does to a text comes back as what the user chose (`Chosen`),
//! which the page carries out as its own edit: its scripts hear it, and it is undone with Command and Z.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::ops::Range;
use std::sync::Mutex;

use lilyframe_host::{MenuAt, WordAt};

use crate::view_surface::objc::{CGRect, Id, Sel, autoreleased, class, msg, objc_msgSend, sel_registerName};

/// What the user chose in the menu, for the page to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Chosen {
    Cut,
    Copy,
    Paste,
    SelectAll,
    /// `text` in place of the `count` UTF-16 units from `start` of the menu's text (a spelling's suggestion).
    Correct { text: String, start: usize, count: usize },
    CopyLink,
    CopyImage,
    SaveImage,
}

const COMMANDS: [Chosen; 7] =
    [Chosen::Cut, Chosen::Copy, Chosen::Paste, Chosen::SelectAll, Chosen::CopyLink, Chosen::CopyImage, Chosen::SaveImage];

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

/// NSRange: UTF-16 units.
#[repr(C)]
#[derive(Clone, Copy)]
struct Units {
    start: usize,
    count: usize,
}

const NOT_FOUND: usize = isize::MAX as usize;

#[link(name = "objc")]
unsafe extern "C" {
    fn object_getClass(object: Id) -> Id;
    fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn sel_getName(name: Sel) -> *const c_char;
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSFontAttributeName: Id;
    static NSForegroundColorAttributeName: Id;
    static NSPasteboardTypeString: Id;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerCreateFontDescriptorsFromURL(url: Id) -> Id;
    fn CTFontCreateWithFontDescriptor(descriptor: Id, size: f64, matrix: *const c_void) -> Id;
}

/// `objc_msgSend` for a method that answers a rectangle (x86_64 gives one that large through memory).
fn send_rect() -> unsafe extern "C" fn() {
    #[cfg(target_arch = "x86_64")]
    return objc_msgSend_stret;
    #[cfg(not(target_arch = "x86_64"))]
    return objc_msgSend;
}

fn bounds(view: Id) -> CGRect {
    // SAFETY: `-[NSView bounds]`, sent as the architecture returns a rectangle.
    unsafe { std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel) -> CGRect>(send_rect())(view, sel(c"bounds")) }
}

fn sel(name: &CStr) -> Sel {
    // SAFETY: a selector's name.
    unsafe { sel_registerName(name.as_ptr()) }
}

/// An autoreleased NSString.
fn string(s: &str) -> Id {
    let made = msg![Id; class(c"NSString"), "alloc"];
    let made = msg![Id; made, "initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4 => usize];
    msg![Id; made, "autorelease"]
}

fn text_of(s: Id) -> String {
    let bytes = if s.is_null() { std::ptr::null() } else { msg![*const c_char; s, "UTF8String"] };
    // SAFETY: the string's own bytes, ended by 0, until the pool goes.
    if bytes.is_null() { String::new() } else { unsafe { CStr::from_ptr(bytes) }.to_string_lossy().into_owned() }
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// A place in a text given in UTF-16 units, in characters.
fn characters(text: &str, at: Units) -> Range<usize> {
    let mut left = at.start;
    let mut rank = |more: usize| {
        left += more;
        let mut seen = 0;
        text.chars().take_while(|c| { seen += c.len_utf16(); seen <= left }).count()
    };
    let start = rank(0);
    start..rank(at.count)
}

/// The place of a view's points of the window's top left, as the page counts them, in its own (AppKit's go up).
fn in_view(view: Id, x: f64, y: f64) -> Point {
    Point { x, y: if msg![bool; view, "isFlipped"] { y } else { bounds(view).h - y } }
}

/// The system's own words in the user's language: a program that is no bundle with translations of its own has them in
/// English otherwise. Before AppKit says its first.
pub fn speak_the_users_language() {
    autoreleased(|| {
        let said = msg![Id; msg![Id; class(c"NSBundle"), "mainBundle"], "infoDictionary"];
        if !said.is_null() && msg![bool; said, "respondsToSelector:", sel(c"setObject:forKey:") => Sel] {
            let yes = msg![Id; class(c"NSNumber"), "numberWithBool:", true => bool];
            msg![(); said, "setObject:forKey:", yes => Id, string("CFBundleAllowMixedLocalizations") => Id];
        }
    });
}

// ---- The definition of a word ----

/// The window's page hears the user asking for a word's definition from now on (`Event::LookUp`): the event the system
/// sends for a harder press, or for three fingers where the user chose them.
pub fn hear_look_up(window: Id) {
    let view = msg![Id; window, "contentView"];
    if !view.is_null() {
        // SAFETY: a method of NSResponder's given to the content view's own class, which has none.
        unsafe { class_addMethod(object_getClass(view), sel(c"quickLookWithEvent:"), look_up as *const c_void, c"v@:@".as_ptr()) };
    }
}

unsafe extern "C" fn look_up(view: Id, _: Sel, event: Id) {
    let at = msg![Point; event, "locationInWindow"];
    let at = msg![Point; view, "convertPoint:fromView:", at => Point, std::ptr::null_mut() => Id];
    let at = in_view(view, at.x, at.y);
    crate::push(crate::Event::LookUp(at.x, at.y));
}

/// The font a word is drawn in; the system's at its size when macOS cannot read it from its file.
fn font(file: &str, size: f64) -> Id {
    let (path, index) = match file.rsplit_once('#') {
        Some((path, index)) if !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()) => (path, index.parse().unwrap_or(0)),
        _ => (file, 0usize),
    };
    let url = msg![Id; class(c"NSURL"), "fileURLWithPath:", string(path) => Id];
    // SAFETY: what CoreText makes is let go with the pool; an NSArray and an NSFont are its CFArray and its CTFont.
    let listed = if path.is_empty() || url.is_null() { std::ptr::null_mut() } else { unsafe { CTFontManagerCreateFontDescriptorsFromURL(url) } };
    if !listed.is_null() {
        msg![Id; listed, "autorelease"];
        if msg![usize; listed, "count"] > index {
            let descriptor = msg![Id; listed, "objectAtIndex:", index => usize];
            let made = unsafe { CTFontCreateWithFontDescriptor(descriptor, size, std::ptr::null()) };
            if !made.is_null() {
                return msg![Id; made, "autorelease"];
            }
        }
    }
    msg![Id; class(c"NSFont"), "systemFontOfSize:", size => f64]
}

/// Shows the definition of a word in the system's bubble, on the word as the page draws it (`moved`: where the page is in
/// the window).
pub fn define(window: Id, word: &WordAt, moved: (f32, f32)) {
    autoreleased(|| {
        let view = msg![Id; window, "contentView"];
        if view.is_null() {
            return;
        }
        let part = |shift: u32| f64::from((word.rgba >> shift) & 0xFF) / 255.0;
        let color = msg![Id; class(c"NSColor"), "colorWithSRGBRed:green:blue:alpha:", part(24) => f64, part(16) => f64, part(8) => f64, part(0) => f64];
        // SAFETY: AppKit's constants.
        let names = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
        let looks = [font(&word.font, f64::from(word.size)), color];
        let looks = msg![Id; class(c"NSDictionary"), "dictionaryWithObjects:forKeys:count:", looks.as_ptr() => *const Id, names.as_ptr() => *const Id, 2 => usize];
        let shown = msg![Id; class(c"NSAttributedString"), "alloc"];
        let shown = msg![Id; shown, "initWithString:attributes:", string(&word.word()) => Id, looks => Id];
        msg![Id; shown, "autorelease"];
        let at = in_view(view, f64::from(word.place.x + moved.0), f64::from(word.baseline + moved.1));
        msg![(); view, "showDefinitionForAttributedString:atPoint:", shown => Id, at => Point];
    });
}

// ---- The text the menu is of ----

thread_local! {
    /// The text view, and the text the page gave it for the menu open last, looked at for a few turns after it.
    static TEXT: RefCell<Option<Id>> = const { RefCell::new(None) };
    static GIVEN: RefCell<Option<(String, u8)>> = const { RefCell::new(None) };
    static CHOSEN: RefCell<Vec<Chosen>> = const { RefCell::new(Vec::new()) };
}

const LOOKED_AT: u8 = 3;

unsafe extern "C" fn hit_nothing(_: Id, _: Sel, _: Point) -> Id {
    std::ptr::null_mut()
}

unsafe extern "C" fn chosen(_: Id, _: Sel, item: Id) {
    let tag = msg![isize; item, "tag"].unsigned_abs();
    if let Some(command) = tag.checked_sub(1).and_then(|i| COMMANDS.get(i)) {
        CHOSEN.with(|c| c.borrow_mut().push(command.clone()));
        crate::js::wake();
    }
}

/// (An item of ours that has nothing to do has its command's tag negated.)
unsafe extern "C" fn may_choose(_: Id, _: Sel, item: Id) -> bool {
    msg![isize; item, "tag"] > 0
}

/// A class of ours, made the first time.
fn own_class(name: &CStr, above: &CStr, methods: &[(&CStr, *const c_void, &CStr)]) -> Id {
    // SAFETY: a class registered once by this name, its methods of the types they say.
    unsafe {
        let made = objc_allocateClassPair(class(above), name.as_ptr(), 0);
        if made.is_null() {
            return class(name);
        }
        for (method, run, types) in methods {
            class_addMethod(made, sel(method), *run, types.as_ptr());
        }
        objc_registerClassPair(made);
        made
    }
}

/// The text view: one for the process, so that a word ignored in one menu stays so (its document's tag).
fn text_view() -> Id {
    if let Some(view) = TEXT.with(|t| *t.borrow()) {
        return view;
    }
    let of = own_class(c"FrogLightMenuText", c"NSTextView", &[(c"hitTest:", hit_nothing as *const c_void, c"@@:{CGPoint=dd}")]);
    let view = msg![Id; msg![Id; of, "alloc"], "initWithFrame:", CGRect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 } => CGRect];
    msg![(); view, "setDrawsBackground:", false => bool];
    msg![(); view, "setAlphaValue:", 0.0 => f64];
    msg![(); view, "setRichText:", false => bool];
    msg![(); view, "setAllowsUndo:", false => bool];
    msg![(); view, "setContinuousSpellCheckingEnabled:", true => bool];
    msg![(); view, "setTextContainerInset:", Point { x: 0.0, y: 0.0 } => Point];
    // (Lines as long as they are: only where the selection is matters.)
    msg![(); view, "setHorizontallyResizable:", true => bool];
    msg![(); view, "setMaxSize:", Point { x: 1e7, y: 1e7 } => Point];
    let lines = msg![Id; view, "textContainer"];
    msg![(); lines, "setWidthTracksTextView:", false => bool];
    msg![(); lines, "setContainerSize:", Point { x: 1e7, y: 1e7 } => Point];
    msg![(); lines, "setLineFragmentPadding:", 0.0 => f64];
    // The tools that rewrite a text would do it later, in a view that is not the page.
    if msg![bool; view, "respondsToSelector:", sel(c"setWritingToolsBehavior:") => Sel] {
        msg![(); view, "setWritingToolsBehavior:", -1 => isize];
    }
    TEXT.with(|t| *t.borrow_mut() = Some(view));
    view
}

fn document_tag() -> isize {
    msg![isize; text_view(), "spellCheckerDocumentTag"]
}

/// Where the text view shows `at`, in the content view's points (its corner nearest the origin, and its size).
fn shown_at(window: Id, content: Id, text: Id, at: Units) -> CGRect {
    type Asked = unsafe extern "C" fn(Id, Sel, Units, *mut Units) -> CGRect;
    // SAFETY: `-[NSTextView firstRectForCharacterRange:actualRange:]`, sent as the architecture returns a rectangle.
    let r = unsafe {
        std::mem::transmute::<unsafe extern "C" fn(), Asked>(send_rect())(text, sel(c"firstRectForCharacterRange:actualRange:"), at, std::ptr::null_mut())
    };
    let corner = msg![Point; window, "convertPointFromScreen:", Point { x: r.x, y: r.y } => Point];
    let corner = msg![Point; content, "convertPoint:fromView:", corner => Point, std::ptr::null_mut() => Id];
    CGRect { x: corner.x, y: corner.y, ..r }
}

/// The page's text put in the text view, what is selected of it where the page draws it, a misspelled word marked.
fn put_text(window: Id, content: Id, menu: &MenuAt, word: Option<&WordAt>, moved: (f32, f32)) -> Id {
    let text = text_view();
    let (start, count) = menu.selected_units();
    let selected = Units { start, count };
    if msg![Id; text, "superview"] != content {
        msg![(); text, "removeFromSuperview"];
        msg![(); content, "addSubview:", text => Id];
    }
    msg![(); text, "setEditable:", true => bool];
    msg![(); text, "setString:", string(&menu.text) => Id];
    let word = word.filter(|w| w.word() == menu.selected_text());
    let size = word.map_or(13.0, |w| f64::from(w.size));
    msg![(); text, "setFont:", font(word.map_or("", |w| &w.font), size) => Id];
    msg![(); text, "setEditable:", menu.editable => bool];
    msg![(); text, "setSelectedRange:", selected => Units];
    if (menu.checked || menu.editable && !menu.field) && count > 0 && !menu.selected_text().contains(char::is_whitespace) {
        let checker = msg![Id; class(c"NSSpellChecker"), "sharedSpellChecker"];
        let wrong = msg![Units; checker, "checkSpellingOfString:startingAt:language:wrap:inSpellDocumentWithTag:wordCount:",
            string(&menu.text) => Id, start as isize => isize, std::ptr::null_mut() => Id, false => bool, document_tag() => isize, std::ptr::null_mut() => *mut isize];
        if wrong.start != NOT_FOUND && wrong.count > 0 && wrong.start >= start && wrong.start + wrong.count <= start + count {
            msg![(); text, "setSpellingState:range:", 1 => isize, wrong => Units];
            msg![(); text, "setSelectedRange:", wrong => Units];
        }
    }
    // (As high as its text first: growing later, it would take the word away from where it was put.)
    msg![(); text, "sizeToFit"];
    msg![(); text, "setFrameOrigin:", Point { x: 0.0, y: 0.0 } => Point];
    let now = shown_at(window, content, text, selected);
    let (x, y) = word.map_or((menu.at.0, menu.at.1), |w| (w.place.x, w.place.y + w.place.h));
    let to = in_view(content, f64::from(x + moved.0), f64::from(y + moved.1));
    msg![(); text, "setFrameOrigin:", Point { x: to.x - now.x, y: to.y - now.y } => Point];
    text
}

// ---- The menu ----

/// The submenus that are about a document's own text (its fonts, its checks, its substitutions, its letters' case), told by
/// an item they hold.
const NOT_A_PAGE_S: [&CStr; 5] =
    [c"orderFrontFontPanel:", c"showGuessPanel:", c"orderFrontSubstitutionsPanel:", c"uppercaseWord:", c"changeLayoutOrientation:"];

fn items(menu: Id) -> Vec<Id> {
    (0..msg![isize; menu, "numberOfItems"]).map(|i| msg![Id; menu, "itemAtIndex:", i => isize]).collect()
}

fn action_of(item: Id) -> &'static CStr {
    let action = msg![Sel; item, "action"];
    // SAFETY: a selector's name lives as long as the process.
    if action.is_null() { c"" } else { unsafe { CStr::from_ptr(sel_getName(action)) } }
}

/// One of the system's own words, in its language, else `word`.
fn system_word(bundle: Id, table: Option<&str>, word: &str) -> Id {
    if bundle.is_null() {
        return string(word);
    }
    msg![Id; bundle, "localizedStringForKey:value:table:", string(word) => Id, string(word) => Id, table.map_or(std::ptr::null_mut(), string) => Id]
}

fn app_kit() -> Id {
    msg![Id; class(c"NSBundle"), "bundleWithIdentifier:", string("com.apple.AppKit") => Id]
}

/// Our own command under an item: `on` when it has something to do.
fn give_command(item: Id, command: &Chosen, on: bool) {
    thread_local! { static TARGET: RefCell<Option<Id>> = const { RefCell::new(None) }; }
    let target = TARGET.with(|t| {
        *t.borrow_mut().get_or_insert_with(|| {
            let of = own_class(
                c"FrogLightMenuChoice",
                c"NSObject",
                &[(c"chosen:", chosen as *const c_void, c"v@:@"), (c"validateMenuItem:", may_choose as *const c_void, c"c@:@")],
            );
            msg![Id; msg![Id; of, "alloc"], "init"]
        })
    });
    let tag = COMMANDS.iter().position(|c| c == command).map_or(0, |i| i as isize + 1);
    msg![(); item, "setTag:", if on { tag } else { -tag } => isize];
    msg![(); item, "setTarget:", target => Id];
    msg![(); item, "setAction:", sel(c"chosen:") => Sel];
}

fn own_item(title: Id, command: &Chosen) -> Id {
    let item = msg![Id; msg![Id; class(c"NSMenuItem"), "alloc"], "initWithTitle:action:keyEquivalent:", title => Id, std::ptr::null_mut() => Sel, string("") => Id];
    give_command(item, command, true);
    msg![Id; item, "autorelease"]
}

/// A right button's press at a point of the content view.
fn press(window: Id, content: Id, at: Point) -> Id {
    let at = msg![Point; content, "convertPoint:toView:", at => Point, std::ptr::null_mut() => Id];
    let number = msg![isize; window, "windowNumber"];
    msg![Id; class(c"NSEvent"), "mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:",
        3 => usize, at => Point, 0 => usize, 0.0 => f64, number => isize, std::ptr::null_mut() => Id, 0 => isize, 1 => isize, 1.0 => f32]
}

/// The menu for what is under the pointer; None when there is nothing to offer (an application's empty areas).
fn menu_for(window: Id, content: Id, menu: &MenuAt, word: Option<&WordAt>, moved: (f32, f32)) -> Option<Id> {
    let has_text = menu.editable || !menu.selected.is_empty();
    let made = if has_text {
        let text = put_text(window, content, menu, word, moved);
        let chosen = msg![Units; text, "selectedRange"];
        let shown = shown_at(window, content, text, chosen);
        let made = msg![Id; text, "menuForEvent:", press(window, content, Point { x: shown.x + 1.0, y: shown.y + shown.h / 2.0 }) => Id];
        // (Asked beside a word, it selects another: what the page has selected stays.)
        msg![(); text, "setSelectedRange:", chosen => Units];
        made
    } else {
        std::ptr::null_mut()
    };
    let made = if made.is_null() { msg![Id; msg![Id; msg![Id; class(c"NSMenu"), "alloc"], "init"], "autorelease"] } else { made };
    if has_text {
        keep_a_page_s(made, menu);
    }
    let mut first = Vec::new();
    if menu.link.is_some() {
        first.push(own_item(system_word(app_kit(), Some("MenuCommands"), "Copy Link"), &Chosen::CopyLink));
    }
    if menu.image.is_some() {
        let path = "/System/Library/Frameworks/WebKit.framework/Versions/A/Frameworks/WebCore.framework";
        let web = msg![Id; class(c"NSBundle"), "bundleWithPath:", string(path) => Id];
        first.push(own_item(system_word(web, None, "Copy Image"), &Chosen::CopyImage));
        first.push(own_item(system_word(web, None, "Download Image"), &Chosen::SaveImage));
    }
    if !first.is_empty() && msg![isize; made, "numberOfItems"] > 0 {
        first.push(msg![Id; class(c"NSMenuItem"), "separatorItem"]);
    }
    for (i, item) in first.into_iter().enumerate() {
        msg![(); made, "insertItem:atIndex:", item => Id, i as isize => isize];
    }
    tidy_separators(made);
    (msg![isize; made, "numberOfItems"] > 0).then_some(made)
}

/// The text view's menu made the page's: without a document's submenus, its commands the page's own, « Select All » after
/// them in a field.
fn keep_a_page_s(made: Id, menu: &MenuAt) {
    let text = text_view();
    for item in items(made) {
        let action = action_of(item);
        let below = msg![Id; item, "submenu"];
        let document_s = !below.is_null() && items(below).into_iter().any(|i| NOT_A_PAGE_S.contains(&action_of(i)));
        // (What is pasted takes the style of where it goes already.)
        // Nor is a word of it reported to Apple from a view the user does not see.
        let no_page_s = [c"pasteAsPlainText:", c"_invokeProofreadingFeedbackReportConcern:"].contains(&action);
        if document_s || no_page_s || !menu.editable && [c"cut:", c"paste:"].contains(&action) {
            msg![(); made, "removeItem:", item => Id];
            continue;
        }
        let command = match action.to_bytes() {
            b"cut:" => Some(Chosen::Cut),
            b"copy:" => Some(Chosen::Copy),
            b"paste:" => Some(Chosen::Paste),
            _ => None,
        };
        if let Some(command) = command {
            let on = match command {
                Chosen::Cut | Chosen::Copy => !menu.selected.is_empty(),
                _ => crate::window_motion::mac::pasteboard_text().is_some_and(|t| !t.is_empty()),
            };
            let place = msg![isize; made, "indexOfItem:", item => Id];
            give_command(item, &command, on);
            if command == Chosen::Paste {
                let all = own_item(system_word(app_kit(), Some("MenuCommands"), "Select All"), &Chosen::SelectAll);
                msg![(); made, "insertItem:atIndex:", all => Id, place + 1 => isize];
            }
        } else if below.is_null() && !action.is_empty() && msg![Id; item, "target"].is_null() {
            msg![(); item, "setTarget:", text => Id];
        }
    }
}

/// No line first, last, or after another.
fn tidy_separators(menu: Id) {
    let mut before = true;
    for item in items(menu) {
        let line = msg![bool; item, "isSeparatorItem"];
        if line && before {
            msg![(); menu, "removeItem:", item => Id];
        }
        before = line;
    }
    if let Some(&last) = items(menu).last()
        && msg![bool; last, "isSeparatorItem"]
    {
        msg![(); menu, "removeItem:", last => Id];
    }
}

/// Opens the menu at the pointer, until the user chose or closed it; what they chose is for `take_chosen`. `moved`: where
/// the page is in the window.
pub fn open_menu(window: Id, menu: &MenuAt, word: Option<&WordAt>, moved: (f32, f32)) {
    autoreleased(|| {
        let content = msg![Id; window, "contentView"];
        if content.is_null() {
            return;
        }
        let Some(made) = menu_for(window, content, menu, word, moved) else { return };
        let text = text_view();
        if msg![Id; text, "superview"] != content {
            msg![(); content, "addSubview:", text => Id];
        }
        GIVEN.with(|g| *g.borrow_mut() = Some((menu.text.clone(), LOOKED_AT)));
        // The text view answers for the text while the menu is open: what the services are offered, what they may do.
        let before = msg![Id; window, "firstResponder"];
        msg![bool; window, "makeFirstResponder:", text => Id];
        let at = in_view(content, f64::from(menu.at.0 + moved.0), f64::from(menu.at.1 + moved.1));
        msg![(); class(c"NSMenu"), "popUpContextMenu:withEvent:forView:", made => Id, press(window, content, at) => Id, text => Id];
        msg![bool; window, "makeFirstResponder:", if before.is_null() { content } else { before } => Id];
        crate::js::wake();
    });
}

/// What the user chose in the menu opened last, once.
pub fn take_chosen() -> Vec<Chosen> {
    let mut chosen = CHOSEN.with(|c| std::mem::take(&mut *c.borrow_mut()));
    if let Some((given, turns)) = GIVEN.with(|g| g.borrow_mut().take()) {
        let now = autoreleased(|| text_of(msg![Id; text_view(), "string"]));
        if now != given {
            chosen.push(difference(&given, &now));
        } else if turns > 0 {
            GIVEN.with(|g| *g.borrow_mut() = Some((given, turns - 1)));
        }
    }
    chosen
}

/// What was put in a text in place of what, the whole of it.
fn difference(before: &str, now: &str) -> Chosen {
    let (a, b): (Vec<char>, Vec<char>) = (before.chars().collect(), now.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - same;
    let after = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count();
    // (Whole words, as they are chosen: the letters a suggestion shares with the word it replaces are part of both.)
    let word = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}' | '-');
    let start = a[..same].iter().rposition(|&c| !word(c)).map_or(0, |i| i + 1);
    let end = a.len() - after + a[a.len() - after..].iter().take_while(|&&c| word(c)).count();
    let long = |c: &[char]| c.iter().map(|c| c.len_utf16()).sum();
    let text = b[start..b.len() - (a.len() - end)].iter().collect();
    Chosen::Correct { text, start: long(&a[..start]), count: long(&a[start..end]) }
}

/// The menu as it would open, an item a line with what it does (`--context`); and `choose`, the first item of that action
/// or that title, chosen.
pub fn describe_menu(window: Id, menu: &MenuAt, word: Option<&WordAt>, moved: (f32, f32), choose: Option<&str>) -> Vec<String> {
    autoreleased(|| {
        let content = msg![Id; window, "contentView"];
        let Some(made) = menu_for(window, content, menu, word, moved) else { return Vec::new() };
        GIVEN.with(|g| *g.borrow_mut() = Some((menu.text.clone(), LOOKED_AT)));
        let mut said = Vec::new();
        let mut choose = choose;
        for item in items(made) {
            if msg![bool; item, "isSeparatorItem"] {
                said.push("-".to_owned());
                continue;
            }
            let title = text_of(msg![Id; item, "title"]);
            let ours = (action_of(item) == c"chosen:").then(|| msg![isize; item, "tag"]);
            let action = match ours {
                Some(tag) => format!("{:?}", COMMANDS[tag.unsigned_abs() - 1]),
                None => action_of(item).to_string_lossy().into_owned(),
            };
            let on = if ours.is_some_and(|tag| tag < 0) { " (off)" } else { "" };
            said.push(format!("{title} [{action}]{on}"));
            if choose.is_some_and(|c| c == action || c == title) {
                choose = None;
                let app = msg![Id; class(c"NSApplication"), "sharedApplication"];
                msg![bool; app, "sendAction:to:from:", msg![Sel; item, "action"] => Sel, msg![Id; item, "target"] => Id, item => Id];
            }
        }
        said
    })
}

// ---- What the page gives the pasteboard ----

pub fn copy_link(address: &str) {
    autoreleased(|| {
        let board = msg![Id; class(c"NSPasteboard"), "generalPasteboard"];
        msg![isize; board, "clearContents"];
        let url = msg![Id; class(c"NSURL"), "URLWithString:", string(address) => Id];
        if !url.is_null() {
            msg![bool; board, "writeObjects:", msg![Id; class(c"NSArray"), "arrayWithObject:", url => Id] => Id];
        }
        // SAFETY: AppKit's constant.
        msg![bool; board, "setString:forType:", string(address) => Id, unsafe { NSPasteboardTypeString } => Id];
    });
}

/// Puts an image's file on the pasteboard as a picture; false when macOS cannot read it.
pub fn copy_image(file: &[u8]) -> bool {
    autoreleased(|| {
        let data = msg![Id; class(c"NSData"), "dataWithBytes:length:", file.as_ptr() => *const u8, file.len() => usize];
        let image = msg![Id; msg![Id; class(c"NSImage"), "alloc"], "initWithData:", data => Id];
        if image.is_null() {
            return false;
        }
        msg![Id; image, "autorelease"];
        let board = msg![Id; class(c"NSPasteboard"), "generalPasteboard"];
        msg![isize; board, "clearContents"];
        msg![bool; board, "writeObjects:", msg![Id; class(c"NSArray"), "arrayWithObject:", image => Id] => Id]
    })
}

// ---- The spelling checker ----

/// The texts given to the checker, by the number it gave each, and what it found in them, by the same.
static ASKED: Mutex<Vec<(isize, String)>> = Mutex::new(Vec::new());
static FOUND: Mutex<Vec<(isize, Vec<Units>)>> = Mutex::new(Vec::new());

#[repr(C)]
struct BlockDescriptor {
    reserved: usize,
    size: usize,
}

/// A block that holds nothing (Apple's block ABI: a global one).
#[repr(C)]
pub(crate) struct Block {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const c_void,
    descriptor: *const BlockDescriptor,
}

// SAFETY: written by nobody.
unsafe impl Sync for Block {}

unsafe extern "C" {
    static _NSConcreteGlobalBlock: [*const c_void; 32];
}

static DESCRIPTOR: BlockDescriptor = BlockDescriptor { reserved: 0, size: std::mem::size_of::<Block>() };
static ON_FOUND: Block = block(found as *const c_void);

/// One that calls `invoke`, a function that takes the block first, then the block's own arguments.
pub(crate) const fn block(invoke: *const c_void) -> Block {
    Block { isa: (&raw const _NSConcreteGlobalBlock).cast(), flags: 1 << 28, reserved: 0, invoke, descriptor: &DESCRIPTOR }
}

/// On a thread of the system's.
unsafe extern "C" fn found(_: *const Block, number: isize, results: Id, _: Id, _: isize) {
    let words = autoreleased(|| {
        let count = if results.is_null() { 0 } else { msg![usize; results, "count"] };
        (0..count).map(|i| msg![Id; results, "objectAtIndex:", i => usize]).filter(|&r| msg![u64; r, "resultType"] == SPELLING).map(|r| msg![Units; r, "range"]).collect()
    });
    if let Ok(mut all) = FOUND.lock() {
        all.push((number, words));
    }
    crate::js::wake();
}

/// NSTextCheckingTypeSpelling.
const SPELLING: u64 = 2;

/// Gives a field's text to the user's checker, which answers later (`take_checked`).
pub fn check(text: String) {
    autoreleased(|| {
        let checker = msg![Id; class(c"NSSpellChecker"), "sharedSpellChecker"];
        let all = Units { start: 0, count: units(&text) };
        let number = msg![isize; checker, "requestCheckingOfString:range:types:options:inSpellDocumentWithTag:completionHandler:",
            string(&text) => Id, all => Units, SPELLING => u64, std::ptr::null_mut() => Id, document_tag() => isize, &raw const ON_FOUND => *const Block];
        if let Ok(mut asked) = ASKED.lock() {
            asked.push((number, text));
        }
    });
}

/// The texts the checker is done with, each with the misspelled words it has, in characters.
pub fn take_checked() -> Vec<(String, Vec<Range<usize>>)> {
    let (Ok(mut asked), Ok(mut found)) = (ASKED.lock(), FOUND.lock()) else { return Vec::new() };
    let mut done = Vec::new();
    found.retain(|(number, words)| {
        let Some(i) = asked.iter().position(|(n, _)| n == number) else { return true };
        let (_, text) = asked.remove(i);
        let words = words.iter().map(|&w| characters(&text, w)).collect();
        done.push((text, words));
        false
    });
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_menu_did_to_a_text_is_the_word_it_put_in_place_of_another() {
        let correct = |text: &str, start, count| Chosen::Correct { text: text.into(), start, count };
        assert_eq!(difference("Une grenouile saute.", "Une grenouille saute."), correct("grenouille", 4, 9));
        assert_eq!(difference("un oiseua", "un oiseau"), correct("oiseau", 3, 6));
        assert_eq!(difference("teh", "the"), correct("the", 0, 3));
        assert_eq!(difference("😀 oiseua vert", "😀 oiseau vert"), correct("oiseau", 3, 6), "in UTF-16 units");
        assert_eq!(difference("a la fin", "à la fin"), correct("à", 0, 1));
    }

    #[test]
    fn a_place_in_utf_16_units_is_one_in_characters() {
        let at = |start, count| characters("😀 été", Units { start, count });
        assert_eq!((at(0, 2), at(3, 3), at(3, 9), at(20, 1)), (0..1, 2..5, 2..5, 5..5));
    }
}
