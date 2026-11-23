//! Experimental, lossless CSS syntax indexing for LillyFrame.UI. Not a CSS validator or runtime.
#![forbid(unsafe_code)]

mod index;
mod lexical;

use std::ops::Range;

/// Half-open UTF-8 byte range in the original stylesheet, not in decoded token text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    start: usize,
    end: usize,
}

impl Span {
    fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn range(self) -> Range<usize> {
        self.start..self.end
    }

    /// Use the originating source. Returns `None` for an out-of-range or split code point.
    pub fn text(self, source: &str) -> Option<&str> {
        source.get(self.range())
    }
}

/// Per-stylesheet limits. Requests above the defaults are clamped to the defaults (hard caps).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub source_bytes: usize,
    /// Total rule and recovery records, including nested records.
    pub rules: usize,
    pub declarations: usize,
    /// Simultaneously open CSS simple blocks/functions (not counting atomic URL tokens).
    pub nesting: usize,
    /// Includes the mandatory native diagnostic; zero is clamped to one.
    pub diagnostics: usize,
}

const MAX_NESTING: usize = 32;
const HARD_CAPS: Limits = Limits {
    source_bytes: 1024 * 1024,
    rules: 16_384,
    declarations: 65_536,
    nesting: MAX_NESTING,
    diagnostics: 128,
};

impl Default for Limits {
    fn default() -> Self {
        HARD_CAPS
    }
}

impl Limits {
    fn bounded(self) -> Self {
        Self {
            source_bytes: self.source_bytes.min(HARD_CAPS.source_bytes),
            rules: self.rules.min(HARD_CAPS.rules),
            declarations: self.declarations.min(HARD_CAPS.declarations),
            nesting: self.nesting.min(HARD_CAPS.nesting),
            diagnostics: self.diagnostics.clamp(1, HARD_CAPS.diagnostics),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NativeSemantics {
    Unsupported,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Limit {
    SourceBytes,
    Nesting,
    Rules,
    Declarations,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticKind {
    NativeNotImplemented,
    LimitReached(Limit),
    UnparsedItem,
    UnclosedBlock,
    UnmatchedCloser,
    UnterminatedComment,
    UnterminatedString,
    UnterminatedUrl,
    UnterminatedAtRule,
    BadString,
    BadUrl,
    BadEscape,
}

impl DiagnosticKind {
    pub fn message(self) -> &'static str {
        match self {
            Self::NativeNotImplemented => "Standard CSS native semantics are not yet implemented.",
            Self::LimitReached(Limit::SourceBytes) => "CSS syntax source byte limit reached.",
            Self::LimitReached(Limit::Nesting) => "CSS syntax nesting limit reached.",
            Self::LimitReached(Limit::Rules) => "CSS syntax rule/recovery record limit reached.",
            Self::LimitReached(Limit::Declarations) => {
                "CSS syntax declaration record limit reached."
            }
            Self::UnparsedItem => "Could not index this CSS item; the raw text is retained.",
            Self::UnclosedBlock => "CSS block or function is missing its closing delimiter.",
            Self::UnmatchedCloser => "Unexpected CSS closing delimiter.",
            Self::UnterminatedComment => "CSS comment reaches the end of source without `*/`.",
            Self::UnterminatedString => {
                "CSS string reaches the end of source without a closing quote."
            }
            Self::UnterminatedUrl => {
                "CSS URL token reaches the end of source without a closing parenthesis."
            }
            Self::UnterminatedAtRule => "CSS at-rule statement is missing a terminating semicolon.",
            Self::BadString => "Unescaped line break in CSS string token.",
            Self::BadUrl => "CSS tokenizer recovered from a malformed unquoted URL.",
            Self::BadEscape => "Backslash is not a CSS escape in this position.",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub kind: DiagnosticKind,
    pub span: Span,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Item {
    Rule(Rule),
    Declaration(Declaration),
    /// A recovered item that could not be indexed as a rule or declaration.
    Unparsed(Span),
}

impl Item {
    pub fn span(&self) -> Span {
        match self {
            Self::Rule(rule) => rule.span,
            Self::Declaration(declaration) => declaration.span,
            Self::Unparsed(span) => *span,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleKind {
    Qualified,
    /// Raw keyword including `@` and any escapes. No assertion about this at-rule's meaning.
    AtRule {
        keyword: Span,
    },
}

/// A rule envelope, not a validated selector or at-rule grammar.
#[derive(Debug, Eq, PartialEq)]
pub struct Rule {
    pub kind: RuleKind,
    pub span: Span,
    pub prelude: Span,
    pub body: Option<Body>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Body {
    /// Raw bytes inside the opening brace, stopping before the closing brace (or at recovery EOF).
    pub span: Span,
    pub contents: BodyContents,
}

#[derive(Debug, Eq, PartialEq)]
pub enum BodyContents {
    /// Context not safely indexed in this spike. Consult `Body::span` for the whole body.
    Opaque,
    /// Indexed envelopes/candidates only, including any recovered items. Not validated.
    Indexed(Vec<Item>),
    /// Prefix indexed before a budget stopped indexing. The body span still covers the raw body.
    Partial(Vec<Item>),
}

/// Syntactic `ident : value` candidate, not an accepted property or value.
#[derive(Debug, Eq, PartialEq)]
pub struct Declaration {
    /// Includes the terminating semicolon when present.
    pub span: Span,
    pub name: Span,
    pub value: Span,
    /// Terminal top-level `!` + `important` token pair (ASCII case-insensitive, escapes allowed).
    pub important: Option<Span>,
}

/// The asset identifier/path and source are borrowed verbatim even if indexing fails or stops.
/// No path resolution, source normalization or reserialization is performed.
#[derive(Debug, Eq, PartialEq)]
pub struct Stylesheet<'a> {
    pub asset: &'a str,
    pub source: &'a str,
    pub native_semantics: NativeSemantics,
    pub items: Vec<Item>,
    pub diagnostics: Vec<Diagnostic>,
    /// Budget stop, if any, independently of whether that diagnostic fit. No validity implication.
    pub stopped: Option<Diagnostic>,
    pub diagnostics_omitted: bool,
}

/// Index CSS syntax without interpreting it. `source` must already be UTF-8.
/// `asset` is caller-supplied provenance only; no files or network are accessed.
pub fn parse_stylesheet<'a>(source: &'a str, asset: &'a str, limits: Limits) -> Stylesheet<'a> {
    let mut state = IndexState {
        limits: limits.bounded(),
        sheet: Stylesheet {
            asset,
            source,
            native_semantics: NativeSemantics::Unsupported,
            items: Vec::new(),
            diagnostics: Vec::new(),
            stopped: None,
            diagnostics_omitted: false,
        },
        rules: 0,
        declarations: 0,
    };
    state.report(DiagnosticKind::NativeNotImplemented, Span::new(0, 0));
    if source.len() > state.limits.source_bytes {
        state.stop(Limit::SourceBytes, Span::new(0, source.len()));
    } else {
        // A UTF-8 BOM is not a prelude token. Keep it in source, and keep offsets absolute.
        let start = if source.starts_with('\u{feff}') { 3 } else { 0 };
        let span = Span::new(start, source.len());
        lexical::inspect(&mut state, span);
        if state.sheet.stopped.is_none() {
            state.sheet.items = index::list(&mut state, span, index::Context::Stylesheet);
        }
    }
    state.sheet
}

struct IndexState<'a> {
    limits: Limits,
    sheet: Stylesheet<'a>,
    rules: usize,
    declarations: usize,
}

impl IndexState<'_> {
    fn report(&mut self, kind: DiagnosticKind, span: Span) {
        if self.sheet.diagnostics.len() < self.limits.diagnostics {
            self.sheet.diagnostics.push(Diagnostic { kind, span });
        } else {
            self.sheet.diagnostics_omitted = true;
        }
    }

    fn stop(&mut self, limit: Limit, span: Span) {
        let kind = DiagnosticKind::LimitReached(limit);
        self.sheet.stopped = Some(Diagnostic { kind, span });
        self.report(kind, span);
    }
}
