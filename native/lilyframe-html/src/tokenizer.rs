//! The HTML tokenizer (HTML §13.2.5) on the bytes of its input: a run of text is one token and a slice of the input when
//! nothing in it changes; an attribute is two slices; a character is looked at once. Parse errors are not reported (they
//! change nothing in the tree). It is the standard's machine with the states that differ only by such errors, or that
//! only wait for the next character of a word (`<!-`, `</scr`), left out.
//!
//! The input may come in chunks (`next`, `last` false). What cannot be told yet stays in the input, a few bytes (the
//! start of a word, of a reference); the rest of a token cut by the end of a chunk is kept apart (`Tokenizer::save`), so
//! that no character is read again however small the chunks are.

use crate::doctype::Doctype;
use crate::names::{self, Name, Names};
use crate::references::{self, Reference};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Data,
    /// The text of a title or a textarea: references, and the element's end tag alone.
    Rcdata,
    /// The text of a style, an iframe…: its end tag alone.
    Rawtext,
    Script,
    /// In a script, past `<!--`.
    ScriptEscaped,
    /// In a script, past `<!--` and then `<script`: a `</script>` does not end it.
    ScriptDoubleEscaped,
    Plaintext,
    Cdata,
    TagName,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValueDouble,
    AttributeValueSingle,
    AttributeValueUnquoted,
    AfterAttributeValueQuoted,
    SelfClosing,
    /// Just past `<!--`, where `>` and `->` end the comment.
    CommentStart,
    Comment,
    BogusComment,
    Doctype,
    /// Past `<?`: a processing instruction's target, or a comment if it is none.
    Instruction,
    InstructionData,
}

/// A part of the source, or of what the tokenizer wrote apart (`Tokenizer::kept`).
#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
    kept: bool,
}

#[derive(Clone, Copy, Debug)]
struct Attribute {
    name: Span,
    value: Span,
}

/// A tag. Its name and its attributes' names are in lower case; of two attributes of one name the first is kept; an end
/// tag has none.
#[derive(Clone, Copy)]
pub struct Tag<'t> {
    pub(crate) name: Name,
    text: &'t str,
    pub(crate) self_closing: bool,
    attributes: &'t [Attribute],
    source: &'t str,
    kept: &'t str,
}

impl<'t> Tag<'t> {
    /// A tag the tree builder makes up (an implied `<body>`).
    pub(crate) fn implied(name: Name) -> Tag<'static> {
        Tag { name, text: names::KNOWN[name.0 as usize], self_closing: false, attributes: &[], source: "", kept: "" }
    }

    pub(crate) fn renamed(self, name: Name) -> Tag<'t> {
        Tag { name, text: names::KNOWN[name.0 as usize], ..self }
    }

    /// Its name, in lower case.
    #[inline]
    pub fn name(&self) -> &'t str {
        self.text
    }

    /// Its attributes, in their order.
    #[inline]
    pub fn attributes(&self) -> impl ExactSizeIterator<Item = (&'t str, &'t str)> + use<'t> {
        let (source, kept) = (self.source, self.kept);
        let text = move |s: Span| if s.kept { &kept[s.start..s.end] } else { &source[s.start..s.end] };
        self.attributes.iter().map(move |a| (text(a.name), text(a.value)))
    }

    pub fn attribute(&self, name: &str) -> Option<&'t str> {
        self.attributes().find(|(n, _)| *n == name).map(|(_, value)| value)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Token<'t> {
    Doctype(&'t Doctype),
    Start(&'t Tag<'t>),
    End(&'t Tag<'t>),
    Comment(&'t str),
    /// A processing instruction (`<?target data?>`, as Chromium parses them in HTML).
    Instruction(&'t str, &'t str),
    Text(&'t str),
    Eof,
}

/// What `advance` stopped at.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Found {
    Doctype,
    Tag { end: bool },
    Comment(Piece),
    Instruction(Piece),
    Text(Piece),
    Eof,
    /// The input so far is used up, and more may come.
    Pause,
}

/// The text of a token: a part of the source, or what is in `Tokenizer::piece`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Piece {
    Source(usize, usize),
    Written,
}

pub(crate) struct Tokenizer {
    pub names: Names,
    pub state: State,
    /// Where the input is read next.
    pub at: usize,
    /// A NUL of this text is U+FFFD, and not left out: `<![CDATA[` opens a section. The tree builder says so after each
    /// token: in foreign content (`foreign`), and for the NUL in an element's text too (`text`).
    pub foreign: bool,
    /// What `foreign` is from the next token on. A fragment's first token is read as HTML's whatever its context (Chromium
    /// 152), and a `<` that opens nothing ends a token there, though its text is one with what came before.
    pub foreign_next: bool,
    pub text: bool,
    /// The start tag before this text: the one whose end tag ends it. None in a fragment whose context is such an
    /// element: `</title>` stays text in the title it is given to (Chromium 152).
    last_start: Option<Name>,
    end: bool,
    name: Name,
    self_closing: bool,
    attributes: Vec<Attribute>,
    /// How many of `attributes` have no part in the source any more (`save`).
    saved: usize,
    /// The names of a tag of many attributes: a list is looked through for a few only.
    many: HashSet<Box<str>>,
    /// The attribute being read has the name of one before it: it is dropped.
    repeated: bool,
    /// What the attributes' names and values are when the source does not have them as they are.
    kept: String,
    /// The token's text so far when the source does not have it as it is, and where the rest of it starts there.
    piece: String,
    written: bool,
    run: usize,
    target: String,
    doctype: Doctype,
}

const REPLACEMENT: char = '\u{fffd}';
const NOWHERE: Span = Span { start: 0, end: 0, kept: true };

// What a byte is in a tag.
const SPACE: u8 = 1;
/// Ends a tag's name: white space, `/`, `>`.
const ENDS_NAME: u8 = 2;
/// Is not itself in a name: an upper-case letter, NUL.
const CHANGES: u8 = 4;
/// Ends an attribute's name: those of a tag's, `=`.
const ENDS_ATTRIBUTE: u8 = 8;
/// Ends a run of an unquoted value: white space, `>`, `&`, NUL.
const ENDS_VALUE: u8 = 16;

static CLASS: [u8; 256] = {
    let mut class = [0u8; 256];
    let mut c = 0;
    while c < 256 {
        let b = c as u8;
        let space = matches!(b, b'\t' | b'\n' | 0x0c | b'\r' | b' ');
        let mut bits = 0;
        if space {
            bits |= SPACE | ENDS_NAME | ENDS_ATTRIBUTE | ENDS_VALUE;
        }
        if matches!(b, b'/' | b'>') {
            bits |= ENDS_NAME | ENDS_ATTRIBUTE;
        }
        if b == b'=' {
            bits |= ENDS_ATTRIBUTE;
        }
        if b.is_ascii_uppercase() || b == 0 {
            bits |= CHANGES;
        }
        if matches!(b, b'>' | b'&' | 0) {
            bits |= ENDS_VALUE;
        }
        class[c] = bits;
        c += 1;
    }
    class
};

#[inline]
pub(crate) fn is_space(b: u8) -> bool {
    CLASS[b as usize] & SPACE != 0
}

/// The first place from `i` of one of three bytes (or the end), eight bytes at a time.
#[inline]
fn find<const A: u8, const B: u8, const C: u8>(b: &[u8], mut i: usize) -> usize {
    const LOW: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    // A byte's high bit is set where the byte is zero; one above it may be too, never one below: the first is right.
    let zero = |w: u64| w.wrapping_sub(LOW) & !w;
    while let Some(word) = b.get(i..).and_then(|rest| rest.first_chunk::<8>()) {
        let w = u64::from_le_bytes(*word);
        let found = (zero(w ^ (A as u64 * LOW)) | zero(w ^ (B as u64 * LOW)) | zero(w ^ (C as u64 * LOW))) & HIGH;
        if found != 0 {
            return i + found.trailing_zeros() as usize / 8;
        }
        i += 8;
    }
    while i < b.len() && b[i] != A && b[i] != B && b[i] != C {
        i += 1;
    }
    i
}

/// Whether a word is there.
#[derive(PartialEq)]
enum Is {
    Yes,
    No,
    /// The input so far ends within it.
    More,
}

/// Whether `b` has, from `i`, this word (in lower case) in any case.
fn word(b: &[u8], i: usize, word: &[u8], last: bool) -> Is {
    let there = &b[i.min(b.len())..];
    let n = there.len().min(word.len());
    match there[..n].eq_ignore_ascii_case(&word[..n]) {
        true if n == word.len() => Is::Yes,
        true if !last => Is::More,
        _ => Is::No,
    }
}

/// The same, the word followed by the end of a tag's name.
fn tag_word(b: &[u8], i: usize, name: &[u8], last: bool) -> Is {
    match word(b, i, name, last) {
        Is::Yes => match b.get(i + name.len()) {
            Some(&c) if CLASS[c as usize] & ENDS_NAME != 0 => Is::Yes,
            None if !last => Is::More,
            _ => Is::No,
        },
        other => other,
    }
}

impl Tokenizer {
    pub fn new(state: State) -> Tokenizer {
        Tokenizer {
            names: Names::default(),
            state,
            at: 0,
            foreign: false,
            foreign_next: false,
            text: false,
            last_start: None,
            end: false,
            name: names::HTML,
            self_closing: false,
            attributes: Vec::new(),
            saved: 0,
            many: HashSet::new(),
            repeated: false,
            kept: String::new(),
            piece: String::new(),
            written: false,
            run: 0,
            target: String::new(),
            doctype: Doctype::default(),
        }
    }

    pub fn doctype(&self) -> &Doctype {
        &self.doctype
    }

    pub fn tag<'t>(&'t self, source: &'t str) -> Tag<'t> {
        Tag {
            name: self.name,
            text: self.names.text(self.name),
            self_closing: self.self_closing,
            attributes: &self.attributes,
            source,
            kept: &self.kept,
        }
    }

    pub fn text_of<'t>(&'t self, source: &'t str, piece: Piece) -> &'t str {
        match piece {
            Piece::Source(start, end) => &source[start..end],
            Piece::Written => &self.piece,
        }
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    // ---- The text of a token being read. ----

    #[inline]
    fn begin(&mut self, at: usize) {
        self.run = at;
        if self.written {
            self.piece.clear();
            self.written = false;
        }
    }

    /// What was read up to `at` written apart, and the token's text going on from `next`.
    fn write(&mut self, source: &str, at: usize, next: usize) {
        self.piece.push_str(&source[self.run..at]);
        self.written = true;
        self.run = next;
    }

    #[inline]
    fn piece_to(&mut self, source: &str, end: usize) -> Piece {
        if self.written {
            self.write(source, end, end);
            Piece::Written
        } else {
            Piece::Source(self.run, end)
        }
    }

    /// The end of the input in a token: what is read of it is kept apart, and the input from `at` on asked for again.
    #[cold]
    fn save(&mut self, source: &str, at: usize) -> Found {
        self.write(source, at, at);
        for a in &mut self.attributes[self.saved..] {
            for span in [&mut a.name, &mut a.value] {
                *span = kept(&mut self.kept, source, *span);
            }
        }
        self.saved = self.attributes.len();
        self.at = at;
        Found::Pause
    }

    /// The input before `at` is gone (`Stream`): the text goes on from the start of what is left.
    pub fn dropped(&mut self) {
        self.at = 0;
        self.run = 0;
    }

    // ---- The tokens. ----

    /// Reads `source` on to the next token. `last`: nothing comes after it.
    #[inline]
    pub fn advance(&mut self, source: &str, last: bool) -> Found {
        loop {
            let found = match self.state {
                State::Data => self.data(source, last),
                State::Rcdata | State::Rawtext => self.raw(source, last),
                State::Script | State::ScriptEscaped | State::ScriptDoubleEscaped => self.script(source, last),
                State::Plaintext => self.plaintext(source, last),
                State::Cdata => self.cdata(source, last),
                State::CommentStart | State::Comment => self.comment(source, last),
                State::BogusComment => self.bogus_comment(source, last),
                State::Doctype => self.document_type(source, last),
                State::Instruction | State::InstructionData => self.instruction(source, last),
                _ => self.in_tag(source, last),
            };
            if let Some(found) = found {
                return found;
            }
        }
    }

    /// The text up to `at`, if there is some.
    #[inline]
    fn text_to(&mut self, source: &str, at: usize) -> Option<Found> {
        self.at = at;
        if self.run == at && self.piece.is_empty() {
            return None;
        }
        Some(Found::Text(self.piece_to(source, at)))
    }

    /// The end of the input so far, the text before it given first.
    #[inline]
    fn end_of_input(&mut self, source: &str, at: usize, last: bool) -> Option<Found> {
        let found = self.text_to(source, at);
        Some(found.unwrap_or(if last { Found::Eof } else { Found::Pause }))
    }

    /// Text starts at `at`: what was written of the last token's is no part of it.
    #[inline]
    fn begin_text(&mut self) {
        self.run = self.at;
        self.piece.clear();
        self.written = false;
    }

    /// A character of the text that is not itself: `with`, then the text from `next` on.
    fn put(&mut self, source: &str, at: usize, with: &str, next: usize) {
        self.write(source, at, next);
        self.piece.push_str(with);
    }

    /// Reads the reference at `i` into the token's text: where the text goes on, or None when more input is needed.
    #[inline]
    fn refer(&mut self, source: &str, i: usize, attribute: bool, last: bool) -> Option<usize> {
        match references::read(source, i, attribute, last) {
            Reference::Ampersand => Some(i + 1),
            Reference::Named(value, end) => {
                self.put(source, i, value, end);
                Some(end)
            }
            Reference::Numeric(value, end) => {
                self.write(source, i, end);
                self.piece.push(value);
                Some(end)
            }
            Reference::More => None,
        }
    }

    fn data(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        self.begin_text();
        let mut i = self.at;
        loop {
            i = find::<b'<', b'&', 0>(b, i);
            match b.get(i) {
                None => return self.end_of_input(source, i, last),
                Some(b'<') => match b.get(i + 1) {
                    Some(c) if c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?') => {
                        if let Some(text) = self.text_to(source, i) {
                            return Some(text);
                        }
                        return self.markup(source, i, last);
                    }
                    None if !last => return self.end_of_input(source, i, last),
                    next => {
                        if i > self.at {
                            self.foreign = self.foreign_next;
                        }
                        // (Chromium 152: the NUL is replaced when the tag is looked for, and is then a character of the text.)
                        if next == Some(&0) {
                            self.put(source, i, "<\u{fffd}", i + 2);
                            i += 1;
                        }
                        i += 1;
                    }
                },
                Some(b'&') => match self.refer(source, i, false, last) {
                    Some(next) => i = next,
                    None => return self.end_of_input(source, i, last),
                },
                Some(_) => {
                    self.put(source, i, if self.foreign { "\u{fffd}" } else { "" }, i + 1);
                    i += 1;
                }
            }
        }
    }

    /// What `<` begins, at `i`: a tag, a comment…, its state entered, or text again.
    fn markup(&mut self, source: &str, i: usize, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        let more = |t: &mut Tokenizer| {
            t.at = i;
            Some(Found::Pause)
        };
        match b[i + 1] {
            b'/' => match b.get(i + 2) {
                Some(c) if c.is_ascii_alphabetic() => self.begin_tag(true, i + 2),
                // `</>` is nothing at all.
                Some(b'>') => self.at = i + 3,
                Some(_) => self.enter(State::BogusComment, i + 2),
                None if !last => return more(self),
                None => {
                    self.at = b.len();
                    return Some(Found::Text(Piece::Source(i, b.len())));
                }
            },
            b'!' => {
                for (start, state) in [("--", State::CommentStart), ("doctype", State::Doctype), ("[CDATA[", State::Cdata)] {
                    if state == State::Cdata && b.get(i + 2..i + 9).is_some_and(|w| w != start.as_bytes()) {
                        break;
                    }
                    match word(b, i + 2, start.as_bytes(), last) {
                        // (Out of foreign content, a comment that starts with it.)
                        Is::Yes if state == State::Cdata && !self.foreign => break,
                        Is::Yes => {
                            self.enter(state, i + 2 + start.len());
                            return None;
                        }
                        Is::More => return more(self),
                        Is::No => {}
                    }
                }
                self.enter(State::BogusComment, i + 2);
            }
            // (Its text has the `?`: a comment's, if it is no processing instruction.)
            b'?' => self.enter(State::Instruction, i + 1),
            _ => self.begin_tag(false, i + 1),
        }
        None
    }

    fn enter(&mut self, state: State, at: usize) {
        self.state = state;
        self.at = at;
        self.begin(at);
    }

    /// The text of a title or a textarea (its references read), or of a style, an iframe…
    fn raw(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        let references = self.state == State::Rcdata;
        // (Chromium 152 leaves a NUL out of a title's text only where the title is a fragment's context.)
        let replacement = if references && !self.text && !self.foreign { "" } else { "\u{fffd}" };
        self.begin_text();
        let mut i = self.at;
        loop {
            i = if references { find::<b'<', b'&', 0>(b, i) } else { find::<b'<', 0, 0>(b, i) };
            match b.get(i) {
                None => return self.end_of_input(source, i, last),
                Some(b'<') => match self.closes(b, i, last) {
                    Is::Yes => return self.close(source, i),
                    Is::More => return self.end_of_input(source, i, last),
                    Is::No => {
                        i += 1;
                        if replacement.is_empty() {
                            // (A NUL where the end tag's name was looked for is replaced all the same.)
                            i += usize::from(b.get(i) == Some(&b'/'));
                            while b[i - 1] != b'<' && b.get(i).is_some_and(u8::is_ascii_alphabetic) {
                                i += 1;
                            }
                            if b.get(i) == Some(&0) {
                                self.put(source, i, "\u{fffd}", i + 1);
                                i += 1;
                            }
                        }
                    }
                },
                Some(b'&') => match self.refer(source, i, false, last) {
                    Some(next) => i = next,
                    None => return self.end_of_input(source, i, last),
                },
                Some(_) => {
                    self.put(source, i, replacement, i + 1);
                    i += 1;
                }
            }
        }
    }

    /// Whether the end tag of the element whose text is read is at `i` ("an appropriate end tag token").
    fn closes(&self, b: &[u8], i: usize, last: bool) -> Is {
        match (b.get(i + 1), self.last_start) {
            (Some(b'/'), Some(name)) => tag_word(b, i + 2, self.names.text(name).as_bytes(), last),
            (None, Some(_)) if !last => Is::More,
            _ => Is::No,
        }
    }

    /// That end tag, the text before it given first.
    fn close(&mut self, source: &str, i: usize) -> Option<Found> {
        let text = self.text_to(source, i);
        if text.is_none() {
            self.begin_tag(true, i + 2);
        }
        text
    }

    fn script(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        self.begin_text();
        let mut i = self.at;
        loop {
            i = if self.state == State::Script { find::<b'<', 0, 0>(b, i) } else { find::<b'<', b'-', 0>(b, i) };
            match b.get(i) {
                None => return self.end_of_input(source, i, last),
                Some(b'<') if self.state == State::ScriptDoubleEscaped => match tag_word(b, i + 1, b"/script", last) {
                    Is::Yes => {
                        self.state = State::ScriptEscaped;
                        i += 9;
                    }
                    Is::More => return self.end_of_input(source, i, last),
                    Is::No => i += 1,
                },
                Some(b'<') => {
                    match self.closes(b, i, last) {
                        Is::Yes => return self.close(source, i),
                        Is::More => return self.end_of_input(source, i, last),
                        Is::No => {}
                    }
                    let (start, state) = match self.state {
                        // (Its two dashes are the first of a `-->` too: `<!-->` opens nothing.)
                        State::Script => (word(b, i + 1, b"!--", last), State::ScriptEscaped),
                        _ => (tag_word(b, i + 1, b"script", last), State::ScriptDoubleEscaped),
                    };
                    match start {
                        Is::Yes => {
                            self.state = state;
                            i += 2;
                        }
                        Is::More => return self.end_of_input(source, i, last),
                        Is::No => i += 1,
                    }
                }
                Some(b'-') => match word(b, i, b"-->", last) {
                    Is::Yes => {
                        self.state = State::Script;
                        i += 3;
                    }
                    Is::More => return self.end_of_input(source, i, last),
                    Is::No => i += 1,
                },
                Some(_) => {
                    self.put(source, i, "\u{fffd}", i + 1);
                    i += 1;
                }
            }
        }
    }

    fn plaintext(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        self.begin_text();
        let mut i = find::<0, 0, 0>(b, self.at);
        while i < b.len() {
            self.put(source, i, "\u{fffd}", i + 1);
            i = find::<0, 0, 0>(b, i + 1);
        }
        self.end_of_input(source, i, last)
    }

    fn cdata(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        self.begin_text();
        let mut i = self.at;
        loop {
            i = find::<b']', 0, 0>(b, i);
            match b.get(i) {
                None => return self.end_of_input(source, i, last),
                Some(b']') => match word(b, i, b"]]>", last) {
                    Is::Yes => {
                        self.state = State::Data;
                        let text = self.text_to(source, i);
                        self.at = i + 3;
                        return text;
                    }
                    Is::More => return self.end_of_input(source, i, last),
                    Is::No => i += 1,
                },
                Some(_) => {
                    self.put(source, i, "\u{fffd}", i + 1);
                    i += 1;
                }
            }
        }
    }

    // ---- Comments, doctypes, processing instructions. ----

    fn finish_comment(&mut self, source: &str, end: usize, next: usize) -> Option<Found> {
        self.state = State::Data;
        self.at = next;
        Some(Found::Comment(self.piece_to(source, end)))
    }

    /// A comment past its `<!--`, up to `-->` or `--!>`. At the end of the input, dashes that could have begun its end
    /// are no part of it.
    fn comment(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        let mut i = self.at;
        if self.state == State::CommentStart {
            for end in [b">" as &[u8], b"->"] {
                match word(b, i, end, last) {
                    Is::Yes => return self.finish_comment(source, i, i + end.len()),
                    Is::More => return self.save(source, i).into(),
                    Is::No => {}
                }
            }
            self.state = State::Comment;
        }
        loop {
            i = find::<b'-', 0, 0>(b, i);
            match b.get(i) {
                None if last => return self.finish_comment(source, i, i),
                None => return self.save(source, i).into(),
                Some(b'-') => {
                    for end in [b"-->" as &[u8], b"--!>"] {
                        match word(b, i, end, last) {
                            Is::Yes => return self.finish_comment(source, i, i + end.len()),
                            Is::More => return self.save(source, i).into(),
                            Is::No if last && matches!(&b[i..], b"-" | b"--" | b"--!") => return self.finish_comment(source, i, b.len()),
                            Is::No => {}
                        }
                    }
                    i += 1;
                }
                Some(_) => {
                    self.put(source, i, "\u{fffd}", i + 1);
                    i += 1;
                }
            }
        }
    }

    /// The token's text up to the first `>`: its end, or None when the input ends first.
    fn to_bracket(&mut self, source: &str) -> Option<usize> {
        let b = source.as_bytes();
        let mut i = self.at;
        loop {
            i = find::<b'>', 0, 0>(b, i);
            match b.get(i)? {
                b'>' => return Some(i),
                _ => {
                    self.put(source, i, "\u{fffd}", i + 1);
                    i += 1;
                }
            }
        }
    }

    fn bogus_comment(&mut self, source: &str, last: bool) -> Option<Found> {
        match self.to_bracket(source) {
            Some(end) => self.finish_comment(source, end, end + 1),
            None if last => self.finish_comment(source, source.len(), source.len()),
            None => self.save(source, source.len()).into(),
        }
    }

    fn document_type(&mut self, source: &str, last: bool) -> Option<Found> {
        let end = self.to_bracket(source);
        if end.is_none() && !last {
            return self.save(source, source.len()).into();
        }
        self.state = State::Data;
        self.at = end.map_or(source.len(), |end| end + 1);
        let piece = self.piece_to(source, end.unwrap_or(source.len()));
        self.doctype = Doctype::read(self.text_of(source, piece), end.is_some());
        Some(Found::Doctype)
    }

    /// Past `<?`: a processing instruction, as Chromium 152 reads one in HTML. Its target is a letter or `_`, then
    /// letters, digits, `_` and `-`, ended by white space, `?` or `>`, and is neither `xml` nor `xml-stylesheet` in any
    /// case (`xml-foo` is one); its data is what follows the white space up to the first `>`, less one `?` before it.
    /// With another target it is a comment, its `?` in it; the end of the input in one drops it whole.
    fn instruction(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        if self.state == State::Instruction {
            let mut i = self.at;
            // (The `?` itself, at the start of its text.)
            if i == self.run && !self.written {
                i += 1;
            }
            while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) {
                i += 1;
            }
            let Some(&end) = b.get(i) else {
                if last {
                    self.at = b.len();
                    self.state = State::Data;
                    return Some(Found::Eof);
                }
                return self.save(source, i).into();
            };
            let piece = self.piece_to(source, i);
            self.at = i;
            let target = self.text_of(source, piece)[1..].to_string();
            let starts = target.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            let reserved = target.eq_ignore_ascii_case("xml") || target.eq_ignore_ascii_case("xml-stylesheet");
            if !starts || reserved || !(is_space(end) || matches!(end, b'?' | b'>')) {
                self.state = State::BogusComment;
                return None;
            }
            self.target = target;
            self.enter(State::InstructionData, i);
        }
        if self.run == self.at && !self.written {
            while b.get(self.at).is_some_and(|&c| is_space(c)) {
                self.at += 1;
            }
            self.run = self.at;
            if self.at == b.len() && !last {
                return Some(Found::Pause);
            }
        }
        let Some(end) = self.to_bracket(source) else {
            if last {
                self.at = b.len();
                self.state = State::Data;
                return Some(Found::Eof);
            }
            return self.save(source, b.len()).into();
        };
        self.state = State::Data;
        self.at = end + 1;
        let piece = match self.piece_to(source, end) {
            Piece::Source(start, end) if source[start..end].ends_with('?') => Piece::Source(start, end - 1),
            Piece::Written if self.piece.ends_with('?') => {
                self.piece.pop();
                Piece::Written
            }
            piece => piece,
        };
        Some(Found::Instruction(piece))
    }

    // ---- Tags. ----

    #[inline]
    fn begin_tag(&mut self, end: bool, at: usize) {
        self.end = end;
        self.self_closing = false;
        self.attributes.clear();
        self.saved = 0;
        self.kept.clear();
        if !self.many.is_empty() {
            self.many.clear();
        }
        self.enter(State::TagName, at);
    }

    fn finish_tag(&mut self, at: usize) -> Option<Found> {
        self.at = at;
        self.state = State::Data;
        if self.end {
            self.attributes.clear();
            self.self_closing = false;
        } else {
            self.last_start = Some(self.name);
        }
        Some(Found::Tag { end: self.end })
    }

    /// The attribute's name or value that ends at `end`.
    #[inline]
    fn span_to(&mut self, source: &str, end: usize) -> Span {
        if !self.written {
            return Span { start: self.run, end, kept: false };
        }
        self.write(source, end, end);
        let start = self.kept.len();
        self.kept.push_str(&self.piece);
        Span { start, end: self.kept.len(), kept: true }
    }

    /// An attribute whose name is read: kept, with no value yet, unless the tag has one of that name.
    #[inline]
    fn begin_attribute(&mut self, source: &str, end: usize) {
        let name = self.span_to(source, end);
        const FEW: usize = 24;
        let text = at_of(&self.kept, source, name);
        self.repeated = if self.attributes.len() < FEW {
            self.attributes.iter().any(|a| at_of(&self.kept, source, a.name) == text)
        } else {
            if self.many.is_empty() {
                self.many = self.attributes.iter().map(|a| at_of(&self.kept, source, a.name).into()).collect();
            }
            !self.many.insert(text.into())
        };
        if !self.repeated {
            self.attributes.push(Attribute { name, value: NOWHERE });
        }
    }

    #[inline]
    fn finish_value(&mut self, source: &str, end: usize) {
        let value = self.span_to(source, end);
        if !self.repeated
            && let Some(a) = self.attributes.last_mut()
        {
            a.value = value;
            // (Read across a chunk's end: its name is kept apart already, its value may not be.)
            self.saved = self.saved.min(self.attributes.len() - 1);
        }
    }

    fn in_tag(&mut self, source: &str, last: bool) -> Option<Found> {
        let b = source.as_bytes();
        let mut i = self.at;
        // The end of the input within a tag: the tag is dropped.
        let out = |t: &mut Tokenizer| {
            if last {
                t.at = b.len();
                t.state = State::Data;
                Some(Found::Eof)
            } else {
                Some(t.save(source, b.len()))
            }
        };
        loop {
            match self.state {
                State::TagName => {
                    while i < b.len() && CLASS[b[i] as usize] & (ENDS_NAME | CHANGES) == 0 {
                        i += 1;
                    }
                    let Some(&c) = b.get(i) else { return out(self) };
                    if CLASS[c as usize] & CHANGES != 0 {
                        self.lower(source, i);
                        i += 1;
                        continue;
                    }
                    self.name = if self.written {
                        self.write(source, i, i);
                        self.names.number(&self.piece)
                    } else {
                        self.names.number(&source[self.run..i])
                    };
                    match c {
                        b'>' => return self.finish_tag(i + 1),
                        b'/' => self.state = State::SelfClosing,
                        _ => self.state = State::BeforeAttributeName,
                    }
                    i += 1;
                }
                State::BeforeAttributeName => {
                    while i < b.len() && is_space(b[i]) {
                        i += 1;
                    }
                    let Some(&c) = b.get(i) else { return out(self) };
                    match c {
                        b'>' => return self.finish_tag(i + 1),
                        b'/' => {
                            self.state = State::SelfClosing;
                            i += 1;
                        }
                        _ => {
                            self.begin(i);
                            self.state = State::AttributeName;
                            // (An `=` first is of the name.)
                            i += usize::from(c == b'=');
                        }
                    }
                }
                State::AttributeName => {
                    while i < b.len() && CLASS[b[i] as usize] & (ENDS_ATTRIBUTE | CHANGES) == 0 {
                        i += 1;
                    }
                    let Some(&c) = b.get(i) else { return out(self) };
                    if CLASS[c as usize] & CHANGES != 0 {
                        self.lower(source, i);
                        i += 1;
                        continue;
                    }
                    self.begin_attribute(source, i);
                    if c == b'=' {
                        self.state = State::BeforeAttributeValue;
                        i += 1;
                    } else {
                        self.state = State::AfterAttributeName;
                    }
                }
                State::AfterAttributeName => {
                    while i < b.len() && is_space(b[i]) {
                        i += 1;
                    }
                    let Some(&c) = b.get(i) else { return out(self) };
                    if c == b'=' {
                        self.state = State::BeforeAttributeValue;
                        i += 1;
                    } else {
                        self.state = State::BeforeAttributeName;
                    }
                }
                State::BeforeAttributeValue => {
                    while i < b.len() && is_space(b[i]) {
                        i += 1;
                    }
                    let Some(&c) = b.get(i) else { return out(self) };
                    self.state = match c {
                        b'"' => State::AttributeValueDouble,
                        b'\'' => State::AttributeValueSingle,
                        b'>' => return self.finish_tag(i + 1),
                        _ => State::AttributeValueUnquoted,
                    };
                    i += usize::from(self.state != State::AttributeValueUnquoted);
                    self.begin(i);
                }
                State::AttributeValueDouble | State::AttributeValueSingle | State::AttributeValueUnquoted => {
                    i = match self.state {
                        State::AttributeValueDouble => find::<b'"', b'&', 0>(b, i),
                        State::AttributeValueSingle => find::<b'\'', b'&', 0>(b, i),
                        _ => {
                            let mut i = i;
                            while i < b.len() && CLASS[b[i] as usize] & ENDS_VALUE == 0 {
                                i += 1;
                            }
                            i
                        }
                    };
                    let Some(&c) = b.get(i) else { return out(self) };
                    match c {
                        b'&' => match self.refer(source, i, true, last) {
                            Some(next) => i = next,
                            None => return Some(self.save(source, i)),
                        },
                        0 => {
                            self.put(source, i, "\u{fffd}", i + 1);
                            i += 1;
                        }
                        b'"' | b'\'' => {
                            self.finish_value(source, i);
                            self.state = State::AfterAttributeValueQuoted;
                            i += 1;
                        }
                        _ => {
                            self.finish_value(source, i);
                            self.state = State::BeforeAttributeName;
                        }
                    }
                }
                State::AfterAttributeValueQuoted => {
                    // (Without a space, the next attribute's name.)
                    self.state = State::BeforeAttributeName;
                }
                _ => {
                    // Past a `/`: the tag closes itself if it ends there.
                    let Some(&c) = b.get(i) else { return out(self) };
                    if c == b'>' {
                        self.self_closing = true;
                        return self.finish_tag(i + 1);
                    }
                    self.state = State::BeforeAttributeName;
                }
            }
        }
    }

    /// An upper-case letter or a NUL of a name.
    fn lower(&mut self, source: &str, i: usize) {
        self.write(source, i, i + 1);
        match source.as_bytes()[i] {
            0 => self.piece.push(REPLACEMENT),
            c => self.piece.push(c.to_ascii_lowercase() as char),
        }
    }
}

fn at_of<'t>(kept: &'t str, source: &'t str, span: Span) -> &'t str {
    if span.kept { &kept[span.start..span.end] } else { &source[span.start..span.end] }
}

/// The span written apart, if it is of the source.
fn kept(to: &mut String, source: &str, span: Span) -> Span {
    if span.kept {
        return span;
    }
    let start = to.len();
    to.push_str(&source[span.start..span.end]);
    Span { start, end: to.len(), kept: true }
}
