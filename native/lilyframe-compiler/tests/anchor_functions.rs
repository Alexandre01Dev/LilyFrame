//! CSS anchor positioning's functions (`anchor()`, `anchor-size()`) in the insets and sizes: the compiler keeps them as
//! the element's rules (the host resolves them once laid out, RECORD prop ANCHOR) and compiles the function's fallback,
//! else auto. Elsewhere, or malformed, they are values it drops, as a browser drops them: the declaration before one
//! stays. `@supports` and `CSS.supports` answer as they are kept.
use lilyframe_compiler::cascade::{supports, supports_declaration};
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::UiLength;

fn compiled(css: &str) -> CompiledPage {
    compile(
        &format!(r#"<!DOCTYPE html><style>{css}</style><body><div id="a">x</div>"#),
        CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() },
    )
}

fn top_of(css: &str) -> UiLength {
    compiled(css).tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.inset.top
}

/// `start` and the percentages of `anchor()` are of the flow of the box's containing block, not of its parent: the nearest
/// box that holds it, else the window, which takes the body's (Chromium 152, measured on each).
#[test]
fn an_edge_goes_along_the_containing_block_s_flow() {
    let along = |body: &str, middle: &str, own: &str| {
        let page = format!(
            r#"<!DOCTYPE html><html style="direction: rtl"><body style="{body}"><div style="{middle}"><p style="direction: rtl"><i id="a" style="position: absolute; left: anchor(--a 20%); {own}">x</i></p></div>"#
        );
        let p = compile(&page, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() });
        p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().anchor.as_deref().unwrap().rules[0].along
    };
    assert_eq!(along("direction: ltr", "", ""), 0.2);
    assert_eq!(along("", "", ""), 0.8);
    assert_eq!(along("", "direction: ltr; position: relative", ""), 0.2);
    assert_eq!(along("", "direction: ltr; position: relative", "position: fixed"), 0.8);
    assert_eq!(along("", "direction: ltr; transform: translateX(0)", "position: fixed"), 0.2);
    // (A line's box holds none by its transformation, nor by layout containment.)
    for by in ["transform: translateX(0)", "contain: layout"] {
        assert_eq!(along("", &format!("direction: ltr; {by}"), ""), 0.2, "{by}");
        assert_eq!(along("", &format!("direction: ltr; display: inline; {by}"), ""), 0.8, "{by}");
    }
    assert_eq!(along("", "direction: ltr; display: inline; filter: blur(0)", ""), 0.2);
    assert_eq!(along("direction: ltr", "position: relative; writing-mode: vertical-rl", ""), 0.8);
}

/// The CSS-wide keywords of anchor positioning's own properties: none is inherited, `inherit` takes the parent's (Chromium
/// 152: a box with `position-anchor: initial` over a name is at its fallback, one with `inherit` at its parent's anchor).
#[test]
fn the_anchor_properties_take_the_css_wide_keywords() {
    let own = "position-anchor: --a; anchor-name: --n; position-visibility: always; position-try-fallbacks: flip-block; left: anchor(right)";
    let spec = |parent: &str, child: &str| {
        let p = compiled(&format!("body {{ {parent} }} #a {{ position: absolute; {child} }}"));
        p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().anchor.as_deref().cloned().unwrap_or_default()
    };
    let set = spec("", own);
    assert_eq!((set.names.len(), set.target.as_deref(), set.visibility, set.fallbacks.len()), (1, Some("--a"), 1, 1));
    for wide in ["initial", "unset", "revert"] {
        let reset = spec("", &format!("{own}; position-anchor: {wide}; anchor-name: {wide}; position-visibility: {wide}; position-try-fallbacks: {wide}"));
        assert_eq!((reset.names.len(), reset.target, reset.visibility, reset.fallbacks.len()), (0, None, 0, 0), "{wide}");
        assert_eq!(reset.rules.len(), 1);
    }
    let taken = spec(own, "position-anchor: inherit; position-visibility: inherit; left: 0");
    assert_eq!((taken.names.len(), taken.target.as_deref(), taken.visibility), (0, Some("--a"), 1));
}

#[test]
fn an_anchored_inset_compiles_its_fallback_and_keeps_its_rule() {
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(bottom) }"), UiLength::Auto);
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: ANCHOR(--a bottom, 4px) }"), UiLength::Points(4.0));
    // An edge of the other axis is valid and reads none, a product is a formula: `auto` in the style. Measured in Chromium
    // 152: in a 200px `position: relative` box after an anchor 30px high, `offsetTop` over `top: 10px` is 30 (its static
    // position) for `anchor(left)`, 7 for `anchor(left, 7px)`, 60 for `calc(anchor(bottom) * 2)`, 10 for `anchor(bottom) 1px`;
    // and `CSS.supports("top", ...)` is true for the first three.
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(left) }"), UiLength::Auto);
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(left, 7px) }"), UiLength::Auto);
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(anchor(bottom) * 2) }"), UiLength::Auto);
    // Malformed: dropped, the declaration before stays.
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(bottom) 1px }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(bottom, auto) }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(20px + 2px) }"), UiLength::Points(22.0));
    let p = compiled("#a { position: absolute; anchor-name: --x; position-anchor: --b; top: calc(anchor(bottom) + 4px); width: anchor-size(width); position-try-fallbacks: flip-block }");
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    let spec = a.anchor.as_deref().expect("its anchor positioning");
    assert_eq!((spec.names.as_slice(), spec.target.as_deref(), spec.rules.len(), spec.fallbacks.as_slice()), (&["--x".to_string()][..], Some("--b"), 2, &[1u8][..]));
    assert_eq!((spec.rules[0].property, spec.rules[0].along, spec.rules[0].offset), (1, 1.0, 4.0));
    // A later value of the property takes its rule away.
    let p = compiled("#a { position: absolute; top: anchor(--b bottom); top: 5px }");
    assert!(p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().anchor.is_none());
}

/// `@position-try` (§5.3): a fallback naming one carries what the rule changes of the box, its whole anchor positioning and
/// its flips. The last rule of a name counts, only the properties it accepts apply, never an important declaration of its
/// own nor over one of the element's; a name without a rule is no option (Chromium 152 on each).
#[test]
fn a_position_try_rule_makes_an_option() {
    use lilyframe_compiler::anchor::TRY;
    let a = |css: &str| {
        let p = compiled(css);
        let n = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
        n.anchor.as_deref().cloned().unwrap_or_default()
    };
    let spec = a("@position-try --t { left: 1px } @position-try --t { inset: auto auto anchor(top) 20%; width: 9px; margin-top: 3px; color: red; justify-self: end; right: 4px !important }\
        #a { position: absolute; left: 300px; top: anchor(--b bottom); position-anchor: --b; position-try-fallbacks: --none, flip-block, --t flip-inline }");
    assert_eq!(spec.fallbacks, vec![1, TRY | 2]);
    assert_eq!(spec.rules.iter().map(|r| r.property).collect::<Vec<_>>(), vec![1]);
    let [tried] = &spec.tries[..] else { panic!("{spec:?}") };
    assert_eq!(tried.rules.iter().map(|r| (r.property, r.along)).collect::<Vec<_>>(), vec![(3, 0.0)]);
    assert_eq!((tried.target.as_deref(), tried.alignment), (Some("--b"), [2, 0]));
    assert_eq!(tried.lengths, vec![(0, Some([0.0, 20.0])), (4, Some([9.0, 0.0])), (7, Some([3.0, 0.0]))]);
    // Over an important declaration of the element's: nothing.
    let spec = a("@position-try --t { left: 1px; top: 2px } #a { position: absolute; left: 300px !important; position-try-fallbacks: --t }");
    assert_eq!(spec.tries[0].lengths, vec![(1, Some([2.0, 0.0]))]);
    // A box in flow has no options.
    assert!(a("@position-try --t { left: 1px } #a { position-try-fallbacks: --t }").tries.is_empty());
}

/// A `position-area` among the fallbacks is a rule of that area alone; `flip-x` and `flip-y` are the flips of the axes there, and
/// `flip-start` the box's own values across the diagonal (CSS Anchor Positioning 1 §5.1; Edge 159).
#[test]
fn areas_and_every_flip_are_options() {
    use lilyframe_compiler::anchor::TRY;
    let a = |css: &str| {
        let p = compiled(&format!("#a {{ position: absolute; position-anchor: --b; {css} }}"));
        let n = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
        n.anchor.as_deref().cloned().unwrap_or_default()
    };
    let spec = a("position-area: bottom; position-try-fallbacks: top, span-all left, flip-x, flip-y, flip-x flip-inline");
    assert_eq!(spec.fallbacks, [TRY, TRY, 2, 1, 0]);
    assert_eq!(spec.tries.iter().map(|t| t.zone.unwrap().tracks).collect::<Vec<_>>(), [[7, 1], [1, 7]]);
    let spec = a("top: anchor(bottom); left: anchor(left); width: 20px; margin-top: 4px; position-try-fallbacks: flip-start, flip-start flip-inline");
    assert_eq!(spec.fallbacks, [TRY, TRY | 2]);
    let turned = &spec.tries[0];
    assert_eq!(turned.rules.iter().map(|r| (r.property, r.along)).collect::<Vec<_>>(), [(0, 1.0), (1, 0.0)]);
    assert_eq!(turned.lengths, [(4, None), (5, Some([20.0, 0.0])), (6, Some([4.0, 0.0])), (7, Some([0.0, 0.0]))]);
    let spec = a("position-area: bottom span-right; position-try-fallbacks: flip-start");
    assert_eq!((spec.zone.unwrap().tracks, spec.tries[0].zone.unwrap().tracks), ([6, 4], [4, 6]));
    // Of a rule's, whatever the case of its name; a flip before it is of the other axis after.
    let spec = a("top: 0; position-area: bottom; position-try-fallbacks: --celC flip-start, flip-block flip-start } @position-try --celC { position-area: top span-left; margin-top: 4px");
    assert_eq!(spec.fallbacks, [TRY, TRY | 2]);
    assert_eq!((spec.tries[0].zone.unwrap().tracks, spec.tries[0].lengths.last()), ([1, 3], Some(&(6, Some([4.0, 0.0])))));
    for refused in ["top bottom", "top flip-x", "--a --b", "flip-x flip-x", "none, top"] {
        assert!(!supports_declaration("position-try-fallbacks", refused), "{refused}");
    }
    // What shows a box: `anchor-valid` asks for its default anchor, where it reads it.
    let shown = |css: &str| a(css).visibility;
    assert_eq!(shown("position-area: top; position-visibility: anchor-valid"), 1 | 8);
    assert_eq!(shown("position-area: top; position-visibility: anchor-valid anchor-visible no-overflow"), 2 | 8);
    assert_eq!(shown("left: 3px; position-visibility: anchor-valid"), 1);
    assert_eq!(shown("position-area: top; position-visibility: anchors-visible"), 0);
    assert!(!supports_declaration("position-visibility", "anchors-valid"));
}

/// `position-area` on an absolute box with a default anchor: its insets start at the area's edges, those on the anchor
/// rules, and `normal` alignment goes toward the anchor (Chromium 158, WPT css-anchor-position
/// `position-area-align-justify`). Without a default anchor, or on a box in flow, it does nothing.
#[test]
fn a_position_area_makes_rules_and_alignment() {
    use lilyframe_compiler::ui::{UiAlign, UiJustify};
    // The rules (property, along, offset), the left and top insets and the self-alignments of #a.
    let a = |css: &str| {
        let p = compiled(css);
        let n = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
        assert!(n.anchor.as_deref().is_none_or(|spec| spec.area.is_none()), "{css}");
        let rules: Vec<(u8, f64, f64)> = n.anchor.as_deref().map_or(Vec::new(), |spec| spec.rules.iter().map(|r| (r.property, r.along, r.offset)).collect());
        (rules, n.style.inset.left, n.style.inset.top, n.style.justify_self, n.style.align_self)
    };
    // top span-left: from the containing block's left to the anchor's right, from its top to the anchor's top.
    let (rules, left, top, justify, align) = a("#a { position: absolute; position-anchor: --b; position-area: top span-left; right: 15px; bottom: 20px; width: 10px }");
    assert_eq!(rules, vec![(2, 1.0, 15.0), (3, 0.0, 20.0)]);
    assert_eq!((left, top, justify, align), (UiLength::Points(0.0), UiLength::Points(0.0), UiJustify::End, UiAlign::FlexEnd));
    // bottom center: the anchor's columns, from its bottom down; explicit alignment kept.
    let (rules, _, _, justify, align) = a("#a { position: fixed; position-anchor: --b; position-area: bottom center; align-self: center }");
    assert_eq!(rules, vec![(0, 0.0, 0.0), (2, 1.0, 0.0), (1, 1.0, 0.0)]);
    assert_eq!((justify, align), (UiJustify::Center, UiAlign::Center));
    // span-all, its size definite: centered on the anchor.
    let (rules, ..) = a("#a { position: absolute; position-anchor: --b; position-area: span-all; width: 10px; height: 10px }");
    assert_eq!(rules, vec![(0, 0.5, 0.0), (2, 0.5, 0.0), (1, 0.5, 0.0), (3, 0.5, 0.0)]);
    // rtl: the left track is the inline end, toward the anchor its start.
    let (_, _, _, justify, _) = a("#a { position: absolute; direction: rtl; position-anchor: --b; position-area: left }");
    assert_eq!(justify, UiJustify::Start);
    // No default anchor, or not absolutely positioned: nothing.
    for css in ["#a { position: absolute; position-area: top left }", "#a { position-anchor: --b; position-area: top left }"] {
        let (rules, left, ..) = a(css);
        assert!(rules.is_empty(), "{css}");
        assert_eq!(left, UiLength::Auto, "{css}");
    }
}

/// `anchor-center` in `justify-self` and `align-self`: `center` in the style; on an absolute box with a default anchor,
/// a rule in each axis it aligns for the layout to center it on the anchor (6 in x, 7 in y), whatever its insets and
/// size there, but where `position-area` centers it across all three tracks already. Without a default anchor it is
/// `center` alone, as Chromium 152 has it (WPT css-align `abspos/justify-self-static-position-001`,
/// `align-self-static-position-008`).
#[test]
fn anchor_center_centers_on_the_default_anchor_or_is_center() {
    use lilyframe_compiler::ui::{UiAlign, UiJustify};
    let a = |css: &str| {
        let p = compiled(css);
        let n = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
        let rules: Vec<(u8, f64, f64)> = n.anchor.as_deref().map_or(Vec::new(), |spec| spec.rules.iter().map(|r| (r.property, r.along, r.offset)).collect());
        (rules, n.style.justify_self, n.style.align_self)
    };
    assert_eq!(a("#a { position: absolute; justify-self: anchor-center; align-self: anchor-center }"), (vec![], UiJustify::Center, UiAlign::Center));
    assert_eq!(a("#a { position: absolute; place-self: anchor-center }"), (vec![], UiJustify::Center, UiAlign::Center));
    let (rules, justify, _) = a("#a { position: absolute; position-anchor: --b; justify-self: anchor-center; width: 10px; height: 10px }");
    assert_eq!((rules, justify), (vec![(6, 0.5, 0.0)], UiJustify::Center));
    let (rules, ..) = a("#a { position: absolute; position-anchor: --b; place-self: anchor-center; width: 10px; height: 10px }");
    assert_eq!(rules, vec![(6, 0.5, 0.0), (7, 0.5, 0.0)]);
    // An inset of its own on the axis, one an anchor gives, or a size of its content's: the same (the layout keeps the
    // insets, its inset-modified containing block).
    let (rules, ..) = a("#a { position: absolute; position-anchor: --b; place-self: anchor-center; left: 5px; top: anchor(top) }");
    assert_eq!(rules, vec![(1, 0.0, 0.0), (6, 0.5, 0.0), (7, 0.5, 0.0)]);
    // Across `position-area`'s three tracks the area's two rules at the center already.
    let (rules, ..) = a("#a { position: absolute; position-anchor: --b; position-area: top; justify-self: anchor-center; width: 10px; height: 10px }");
    assert!(rules.contains(&(0, 0.5, 0.0)) && rules.contains(&(2, 0.5, 0.0)) && !rules.iter().any(|rule| rule.0 == 6), "{rules:?}");
    // A later value takes it away.
    let (rules, justify, _) = a("#a { position: absolute; position-anchor: --b; justify-self: anchor-center; justify-self: end; width: 10px }");
    assert_eq!((rules, justify), (vec![], UiJustify::End));
}

#[test]
fn supports_answers_as_anchor_positioning_is_kept() {
    for condition in ["(top: anchor(top))", "(width: anchor-size(width))", "(top: calc(anchor(top) + 4px))", "(anchor-name: --a)", "(position-anchor: --a)", "(position-try-fallbacks: flip-block)", "(position-area: top span-left)"] {
        assert!(supports(condition), "{condition}");
    }
    // (Chromium 152's `CSS.supports` on each.)
    for condition in ["(top: anchor(left))", "(top: min(anchor(top), 4px))", "(margin: anchor-size(width))", "(min-width: anchor-size(width))", "(left: anchor(left, 0))", "(left: anchor(left, 1em))", "(inset: anchor(top))", "(position-visibility: always)", "(position-visibility: no-overflow anchors-visible)"] {
        assert!(supports(condition), "{condition}");
    }
    for condition in ["(margin-top: anchor(top))", "(width: anchor(left))", "(padding-left: anchor-size(width))", "(left: calc(anchor(left) + 1))", "(left: anchor(left, 1))", "(left: anchor(left, auto))", "(anchor-name: a)", "(position-visibility: anchors-valid)", "(position-visibility: always no-overflow)"] {
        assert!(!supports(condition), "{condition}");
    }
    // A keyword or a string that only names an anchor is no call to it.
    for condition in ["(justify-self: anchor-center)", "(top: calc(10px + 2%))"] {
        assert!(supports(condition), "{condition}");
    }
    for property in ["background-image", "cursor", "content"] {
        assert_eq!(supports(&format!("({property}: url('anchor(1).png'))")), supports(&format!("({property}: url('a.png'))")), "{property}");
    }
    assert_eq!(supports("(font-family: 'anchor(1)')"), supports("(font-family: 'a')"));
    let p = compiled("@supports (top: anchor(top)) { #a { width: 10px } } @supports not (top: anchor(top)) { #a { height: 20px } }");
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    assert_eq!(a.style.width, UiLength::Points(10.0));
    assert_ne!(a.style.height, UiLength::Points(20.0));
}

/// `CSS.supports(property, value)`: a known property by that name in any case, a custom one as it is, and a value it
/// keeps, which is never a condition, a list of declarations or an `!important`.
#[test]
fn supports_declaration_judges_one_value_of_one_property() {
    for (property, value, kept) in [
        ("top", "anchor(top)", true),
        ("TOP", "Anchor(Top)", true),
        ("TOP", "10PX", true),
        ("top", "  10px  ", true),
        ("display", "grid", true),
        ("display", "blocky", false),
        ("anchor-name", "--a", true),
        ("margin-top", "anchor(top)", false),
        (" top", "10px", false),
        ("color", "red) or (display: grid", false),
        ("color", "red; display: none", false),
        ("color", "red !important", false),
        ("color", "rgb(1 2 3))", false),
        ("color", "{red}", false),
        ("--x", "anchor(top)", true),
        ("--x", "{ a: b }", true),
        ("--x", "a; b", false),
        ("--x", "'a; b'", true),
    ] {
        assert_eq!(supports_declaration(property, value), kept, "{property}: {value}");
    }
}
