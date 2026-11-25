//! The browser's default styles, copied from the C# `Css/UserAgentStylesheet.cs` (the HTML Standard's rendering
//! section as Chromium applies it, the phrasing elements' italics, sizes, offsets and lines included, and Edge 158's form
//! controls on Windows 11). Its unicode-bidi rules are Blink 158's html.css (core/html/resources/html.css @158.0.8127.100, the
//! HTML Standard §15.3.5).

pub const CSS: &str = r#"html, address, blockquote, body, center, dialog, div, figure, figcaption, footer, form, header, hr, legend,
listing, main, p, plaintext, pre, search, xmp, article, aside, h1, h2, h3, h4, h5, h6, hgroup, nav, section,
dir, dd, dl, dt, menu, ol, ul, fieldset, details, summary, optgroup { display: block; }
li { display: list-item; }
ul, menu, dir { list-style-type: disc; }
ol { list-style-type: decimal; }
:is(dir, menu, ol, ul) :is(dir, menu, ul) { list-style-type: circle; }
:is(dir, menu, ol, ul) :is(dir, menu, ol, ul) :is(dir, menu, ul) { list-style-type: square; }
ol[type="1"], li[type="1"] { list-style-type: decimal; }
ol[type="a"], li[type="a"] { list-style-type: lower-alpha; }
ol[type="A"], li[type="A"] { list-style-type: upper-alpha; }
ol[type="i"], li[type="i"] { list-style-type: lower-roman; }
ol[type="I"], li[type="I"] { list-style-type: upper-roman; }
ul[type="none" i], li[type="none" i] { list-style-type: none; }
ul[type="disc" i], li[type="disc" i] { list-style-type: disc; }
ul[type="circle" i], li[type="circle" i] { list-style-type: circle; }
ul[type="square" i], li[type="square" i] { list-style-type: square; }
table { display: table; border-collapse: separate; border-spacing: 2px; border-color: gray; box-sizing: border-box;
  text-indent: initial; }
caption { display: table-caption; text-align: center; }
colgroup { display: table-column-group; }
col { display: table-column; }
thead { display: table-header-group; vertical-align: middle; border-color: inherit; }
tbody { display: table-row-group; vertical-align: middle; border-color: inherit; }
tfoot { display: table-footer-group; vertical-align: middle; border-color: inherit; }
table > tr { vertical-align: middle; }
tr { display: table-row; vertical-align: inherit; border-color: inherit; }
td, th { display: table-cell; vertical-align: inherit; padding: 1px; }
th { font-weight: bold; text-align: center; }
area, base, basefont, datalist, head, link, meta, noembed, noframes, param, rp, script, style, template, title,
[hidden]:not([hidden=until-found i]) { display: none; }
dialog:not([open]) { display: none; }
html { line-height: normal; }
[dir]:dir(ltr), bdi:dir(ltr) { direction: ltr; }
[dir]:dir(rtl), bdi:dir(rtl) { direction: rtl; }
address, blockquote, center, div, figure, figcaption, footer, form, header, hr, legend, listing, main, p, plaintext,
pre, summary, xmp, article, aside, h1, h2, h3, h4, h5, h6, hgroup, nav, section, search, table, caption, colgroup, col,
thead, tbody, tfoot, tr, td, th, dir, dd, dl, dt, menu, ol, ul, li, bdi, output, [dir="ltr" i], [dir="rtl" i],
[dir="auto" i] { unicode-bidi: isolate; }
bdo, bdo[dir] { unicode-bidi: isolate-override; }
textarea[dir="auto" i], pre[dir="auto" i] { unicode-bidi: plaintext; }
body { margin: 8px; }
p, blockquote, figure, listing, plaintext, pre, xmp, dl { margin-block-start: 1em; margin-block-end: 1em; }
blockquote, figure { margin-inline-start: 40px; margin-inline-end: 40px; }
dd { margin-inline-start: 40px; }
dir, menu, ol, ul { margin-block-start: 1em; margin-block-end: 1em; padding-inline-start: 40px; }
:is(dir, dl, menu, ol, ul) :is(dir, dl, menu, ol, ul) { margin-block-start: 0; margin-block-end: 0; }
h1 { margin-block-start: 0.67em; margin-block-end: 0.67em; font-size: 2em; font-weight: bold; }
h2 { margin-block-start: 0.83em; margin-block-end: 0.83em; font-size: 1.5em; font-weight: bold; }
h3 { margin-block-start: 1em; margin-block-end: 1em; font-size: 1.17em; font-weight: bold; }
h4 { margin-block-start: 1.33em; margin-block-end: 1.33em; font-size: 1em; font-weight: bold; }
h5 { margin-block-start: 1.67em; margin-block-end: 1.67em; font-size: 0.83em; font-weight: bold; }
h6 { margin-block-start: 2.33em; margin-block-end: 2.33em; font-size: 0.67em; font-weight: bold; }
hr { margin: 0.5em auto; border-width: 1px; border-style: inset; overflow: hidden; }
iframe { border: 2px inset; }
fieldset { margin-left: 2px; margin-right: 2px; padding: 0.35em 0.75em 0.625em; border: 2px groove; }
b, strong, th { font-weight: bolder; }
u, ins { text-decoration: underline; }
abbr[title], acronym[title] { text-decoration: dotted underline; }
i, cite, em, var, address, dfn { font-style: italic; }
big { font-size: larger; }
small { font-size: smaller; }
s, strike, del { text-decoration: line-through; }
sub { vertical-align: sub; font-size: smaller; }
sup { vertical-align: super; font-size: smaller; }
pre, listing, xmp, plaintext, code, kbd, samp, tt { font-family: monospace; }
pre, listing, xmp, plaintext { white-space: pre; }
a:any-link { color: #0000ee; text-decoration: underline; cursor: pointer; }
hr { color: gray; }
mark { background-color: yellow; color: black; }
input, textarea, select, button { margin: 0; font: 13.333px Arial; color: #000000; letter-spacing: normal;
  word-spacing: normal; line-height: normal; text-transform: none; text-indent: 0; text-shadow: none;
  display: inline-block; text-align: start; appearance: auto; }
input { padding: 1px 2px; background-color: #ffffff; border: 2px solid #767676; }
textarea { padding: 2px; background-color: #ffffff; border: 1px solid #767676; font-family: Consolas, monospace; }
button { padding: 1px 6px; border: 2px outset #000000; background-color: #f0f0f0; text-align: center; box-sizing: border-box; }
input[type="submit" i], input[type="button" i], input[type="reset" i] { padding: 1px 6px; background-color: #f0f0f0;
  border: 2px outset #000000; text-align: center; box-sizing: border-box; }
select, button, input[type="submit" i], input[type="button" i], input[type="reset" i] { cursor: default; }
a:any-link:focus-visible { outline-offset: 1px; }
input[type="hidden" i] { display: none; }
input[type="file" i] { padding: initial; border: initial; background-color: transparent; white-space: pre; cursor: default; }
input[type="date" i], input[type="datetime-local" i], input[type="month" i], input[type="time" i], input[type="week" i] { font-family: monospace; padding: 0 0 0 1px; white-space: pre; cursor: default; }
input[type="date" i]:disabled, input[type="datetime-local" i]:disabled, input[type="month" i]:disabled, input[type="time" i]:disabled, input[type="week" i]:disabled { color: rgb(84, 84, 84); background-color: rgba(239, 239, 239, 0.3); }
select { display: inline-block; box-sizing: border-box; padding: 1px 16px 1px 4px; border: 1px solid #767676; background-color: #ffffff; white-space: pre; }
select[multiple], select[size]:not([size="0"]):not([size="1"]) { padding: 0; vertical-align: text-bottom; overflow: hidden; }
select:disabled { color: rgba(16, 16, 16, 0.3); border-color: rgba(118, 118, 118, 0.3); }
input[type="checkbox" i] { margin: 3px 3px 3px 4px; box-sizing: border-box; padding: initial; border: initial; }
input[type="radio" i] { margin: 3px 3px 0px 5px; box-sizing: border-box; padding: initial; border: initial; }
input[type="range" i] { margin: 2px; padding: initial; border: initial; background-color: transparent; }
input[type="color" i] { inline-size: 50px; block-size: 27px; border: 1px solid #767676; padding: 1px 2px; box-sizing: border-box;
  background-color: #efefef; }
progress { display: inline-block; box-sizing: border-box; inline-size: 10em; block-size: 1em; vertical-align: -0.2em; }
meter { display: inline-block; box-sizing: border-box; inline-size: 5em; block-size: 1em; vertical-align: -0.2em; }
:focus-visible { outline: auto 1px #101010; }
math { direction: ltr; text-indent: 0; letter-spacing: normal; line-height: normal; word-spacing: normal; font-family: math;
  font-size: inherit; font-style: normal; font-weight: normal; display: inline math; math-shift: normal; math-style: compact;
  math-depth: 0; }
math[display="block" i] { display: block math; math-style: normal; }
math[display="inline" i] { display: inline math; math-style: compact; }
math mrow, math mi, math mn, math mo, math mtext, math ms, math mspace, math mfrac, math msqrt, math mroot, math msub, math msup, math msubsup, math munder, math mover, math munderover, math mmultiscripts, math mprescripts, math none, math mstyle, math merror, math mpadded, math mphantom, math semantics, math maction, math annotation, math annotation-xml { display: block math; font-size: math; }
math mtable { display: inline-table; math-style: compact; font-size: math; }
math mtr { display: table-row; font-size: math; }
math mtd { display: table-cell; text-align: center; padding: 0.5ex 0.4em; font-size: math; }
math semantics > :not(:first-child), math maction > :not(:first-child) { display: none; }
math mphantom { visibility: hidden; }
math merror { border: 1px solid red; background-color: lightyellow; }
math mi { text-transform: math-auto; }
math mfrac { padding-inline: 1px; }
math mfrac > * { math-depth: auto-add; math-style: compact; }
math mfrac > :nth-child(2) { math-shift: compact; }
math mroot > :not(:first-child) { math-depth: add(2); math-style: compact; }
math mroot, math msqrt { math-shift: compact; }
math msub > :not(:first-child), math msup > :not(:first-child), math msubsup > :not(:first-child),
  math mmultiscripts > :not(:first-child), math munder > :not(:first-child), math mover > :not(:first-child),
  math munderover > :not(:first-child) { math-depth: add(1); math-style: compact; }
math munder[accentunder="true" i] > :nth-child(2), math mover[accent="true" i] > :nth-child(2),
  math munderover[accentunder="true" i] > :nth-child(2), math munderover[accent="true" i] > :nth-child(3) { font-size: inherit; }
math msub > :nth-child(2), math msubsup > :nth-child(2), math mmultiscripts > :nth-child(even),
  math mmultiscripts > mprescripts ~ :nth-child(odd), math mover[accent="true" i] > :first-child,
  math munderover[accent="true" i] > :first-child { math-shift: compact; }
math mmultiscripts > mprescripts ~ :nth-child(even) { math-shift: inherit; }"#;
