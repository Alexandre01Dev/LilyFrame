//! An iframe's `sandbox` in its record (format 7, `prop::IFRAME`, the flags byte): 32 `SANDBOX_KNOWN`, always written
//! by this compiler; 64 `OPAQUE_ORIGIN`, a `sandbox` without the `allow-same-origin` token (HTML §4.8.5: its page's
//! origin is opaque, and it may learn nothing of the page around it). A host reads a record without 32 (an older
//! bundle) as unknown, so closed. Asked by the JS bridge session for IntersectionObserver's `frame` (security rule 6b).
//! The C# HtmlCssCompiler's IframeSandboxTests, case for case.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Sandbox;
use lilyframe_compiler::record::{node_section, prop, read_nodes};

fn page(body: &str) -> CompiledPage {
    compile(&format!("<!DOCTYPE html><body>{body}"), CompileOptions { viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() })
}

/// The iframe's (scripts, sandbox known, opaque origin) from its node, and its record's flags byte.
fn sandbox_of(attributes: &str) -> ((bool, bool, bool), u8) {
    let p = page(&format!("<iframe {attributes} srcdoc='<p>x</p>'></iframe>"));
    let node = p.tree.nodes.iter().find_map(|n| n.iframe.as_deref()).unwrap_or_else(|| panic!("no iframe: {attributes}"));
    let fields = (node.scripts, node.sandbox_known, node.opaque_origin);
    let section = node_section(&p.tree, p.root.expect("compiled"));
    let flags = read_nodes(&section)
        .into_iter()
        .find_map(|(_, props)| props.into_iter().find(|(tag, _)| *tag == prop::IFRAME))
        .map(|(_, body)| body[1])
        .expect("an IFRAME prop");
    // (128: what else its sandbox keeps from its page is in the last byte.)
    assert_eq!((flags & 128 != 0, node.kept != 0), (attributes.contains("sandbox"), attributes.contains("sandbox")), "{attributes}");
    (fields, flags & 127)
}

/// Where its page may send the pages around it, whether it sends forms and opens windows (HTML 7.1.5's flags).
#[test]
fn what_else_a_sandbox_keeps_is_written_with_it() {
    let kept = |attributes: &str| {
        let p = page(&format!("<iframe {attributes} srcdoc='<p>x</p>'></iframe>"));
        let section = node_section(&p.tree, p.root.expect("compiled"));
        let body = read_nodes(&section).into_iter().find_map(|(_, props)| props.into_iter().find(|(tag, _)| *tag == prop::IFRAME)).unwrap().1;
        if body[1] & 128 == 0 { 0 } else { body[body.len() - 1] >> 4 }
    };
    let (never, forms, popups) = (Sandbox::TOP, Sandbox::NO_FORMS, Sandbox::NO_POPUPS);
    assert_eq!(kept(""), 0);
    assert_eq!(kept("sandbox"), never | forms | popups);
    assert_eq!(kept("sandbox='allow-scripts allow-forms'"), never | popups);
    assert_eq!(kept("sandbox='ALLOW-POPUPS\tallow-forms'"), never);
    assert_eq!(kept("sandbox='allow-top-navigation'"), 1 | forms | popups);
    assert_eq!(kept("sandbox='allow-top-navigation-by-user-activation'"), 2 | forms | popups);
    // Both: without a gesture too.
    assert_eq!(kept("sandbox='allow-top-navigation-by-user-activation allow-top-navigation'"), 1 | forms | popups);
    assert_eq!(kept("sandbox='allow-top-navigation-x allow-form' referrerpolicy=origin"), never | forms | popups);
}

#[test]
fn an_iframes_sandbox_is_written_known_and_opaque_without_allow_same_origin() {
    const KNOWN: u8 = 32;
    const OPAQUE: u8 = 64;
    const SCRIPTS: u8 = 1;
    // No sandbox: known, not opaque (a srcdoc's page has its parent's origin), scripts as the options give them.
    assert_eq!(sandbox_of(""), ((true, true, false), SCRIPTS | KNOWN));
    // An empty sandbox, or one of whitespace only: every restriction, opaque, no scripts.
    assert_eq!(sandbox_of("sandbox"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox=''"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox=' \t\n '"), ((false, true, true), KNOWN | OPAQUE));
    // allow-same-origin alone: its origin kept, its scripts still off.
    assert_eq!(sandbox_of("sandbox='allow-same-origin'"), ((false, true, false), KNOWN));
    // Among other tokens, in another case, between tabs, newlines and form feeds.
    assert_eq!(sandbox_of("sandbox='allow-scripts allow-same-origin'"), ((true, true, false), SCRIPTS | KNOWN));
    assert_eq!(sandbox_of("sandbox='ALLOW-Same-Origin'"), ((false, true, false), KNOWN));
    assert_eq!(sandbox_of("sandbox=\"allow-forms\tallow-same-origin\nallow-popups\x0c\""), ((false, true, false), KNOWN));
    // allow-scripts alone: scripts, but opaque.
    assert_eq!(sandbox_of("sandbox='allow-scripts'"), ((true, true, true), SCRIPTS | KNOWN | OPAQUE));
    // A token that only looks like it, or a part of one: opaque.
    assert_eq!(sandbox_of("sandbox='allow-same-origin-x'"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox='xallow-same-origin'"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox='allow-same_origin'"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox='allow-same-origin,allow-scripts'"), ((false, true, true), KNOWN | OPAQUE));
    // ASCII case only: a long s (U+017F) or a Kelvin sign (U+212A) is not an s or a k.
    assert_eq!(sandbox_of("sandbox='allow-\u{17f}ame-origin'"), ((false, true, true), KNOWN | OPAQUE));
    assert_eq!(sandbox_of("sandbox='allow-same-origin allow-\u{17f}cripts'"), ((false, true, false), KNOWN));
    // A non-breaking space is not a separator (ASCII whitespace only).
    assert_eq!(sandbox_of("sandbox='allow-scripts\u{a0}allow-same-origin'"), ((false, true, true), KNOWN | OPAQUE));
    // Written twice: the first attribute counts (HTML's parser keeps it).
    assert_eq!(sandbox_of("sandbox='allow-scripts' sandbox='allow-same-origin'"), ((true, true, true), SCRIPTS | KNOWN | OPAQUE));
    // The other flags keep their bits.
    let (_, flags) = sandbox_of("sandbox='allow-same-origin' scrolling=no loading=lazy");
    assert_eq!(flags, KNOWN | 2 | 4);
}
