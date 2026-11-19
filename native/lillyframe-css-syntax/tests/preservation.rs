use lillyframe_css_syntax::{
    BodyContents, Declaration, DiagnosticKind, Item, Limit, Limits, NativeSemantics, Rule,
    RuleKind, Span, Stylesheet, parse_stylesheet,
};

fn parse(source: &str) -> Stylesheet<'_> {
    parse_stylesheet(source, "assets/theme/site.css", Limits::default())
}

fn rule(item: &Item) -> &Rule {
    let Item::Rule(rule) = item else {
        panic!("expected a rule, got {item:?}")
    };
    rule
}

fn declaration(item: &Item) -> &Declaration {
    let Item::Declaration(declaration) = item else {
        panic!("expected a declaration, got {item:?}")
    };
    declaration
}

fn children(rule: &Rule) -> &[Item] {
    let BodyContents::Indexed(items) = &rule.body.as_ref().unwrap().contents else {
        panic!("expected an indexed body, got {rule:?}")
    };
    items
}

fn texts<'a>(items: &[Item], source: &'a str) -> Vec<&'a str> {
    items
        .iter()
        .map(|item| item.span().text(source).unwrap())
        .collect()
}

fn diagnostics(sheet: &Stylesheet<'_>) -> Vec<DiagnosticKind> {
    sheet
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.kind)
        .collect()
}

#[test]
fn exact_borrowed_source_and_asset_with_utf8_crlf_and_escapes() {
    let source = String::from(
        "\u{feff}/* 🐸 */\r\n<!--\r\n  .focus\\:x:focus, [data-icon=\"🐸\"] /*keep*/ {\r\n    content: \"🐸;{}\";\r\n}\r\n-->\r\n",
    );
    let asset = String::from("../assets/🐸/theme.css?v=1");
    let sheet = parse_stylesheet(&source, &asset, Limits::default());
    assert!(std::ptr::eq(sheet.source, source.as_str()));
    assert!(std::ptr::eq(sheet.asset, asset.as_str()));
    assert_eq!(sheet.source.as_bytes(), source.as_bytes());
    assert_eq!(sheet.native_semantics, NativeSemantics::Unsupported);
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
    assert!(
        sheet.diagnostics[0]
            .kind
            .message()
            .contains("not yet implemented")
    );
    assert_eq!(sheet.items.len(), 1);
    let outer = rule(&sheet.items[0]);
    assert_eq!(outer.kind, RuleKind::Qualified);
    assert_eq!(outer.span.range().start, source.find(".focus").unwrap());
    assert_eq!(
        outer.prelude.text(&source),
        Some(".focus\\:x:focus, [data-icon=\"🐸\"] /*keep*/ ")
    );
    assert_eq!(texts(children(outer), &source), ["content: \"🐸;{}\";"]);
    assert_eq!(
        outer.body.as_ref().unwrap().span.text(&source),
        Some("\r\n    content: \"🐸;{}\";\r\n")
    );
}

#[test]
fn retains_ordered_imports_layers_charset_and_unknown_plugin_directives() {
    let source = concat!(
        "@charset \"UTF-8\"; /*keep as raw*/ @CHARSET 'syntactically-unchecked';\n",
        "@import url(../one\\(1\\).css) layer(base);\n",
        "@import './two.css' supports(display: grid) screen;\n",
        "@layer base, utilities;\n",
        "@plug\\69 n './unknown.js';\n",
        "@custom-future ident { @other ???; { \"{not a block}\" } }\n",
        "a { @apply hover:foo bar; }\n",
        "@import url(./late.css);\n",
    );
    let sheet = parse(source);
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
    let got = texts(&sheet.items, source);
    assert_eq!(
        got,
        [
            "@charset \"UTF-8\";",
            "@CHARSET 'syntactically-unchecked';",
            "@import url(../one\\(1\\).css) layer(base);",
            "@import './two.css' supports(display: grid) screen;",
            "@layer base, utilities;",
            "@plug\\69 n './unknown.js';",
            "@custom-future ident { @other ???; { \"{not a block}\" } }",
            "a { @apply hover:foo bar; }",
            "@import url(./late.css);",
        ]
    );
    let plugin = rule(&sheet.items[5]);
    let RuleKind::AtRule { keyword } = plugin.kind else {
        panic!("expected at-rule")
    };
    assert_eq!(keyword.text(source), Some("@plug\\69 n"));
    assert_eq!(plugin.prelude.text(source), Some(" './unknown.js'"));
    assert!(matches!(
        rule(&sheet.items[6]).body.as_ref().unwrap().contents,
        BodyContents::Opaque
    ));
    assert_eq!(
        texts(children(rule(&sheet.items[7])), source),
        ["@apply hover:foo bar;"]
    );
}

#[test]
fn duplicate_fallbacks_and_important_are_candidate_spans_not_property_validation() {
    let source = concat!(
        "* { color: red; co\\6cor /* before colon */: color(display-p3 1 0 0);",
        " color:var(--ink)!/**/IMPO\\52TANT /* trailing */ ;",
        " --message: \"!important;[)}]\"; --loose: fn(!important);",
        " --trailing: one !important two; unknown-future: [\"{ ; }\"] }",
    );
    let sheet = parse(source);
    let items = children(rule(&sheet.items[0]));
    let decls: Vec<_> = items.iter().map(declaration).collect();
    assert_eq!(
        decls
            .iter()
            .map(|d| d.name.text(source).unwrap())
            .collect::<Vec<_>>(),
        [
            "color",
            "co\\6cor",
            "color",
            "--message",
            "--loose",
            "--trailing",
            "unknown-future"
        ]
    );
    assert_eq!(decls[2].value.text(source), Some("var(--ink)"));
    assert_eq!(
        decls[2].important.unwrap().text(source),
        Some("!/**/IMPO\\52TANT")
    );
    assert_eq!(
        decls[2].span.text(source),
        Some("color:var(--ink)!/**/IMPO\\52TANT /* trailing */ ;")
    );
    assert_eq!(decls[6].value.text(source), Some(" [\"{ ; }\"] "));
    assert!(decls[3..].iter().all(|d| d.important.is_none()));
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
}

#[test]
fn grouping_envelopes_indexed_but_mixed_style_bodies_stay_raw() {
    let source = concat!(
        "@LaYeR ui { @media (width > 20px) { @s\\75 pports (display: grid) { ",
        "@container shell (inline-size > 1px) { .a, a:is(.b,.c) { ",
        "color: var(--color); &:has(> .child) { content: \"}\"; } ",
        "a:hover { display: grid; } --future: { k: v }; } } } } }\n",
        "@keyframes pulse { from { opacity: 0 } to { opacity: 1 } }",
    );
    let sheet = parse(source);
    let mut group = &sheet.items[0];
    for _ in 0..4 {
        group = &children(rule(group))[0];
    }
    let style = rule(group);
    assert_eq!(style.prelude.text(source), Some(".a, a:is(.b,.c) "));
    let body = style.body.as_ref().unwrap();
    assert!(matches!(body.contents, BodyContents::Opaque));
    assert!(
        body.span
            .text(source)
            .unwrap()
            .contains("a:hover { display: grid; } --future: { k: v };")
    );
    assert!(matches!(
        rule(&sheet.items[1]).body.as_ref().unwrap().contents,
        BodyContents::Opaque
    ));
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
}

#[test]
fn indexes_generated_tailwind_fixture_without_utility_knowledge() {
    let source =
        include_str!("../../../tests/LillyFrame.Tests/Fixtures/moss-web-tailwind-generated.css");
    let sheet = parse(source);
    assert!(std::ptr::eq(sheet.source, source));
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
    assert_eq!(sheet.items.len(), 6);
    let mut counts = [0; 3];
    visit(&sheet.items, source, 0..source.len(), &mut counts);
    assert_eq!(counts, [21, 20, 0]);
    let responsive_group = rule(&sheet.items[5]);
    let layer = rule(&children(responsive_group)[0]);
    let utility = rule(&children(layer)[0]);
    assert!(utility.prelude.text(source).unwrap().contains("\\:"));
    assert!(children(utility).iter().any(|d| {
        declaration(d)
            .value
            .text(source)
            .unwrap()
            .contains("repeat(")
    }));
}

#[test]
fn recovered_fragments_have_source_locations_and_later_rules_survive() {
    let source = "} a { broken; content: \"bad\r\n; color: red; } b { width: 4px; } bare 🐸";
    let sheet = parse(source);
    assert_eq!(
        texts(&sheet.items, source),
        [
            "}",
            "a { broken; content: \"bad\r\n; color: red; }",
            "b { width: 4px; }",
            "bare 🐸"
        ]
    );
    let items = children(rule(&sheet.items[1]));
    assert!(matches!(items[0], Item::Unparsed(_)));
    assert_eq!(items[0].span().text(source), Some("broken;"));
    assert_eq!(items[2].span().text(source), Some("color: red;"));
    assert!(matches!(sheet.items[3], Item::Unparsed(_)));
    assert_eq!(sheet.stopped, None);
    for (kind, raw) in [
        (DiagnosticKind::UnmatchedCloser, "}"),
        (DiagnosticKind::BadString, "\"bad"),
        (DiagnosticKind::UnparsedItem, "broken;"),
        (DiagnosticKind::UnparsedItem, "bare 🐸"),
    ] {
        assert!(
            sheet
                .diagnostics
                .iter()
                .any(|d| d.kind == kind && d.span.text(source) == Some(raw))
        );
    }
}

#[test]
fn detects_eof_and_token_recovery_without_rewriting() {
    for (source, kind, fragment) in [
        (
            "a{ color:red /*🐸*/ /*/",
            DiagnosticKind::UnterminatedComment,
            "/*/",
        ),
        ("/*🐸*", DiagnosticKind::UnterminatedComment, "/*🐸*"),
        (
            "a{content:\"🐸\\\"",
            DiagnosticKind::UnterminatedString,
            "\"🐸\\\"",
        ),
        ("a{content:'", DiagnosticKind::UnterminatedString, "'"),
        (
            "@import url(./🐸\\)",
            DiagnosticKind::UnterminatedUrl,
            "url(./🐸\\)",
        ),
        (
            "a { b: url(foo bar); }",
            DiagnosticKind::BadUrl,
            "url(foo bar)",
        ),
        ("a \\\n { b: red; }", DiagnosticKind::BadEscape, "\\"),
        ("a{ x: calc(2", DiagnosticKind::UnclosedBlock, "calc("),
        ("a{ x: \"sets a }\"", DiagnosticKind::UnclosedBlock, "{"),
        (
            "@unknown 🐸",
            DiagnosticKind::UnterminatedAtRule,
            "@unknown 🐸",
        ),
        (
            "@charset \"UTF-8\"",
            DiagnosticKind::UnterminatedAtRule,
            "@charset \"UTF-8\"",
        ),
        (
            "@future { a: \" 🐸",
            DiagnosticKind::UnterminatedString,
            "\" 🐸",
        ),
    ] {
        let sheet = parse(source);
        assert_eq!(sheet.source, source);
        assert!(
            sheet
                .diagnostics
                .iter()
                .any(|d| d.kind == kind && d.span.text(source) == Some(fragment)),
            "{source:?}: {:?}",
            sheet.diagnostics
        );
        if source.starts_with("/*") {
            assert!(sheet.items.is_empty()); // Comment-only source is still available verbatim.
        } else {
            assert_eq!(texts(&sheet.items, source), [source]);
        }
    }
    let sheet = parse("a { content: '\\\''; x: url(a\\)b); } /*/🐸*/");
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
}

#[test]
fn byte_line_nesting_and_diagnostic_budgets_are_hard_capped() {
    let many_lines = format!("{}🐸 {{}}", "\r\n".repeat(350_000));
    let sheet = parse(&many_lines);
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
    assert_eq!(sheet.items[0].span().range().start, 700_000);
    let huge = format!("{}🐸", "\n".repeat(Limits::default().source_bytes - 1));
    let sheet = parse_stylesheet(
        &huge,
        "large.css",
        Limits {
            source_bytes: usize::MAX,
            ..Limits::default()
        },
    );
    assert!(std::ptr::eq(sheet.source, huge.as_str()));
    assert!(sheet.items.is_empty());
    assert_eq!(
        sheet.stopped.unwrap().kind,
        DiagnosticKind::LimitReached(Limit::SourceBytes)
    );
    let deep = format!("@unknown {{ x: {}", "f(".repeat(30_000));
    let sheet = parse_stylesheet(
        &deep,
        "deep.css",
        Limits {
            nesting: usize::MAX,
            ..Limits::default()
        },
    );
    let stopped = sheet.stopped.unwrap();
    assert_eq!(stopped.kind, DiagnosticKind::LimitReached(Limit::Nesting));
    assert_eq!(stopped.span.text(&deep), Some("f("));
    assert_eq!(
        stopped.span.range().start,
        "@unknown { x: ".len() + 31 * "f(".len()
    );
    assert!(sheet.items.is_empty());
    let bad = "}".repeat(1_000);
    let sheet = parse_stylesheet(
        &bad,
        "bad.css",
        Limits {
            diagnostics: usize::MAX,
            ..Limits::default()
        },
    );
    assert_eq!(sheet.diagnostics.len(), Limits::default().diagnostics);
    assert!(sheet.diagnostics_omitted);
    assert_eq!(sheet.items.len(), 1_000);
    let only_native = parse_stylesheet(
        &bad,
        "bad.css",
        Limits {
            rules: 0,
            diagnostics: 0,
            ..Limits::default()
        },
    );
    assert_eq!(
        diagnostics(&only_native),
        [DiagnosticKind::NativeNotImplemented]
    );
    assert!(only_native.diagnostics_omitted);
    assert_eq!(
        only_native.stopped.unwrap().kind,
        DiagnosticKind::LimitReached(Limit::Rules)
    );
}

#[test]
fn rule_and_declaration_quotas_keep_a_prefix_and_raw_enclosing_bodies() {
    let source = "a {} @layer x { b { color:red; width:0 } c{} } d{}";
    let sheet = parse_stylesheet(
        source,
        "budget.css",
        Limits {
            declarations: 1,
            ..Limits::default()
        },
    );
    assert_eq!(
        texts(&sheet.items, source),
        ["a {}", "@layer x { b { color:red; width:0 } c{} }"]
    );
    let layer = rule(&sheet.items[1]).body.as_ref().unwrap();
    assert_eq!(
        layer.span.text(source),
        Some(" b { color:red; width:0 } c{} ")
    );
    let BodyContents::Partial(items) = &layer.contents else {
        panic!("layer not marked partial")
    };
    let body = rule(&items[0]).body.as_ref().unwrap();
    let BodyContents::Partial(items) = &body.contents else {
        panic!("style not marked partial")
    };
    assert_eq!(texts(items, source), ["color:red;"]);
    let stop = sheet.stopped.unwrap();
    assert_eq!(stop.kind, DiagnosticKind::LimitReached(Limit::Declarations));
    assert_eq!(stop.span.text(source), Some("width:0 "));
    let sheet = parse_stylesheet(
        source,
        "budget.css",
        Limits {
            rules: 2,
            ..Limits::default()
        },
    );
    let stop = sheet.stopped.unwrap();
    assert_eq!(stop.kind, DiagnosticKind::LimitReached(Limit::Rules));
    assert_eq!(stop.span.text(source), Some("b { color:red; width:0 }"));
    assert_eq!(sheet.items.len(), 2);
    assert_eq!(
        rule(&sheet.items[1]).body.as_ref().unwrap().contents,
        BodyContents::Partial(Vec::new())
    );
    let sheet = parse_stylesheet(
        "/* no items */\n",
        "budget.css",
        Limits {
            rules: 0,
            declarations: 0,
            ..Limits::default()
        },
    );
    assert_eq!(sheet.stopped, None);
}

#[test]
fn absolute_record_caps_and_nesting_boundary() {
    let hard = Limits::default();
    let limits = Limits {
        rules: usize::MAX,
        declarations: usize::MAX,
        ..hard
    };
    let rules = "a{}".repeat(hard.rules + 1);
    let sheet = parse_stylesheet(&rules, "rules.css", limits);
    assert_eq!(sheet.items.len(), hard.rules);
    assert_eq!(
        sheet.stopped.unwrap().span.range(),
        rules.len() - 3..rules.len()
    );

    let declarations = format!("a{{{}}}", "x:0;".repeat(hard.declarations + 1));
    let sheet = parse_stylesheet(&declarations, "declarations.css", limits);
    let body = rule(&sheet.items[0]).body.as_ref().unwrap();
    let BodyContents::Partial(items) = &body.contents else {
        panic!("expected a partial body")
    };
    assert_eq!(items.len(), hard.declarations);
    assert_eq!(
        sheet.stopped.unwrap().span.range(),
        declarations.len() - 5..declarations.len() - 1
    );

    let grouped = format!(
        "{}a{{}}{}",
        "@layer x{".repeat(hard.nesting - 1),
        "}".repeat(hard.nesting - 1)
    );
    let sheet = parse(&grouped);
    assert_eq!(diagnostics(&sheet), [DiagnosticKind::NativeNotImplemented]);
    assert_eq!(sheet.stopped, None);
    let mut counts = [0; 3];
    visit(&sheet.items, &grouped, 0..grouped.len(), &mut counts);
    assert_eq!(counts, [hard.nesting, 0, 0]);
}

#[test]
fn deterministic_unicode_and_css_token_fuzz_preserves_ranges_and_quotas() {
    let fragments = [
        "a",
        ".x",
        "\u{feff}",
        "é",
        "🐸",
        "\0",
        "\r\n",
        "\x0c",
        " ",
        "value:",
        ";",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        "!important",
        "\\",
        "\\10ffff ",
        "\\\r\n",
        "::",
        "/*",
        "*/",
        "\"",
        "'",
        "<!--",
        "-->",
        "@charset",
        "@media",
        "@plug",
        "url(",
        "url(\\)🐸)",
        "url(\"🐸\")",
        "@supports (x:y) {",
        "{n:f(x)!important}",
        "-1e+2px",
    ];
    let mut seed = 0x7ffc_e141_3e26_4513u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize
    };
    for attempt in 0..5_000 {
        let mut source = if attempt % 3 == 0 {
            String::from("@layer { .🐸 { a: ")
        } else {
            String::new()
        };
        for _ in 0..next() % 80 {
            let choice = next();
            if choice % 3 == 0 {
                // Generate arbitrary Unicode scalars, i.e. valid but not necessarily CSS UTF-8 bytes.
                if let Some(ch) = char::from_u32((next() % 0x11_0000) as u32) {
                    source.push(ch);
                }
            } else {
                source.push_str(fragments[choice % fragments.len()]);
            }
        }
        let limits = if attempt % 2 == 0 {
            Limits::default()
        } else {
            Limits {
                rules: 3,
                declarations: 2,
                nesting: 4,
                diagnostics: 4,
                ..Limits::default()
            }
        };
        let sheet = parse_stylesheet(&source, "fuzz.css", limits);
        assert!(std::ptr::eq(sheet.source, source.as_str()));
        assert!(sheet.diagnostics.len() <= limits.diagnostics);
        for d in sheet.diagnostics.iter().chain(sheet.stopped.iter()) {
            assert!(d.span.text(&source).is_some(), "{source:?}: {d:?}");
        }
        let mut counts = [0; 3];
        visit(&sheet.items, &source, 0..source.len(), &mut counts);
        assert!(counts[0] + counts[2] <= limits.rules);
        assert!(counts[1] <= limits.declarations);
    }
}

fn visit(items: &[Item], source: &str, parent: std::ops::Range<usize>, counts: &mut [usize; 3]) {
    let mut cursor = parent.start;
    for item in items {
        let span = item.span();
        let raw = span.range();
        assert!(
            cursor <= raw.start && raw.start < raw.end && raw.end <= parent.end,
            "{source:?}: {item:?}"
        );
        cursor = raw.end;
        check_span(span, source, &parent);
        match item {
            Item::Rule(rule) => {
                counts[0] += 1;
                if let RuleKind::AtRule { keyword } = rule.kind {
                    check_span(keyword, source, &raw);
                    assert_eq!(keyword.range().start, raw.start);
                    assert_eq!(keyword.range().end, rule.prelude.range().start);
                    assert!(keyword.text(source).unwrap().starts_with('@'));
                }
                check_span(rule.prelude, source, &raw);
                if let Some(body) = &rule.body {
                    check_span(body.span, source, &raw);
                    assert_eq!(source.as_bytes()[body.span.range().start - 1], b'{');
                    assert_eq!(rule.prelude.range().end, body.span.range().start - 1);
                    if body.span.range().end < raw.end {
                        assert_eq!(body.span.range().end + 1, raw.end);
                        assert_eq!(source.as_bytes()[body.span.range().end], b'}');
                    }
                    if let BodyContents::Indexed(items) | BodyContents::Partial(items) =
                        &body.contents
                    {
                        visit(items, source, body.span.range(), counts);
                    }
                }
            }
            Item::Declaration(declaration) => {
                counts[1] += 1;
                check_span(declaration.name, source, &raw);
                check_span(declaration.value, source, &raw);
                assert_eq!(source.as_bytes()[declaration.value.range().start - 1], b':');
                if let Some(important) = declaration.important {
                    check_span(important, source, &raw);
                    assert_eq!(declaration.value.range().end, important.range().start);
                    assert!(important.text(source).unwrap().starts_with('!'));
                }
            }
            Item::Unparsed(_) => counts[2] += 1,
        }
    }
}

fn check_span(span: Span, source: &str, outer: &std::ops::Range<usize>) {
    let inner = span.range();
    assert!(
        outer.start <= inner.start && inner.end <= outer.end && span.text(source).is_some(),
        "{source:?}: {inner:?} outside {outer:?}"
    );
}
