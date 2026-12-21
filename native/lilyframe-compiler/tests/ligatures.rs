//! Which texts are never drawn with their letters joined in one glyph (`TextStyle::unligated`): `font-variant-ligatures`,
//! inherited, and `font-feature-settings`, which wins over it.
use lilyframe_compiler::compiler::{compile, CompileOptions};

#[test]
fn a_text_says_whether_its_letters_may_be_joined() {
    let html = "<style>.n{font-variant-ligatures:none}.c{font-variant-ligatures:no-common-ligatures}.d{font-variant-ligatures:no-discretionary-ligatures}\
        .f{font-feature-settings:\"liga\" 0}.w{font-variant-ligatures:none;font-feature-settings:\"liga\"}.v{font-variant:none}.b{font-variant-ligatures:normal}</style>\
        <p>plain</p><p class=n>none<b>child</b><i class=b>back</i></p><p class=c>common</p><p class=d>other</p><p class=f>off</p><p class=w>on</p><p class=v>all</p>";
    let page = compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() });
    let of = |text: &str| page.tree.nodes.iter().find(|n| n.text.as_deref() == Some(text)).unwrap_or_else(|| panic!("{text}")).text_style.unligated;
    let texts = ["plain", "none", "child", "back", "common", "other", "off", "on", "all"];
    assert_eq!(texts.map(of), [false, true, true, false, true, false, true, false, true]);
}
