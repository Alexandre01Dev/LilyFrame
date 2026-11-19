use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserInput, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};

use crate::{
    Body, BodyContents, Declaration, DiagnosticKind, IndexState, Item, Limit, Rule, RuleKind, Span,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    Stylesheet,
    Group,
    Declarations,
}

pub(super) fn list(state: &mut IndexState<'_>, span: Span, context: Context) -> Vec<Item> {
    let source = &state.sheet.source[span.range()];
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    let mut callbacks = Boundaries {
        base: span.start,
        context,
    };
    let mut items = Vec::new();
    while state.sheet.stopped.is_none() {
        let Some(next) = peek_item(&mut parser, context) else {
            break;
        };
        let start = callbacks.position(&parser);
        let candidate = match next {
            // In rule lists, don't silently drop a stray separator/closer, or fold it into the
            // prelude of the next rule. In a declaration list, empty statements are trivia.
            Next::Stray => {
                let _ = parser.next_including_whitespace_and_comments();
                None
            }
            // StyleSheetParser intentionally skips an initial @charset. We index it as an
            // ordinary raw at-rule via RuleBodyParser, not as an encoding instruction.
            _ if context == Context::Stylesheet && next != Next::Charset => {
                StyleSheetParser::new(&mut parser, &mut callbacks).next()
            }
            _ => RuleBodyParser::new(&mut parser, &mut callbacks).next(),
        };
        let end = callbacks.position(&parser);
        let raw = Span::new(start, end);
        if matches!(&candidate, Some(Ok(Candidate::Declaration { .. }))) {
            if state.declarations == state.limits.declarations {
                state.stop(Limit::Declarations, raw);
                break;
            }
            state.declarations += 1;
        } else {
            if state.rules == state.limits.rules {
                state.stop(Limit::Rules, raw);
                break;
            }
            state.rules += 1;
        }
        items.push(match candidate {
            Some(Ok(Candidate::Rule { head, body })) => finish_rule(state, raw, head, body),
            Some(Ok(Candidate::Declaration {
                name,
                value,
                important,
            })) => Item::Declaration(Declaration {
                span: raw,
                name,
                value,
                important,
            }),
            Some(Err(_)) | None => {
                state.report(DiagnosticKind::UnparsedItem, raw);
                Item::Unparsed(raw)
            }
        });
    }
    items
}

fn finish_rule(state: &mut IndexState<'_>, raw: Span, head: Head, body: Option<Span>) -> Item {
    if body.is_none() && raw.end == head.prelude.end {
        state.report(DiagnosticKind::UnterminatedAtRule, raw);
    }
    let body = body.map(|span| {
        let contents = match head.body_context {
            Some(Context::Declarations) if has_mixed_block(&state.sheet.source[span.range()]) => {
                BodyContents::Opaque
            }
            Some(context) => {
                let items = list(state, span, context);
                if state.sheet.stopped.is_some() {
                    BodyContents::Partial(items)
                } else {
                    BodyContents::Indexed(items)
                }
            }
            None => BodyContents::Opaque,
        };
        Body { span, contents }
    });
    Item::Rule(Rule {
        kind: head.kind,
        span: raw,
        prelude: head.prelude,
        body,
    })
}

/// Don't ask RuleBodyParser to choose between `a:hover { ... }` and `a: hover { ... }`.
/// Its declaration-first probe depends on a property grammar we deliberately do not have.
fn has_mixed_block(source: &str) -> bool {
    let mut input = ParserInput::new(source);
    let mut parser = Parser::new(&mut input);
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        if matches!(token, Token::CurlyBracketBlock) {
            return true;
        }
        // cssparser skips functions/square/parenthesis blocks on the next call.
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Charset,
    Stray,
    Other,
}

fn peek_item(parser: &mut Parser<'_, '_>, context: Context) -> Option<Next> {
    loop {
        let before = parser.state();
        let next = match parser.next_including_whitespace_and_comments().ok()? {
            Token::WhiteSpace(_) | Token::Comment(_) => continue,
            Token::CDO | Token::CDC if context == Context::Stylesheet => continue,
            Token::Semicolon if context == Context::Declarations => continue,
            Token::Semicolon
            | Token::CloseCurlyBracket
            | Token::CloseSquareBracket
            | Token::CloseParenthesis => Next::Stray,
            Token::AtKeyword(name) if name.eq_ignore_ascii_case("charset") => Next::Charset,
            _ => Next::Other,
        };
        parser.reset(&before);
        return Some(next);
    }
}

struct Boundaries {
    base: usize,
    context: Context,
}

struct Head {
    kind: RuleKind,
    prelude: Span,
    body_context: Option<Context>,
}

enum Candidate {
    Rule {
        head: Head,
        body: Option<Span>,
    },
    Declaration {
        name: Span,
        value: Span,
        important: Option<Span>,
    },
}

impl Boundaries {
    fn position(&self, input: &Parser<'_, '_>) -> usize {
        self.base + input.position().byte_index()
    }

    fn consume(&self, input: &mut Parser<'_, '_>) -> Span {
        let start = self.position(input);
        drain(input);
        Span::new(start, self.position(input))
    }
}

fn drain(input: &mut Parser<'_, '_>) {
    while input.next_including_whitespace_and_comments().is_ok() {}
}

impl<'i> AtRuleParser<'i> for Boundaries {
    type Prelude = Head;
    type AtRule = Candidate;
    type Error = ();

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i, '_>,
    ) -> Result<Head, ParseError<'i, ()>> {
        let group = self.context != Context::Declarations
            && ["layer", "media", "supports", "container"]
                .iter()
                .any(|rule| name.eq_ignore_ascii_case(rule));
        let prelude = self.consume(input);
        // The delimiter-free prelude begins immediately after the (possibly escaped) keyword.
        // Its start is also the keyword end. The keyword start is supplied by the next callback.
        Ok(Head {
            kind: RuleKind::AtRule {
                keyword: Span::new(prelude.start, prelude.start),
            },
            prelude,
            body_context: group.then_some(Context::Group),
        })
    }

    fn rule_without_block(&mut self, mut head: Head, start: &ParserState) -> Result<Candidate, ()> {
        self.set_keyword_start(&mut head, start);
        Ok(Candidate::Rule { head, body: None })
    }

    fn parse_block(
        &mut self,
        mut head: Head,
        start: &ParserState,
        input: &mut Parser<'i, '_>,
    ) -> Result<Candidate, ParseError<'i, ()>> {
        self.set_keyword_start(&mut head, start);
        Ok(Candidate::Rule {
            head,
            body: Some(self.consume(input)),
        })
    }
}

impl Boundaries {
    fn set_keyword_start(&self, head: &mut Head, start: &ParserState) {
        head.kind = RuleKind::AtRule {
            keyword: Span::new(
                self.base + start.position().byte_index(),
                head.prelude.start,
            ),
        };
    }
}

impl<'i> QualifiedRuleParser<'i> for Boundaries {
    type Prelude = Head;
    type QualifiedRule = Candidate;
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i, '_>) -> Result<Head, ParseError<'i, ()>> {
        Ok(Head {
            kind: RuleKind::Qualified,
            prelude: self.consume(input),
            body_context: Some(Context::Declarations),
        })
    }

    fn parse_block(
        &mut self,
        head: Head,
        _start: &ParserState,
        input: &mut Parser<'i, '_>,
    ) -> Result<Candidate, ParseError<'i, ()>> {
        Ok(Candidate::Rule {
            head,
            body: Some(self.consume(input)),
        })
    }
}

impl<'i> DeclarationParser<'i> for Boundaries {
    type Declaration = Candidate;
    type Error = ();

    fn parse_value(
        &mut self,
        _name: CowRcStr<'i>,
        input: &mut Parser<'i, '_>,
        start: &ParserState,
    ) -> Result<Candidate, ParseError<'i, ()>> {
        let name_start = self.base + start.position().byte_index();
        let mut prefix = ParserInput::new(input.slice(start.position()..input.position()));
        let mut prefix = Parser::new(&mut prefix);
        // RuleBodyParser already consumed the identifier and colon; re-read only the identifier
        // to get its exact end, including any escape terminator, without storing a decoded name.
        prefix.expect_ident()?;
        let name = Span::new(name_start, name_start + prefix.position().byte_index());
        let value_start = self.position(input);
        let mut bang = None;
        let mut important = None;
        loop {
            let start = self.position(input);
            let Ok(token) = input.next_including_whitespace_and_comments() else {
                break;
            };
            match token {
                Token::WhiteSpace(_) | Token::Comment(_) => continue,
                Token::Delim('!') => {
                    bang = Some(start);
                    important = None;
                }
                Token::Ident(name) if name.eq_ignore_ascii_case("important") => {
                    important = bang
                        .take()
                        .map(|bang| Span::new(bang, self.position(input)));
                }
                token => {
                    bang = None;
                    important = None;
                    if matches!(
                        token,
                        Token::Function(_)
                            | Token::ParenthesisBlock
                            | Token::SquareBracketBlock
                            | Token::CurlyBracketBlock
                    ) {
                        // Consume it now, so the following start points *after* the closing token.
                        input.parse_nested_block(|nested| {
                            drain(nested);
                            Ok(())
                        })?;
                    }
                }
            }
        }
        let value = Span::new(
            value_start,
            important.map_or_else(|| self.position(input), |span| span.start),
        );
        Ok(Candidate::Declaration {
            name,
            value,
            important,
        })
    }
}

impl<'i> RuleBodyItemParser<'i, Candidate, ()> for Boundaries {
    fn parse_declarations(&self) -> bool {
        self.context == Context::Declarations
    }

    fn parse_qualified(&self) -> bool {
        self.context != Context::Declarations
    }
}
