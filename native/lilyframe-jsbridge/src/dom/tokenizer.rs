//! The HTML tokenizer (HTML §13.2.5), every state of it; parse errors are not reported (they change nothing in the
//! tree). Character references follow the standard's rules, legacy names without semicolon and the attribute rule
//! included.

use super::entities::{ENTITIES, LONGEST};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub end: bool,
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub self_closing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doctype {
    pub name: Option<String>,
    pub public: Option<String>,
    pub system: Option<String>,
    pub force_quirks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Doctype(Doctype),
    Tag(Tag),
    Comment(String),
    /// A processing instruction (`<?target data?>`, as Chromium parses them in HTML): its target and data.
    ProcessingInstruction(String, String),
    Character(char),
    Eof,
    /// Streaming: the input so far is used up, more may come (the tokenizer resumes where it stopped).
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Data,
    Rcdata,
    Rawtext,
    ScriptData,
    Plaintext,
    TagOpen,
    EndTagOpen,
    TagName,
    RcdataLessThan,
    RcdataEndTagOpen,
    RcdataEndTagName,
    RawtextLessThan,
    RawtextEndTagOpen,
    RawtextEndTagName,
    ScriptDataLessThan,
    ScriptDataEndTagOpen,
    ScriptDataEndTagName,
    ScriptDataEscapeStart,
    ScriptDataEscapeStartDash,
    ScriptDataEscaped,
    ScriptDataEscapedDash,
    ScriptDataEscapedDashDash,
    ScriptDataEscapedLessThan,
    ScriptDataEscapedEndTagOpen,
    ScriptDataEscapedEndTagName,
    ScriptDataDoubleEscapeStart,
    ScriptDataDoubleEscaped,
    ScriptDataDoubleEscapedDash,
    ScriptDataDoubleEscapedDashDash,
    ScriptDataDoubleEscapedLessThan,
    ScriptDataDoubleEscapeEnd,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValueDouble,
    AttributeValueSingle,
    AttributeValueUnquoted,
    AfterAttributeValueQuoted,
    SelfClosingStartTag,
    BogusComment,
    MarkupDeclarationOpen,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentLessThan,
    CommentLessThanBang,
    CommentLessThanBangDash,
    CommentLessThanBangDashDash,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePublicKeyword,
    BeforeDoctypePublicIdentifier,
    DoctypePublicIdentifierDouble,
    DoctypePublicIdentifierSingle,
    AfterDoctypePublicIdentifier,
    BetweenDoctypePublicAndSystem,
    AfterDoctypeSystemKeyword,
    BeforeDoctypeSystemIdentifier,
    DoctypeSystemIdentifierDouble,
    DoctypeSystemIdentifierSingle,
    AfterDoctypeSystemIdentifier,
    BogusDoctype,
    CdataSection,
    CdataSectionBracket,
    CdataSectionEnd,
}

pub struct Tokenizer {
    input: Vec<char>,
    pos: usize,
    pub state: State,
    /// The state a character reference returns to.
    return_state: State,
    temp: String,
    last_start_tag: String,
    pending: VecDeque<Token>,
    tag: Tag,
    attr_name: String,
    attr_value: String,
    in_attr: bool,
    comment: String,
    doctype: Doctype,
    /// The adjusted current node is in foreign content (the tree builder says so): `<![CDATA[` opens a section.
    pub allow_cdata: bool,
    eof: bool,
    /// Streaming (the streaming HTML methods): the input is not all here; a step that would need more of it is undone
    /// and the tokenizer pauses until `feed` gives more or `finish` says there is no more.
    streaming: bool,
    paused: bool,
    /// The last chunk ended with CR (made LF): a LF starting the next one is its pair.
    after_cr: bool,
}

const REPLACEMENT: char = '\u{fffd}';

fn is_ascii_alpha(c: char) -> bool {
    c.is_ascii_alphabetic()
}

fn ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0c' | ' ')
}

impl Tokenizer {
    pub fn new(input: &str) -> Tokenizer {
        // Input stream preprocessing: CR LF and lone CR become LF.
        let mut chars = Vec::with_capacity(input.len());
        let mut it = input.chars().peekable();
        while let Some(c) = it.next() {
            if c == '\r' {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                chars.push('\n');
            } else {
                chars.push(c);
            }
        }
        Tokenizer {
            input: chars,
            pos: 0,
            state: State::Data,
            return_state: State::Data,
            temp: String::new(),
            last_start_tag: String::new(),
            pending: VecDeque::new(),
            tag: Tag { end: false, name: String::new(), attrs: Vec::new(), self_closing: false },
            attr_name: String::new(),
            attr_value: String::new(),
            in_attr: false,
            comment: String::new(),
            doctype: Doctype::default(),
            allow_cdata: false,
            eof: false,
            streaming: false,
            paused: false,
            after_cr: input.ends_with('\r'),
        }
    }

    /// A tokenizer for input that comes in chunks.
    pub fn streaming() -> Tokenizer {
        let mut t = Tokenizer::new("");
        t.streaming = true;
        t
    }

    /// More input (preprocessed as the rest was: CR LF and lone CR become LF, across chunks too).
    pub fn feed(&mut self, chunk: &str) {
        let mut it = chunk.chars().peekable();
        if self.after_cr && it.peek() == Some(&'\n') {
            it.next();
        }
        self.after_cr = false;
        while let Some(c) = it.next() {
            if c == '\r' {
                if it.peek() == Some(&'\n') {
                    it.next();
                } else if it.peek().is_none() {
                    self.after_cr = true;
                }
                self.input.push('\n');
            } else {
                self.input.push(c);
            }
        }
    }

    /// No more input: the end of the input is the end of the file.
    pub fn finish(&mut self) {
        self.streaming = false;
    }

    /// Streaming, with fewer than `n` characters left: pause (the step is undone, to run again with more input).
    fn short(&mut self, n: usize) -> bool {
        if self.streaming && self.input.len().saturating_sub(self.pos) < n {
            self.paused = true;
            return true;
        }
        false
    }

    /// For a fragment's context (a `title`'s text) and for the tree builder's switches after a start tag.
    pub fn set_last_start_tag(&mut self, name: &str) {
        self.last_start_tag = name.to_string();
    }

    fn next_char(&mut self) -> Option<char> {
        if self.pos < self.input.len() {
            let c = self.input[self.pos];
            self.pos += 1;
            Some(c)
        } else {
            self.pos = self.input.len() + 1;
            None
        }
    }

    fn reconsume(&mut self) {
        self.pos -= 1;
    }

    fn starts_with_ci(&self, word: &str) -> bool {
        let mut i = self.pos;
        for w in word.chars() {
            match self.input.get(i) {
                Some(c) if c.to_ascii_lowercase() == w.to_ascii_lowercase() => i += 1,
                _ => return false,
            }
        }
        true
    }

    fn starts_with(&self, word: &str) -> bool {
        let mut i = self.pos;
        for w in word.chars() {
            if self.input.get(i) != Some(&w) {
                return false;
            }
            i += 1;
        }
        true
    }

    fn emit(&mut self, token: Token) {
        self.pending.push_back(token);
    }

    fn emit_char(&mut self, c: char) {
        self.pending.push_back(Token::Character(c));
    }

    fn emit_str(&mut self, s: &str) {
        for c in s.chars() {
            self.pending.push_back(Token::Character(c));
        }
    }

    fn new_tag(&mut self, end: bool) {
        self.tag = Tag { end, name: String::new(), attrs: Vec::new(), self_closing: false };
        self.in_attr = false;
    }

    fn start_attr(&mut self) {
        self.finish_attr();
        self.in_attr = true;
        self.attr_name.clear();
        self.attr_value.clear();
    }

    fn finish_attr(&mut self) {
        if !self.in_attr {
            return;
        }
        self.in_attr = false;
        // A duplicate attribute is dropped.
        if !self.tag.attrs.iter().any(|(n, _)| *n == self.attr_name) {
            self.tag.attrs.push((std::mem::take(&mut self.attr_name), std::mem::take(&mut self.attr_value)));
        }
    }

    fn emit_tag(&mut self) {
        self.finish_attr();
        let mut tag = std::mem::replace(&mut self.tag, Tag { end: false, name: String::new(), attrs: Vec::new(), self_closing: false });
        if tag.end {
            tag.attrs.clear();
            tag.self_closing = false;
        } else {
            self.last_start_tag = tag.name.clone();
        }
        self.emit(Token::Tag(tag));
    }

    fn appropriate_end_tag(&self) -> bool {
        !self.last_start_tag.is_empty() && self.tag.name == self.last_start_tag
    }

    fn emit_doctype(&mut self) {
        let d = std::mem::take(&mut self.doctype);
        self.emit(Token::Doctype(d));
    }

    /// After `<?`: a processing instruction, as Chromium (Edge 158) tokenizes them. Its target is an ASCII letter or
    /// `_`, then ASCII letters, digits, `_` and `-`, ended by whitespace, `?` or `>`, and not `xml` in any case; its
    /// data is what follows the whitespace up to the first `>`, less one `?` before it (NUL becomes U+FFFD). A target
    /// that breaks these rules leaves a bogus comment (false is returned, nothing consumed); the end of the input inside
    /// one drops it whole.
    fn processing_instruction(&mut self) -> bool {
        let n = self.input.len();
        let mut i = self.pos;
        if i >= n {
            if self.streaming {
                self.paused = true;
                return true;
            }
            self.pos = n + 1;
            self.eof = true;
            return true;
        }
        let first = self.input[i];
        if !(first.is_ascii_alphabetic() || first == '_') {
            return false;
        }
        let start = i;
        while i < n && (self.input[i].is_ascii_alphanumeric() || self.input[i] == '_' || self.input[i] == '-') {
            i += 1;
        }
        if i >= n {
            if self.streaming {
                self.paused = true;
                return true;
            }
            self.pos = n + 1;
            self.eof = true;
            return true;
        }
        let end = self.input[i];
        if !(ws(end) || end == '?' || end == '>') {
            return false;
        }
        let target: String = self.input[start..i].iter().collect();
        if target.eq_ignore_ascii_case("xml") {
            return false;
        }
        while i < n && ws(self.input[i]) {
            i += 1;
        }
        let data_start = i;
        while i < n && self.input[i] != '>' {
            i += 1;
        }
        if i >= n {
            if self.streaming {
                self.paused = true;
                return true;
            }
            self.pos = n + 1;
            self.eof = true;
            return true;
        }
        let mut data_end = i;
        if data_end > data_start && self.input[data_end - 1] == '?' {
            data_end -= 1;
        }
        let data: String = self.input[data_start..data_end].iter().map(|&c| if c == '\0' { REPLACEMENT } else { c }).collect();
        self.pos = i + 1;
        self.state = State::Data;
        self.emit(Token::ProcessingInstruction(target, data));
        true
    }

    fn emit_comment(&mut self) {
        let c = std::mem::take(&mut self.comment);
        self.emit(Token::Comment(c));
    }

    /// Where a character reference's text goes: the attribute's value, or the output.
    fn flush_reference(&mut self, text: &str) {
        if self.consumed_in_attribute() {
            self.attr_value.push_str(text);
        } else {
            self.emit_str(text);
        }
    }

    fn consumed_in_attribute(&self) -> bool {
        matches!(self.return_state, State::AttributeValueDouble | State::AttributeValueSingle | State::AttributeValueUnquoted)
    }

    /// The character reference after an '&' (HTML §13.2.5.72 to .80), its text added where it belongs.
    fn character_reference(&mut self) {
        let start = self.pos;
        if self.streaming {
            let mut i = self.pos;
            let n = self.input.len();
            if i < n && self.input[i] == '#' {
                i += 1;
                if i < n && matches!(self.input[i], 'x' | 'X') {
                    i += 1;
                }
                while i < n && self.input[i].is_ascii_hexdigit() {
                    i += 1;
                }
            } else {
                while i < n && self.input[i].is_ascii_alphanumeric() {
                    i += 1;
                }
            }
            if i >= n {
                self.paused = true;
                return;
            }
        }
        match self.input.get(self.pos).copied() {
            Some(c) if c.is_ascii_alphanumeric() => self.named_reference(start),
            Some('#') => {
                self.pos += 1;
                let hex = matches!(self.input.get(self.pos), Some('x') | Some('X'));
                if hex {
                    self.pos += 1;
                }
                let digits_start = self.pos;
                let mut value: u32 = 0;
                let mut overflow = false;
                while let Some(&c) = self.input.get(self.pos) {
                    let d = if hex { c.to_digit(16) } else { c.to_digit(10) };
                    let Some(d) = d else { break };
                    value = value.checked_mul(if hex { 16 } else { 10 }).and_then(|v| v.checked_add(d)).unwrap_or_else(|| {
                        overflow = true;
                        0x110000
                    });
                    if overflow {
                        value = 0x110000;
                    }
                    self.pos += 1;
                }
                if self.pos == digits_start {
                    // No digits: "&#" (and its "x") as they are.
                    self.pos = start;
                    self.flush_reference("&");
                    return;
                }
                if self.input.get(self.pos) == Some(&';') {
                    self.pos += 1;
                }
                let c = numeric(value);
                self.flush_reference(&c.to_string());
            }
            _ => self.flush_reference("&"),
        }
    }

    fn named_reference(&mut self, start: usize) {
        // The longest name of the table the input starts with.
        let mut longest: Option<(usize, &str)> = None;
        let mut candidate = String::new();
        for i in 0..LONGEST {
            let Some(&c) = self.input.get(start + i) else { break };
            if !c.is_ascii() {
                break;
            }
            candidate.push(c);
            if let Ok(k) = ENTITIES.binary_search_by(|(n, _)| n.cmp(&candidate.as_str())) {
                longest = Some((i + 1, ENTITIES[k].1));
            }
            // No name has this prefix: stop looking.
            let at = ENTITIES.partition_point(|(n, _)| *n < candidate.as_str());
            if at >= ENTITIES.len() || !ENTITIES[at].0.starts_with(candidate.as_str()) {
                break;
            }
        }
        match longest {
            Some((length, text)) => {
                let last = self.input[start + length - 1];
                let next = self.input.get(start + length).copied();
                if self.consumed_in_attribute() && last != ';' && matches!(next, Some(c) if c == '=' || c.is_ascii_alphanumeric()) {
                    // In an attribute, "&notit=" stays as it is.
                    let raw: String = self.input[start - 1..start + length].iter().collect();
                    self.pos = start + length;
                    self.flush_reference(&raw);
                    return;
                }
                self.pos = start + length;
                self.flush_reference(text);
            }
            None => {
                // Ambiguous ampersand: the '&' alone, the name's characters go through the return state.
                self.flush_reference("&");
            }
        }
    }

    /// The next token.
    pub fn next_token(&mut self) -> Token {
        loop {
            if let Some(t) = self.pending.pop_front() {
                return t;
            }
            if self.eof {
                return Token::Eof;
            }
            if self.streaming && self.pos >= self.input.len() {
                return Token::Pause;
            }
            let (pos, state) = (self.pos, self.state);
            self.step();
            if self.paused {
                self.paused = false;
                self.pos = pos;
                self.state = state;
                return Token::Pause;
            }
        }
    }

    fn step(&mut self) {
        use State::*;
        let c = self.next_char();
        match self.state {
            Data => match c {
                Some('&') => {
                    self.return_state = Data;
                    self.character_reference();
                }
                Some('<') => self.state = TagOpen,
                Some('\0') => self.emit_char('\0'),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            Rcdata => match c {
                Some('&') => {
                    self.return_state = Rcdata;
                    self.character_reference();
                }
                Some('<') => self.state = RcdataLessThan,
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            Rawtext => match c {
                Some('<') => self.state = RawtextLessThan,
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            ScriptData => match c {
                Some('<') => self.state = ScriptDataLessThan,
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            Plaintext => match c {
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            TagOpen => match c {
                Some('!') => self.state = MarkupDeclarationOpen,
                Some('/') => self.state = EndTagOpen,
                Some(c) if is_ascii_alpha(c) => {
                    self.new_tag(false);
                    self.reconsume();
                    self.state = TagName;
                }
                Some('?') => {
                    if !self.processing_instruction() {
                        self.comment.clear();
                        self.reconsume();
                        self.state = BogusComment;
                    }
                }
                None => {
                    self.emit_char('<');
                    self.eof = true;
                }
                Some(_) => {
                    self.emit_char('<');
                    self.reconsume();
                    self.state = Data;
                }
            },
            EndTagOpen => match c {
                Some(c) if is_ascii_alpha(c) => {
                    self.new_tag(true);
                    self.reconsume();
                    self.state = TagName;
                }
                Some('>') => self.state = Data,
                None => {
                    self.emit_str("</");
                    self.eof = true;
                }
                Some(_) => {
                    self.comment.clear();
                    self.reconsume();
                    self.state = BogusComment;
                }
            },
            TagName => match c {
                Some(c) if ws(c) => self.state = BeforeAttributeName,
                Some('/') => self.state = SelfClosingStartTag,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                Some('\0') => self.tag.name.push(REPLACEMENT),
                Some(c) => self.tag.name.push(c.to_ascii_lowercase()),
                None => self.eof = true,
            },
            RcdataLessThan => self.less_than(c, Rcdata, RcdataEndTagOpen),
            RcdataEndTagOpen => self.end_tag_open(c, Rcdata, RcdataEndTagName),
            RcdataEndTagName => self.end_tag_name(c, Rcdata),
            RawtextLessThan => self.less_than(c, Rawtext, RawtextEndTagOpen),
            RawtextEndTagOpen => self.end_tag_open(c, Rawtext, RawtextEndTagName),
            RawtextEndTagName => self.end_tag_name(c, Rawtext),
            ScriptDataLessThan => match c {
                Some('/') => {
                    self.temp.clear();
                    self.state = ScriptDataEndTagOpen;
                }
                Some('!') => {
                    self.state = ScriptDataEscapeStart;
                    self.emit_str("<!");
                }
                _ => {
                    self.emit_char('<');
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptData;
                }
            },
            ScriptDataEndTagOpen => self.end_tag_open(c, ScriptData, ScriptDataEndTagName),
            ScriptDataEndTagName => self.end_tag_name(c, ScriptData),
            ScriptDataEscapeStart => match c {
                Some('-') => {
                    self.state = ScriptDataEscapeStartDash;
                    self.emit_char('-');
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptData;
                }
            },
            ScriptDataEscapeStartDash => match c {
                Some('-') => {
                    self.state = ScriptDataEscapedDashDash;
                    self.emit_char('-');
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptData;
                }
            },
            ScriptDataEscaped => match c {
                Some('-') => {
                    self.state = ScriptDataEscapedDash;
                    self.emit_char('-');
                }
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            ScriptDataEscapedDash => match c {
                Some('-') => {
                    self.state = ScriptDataEscapedDashDash;
                    self.emit_char('-');
                }
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('\0') => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(c);
                }
                None => self.eof = true,
            },
            ScriptDataEscapedDashDash => match c {
                Some('-') => self.emit_char('-'),
                Some('<') => self.state = ScriptDataEscapedLessThan,
                Some('>') => {
                    self.state = ScriptData;
                    self.emit_char('>');
                }
                Some('\0') => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataEscaped;
                    self.emit_char(c);
                }
                None => self.eof = true,
            },
            ScriptDataEscapedLessThan => match c {
                Some('/') => {
                    self.temp.clear();
                    self.state = ScriptDataEscapedEndTagOpen;
                }
                Some(c) if is_ascii_alpha(c) => {
                    self.temp.clear();
                    self.emit_char('<');
                    self.reconsume();
                    self.state = ScriptDataDoubleEscapeStart;
                }
                _ => {
                    self.emit_char('<');
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptDataEscaped;
                }
            },
            ScriptDataEscapedEndTagOpen => self.end_tag_open(c, ScriptDataEscaped, ScriptDataEscapedEndTagName),
            ScriptDataEscapedEndTagName => self.end_tag_name(c, ScriptDataEscaped),
            ScriptDataDoubleEscapeStart => match c {
                Some(c) if ws(c) || c == '/' || c == '>' => {
                    self.state = if self.temp == "script" { ScriptDataDoubleEscaped } else { ScriptDataEscaped };
                    self.emit_char(c);
                }
                Some(c) if is_ascii_alpha(c) => {
                    self.temp.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptDataEscaped;
                }
            },
            ScriptDataDoubleEscaped => match c {
                Some('-') => {
                    self.state = ScriptDataDoubleEscapedDash;
                    self.emit_char('-');
                }
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('\0') => self.emit_char(REPLACEMENT),
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            ScriptDataDoubleEscapedDash => match c {
                Some('-') => {
                    self.state = ScriptDataDoubleEscapedDashDash;
                    self.emit_char('-');
                }
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('\0') => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(c);
                }
                None => self.eof = true,
            },
            ScriptDataDoubleEscapedDashDash => match c {
                Some('-') => self.emit_char('-'),
                Some('<') => {
                    self.state = ScriptDataDoubleEscapedLessThan;
                    self.emit_char('<');
                }
                Some('>') => {
                    self.state = ScriptData;
                    self.emit_char('>');
                }
                Some('\0') => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(REPLACEMENT);
                }
                Some(c) => {
                    self.state = ScriptDataDoubleEscaped;
                    self.emit_char(c);
                }
                None => self.eof = true,
            },
            ScriptDataDoubleEscapedLessThan => match c {
                Some('/') => {
                    self.temp.clear();
                    self.state = ScriptDataDoubleEscapeEnd;
                    self.emit_char('/');
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptDataDoubleEscaped;
                }
            },
            ScriptDataDoubleEscapeEnd => match c {
                Some(c) if ws(c) || c == '/' || c == '>' => {
                    self.state = if self.temp == "script" { ScriptDataEscaped } else { ScriptDataDoubleEscaped };
                    self.emit_char(c);
                }
                Some(c) if is_ascii_alpha(c) => {
                    self.temp.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = ScriptDataDoubleEscaped;
                }
            },
            BeforeAttributeName => match c {
                Some(c) if ws(c) => {}
                Some('/') | Some('>') | None => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = AfterAttributeName;
                }
                Some('=') => {
                    self.start_attr();
                    self.attr_name.push('=');
                    self.state = AttributeName;
                }
                Some(_) => {
                    self.start_attr();
                    self.reconsume();
                    self.state = AttributeName;
                }
            },
            AttributeName => match c {
                Some(c) if ws(c) || c == '/' || c == '>' => {
                    self.reconsume();
                    self.state = AfterAttributeName;
                }
                None => self.state = AfterAttributeName,
                Some('=') => self.state = BeforeAttributeValue,
                Some('\0') => self.attr_name.push(REPLACEMENT),
                Some(c) => self.attr_name.push(c.to_ascii_lowercase()),
            },
            AfterAttributeName => match c {
                Some(c) if ws(c) => {}
                Some('/') => self.state = SelfClosingStartTag,
                Some('=') => self.state = BeforeAttributeValue,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                None => self.eof = true,
                Some(_) => {
                    self.start_attr();
                    self.reconsume();
                    self.state = AttributeName;
                }
            },
            BeforeAttributeValue => match c {
                Some(c) if ws(c) => {}
                Some('"') => self.state = AttributeValueDouble,
                Some('\'') => self.state = AttributeValueSingle,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = AttributeValueUnquoted;
                }
            },
            AttributeValueDouble | AttributeValueSingle => {
                let quote = if self.state == AttributeValueDouble { '"' } else { '\'' };
                match c {
                    Some(q) if q == quote => self.state = AfterAttributeValueQuoted,
                    Some('&') => {
                        self.return_state = self.state;
                        self.character_reference();
                    }
                    Some('\0') => self.attr_value.push(REPLACEMENT),
                    Some(c) => self.attr_value.push(c),
                    None => self.eof = true,
                }
            }
            AttributeValueUnquoted => match c {
                Some(c) if ws(c) => self.state = BeforeAttributeName,
                Some('&') => {
                    self.return_state = AttributeValueUnquoted;
                    self.character_reference();
                }
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                Some('\0') => self.attr_value.push(REPLACEMENT),
                Some(c) => self.attr_value.push(c),
                None => self.eof = true,
            },
            AfterAttributeValueQuoted => match c {
                Some(c) if ws(c) => self.state = BeforeAttributeName,
                Some('/') => self.state = SelfClosingStartTag,
                Some('>') => {
                    self.state = Data;
                    self.emit_tag();
                }
                None => self.eof = true,
                Some(_) => {
                    self.reconsume();
                    self.state = BeforeAttributeName;
                }
            },
            SelfClosingStartTag => match c {
                Some('>') => {
                    self.tag.self_closing = true;
                    self.state = Data;
                    self.emit_tag();
                }
                None => self.eof = true,
                Some(_) => {
                    self.reconsume();
                    self.state = BeforeAttributeName;
                }
            },
            BogusComment => match c {
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
                Some('\0') => self.comment.push(REPLACEMENT),
                Some(c) => self.comment.push(c),
            },
            MarkupDeclarationOpen => {
                if c.is_some() {
                    self.reconsume();
                }
                if self.short(7) {
                    return;
                }
                if self.starts_with("--") {
                    self.pos += 2;
                    self.comment.clear();
                    self.state = CommentStart;
                } else if self.starts_with_ci("doctype") {
                    self.pos += 7;
                    self.state = State::Doctype;
                } else if self.starts_with("[CDATA[") {
                    self.pos += 7;
                    if self.allow_cdata {
                        self.state = CdataSection;
                    } else {
                        self.comment = "[CDATA[".to_string();
                        self.state = BogusComment;
                    }
                } else {
                    self.comment.clear();
                    self.state = BogusComment;
                }
            }
            CommentStart => match c {
                Some('-') => self.state = CommentStartDash,
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = Comment;
                }
            },
            CommentStartDash => match c {
                Some('-') => self.state = CommentEnd,
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
                Some(_) => {
                    self.comment.push('-');
                    self.reconsume();
                    self.state = Comment;
                }
            },
            Comment => match c {
                Some('<') => {
                    self.comment.push('<');
                    self.state = CommentLessThan;
                }
                Some('-') => self.state = CommentEndDash,
                Some('\0') => self.comment.push(REPLACEMENT),
                Some(c) => self.comment.push(c),
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
            },
            CommentLessThan => match c {
                Some('!') => {
                    self.comment.push('!');
                    self.state = CommentLessThanBang;
                }
                Some('<') => self.comment.push('<'),
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = Comment;
                }
            },
            CommentLessThanBang => match c {
                Some('-') => self.state = CommentLessThanBangDash,
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = Comment;
                }
            },
            CommentLessThanBangDash => match c {
                Some('-') => self.state = CommentLessThanBangDashDash,
                _ => {
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = CommentEndDash;
                }
            },
            CommentLessThanBangDashDash => {
                if c.is_some() {
                    self.reconsume();
                }
                self.state = CommentEnd;
            }
            CommentEndDash => match c {
                Some('-') => self.state = CommentEnd,
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
                Some(_) => {
                    self.comment.push('-');
                    self.reconsume();
                    self.state = Comment;
                }
            },
            CommentEnd => match c {
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                Some('!') => self.state = CommentEndBang,
                Some('-') => self.comment.push('-'),
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
                Some(_) => {
                    self.comment.push_str("--");
                    self.reconsume();
                    self.state = Comment;
                }
            },
            CommentEndBang => match c {
                Some('-') => {
                    self.comment.push_str("--!");
                    self.state = CommentEndDash;
                }
                Some('>') => {
                    self.state = Data;
                    self.emit_comment();
                }
                None => {
                    self.emit_comment();
                    self.eof = true;
                }
                Some(_) => {
                    self.comment.push_str("--!");
                    self.reconsume();
                    self.state = Comment;
                }
            },
            State::Doctype => match c {
                Some(c) if ws(c) => self.state = BeforeDoctypeName,
                Some('>') => {
                    self.reconsume();
                    self.state = BeforeDoctypeName;
                }
                None => {
                    self.doctype = quirky_doctype();
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(_) => {
                    self.reconsume();
                    self.state = BeforeDoctypeName;
                }
            },
            BeforeDoctypeName => match c {
                Some(c) if ws(c) => {}
                Some('>') => {
                    self.doctype = quirky_doctype();
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.doctype = quirky_doctype();
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(c) => {
                    let first = if c == '\0' { REPLACEMENT } else { c.to_ascii_lowercase() };
                    self.doctype = named_doctype(first);
                    self.state = DoctypeName;
                }
            },
            DoctypeName => match c {
                Some(c) if ws(c) => self.state = AfterDoctypeName,
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(c) => {
                    let c = if c == '\0' { REPLACEMENT } else { c.to_ascii_lowercase() };
                    self.doctype.name.get_or_insert_with(String::new).push(c);
                }
            },
            AfterDoctypeName => match c {
                Some(c) if ws(c) => {}
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(_) => {
                    self.reconsume();
                    if self.short(6) {
                        return;
                    }
                    if self.starts_with_ci("public") {
                        self.pos += 6;
                        self.state = AfterDoctypePublicKeyword;
                    } else if self.starts_with_ci("system") {
                        self.pos += 6;
                        self.state = AfterDoctypeSystemKeyword;
                    } else {
                        self.pos += 1;
                        self.doctype.force_quirks = true;
                        self.state = BogusDoctype;
                    }
                }
            },
            AfterDoctypePublicKeyword | BeforeDoctypePublicIdentifier => {
                let after_keyword = self.state == AfterDoctypePublicKeyword;
                match c {
                    Some(c) if ws(c) => {
                        if after_keyword {
                            self.state = BeforeDoctypePublicIdentifier;
                        }
                    }
                    Some('"') => {
                        self.doctype.public = Some(String::new());
                        self.state = DoctypePublicIdentifierDouble;
                    }
                    Some('\'') => {
                        self.doctype.public = Some(String::new());
                        self.state = DoctypePublicIdentifierSingle;
                    }
                    Some('>') => {
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof = true;
                    }
                    Some(_) => {
                        self.doctype.force_quirks = true;
                        self.reconsume();
                        self.state = BogusDoctype;
                    }
                }
            }
            DoctypePublicIdentifierDouble | DoctypePublicIdentifierSingle => {
                let quote = if self.state == DoctypePublicIdentifierDouble { '"' } else { '\'' };
                match c {
                    Some(q) if q == quote => self.state = AfterDoctypePublicIdentifier,
                    Some('\0') => self.doctype.public.get_or_insert_with(String::new).push(REPLACEMENT),
                    Some('>') => {
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof = true;
                    }
                    Some(c) => self.doctype.public.get_or_insert_with(String::new).push(c),
                }
            }
            AfterDoctypePublicIdentifier | BetweenDoctypePublicAndSystem => {
                let after = self.state == AfterDoctypePublicIdentifier;
                match c {
                    Some(c) if ws(c) => {
                        if after {
                            self.state = BetweenDoctypePublicAndSystem;
                        }
                    }
                    Some('>') => {
                        self.state = Data;
                        self.emit_doctype();
                    }
                    Some('"') => {
                        self.doctype.system = Some(String::new());
                        self.state = DoctypeSystemIdentifierDouble;
                    }
                    Some('\'') => {
                        self.doctype.system = Some(String::new());
                        self.state = DoctypeSystemIdentifierSingle;
                    }
                    None => {
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof = true;
                    }
                    Some(_) => {
                        self.doctype.force_quirks = true;
                        self.reconsume();
                        self.state = BogusDoctype;
                    }
                }
            }
            AfterDoctypeSystemKeyword | BeforeDoctypeSystemIdentifier => {
                let after_keyword = self.state == AfterDoctypeSystemKeyword;
                match c {
                    Some(c) if ws(c) => {
                        if after_keyword {
                            self.state = BeforeDoctypeSystemIdentifier;
                        }
                    }
                    Some('"') => {
                        self.doctype.system = Some(String::new());
                        self.state = DoctypeSystemIdentifierDouble;
                    }
                    Some('\'') => {
                        self.doctype.system = Some(String::new());
                        self.state = DoctypeSystemIdentifierSingle;
                    }
                    Some('>') => {
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof = true;
                    }
                    Some(_) => {
                        self.doctype.force_quirks = true;
                        self.reconsume();
                        self.state = BogusDoctype;
                    }
                }
            }
            DoctypeSystemIdentifierDouble | DoctypeSystemIdentifierSingle => {
                let quote = if self.state == DoctypeSystemIdentifierDouble { '"' } else { '\'' };
                match c {
                    Some(q) if q == quote => self.state = AfterDoctypeSystemIdentifier,
                    Some('\0') => self.doctype.system.get_or_insert_with(String::new).push(REPLACEMENT),
                    Some('>') => {
                        self.doctype.force_quirks = true;
                        self.state = Data;
                        self.emit_doctype();
                    }
                    None => {
                        self.doctype.force_quirks = true;
                        self.emit_doctype();
                        self.eof = true;
                    }
                    Some(c) => self.doctype.system.get_or_insert_with(String::new).push(c),
                }
            }
            AfterDoctypeSystemIdentifier => match c {
                Some(c) if ws(c) => {}
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.doctype.force_quirks = true;
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(_) => {
                    self.reconsume();
                    self.state = BogusDoctype;
                }
            },
            BogusDoctype => match c {
                Some('>') => {
                    self.state = Data;
                    self.emit_doctype();
                }
                None => {
                    self.emit_doctype();
                    self.eof = true;
                }
                Some(_) => {}
            },
            CdataSection => match c {
                Some(']') => self.state = CdataSectionBracket,
                Some(c) => self.emit_char(c),
                None => self.eof = true,
            },
            CdataSectionBracket => match c {
                Some(']') => self.state = CdataSectionEnd,
                _ => {
                    self.emit_char(']');
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = CdataSection;
                }
            },
            CdataSectionEnd => match c {
                Some(']') => self.emit_char(']'),
                Some('>') => self.state = Data,
                _ => {
                    self.emit_str("]]");
                    if c.is_some() {
                        self.reconsume();
                    }
                    self.state = CdataSection;
                }
            },
        }
    }

    fn less_than(&mut self, c: Option<char>, back: State, end_open: State) {
        match c {
            Some('/') => {
                self.temp.clear();
                self.state = end_open;
            }
            _ => {
                self.emit_char('<');
                if c.is_some() {
                    self.reconsume();
                }
                self.state = back;
            }
        }
    }

    fn end_tag_open(&mut self, c: Option<char>, back: State, name: State) {
        match c {
            Some(c) if is_ascii_alpha(c) => {
                self.new_tag(true);
                self.reconsume();
                self.state = name;
            }
            _ => {
                self.emit_str("</");
                if c.is_some() {
                    self.reconsume();
                }
                self.state = back;
            }
        }
    }

    fn end_tag_name(&mut self, c: Option<char>, back: State) {
        match c {
            Some(c) if ws(c) && self.appropriate_end_tag() => self.state = State::BeforeAttributeName,
            Some('/') if self.appropriate_end_tag() => self.state = State::SelfClosingStartTag,
            Some('>') if self.appropriate_end_tag() => {
                self.state = State::Data;
                self.emit_tag();
            }
            Some(c) if is_ascii_alpha(c) => {
                self.tag.name.push(c.to_ascii_lowercase());
                self.temp.push(c);
            }
            _ => {
                self.emit_str("</");
                let temp = std::mem::take(&mut self.temp);
                self.emit_str(&temp);
                if c.is_some() {
                    self.reconsume();
                }
                self.state = back;
            }
        }
    }
}

fn quirky_doctype() -> Doctype {
    Doctype { force_quirks: true, ..Doctype::default() }
}

fn named_doctype(first: char) -> Doctype {
    Doctype { name: Some(first.to_string()), ..Doctype::default() }
}

/// A numeric character reference's character, as the standard remaps it.
fn numeric(value: u32) -> char {
    const C1: [(u32, u32); 27] = [
        (0x80, 0x20AC), (0x82, 0x201A), (0x83, 0x0192), (0x84, 0x201E), (0x85, 0x2026), (0x86, 0x2020), (0x87, 0x2021),
        (0x88, 0x02C6), (0x89, 0x2030), (0x8A, 0x0160), (0x8B, 0x2039), (0x8C, 0x0152), (0x8E, 0x017D), (0x91, 0x2018),
        (0x92, 0x2019), (0x93, 0x201C), (0x94, 0x201D), (0x95, 0x2022), (0x96, 0x2013), (0x97, 0x2014), (0x98, 0x02DC),
        (0x99, 0x2122), (0x9A, 0x0161), (0x9B, 0x203A), (0x9C, 0x0153), (0x9E, 0x017E), (0x9F, 0x0178),
    ];
    if value == 0 || value > 0x10FFFF || (0xD800..=0xDFFF).contains(&value) {
        return REPLACEMENT;
    }
    if let Some(&(_, mapped)) = C1.iter().find(|&&(from, _)| from == value) {
        return char::from_u32(mapped).unwrap();
    }
    char::from_u32(value).unwrap_or(REPLACEMENT)
}
