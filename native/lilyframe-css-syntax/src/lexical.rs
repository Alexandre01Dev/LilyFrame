use cssparser::{Parser, ParserInput, Token};

use crate::{DiagnosticKind, IndexState, Limit, MAX_NESTING, Span};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Closer {
    Curly,
    Square,
    Paren,
}

/// Visit even the tokens inside bodies that will remain opaque. cssparser's high-level recovery
/// can skip arbitrary nested blocks, and EOF can stand in for several closing tokens. Check both
/// before letting those parsers run. No token list or line table is built.
pub(super) fn inspect(state: &mut IndexState<'_>, source_span: Span) {
    let source = state.sheet.source;
    let mut stack = [(Closer::Curly, Span::new(0, 0)); MAX_NESTING];
    let mut depth = 0;
    let mut base = source_span.start;

    'segments: while base < source_span.end {
        let mut input = ParserInput::new(&source[base..source_span.end]);
        let mut parser = Parser::new(&mut input);
        loop {
            let start = base + parser.position().byte_index();
            // Clone only the token handle (CowRcStr shares any decoded token storage).
            let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                break 'segments;
            };
            let end = base + parser.position().byte_index();
            let span = Span::new(start, end);
            let opening = match token {
                Token::CurlyBracketBlock => Some(Closer::Curly),
                Token::SquareBracketBlock => Some(Closer::Square),
                Token::ParenthesisBlock | Token::Function(_) => Some(Closer::Paren),
                _ => None,
            };
            if let Some(closer) = opening {
                if depth == state.limits.nesting {
                    state.stop(Limit::Nesting, span);
                    return;
                }
                stack[depth] = (closer, span);
                depth += 1;
                // Parser normally auto-skips a block after returning the opening token.
                // Restart at the end of that token instead, so the exact same tokenizer visits
                // every inner token and closer without cssparser's recovery stack growing first.
                base = end;
                continue 'segments;
            }
            let closing = match token {
                Token::CloseCurlyBracket => Some(Closer::Curly),
                Token::CloseSquareBracket => Some(Closer::Square),
                Token::CloseParenthesis => Some(Closer::Paren),
                _ => None,
            };
            if let Some(closer) = closing {
                if depth > 0 && stack[depth - 1].0 == closer {
                    depth -= 1;
                } else {
                    state.report(DiagnosticKind::UnmatchedCloser, span);
                }
            }
            let raw = &source[start..end];
            let diagnostic = match token {
                Token::BadString(_) => Some(DiagnosticKind::BadString),
                Token::BadUrl(_) => Some(DiagnosticKind::BadUrl),
                Token::Delim('\\') => Some(DiagnosticKind::BadEscape),
                // cssparser excludes delimiters from the comment payload, including at EOF.
                Token::Comment(text) if raw.len() == text.len() + 2 => {
                    Some(DiagnosticKind::UnterminatedComment)
                }
                Token::QuotedString(_)
                    if raw.len() < 2 || !ends_in_unescaped(raw.as_bytes(), raw.as_bytes()[0]) =>
                {
                    Some(DiagnosticKind::UnterminatedString)
                }
                Token::UnquotedUrl(_) if !ends_in_unescaped(raw.as_bytes(), b')') => {
                    Some(DiagnosticKind::UnterminatedUrl)
                }
                _ => None,
            };
            if let Some(kind) = diagnostic {
                state.report(kind, span);
            }
        }
    }
    for &(_, opener) in &stack[..depth] {
        state.report(DiagnosticKind::UnclosedBlock, opener);
    }
}

fn ends_in_unescaped(bytes: &[u8], delimiter: u8) -> bool {
    let Some((&last, rest)) = bytes.split_last() else {
        return false;
    };
    last == delimiter && rest.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 0
}
