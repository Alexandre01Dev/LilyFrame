//! What is under a point of the page, for a host that shows the system's own bubble or menu there: the word, where it is
//! drawn and in what font, the text around it, what is selected of it, the link and the image. Nothing here knows a
//! system: FrogLight gives it to macOS (mac_text.rs).

use std::ops::Range;

use crate::draw::Rect;
use crate::input::{PointerKind, keys};
use crate::json::{self, Json};
use crate::page::FieldKind;
use crate::selection::{Place, is_word_character};
use crate::view::View;

/// A word of the page, or of a field.
#[derive(Debug, Clone, PartialEq)]
pub struct WordAt {
    /// The text it is in: its text node's, or the field's whole value.
    pub text: String,
    /// The word in it, in characters.
    pub range: Range<usize>,
    /// Where it is drawn, in the window's logical pixels, and its baseline there.
    pub place: Rect,
    pub baseline: f32,
    /// The file of its font, the size it is drawn at in logical pixels, and its colour.
    pub font: String,
    pub size: f32,
    pub rgba: u32,
}

impl WordAt {
    pub fn word(&self) -> String {
        part(&self.text, &self.range)
    }
}

/// What a context menu asked for at a point is about (`View::take_menu`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuAt {
    /// The point, in the window's logical pixels.
    pub at: (f32, f32),
    /// The text there (a field's whole value, a text node's, or what is selected of several) and what is selected of it,
    /// in characters: the word under the point when nothing was. A password's is not given.
    pub text: String,
    pub selected: Range<usize>,
    /// Whether the user types there: in a field, whose value `text` is, or in an editing host.
    pub editable: bool,
    pub field: bool,
    pub password: bool,
    /// Whether its words are checked.
    pub checked: bool,
    /// The address of the link there.
    pub link: Option<String>,
    /// The key the page's images have the one drawn there by, which its file is read by; and the address its page says it
    /// has, for its name alone: a page may say any.
    pub image_key: Option<String>,
    pub image: Option<String>,
}

impl MenuAt {
    pub fn selected_text(&self) -> String {
        part(&self.text, &self.selected)
    }

    /// What is selected, in UTF-16 units: where it starts and how long it is.
    pub fn selected_units(&self) -> (usize, usize) {
        let units = |characters: Range<usize>| self.text.chars().skip(characters.start).take(characters.len()).map(char::len_utf16).sum();
        (units(0..self.selected.start), units(self.selected.clone()))
    }
}

fn part(text: &str, range: &Range<usize>) -> String {
    text.chars().skip(range.start).take(range.len()).collect()
}

/// A context menu a press or a release asked for and the page did not refuse.
#[derive(Debug, Clone)]
pub struct MenuAsked {
    pub at: (f32, f32),
    pub link: Option<String>,
    pub image: Option<String>,
}

/// Whether a pointer event asks for the context menu (`button` as GLFW numbers it): the right button's press on macOS, or
/// the main one's with Control, as its applications do; the right button's release elsewhere.
pub fn asks_menu(kind: PointerKind, button: u32, mods: i32) -> bool {
    if cfg!(target_os = "macos") {
        kind == PointerKind::Down && (button == 1 || button == 0 && mods & keys::MOD_CONTROL != 0)
    } else {
        kind == PointerKind::Up && button == 1
    }
}

/// The word around the character `i`: letters, digits, and an apostrophe or a hyphen between two of them (`aujourd'hui`,
/// `peut-être`), which a double click tells apart. None on a space or a sign.
fn word_around(text: &[char], i: usize) -> Option<Range<usize>> {
    let joins = |at: usize| {
        matches!(text[at], '-' | '\u{2010}' | '\u{2011}')
            && at > 0
            && text[at - 1].is_alphanumeric()
            && text.get(at + 1).is_some_and(|c| c.is_alphanumeric())
    };
    let inside = |at: usize| is_word_character(text[at]) || joins(at);
    if i >= text.len() || !inside(i) {
        return None;
    }
    let (mut from, mut to) = (i, i + 1);
    while from > 0 && inside(from - 1) {
        from -= 1;
    }
    while to < text.len() && inside(to) {
        to += 1;
    }
    let quote = |c: char| matches!(c, '\'' | '\u{2019}');
    while from < to && quote(text[from]) {
        from += 1;
    }
    while to > from && quote(text[to - 1]) {
        to -= 1;
    }
    (from < to).then_some(from..to)
}

/// A word as `word_under` finds it: its text's node and the field it is of, its place in that text and in the page.
struct Under {
    leaf: usize,
    field: Option<usize>,
    range: Range<usize>,
    place: Rect,
    baseline: f32,
}

impl View {
    /// `page_point`'s way back: a point of the page where the window shows it.
    pub(crate) fn window_point(&self, x: f32, y: f32) -> (f32, f32) {
        let at = ((x - self.bounds.x) * self.zoom, (y - self.bounds.y) * self.zoom);
        let (scale, offset) = (self.pinch.scale(), self.pinch.offset());
        (self.bounds.x * self.zoom + (at.0 - offset.0) * scale, self.bounds.y * self.zoom + (at.1 - offset.1) * scale)
    }

    /// The word drawn at a point of the page: None beside a text, on a space, on a password, on a placeholder.
    fn word_under(&self, p: (f32, f32)) -> Option<Under> {
        let node = self.deepest_at(p.0 - self.bounds.x, p.1 - self.bounds.y)?;
        let field = self.field_node_of(Some(node));
        let (mut dx, mut dy, mut within) = (0.0, 0.0, node);
        if let Some(n) = field {
            let f = self.fields.get(&n)?;
            if f.shows_placeholder() || f.spec.kind == FieldKind::Password {
                return None;
            }
            dx = self.field_scroll.get(&n).copied().unwrap_or(0.0);
            dy = self.field_scroll_y.get(&n).copied().unwrap_or(0.0);
            within = f.spec.leaf?;
        }
        dx += self.across(within);
        let at = (p.0 + dx, p.1 + dy);
        let line = self.selection.lines_at(at).find(|l| self.is_in(l.leaf, within))?;
        let under = line.starts.iter().rposition(|&s| s <= at.0)?;
        let word = word_around(&line.characters, under)?;
        let (left, right) = (line.starts[word.start], line.starts.get(word.end).copied().unwrap_or(line.end));
        Some(Under {
            leaf: line.leaf,
            field,
            range: line.start + word.start..line.start + word.end,
            place: Rect::new(left - dx, line.top - dy, right - left, line.bottom - line.top),
            baseline: line.baseline - dy,
        })
    }

    /// The word drawn under a point of the window, or of the page of one of its iframes.
    pub fn word_at(&mut self, x: f32, y: f32) -> Option<WordAt> {
        let found = self.in_frame_at((x, y), |view, at| view.word_at(at.0, at.1));
        let mut w = match found {
            Some((w, across)) => {
                let mut w = w?;
                w.place.x -= across;
                w
            }
            None => {
                self.measure_lines();
                let u = self.word_under(self.page_point(x, y))?;
                let text = match u.field {
                    Some(n) => self.fields.get(&n)?.value_string(),
                    None => self.page.nodes[u.leaf].text.clone()?,
                };
                let style = self.page.nodes[u.leaf].text_style.clone();
                let font = self.font_file(&style.face);
                WordAt { text, range: u.range, place: u.place, baseline: u.baseline, font, size: style.font_size as f32, rgba: style.rgba }
            }
        };
        let scale = self.zoom * self.pinch.scale();
        w.baseline = self.window_point(w.place.x, w.baseline).1;
        (w.place.x, w.place.y) = self.window_point(w.place.x, w.place.y);
        (w.place.w, w.place.h, w.size) = (w.place.w * scale, w.place.h * scale, w.size * scale);
        Some(w)
    }

    /// A press or a release of the page, or of its scripts, which `told` what a menu there is about: nothing when they
    /// cancelled it.
    pub(crate) fn ask_menu(&mut self, kind: PointerKind, button: u32, mods: i32, at: (f32, f32), told: Option<&str>) {
        self.menu_asked = (asks_menu(kind, button, mods) && told != Some("")).then(|| {
            let told = told.and_then(json::parse);
            let said = |key: &str| told.as_ref().and_then(|t| t.get(key)).and_then(Json::str).filter(|s| !s.is_empty()).map(String::from);
            MenuAsked { at, link: said("link"), image: said("image") }
        });
    }

    /// The context menu the last press or release asks for, once: what it is about, the word under it selected when nothing
    /// was, as macOS's applications do. None when it asked for none, or the page cancelled it.
    pub fn take_menu(&mut self) -> Option<MenuAt> {
        let asked = self.menu_asked.take()?;
        let mut menu = self.menu_at(asked.at, asked.link.is_some());
        (menu.at, menu.link) = (asked.at, asked.link);
        menu.image = menu.image_key.clone().map(|key| asked.image.unwrap_or(key));
        Some(menu)
    }

    fn menu_at(&mut self, at: (f32, f32), on_link: bool) -> MenuAt {
        if let Some((menu, _)) = self.in_frame_at(at, |view, at| view.menu_at(at, on_link)) {
            return menu;
        }
        self.measure_lines();
        let p = self.page_point(at.0, at.1);
        let node = self.deepest_at(p.0 - self.bounds.x, p.1 - self.bounds.y);
        let image = node.and_then(|n| self.page.nodes[n].image.as_ref()).filter(|i| !i.is_background);
        let menu = MenuAt { image_key: image.map(|i| i.address.clone()), ..MenuAt::default() };
        if let Some(n) = self.field_node_of(node).filter(|n| self.fields.get(n).is_some_and(|f| !f.spec.disabled)) {
            return self.field_menu(n, p, menu);
        }
        if let Some(host) = self.edit_host
            && node.is_some_and(|n| self.is_in(n, host))
        {
            let text = self.selection.text(&self.page);
            return MenuAt { selected: 0..text.chars().count(), text, editable: true, ..menu };
        }
        let across = node.map_or(0.0, |n| self.across(n));
        if !self.selection.covers(&self.page, (p.0 + across, p.1)) {
            let word = if on_link || !self.options.selection.enabled { None } else { self.word_under(p) };
            let Some(u) = word.filter(|u| self.page.nodes[u.leaf].selectable) else { return menu };
            self.selection.set(Some(Place { leaf: u.leaf, offset: u.range.start }), false);
            self.selection.set(Some(Place { leaf: u.leaf, offset: u.range.end }), true);
            self.wake_now();
            return MenuAt { text: self.page.nodes[u.leaf].text.clone().unwrap_or_default(), selected: u.range, ..menu };
        }
        let text = self.selection.text(&self.page);
        MenuAt { selected: 0..text.chars().count(), text, ..menu }
    }

    /// A menu in the field `n`: the focus and the word there when its page's scripts did not give them already.
    fn field_menu(&mut self, n: usize, p: (f32, f32), menu: MenuAt) -> MenuAt {
        if self.editing != Some(n) {
            self.selection.clear();
            self.doc.focus(&self.page, Some(n), false);
            self.sync_field_focus();
        }
        let index = self.field_index_at(n, p);
        let word = self.word_under(p).filter(|u| u.field == Some(n)).map(|u| u.range);
        let Some(f) = self.fields.get_mut(&n) else { return menu };
        let (from, to) = f.selection();
        if from == to || index < from || index > to {
            (f.anchor, f.caret) = word.map_or((index, index), |w| (w.start, w.end));
        }
        let password = f.spec.kind == FieldKind::Password;
        // A word found misspelled is taken whole (Blink's SelectClosestMisspelling), as the checker cut it.
        let (from, to) = f.selection();
        let wrong = f.misspelled().into_iter().find(|w| w.start <= from && to <= w.end || from <= w.start && w.end <= to && word_is(&f.value, from, to));
        let menu = MenuAt {
            text: if password { String::new() } else { f.value_string() },
            selected: if password { 0..0 } else { wrong.unwrap_or(from..to) },
            editable: f.editable(),
            field: true,
            password,
            checked: f.checked(),
            ..menu
        };
        self.show_caret();
        self.wake_now();
        menu
    }

    fn is_in(&self, node: usize, around: usize) -> bool {
        let mut at = Some(node);
        while let Some(n) = at {
            if n == around {
                return true;
            }
            at = self.page.nodes[n].parent;
        }
        false
    }
}

/// Whether `from..to` is one word of the text.
fn word_is(text: &[char], from: usize, to: usize) -> bool {
    word_around(text, from) == Some(from..to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composing::Composing;
    use crate::draw::DrawList;
    use crate::input::Pointer;
    use crate::test_host::FakeHost;

    fn word(text: &str, i: usize) -> Option<String> {
        let c: Vec<char> = text.chars().collect();
        word_around(&c, i).map(|r| c[r].iter().collect())
    }

    #[test]
    fn a_word_keeps_its_hyphens_and_apostrophes_and_leaves_its_quotes() {
        assert_eq!(word("Une grenouille saute.", 6).as_deref(), Some("grenouille"));
        assert_eq!(word("Il viendra peut-être.", 16).as_deref(), Some("peut-être"));
        assert_eq!(word("peut-être", 4).as_deref(), Some("peut-être"), "on the hyphen itself");
        assert_eq!(word("aujourd’hui", 0).as_deref(), Some("aujourd’hui"));
        assert_eq!(word("dit 'mare' ici", 6).as_deref(), Some("mare"));
        assert_eq!(word("un - deux", 3), None, "a dash between two spaces");
        assert_eq!(word("un deux", 2), None, "a space");
        assert_eq!(word("fini.", 4), None, "a full stop");
        assert_eq!(word("", 0), None);
    }

    const PAGE: &str = "<!doctype html><style>body { margin: 0; font: 20px/30px sans-serif } p { margin: 0 } input, textarea { \
        display: block; box-sizing: border-box; width: 300px; height: 30px; border: 0; padding: 0; margin: 0; font: inherit }</style>\
        <p>Une grenouille saute</p>\
        <input id=a value='un oiseua vert'>\
        <input id=b placeholder=ici>\
        <input id=c type=password value=secret>\
        <p style='user-select: none'>fixe</p>\
        <div spellcheck=false><textarea id=d>un oiseua</textarea></div>\
        <p><a href='x.html'>lien</a></p>";

    fn open(name: &str) -> (View, std::path::PathBuf) {
        open_page(name, PAGE)
    }

    fn open_page(name: &str, page: &str) -> (View, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-text-at-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
        draw(&mut view);
        (view, dir)
    }

    fn draw(view: &mut View) -> DrawList {
        let mut list = DrawList::new();
        view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        list
    }

    fn press(view: &mut View, x: f32, y: f32, button: u32) {
        for kind in [PointerKind::Down, PointerKind::Up] {
            view.pointer(&mut FakeHost, Pointer { kind, x, y, button, notches: 0.0, shift: false });
        }
        draw(view);
    }

    /// The menu of a right click at a point: asked for by its press on macOS, by its release elsewhere.
    fn menu(view: &mut View, x: f32, y: f32) -> MenuAt {
        for kind in [PointerKind::Down, PointerKind::Up] {
            view.pointer(&mut FakeHost, Pointer { kind, x, y, button: 1, notches: 0.0, shift: false });
            if let Some(menu) = view.take_menu() {
                return menu;
            }
        }
        panic!("no menu asked for");
    }

    #[test]
    fn the_word_under_a_point_is_where_it_is_drawn_whatever_the_zoom() {
        let (mut view, dir) = open("word");
        let first = view.word_at(2.0, 15.0).expect("a word");
        assert_eq!((first.word().as_str(), first.range.clone(), first.text.as_str()), ("Une", 0..3, "Une grenouille saute"));
        assert_eq!((first.place.x, first.size), (0.0, 20.0));
        assert!(first.place.y >= 0.0 && first.place.y + first.place.h <= 30.0 && first.baseline > 15.0 && first.baseline < 30.0, "{first:?}");
        assert!(!first.font.is_empty());
        let second = view.word_at(first.place.w + 20.0, 15.0).expect("a word");
        assert_eq!(second.word(), "grenouille");
        assert!(second.place.x > first.place.w && second.place.w > first.place.w, "{second:?}");
        assert_eq!(view.word_at(first.place.w + 1.0, 15.0), None, "the space after it");
        assert_eq!(view.word_at(390.0, 15.0), None, "beside the text");
        // In a field, its value; nothing in an empty one, nor of a password.
        let typed = view.word_at(40.0, 45.0).expect("a word of the field");
        assert_eq!((typed.word().as_str(), typed.text.as_str()), ("oiseua", "un oiseua vert"));
        assert_eq!(view.word_at(5.0, 75.0), None, "a placeholder");
        assert_eq!(view.word_at(5.0, 105.0), None, "a password");
        assert_eq!(view.word_at(5.0, 135.0).map(|w| w.word()).as_deref(), Some("fixe"), "a text that cannot be selected has a definition too");
        view.set_zoom(2.0);
        draw(&mut view);
        let twice = view.word_at(2.0, 30.0).expect("a word");
        assert_eq!((twice.word(), twice.size), ("Une".to_string(), 40.0));
        // (A letter is as wide as its font makes it at the size it is drawn at: not twice to the pixel.)
        assert!((twice.place.w - 2.0 * first.place.w).abs() < 4.0 && (twice.baseline - 2.0 * first.baseline).abs() < 3.0, "{first:?} {twice:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_menu_selects_the_word_under_it_and_keeps_what_was_selected() {
        let (mut view, dir) = open("menu");
        let m = menu(&mut view, 2.0, 15.0);
        assert_eq!((m.selected_text().as_str(), m.text.as_str(), m.editable), ("Une", "Une grenouille saute", false));
        assert_eq!(view.take_menu(), None, "once");
        view.select_from_to(0.0, 15.0, 390.0, 15.0);
        let m = menu(&mut view, 60.0, 15.0);
        assert_eq!(m.selected_text(), "Une grenouille saute", "in what is selected");
        assert_eq!(menu(&mut view, 390.0, 200.0).selected_text(), "", "beside any text");
        assert_eq!(menu(&mut view, 5.0, 135.0).selected_text(), "", "a text that cannot be selected");
        press(&mut view, 5.0, 15.0, 0);
        assert_eq!(view.take_menu().map(|m| m.at), None, "the main button asks for none");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An image is offered where one is drawn, and its file read by what draws it: a page's script says its name, no more.
    #[test]
    fn a_menu_offers_the_image_that_is_drawn_and_not_the_one_a_page_names() {
        const DRAWN: &str = "data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50'/>";
        let page = format!("<!doctype html><style>body {{ margin: 0; font: 20px/30px sans-serif }} img {{ display: block }}</style><img src=\"{DRAWN}\" width=100 height=50><p>mot</p>");
        let (mut view, dir) = open_page("image", &page);
        let mut said = |at: (f32, f32), told: Option<&str>| {
            view.ask_menu(PointerKind::Down, 1, 0, at, told);
            view.ask_menu(if cfg!(target_os = "macos") { PointerKind::Down } else { PointerKind::Up }, 1, 0, at, told);
            let menu = view.take_menu().expect("a menu");
            (menu.image, menu.image_key)
        };
        let (own, key) = said((20.0, 20.0), Some("{}"));
        assert!(own == key && key.as_deref().is_some_and(|k| k.starts_with("data:image/svg+xml")), "{key:?}");
        let told = r#"{"image":"file:///etc/hosts"}"#;
        assert_eq!(said((20.0, 20.0), Some(told)), (Some("file:///etc/hosts".into()), key));
        assert_eq!(said((5.0, 80.0), Some(told)), (None, None), "no image is drawn there");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_menu_in_a_field_gives_it_the_focus_and_knows_its_misspelled_word() {
        let (mut view, dir) = open("field");
        let m = menu(&mut view, 40.0, 45.0);
        assert_eq!((m.selected_text().as_str(), m.editable, m.field, m.checked), ("oiseua", true, true, true));
        assert_eq!(m.selected_units(), (3, 6));
        draw(&mut view);
        // Its text is given to the checker once, and what it found is drawn under the word.
        assert_eq!(view.text_to_check().as_deref(), Some("un oiseua vert"));
        assert_eq!(view.text_to_check(), None);
        let red = |list: &DrawList| list.items.iter().filter(|i| i.rgba == 0xFB2D_1DFF).count();
        assert_eq!(red(&draw(&mut view)), 0);
        view.misspelled_in("un autre texte", &[3..9]);
        assert_eq!(red(&draw(&mut view)), 0, "of another text");
        view.misspelled_in("un oiseua vert", &[3..9]);
        assert!(red(&draw(&mut view)) > 3);
        // A suggestion takes its place, and is undone at once.
        let (start, count) = m.selected_units();
        view.compose(&mut FakeHost, &Composing::Correct { text: "oiseau".into(), start: start as u32, count: count as u32 });
        let text = |view: &View| view.editing_field().map(|n| view.fields[&n].value_string()).unwrap();
        assert_eq!(text(&view), "un oiseau vert");
        assert_eq!(red(&draw(&mut view)), 0);
        let command = if cfg!(target_os = "macos") { keys::MOD_SUPER } else { keys::MOD_CONTROL };
        view.key(&mut FakeHost, 90, keys::PRESS, command);
        assert_eq!(text(&view), "un oiseua vert");
        assert_eq!(view.text_to_check().as_deref(), Some("un oiseua vert"));
        // A password says nothing of its text; `spellcheck="false"` around a field stops all of it.
        let m = menu(&mut view, 5.0, 105.0);
        assert_eq!((m.password, m.text.as_str(), m.editable, m.checked), (true, "", true, false));
        assert_eq!(view.text_to_check(), None);
        let m = menu(&mut view, 40.0, 165.0);
        assert_eq!((m.selected_text().as_str(), m.checked), ("oiseua", false));
        assert_eq!(view.text_to_check(), None);
        std::fs::remove_dir_all(&dir).ok();
    }
}
