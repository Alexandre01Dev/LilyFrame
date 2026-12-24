//! What a page writes never ends the compiler: declarations, sheets and markup of every kind, each changed at every
//! character (one that is not ASCII put in, one replaced, the end cut off), are compiled, taken or refused, without a panic.
//! LILYFRAME_HOSTILE names a file of more (a line each, as `WRITTEN`), for a longer run.

use lilyframe_compiler::compiler::compile;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Mutex;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::options;

/// A line each: a tag's is markup, one with a brace or an at sign a sheet, any other a declaration.
const WRITTEN: &str = r##"
width: calc(100% - (2 * 1.5em + min(10px, 2vw)))
width: fit-content(20em)
width: calc-size(auto, size * 1.5)
height: clamp(1px, 50%, max(3em, 4rem))
aspect-ratio: auto 16 / 9
margin: 1px auto 2em -3%
inset: anchor(--a top, 10px) auto anchor(bottom) 0
position-area: top span-left
padding-inline: env(safe-area-inset-left, 20px) var(--b, 1px)
--a: { a: b }
color: rgb(10 20 30 / 50%)
color: color-mix(in oklch longer hue, #a1b2c3 30%, hsl(120deg 100% 50% / .5))
color: light-dark(#fff, rgba(1, 2, 3, .5))
color: color(display-p3 1 0.5 0 / 80%)
background: url("a b.png") no-repeat left 10px top 20% / 50% auto padding-box, linear-gradient(to right, red 10%, 40%, blue) #abc
background: image-set("a.png" 1x, url(b.png) type("image/png") 2x) fixed
background-image: repeating-conic-gradient(from 45deg at 20% 30%, red 0 10%, blue 0 20%)
background-image: radial-gradient(circle closest-side at center, rgba(1,2,3,.4) 1px, transparent 50%)
background-position: right 3px bottom 10%, center
border: thin solid currentColor
border-image: url(a.png) 30 fill / 10px / 2 round stretch
border-radius: 10px 20% / 5px 1em
box-shadow: inset 0 0 0 1px red, 2px 3px 4px -1px rgba(0,0,0,.4)
clip-path: polygon(evenodd, 0 0, 100% 0, calc(50% + 1px) 100%)
clip-path: inset(10% 20px round 4px / 2px) border-box
clip-path: path(evenodd, "M0 0 L10 10 A5 5 0 01 20 20 z")
clip-path: shape(from 0 0, line to 10px 10px, arc by 1px 2px of 3px cw large, close)
clip: rect(1px, 2px, auto, 4px)
column-rule: 2px dotted red
columns: 3 200px
contain: size layout style paint
contain-intrinsic-size: auto 300px none
container: card / inline-size
content: "a\26 b" counter(c, lower-roman) counters(c, ".") attr(title) open-quote url(a.png) / "alt"
counter-reset: a 1 reversed(b) c -3
counter-set: a 1
cursor: url(a.cur) 2 3, pointer
display: inline flow-root list-item
filter: blur(2px) drop-shadow(1px 2px 3px red) hue-rotate(20deg) url(#f)
backdrop-filter: saturate(180%) blur(20px)
flex: 1 0 calc(10% + 2px)
flex-flow: row-reverse wrap
font: italic small-caps 700 condensed 12px/1.5 "Helvetica Neue", Arial, sans-serif
font-family: "a b", c\20 d, system-ui
font-feature-settings: "liga" 0, 'kern' on
font-variation-settings: "wght" 350.5
font-variant: small-caps tabular-nums stylistic(a) styleset(b, c)
font-variant-alternates: character-variant(a)
font-size-adjust: ex-height 0.5
font-style: oblique 10deg
font-palette: palette-mix(in lab, light, dark 20%)
gap: 10px 2%
grid: [a] "x y ." 40px [b] "x z z" minmax(10px, 1fr) / auto-flow 1fr repeat(2, [c] 20px)
grid-area: 1 / span 2 / a 3 / span b
grid-template-columns: [a b] repeat(auto-fill, minmax(min(100%, 200px), 1fr)) [c] fit-content(20%) subgrid
grid-template-rows: subgrid [a] repeat(2, [b] [c]) [d]
grid-template-areas: "a a b" "c . ."
hanging-punctuation: first last
hyphenate-limit-chars: 6 3 2
initial-letter: 3 2
line-height: calc(1.2 * 1em)
line-clamp: 3 "…"
list-style: square inside url(a.png)
list-style-type: symbols(cyclic "*" "†")
mask: url(a.svg#m) center / contain no-repeat intersect, linear-gradient(#000, transparent)
mask-border: url(a.png) 30 / 10px
offset: path("M0 0 L 10 10") 20% auto 45deg / 10px 20px
offset-path: ray(45deg closest-side contain at 10% 20%)
object-position: right 10% top 3px
object-view-box: inset(10% 20% round 3px)
overflow: hidden clip
quotes: "«" "»" '‹' '›'
rotate: 1 0 1 45deg
scale: 1.5 200%
scroll-snap-type: y mandatory
scrollbar-color: red blue
shape-outside: margin-box ellipse(closest-side 20% at 10px 20px)
stroke-dasharray: 1px, 2 3%
tab-size: 4
text-decoration: underline wavy red 2px
text-emphasis: "x" filled sesame red
text-indent: 2em hanging each-line
text-box: trim-both cap alphabetic
text-shadow: 1px 1px 2px black, 0 0 1em blue
text-underline-position: under left
transform: translate(10%, 2px) rotate(.5turn) scale(1.5) skew(10deg, 5deg) matrix(1, 0, 0, 1, 10, 20) perspective(100px)
transform: matrix3d(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1) translate3d(1px, 2px, 3px)
transform-origin: left 20% 3px
transition: opacity .3s cubic-bezier(.1, .2, .3, 1) 1s, transform 200ms steps(4, jump-end) allow-discrete
animation: 3s ease-in 1s infinite alternate both running a, b 2s linear(0, .5 20% 30%, 1)
unicode-range: U+0025-00FF, u+4??
vertical-align: calc(10% + 1px)
view-timeline: --a inline 10px 20%
will-change: transform, opacity
word-spacing: 10%
zoom: 150%
all: revert-layer
width: attr(data-a type(<length>), 10px)
width: if(media(width > 100px): 10px; else: 20px)
width: random(1px, 10px, by 2px)
corner-shape: superellipse(2) squircle
interpolate-size: allow-keywords
@media screen and (min-width: 100px) and (max-width: 90em), not print { a { color: red } }
@media (100px <= width < 50em) or (not (orientation: landscape)) { a { color: red } }
@media (min-resolution: 1.5dppx) and (aspect-ratio > 16/9) { a { color: red } }
@media only screen and (prefers-color-scheme: dark) { a { color: red } }
@supports (display: grid) and (not (color: a)) or selector(a:has(> b)) { a { color: red } }
@supports font-tech(color-COLRv1) { a { color: red } }
@import url("a.css") layer(b.c) supports(display: grid) screen and (min-width: 1px);
@layer a, b.c; @layer b { a { color: red } }
@font-face { font-family: "a b"; src: local("Arial Bold"), url(a.woff2) format("woff2") tech(variations), url(b.ttf); font-weight: 100 900; font-style: oblique 0deg 10deg; unicode-range: U+26, U+0-7F, U+4??; size-adjust: 90%; ascent-override: 80% }
@keyframes a { from { left: 0 } 33.3%, 50% { left: 10px; animation-timing-function: steps(2) } to { left: 20px } }
@counter-style a { system: extends decimal; symbols: "a" b url(c.png); additive-symbols: 10 "x", 1 "i"; range: 1 5, infinite 0; negative: "(" ")"; pad: 3 "0"; prefix: "<"; suffix: ">"; fallback: disc }
@container card (width > 100px) and (not (height < 2em)) or style(--a: b) { a { color: red } }
@scope (.a) to (.b > .c) { :scope { color: red } p { color: blue } }
@property --a { syntax: "<length> | <color># | a+"; inherits: true; initial-value: 10px }
@font-feature-values "a b" { @styleset { a: 1 2; b: 3 } @swash { c: 1 } }
@font-palette-values --a { font-family: b; base-palette: 1; override-colors: 0 red, 1 #abcdef }
@position-try --a { inset: anchor(top) auto; margin: 1px }
@starting-style { a { opacity: 0 } }
@page a:first { margin: 1in; @top-left { content: "x" } }
@namespace svg url("http://www.w3.org/2000/svg");
@view-transition { navigation: auto }
a#b.c[d], a > b ~ c + d e, *|a { color: red !important }
[a="b" i], [a~=b], [a|='b'], [a^=b], [a$=b], [a*=b s] { color: red }
:nth-child(2n + 1 of .a, b), :nth-last-of-type(-n+3), :nth-child(even) { color: red }
:is(a, b c) :where(:not(.a, #b)):has(> a, + b) { color: red }
a:lang("en-*", fr):dir(rtl)::before, ::part(a b), ::slotted(.a), ::highlight(b) { content: "x" }
.\31 a\00e9 b\{, .a\:b { color: red }
.a { color: red; &:hover { left: 0 } .b & { left: 1px } > c { top: 0 } @media (width > 1px) { top: 1px } }
a::first-line { color: red } a::first-letter { float: left } li::marker { content: "x" } input::placeholder { color: red }
/* a */ a { /* b */ color: /* c */ red; } <!-- b { left: 0 } -->
@charset "utf-8"; a { background: url( a\)b.png ); color: r\65 d }
<p align=center style="color: red">a&eacute;&#x41;&#66;&notin;&amp;b<br/>c</p>
<img src="a.png" srcset="b.png 1x, c.png 2x, d.png 300w" sizes="(min-width: 100px) 50vw, 100px" width="10%" height=20 alt="x" usemap="#m">
<picture><source srcset="a.webp 2x" media="(min-width: 1px)" type="image/webp"><img src="data:image/png;base64,iVBORw0KGgo="></picture>
<table border=1 cellpadding="2" width="50%" bgcolor="#abc" frame=hsides rules="all"><col span=2 width="1*"><tr height=10 valign=top><td colspan=2 rowspan="0" nowrap background="a.png">x</table>
<font size="+2" color="chucknorris" face="Arial, b">x</font><hr size=3 noshade width=50% color=red>
<ol start="-3" type="a" reversed><li value="5">x<li>y</ol><ul type=square><li>z</ul>
<input type="date" value="2020-02-29" min="2019-01-01" max=2021-12-31 step="7"><input type=week value="2020-W10"><input type=month value="2020-10">
<input type="time" value="12:34:56.789"><input type=datetime-local value="2020-10-10T12:30"><input type=color value="#12abEF">
<input type="range" min="1" max="10.5" step="0.5" value="3e0" list="l"><datalist id=l><option value="3" label="x"></datalist>
<input type=number value="-1.5e3" size="10"><input type=text placeholder="a b" maxlength="3" value="x" size=5>
<textarea rows="3" cols="20" placeholder="x">a b</textarea><select size="2"><optgroup label="a"><option selected>b</optgroup></select>
<meter min=0 max="10" low="2" high=8 optimum="5" value="3"></meter><progress max="2" value=".5"></progress>
<iframe srcdoc="<p>a&lt;" width="100" height="50%" frameborder="0" marginwidth="3" sandbox="allow-scripts"></iframe>
<body bgcolor="red" text="#123" link="blue" background="a.png" marginheight="3" topmargin=2>x
<svg width="10mm" height="50%" viewBox="0 0 10 10.5" preserveAspectRatio="xMidYMin slice"><path d="M0,0 L10-5.5e1 a1,1 0 01.5.5 z" fill="url(#g) red" transform="rotate(45 1,2) translate(3)"/></svg>
<svg><linearGradient id="g" x1="10%" gradientTransform="skewX(3)"><stop offset="50%" style="stop-color: red"/></linearGradient><text x="1 2" dy=".3em" font-size="10">a<tspan>b</tspan></text></svg>
<svg><filter id="f"><feColorMatrix type="matrix" values="1 0 0 0 0 0 1 0 0 0"/><feGaussianBlur stdDeviation="2 3"/></filter><use xlink:href="#g" x="1"/><polygon points="0,0 1 2,3"/></svg>
<math display="block"><mfrac linethickness="2px"><mi mathvariant="bold">x</mi><mn>2</mn></mfrac><mo lspace="0.2em" stretchy="true" minsize="50%">(</mo><mspace width="1em"/><mtable columnalign="left right"><mtr><mtd>a</mtd></mtr></mtable></math>
<!DOCTYPE html PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd"><html lang="en-US"><p>x
<!-- a --><![CDATA[ b ]]><?xml version="1.0"?><p title='a>b' hidden=until-found dir=auto>x</p><a href="#b" name=c>d</a>
<meta name="viewport" content="width=device-width, initial-scale=1.5, user-scalable=no"><meta name=color-scheme content="light dark"><base href="http://a.b/c/">x
<details open><summary>a</summary>b</details><dialog open popover="auto">c</dialog><marquee direction="up" width="20" bgcolor=red>d</marquee>
<ruby>a<rp>(</rp><rt>b</rt><rp>)</rp></ruby><bdo dir=rtl>c</bdo><q cite="d">e</q><wbr><nobr>f</nobr>&shy;g
<div><template shadowrootmode="open"><style>:host(.a) { color: red } ::slotted(b) { left: 0 }</style><slot name="s">x</slot></template><b slot="s">y</b></div>
<a style="content: attr(href)" href="&lt;">x</a><p style='font: 12px "a'>y</p>
"##;

thread_local! {
    static WHERE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// What is put in: two bytes, three, four; two whose lower case has another length; a space and a sign the parsers look for.
const PUT: [&str; 9] = ["é", "画", "😀", "İ", "\u{212A}", "\u{A0}", "(", "\"", "\\"];

/// `written` changed at each of its characters.
fn changed(written: &str) -> Vec<String> {
    let mut out = vec![written.to_string()];
    for (n, (at, c)) in written.char_indices().enumerate() {
        let (before, after) = (&written[..at], &written[at + c.len_utf8()..]);
        for put in PUT.iter().skip((n + written.len()) % 3).step_by(3) {
            out.push(format!("{before}{put}{c}{after}"));
        }
        out.push(format!("{before}{}{after}", PUT[(n + written.len()) % 4]));
        out.push(format!("{before}{after}"));
        out.push(format!("{before}{}", if n % 2 == 0 { "" } else { "é" }));
    }
    out
}

fn attribute(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;")
}

/// The page some of the changed lines make.
fn page(lines: &[String]) -> String {
    let mut out = String::from("<!DOCTYPE html><html><body><div class=a id=b title=t data-a=3px lang=en><p class=c>x <a href=y>z</a></p></div>");
    for line in lines {
        if line.starts_with('<') {
            out.push_str(line);
        } else if line.contains(['{', '@']) && !line.starts_with("--") {
            out.push_str(&format!("<style>{}</style>", line.replace("</style", "")));
        } else {
            out.push_str(&format!("<p style=\"{}\">x<img src=a.png></p>", attribute(line)));
        }
    }
    out
}

/// Where compiling these panics: found by halves, one of each half that does.
fn faults(lines: &[String], found: &Mutex<BTreeMap<String, String>>) {
    let text = page(lines);
    if catch_unwind(AssertUnwindSafe(|| drop(compile(&text, options())))).is_ok() {
        return;
    }
    if let [one] = lines {
        found.lock().unwrap().entry(WHERE.with_borrow(Clone::clone)).or_insert_with(|| one.clone());
        return;
    }
    let (a, b) = lines.split_at(lines.len() / 2);
    faults(a, found);
    faults(b, found);
}

#[test]
fn nothing_a_page_writes_ends_the_compiler() {
    let more = std::env::var_os("LILYFRAME_HOSTILE").map(|f| std::fs::read_to_string(f).unwrap());
    let written: Vec<&str> = more.as_deref().unwrap_or(WRITTEN).lines().filter(|l| !l.is_empty()).collect();
    // (Markup may leave a tag open that takes what follows: each alone. The others are read apart from each other.)
    let mut pages: Vec<Vec<String>> = Vec::new();
    for line in &written {
        let lines = changed(line);
        pages.extend(lines.chunks(if line.starts_with('<') { 1 } else { 100 }).map(<[String]>::to_vec));
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        WHERE.set(format!("{at}: {}", info.payload_as_str().unwrap_or("")));
    }));
    let (found, next) = (Mutex::new(BTreeMap::new()), std::sync::atomic::AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let work = || while let Some(lines) = pages.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                faults(lines, &found);
            };
            std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(scope, work).unwrap();
        }
    });
    std::panic::set_hook(before);
    let found = found.into_inner().unwrap();
    let list: Vec<String> = found.iter().map(|(at, line)| format!("{at}\n    {line}")).collect();
    assert!(list.is_empty(), "{} places, of {} pages:\n{}", list.len(), pages.len(), list.join("\n"));
}
