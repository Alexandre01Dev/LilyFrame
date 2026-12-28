//! LilyFrame's HTML parser: the HTML Standard's tokenizer and tree construction (HTML §13.2), as Chromium 152 applies
//! them, one for the page compiler and the page's scripts (`innerHTML`, `document.write`, `DOMParser`…). It makes no
//! node: whoever parses gives a `Sink` that does, and gets the same tree in its own nodes.
//!
//! The input is hostile. The time a parse takes is in proportion to its input, whatever is misnested in it: no question
//! asked at a tag walks the open elements (`stack`), and the work a page does not write is counted
//! (`builder::FREE_WORK`). Nothing recurses with the depth of the tree, and no element is put deeper than Chromium
//! puts one (`builder::MAX_DEPTH`).

mod builder;
mod doctype;
pub mod entities;
pub mod fields;
pub mod foreign;
mod names;
pub mod pattern;
mod references;
mod stack;
mod tokenizer;

use builder::{Builder, Progress};
pub use doctype::{Doctype, Mode};
pub use names::Namespace;
pub use references::decode;
use tokenizer::{Found, State, Token, Tokenizer};
pub use tokenizer::Tag;

/// What a parse does to a tree. A node is a small value the sink knows it by.
pub trait Sink {
    type Node: Copy + Eq;
    /// What a formatting element is made again from (`create_again`), when its node may not say it any more.
    type Saved;

    /// The document (a fragment's never asks for it).
    fn document(&self) -> Self::Node;
    fn doctype(&mut self, doctype: &Doctype);
    /// An element for a tag, not in the tree yet. A foreign one's names are in lower case (`foreign` has the DOM's).
    fn create_element(&mut self, namespace: Namespace, tag: &Tag) -> Self::Node;
    /// A comment, or None if the tree has none.
    fn create_comment(&mut self, text: &str) -> Option<Self::Node>;
    fn create_instruction(&mut self, target: &str, data: &str) -> Option<Self::Node>;
    fn save(&mut self, tag: &Tag) -> Self::Saved;
    /// An element like a formatting element was when its tag was read.
    fn create_again(&mut self, node: Self::Node, saved: &Self::Saved) -> Self::Node;
    /// Puts a node in a parent, before one of its children or (None) at its end, out of where it was.
    fn insert(&mut self, node: Self::Node, parent: Self::Node, before: Option<Self::Node>);
    /// Puts text there: at the end of the text node before the place, if there is one, or in a new one.
    fn insert_text(&mut self, text: &str, parent: Self::Node, before: Option<Self::Node>);
    fn parent(&self, node: Self::Node) -> Option<Self::Node>;
    fn remove(&mut self, node: Self::Node);
    /// All the children of a node put at the end of another's.
    fn move_children(&mut self, from: Self::Node, to: Self::Node);
    /// A second `<html>` or `<body>` tag: the attributes the element does not have.
    fn add_missing_attributes(&mut self, node: Self::Node, tag: &Tag);
    /// Where a template's content goes.
    fn template_contents(&mut self, template: Self::Node) -> Self::Node {
        template
    }
    /// A template tag in an HTML element: the template, not in the tree, whose content is a shadow root just attached to
    /// `host`; None if it declares none there.
    fn declarative_shadow(&mut self, host: Self::Node, tag: &Tag) -> Option<Self::Node> {
        let _ = (host, tag);
        None
    }
    /// An element whose content is text (a style, a textarea…) is whole.
    fn text_ended(&mut self, node: Self::Node) {
        let _ = node;
    }
    /// A script's end tag was read.
    fn script_ended(&mut self, script: Self::Node) {
        let _ = script;
    }
    /// Asked before each token: the page ends here, as if its source did.
    fn enough(&mut self) -> bool {
        false
    }
    /// Asked before each token: the parse stops where it is, unfinished (its script ran out of time).
    fn stopped(&mut self) -> bool {
        false
    }
    /// Asked after each token of a stream: it waits, its input kept (a script is to run first).
    fn waits(&mut self) -> bool {
        false
    }
}

/// The element a fragment is parsed in.
pub struct Context<'a, N> {
    pub node: N,
    pub namespace: Namespace,
    /// Its local name, as the DOM has it.
    pub name: &'a str,
    /// An annotation-xml whose `encoding` is `text/html` or `application/xhtml+xml`.
    pub html_encoding: bool,
    /// The nearest form it is in, itself included.
    pub form: Option<N>,
}

/// The state the tokenizer starts a fragment in.
fn state_in<N>(context: &Context<N>, scripting: bool) -> State {
    if context.namespace != Namespace::Html {
        return State::Data;
    }
    match context.name {
        "title" | "textarea" => State::Rcdata,
        "style" | "xmp" | "iframe" | "noembed" | "noframes" => State::Rawtext,
        "noscript" if scripting => State::Rawtext,
        "script" => State::Script,
        "plaintext" => State::Plaintext,
        _ => State::Data,
    }
}

/// How a run over an input ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ended {
    Done,
    /// The input is used up.
    Paused,
    /// The sink waits.
    Waits,
    Stopped,
}

fn run<S: Sink>(tokens: &mut Tokenizer, builder: &mut Builder<S>, source: &str, last: bool) -> Ended {
    while !builder.p.done {
        if builder.sink.stopped() {
            return Ended::Stopped;
        }
        let found = if builder.sink.enough() { Found::Eof } else { tokens.advance(source, last) };
        match found {
            Found::Text(piece) => builder.token(Token::Text(tokens.text_of(source, piece))),
            Found::Tag { end } => {
                let tag = tokens.tag(source);
                builder.token(if end { Token::End(&tag) } else { Token::Start(&tag) });
            }
            Found::Comment(piece) => builder.token(Token::Comment(tokens.text_of(source, piece))),
            Found::Instruction(piece) => builder.token(Token::Instruction(tokens.target(), tokens.text_of(source, piece))),
            Found::Doctype => builder.token(Token::Doctype(tokens.doctype())),
            Found::Eof => {
                while !builder.p.done {
                    builder.token(Token::Eof);
                }
            }
            Found::Pause => return Ended::Paused,
        }
        if let Some(state) = builder.p.switch.take() {
            tokens.state = state;
        }
        tokens.foreign_next = builder.p.in_foreign();
        tokens.foreign = tokens.foreign_next;
        tokens.text = builder.p.in_text();
        if builder.sink.waits() {
            return if builder.p.done { Ended::Done } else { Ended::Waits };
        }
    }
    Ended::Done
}

/// The input stream's preprocessing: CR LF and a lone CR are LF. Most sources have none and stay as they are.
fn normalized(source: &str) -> std::borrow::Cow<'_, str> {
    if source.contains('\r') { source.replace("\r\n", "\n").replace('\r', "\n").into() } else { source.into() }
}

/// What a parse was, beside its nodes.
#[derive(Clone, Copy, Debug)]
pub struct Parsed {
    pub mode: Mode,
    /// The work left to the page's misnesting (`builder::FREE_WORK`); 0 once some of it was not mended.
    pub work_left: u64,
}

/// Parses a whole document. `scripting`: a noscript is text, as in a browser that runs scripts.
pub fn parse_document<S: Sink>(sink: S, source: &str, scripting: bool) -> (S, Parsed) {
    let source = normalized(source);
    let mut tokens = Tokenizer::new(State::Data);
    let mut builder = Builder { p: Progress::new(scripting), sink };
    builder.p.given(source.len());
    run(&mut tokens, &mut builder, &source, true);
    (builder.sink, Parsed { mode: builder.p.document_mode, work_left: builder.p.work_left() })
}

/// The fragment parsing algorithm: `source` parsed in `context`, its nodes put in `root` (an html element of the sink's
/// that stands for the context), in a document of mode `mode`.
pub fn parse_fragment<S: Sink>(sink: S, root: S::Node, context: &Context<S::Node>, source: &str, mode: Mode, scripting: bool) -> (S, Parsed) {
    let source = normalized(source);
    let mut tokens = Tokenizer::new(state_in(context, scripting));
    let mut builder = Builder { p: Progress::new(scripting), sink };
    builder.p.document_mode = mode;
    builder.p.given(source.len());
    let name = tokens.names.number(&context.name.to_ascii_lowercase());
    builder.p.enter(root, context, name);
    tokens.foreign_next = builder.p.in_foreign();
    run(&mut tokens, &mut builder, &source, true);
    (builder.sink, Parsed { mode, work_left: builder.p.work_left() })
}

/// A fragment whose source comes in chunks, its tree changed by others between them: all but the sink, which each call
/// is given.
pub struct Stream<N, V> {
    tokens: Tokenizer,
    progress: Option<Progress<N, V>>,
    /// The input not read yet.
    input: String,
    /// The last chunk ended with a CR, made LF: a LF at the start of the next is its pair.
    after_cr: bool,
}

/// Where a stream is after a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Streamed {
    /// It takes more.
    Open,
    Done,
    /// The sink stopped it (`Sink::stopped`).
    Stopped,
}

impl<N: Copy + Eq, V> Stream<N, V> {
    /// As `parse_fragment`, of a sink that each `write` is given.
    pub fn open(root: N, context: &Context<N>, mode: Mode, scripting: bool) -> Stream<N, V> {
        let mut tokens = Tokenizer::new(state_in(context, scripting));
        let mut progress = Progress::new(scripting);
        progress.document_mode = mode;
        progress.enter(root, context, tokens.names.number(&context.name.to_ascii_lowercase()));
        tokens.foreign_next = progress.in_foreign();
        Stream { tokens, progress: Some(progress), input: String::new(), after_cr: false }
    }

    pub fn is_done(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.done)
    }

    /// Parses a chunk, and what was left of those before it. `last`: there is no more.
    pub fn write<S: Sink<Node = N, Saved = V>>(&mut self, sink: S, chunk: &str, last: bool) -> (S, Streamed) {
        let Some(mut progress) = self.progress.take() else { return (sink, Streamed::Stopped) };
        progress.given(chunk.len());
        let paired = if self.after_cr { chunk.strip_prefix('\n').unwrap_or(chunk) } else { chunk };
        // (An empty chunk leaves the pair to the next.)
        self.after_cr = if chunk.is_empty() { self.after_cr } else { chunk.ends_with('\r') };
        self.input.push_str(&normalized(paired));
        let mut builder = Builder { p: progress, sink };
        let ended = run(&mut self.tokens, &mut builder, &self.input, last);
        // (Not each time, or a chunk with thousands of scripts, which stop the parse one by one, would be moved as often.)
        let read = self.tokens.at.min(self.input.len());
        if read * 2 >= self.input.len() {
            self.input.drain(..read);
            self.tokens.dropped();
        }
        if ended == Ended::Paused {
            references::shorten(&mut self.input, self.tokens.at);
        }
        let streamed = match ended {
            Ended::Done => Streamed::Done,
            Ended::Paused | Ended::Waits => Streamed::Open,
            Ended::Stopped => Streamed::Stopped,
        };
        self.progress = Some(builder.p);
        (builder.sink, streamed)
    }
}
