//! The browser's default styles, copied from the C# `Css/UserAgentStylesheet.cs` (the HTML Standard's rendering
//! section as Chromium applies it, the phrasing elements' italics, sizes, offsets and lines included, and Edge 158's form
//! controls on Windows 11). Its unicode-bidi rules are Blink 158's html.css (core/html/resources/html.css @158.0.8127.100, the
//! HTML Standard §15.3.5).

pub const CSS: &str = r#"html, address, blockquote, body, center, dialog, div, figure, figcaption, footer, form, header, hr, legend,
listing, main, p, plaintext, pre, search, xmp, article, aside, h1, h2, h3, h4, h5, h6, hgroup, nav, section,
dir, dd, dl, dt, menu, ol, ul, fieldset, details, summary, optgroup { display: block; }
li { display: list-item; }
details > summary:first-of-type { display: list-item; counter-increment: list-item 0;
  list-style: disclosure-closed inside; }
details[open] > summary:first-of-type { list-style-type: disclosure-open; }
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
caption { display: table-caption; text-align: -webkit-center; }
center { text-align: -webkit-center; }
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
[hidden=until-found i]:not(script, style, template) { content-visibility: hidden; }
dialog:not([open]), [popover]:not(:popover-open):not(dialog[open]) { display: none; }
slot { display: contents; }
dialog { position: absolute; inset-inline: 0; width: fit-content; height: fit-content; margin: auto; padding: 1em;
  border: solid; background-color: Canvas; color: CanvasText; }
dialog:modal { position: fixed; inset-block: 0; overflow: auto; max-width: calc(100% - 6px - 2em);
  max-height: calc(100% - 6px - 2em); user-select: text; visibility: visible; }
[popover] { position: fixed; inset: 0; width: fit-content; height: fit-content; margin: auto; padding: 0.25em;
  border: solid; overflow: auto; background-color: Canvas; color: CanvasText; }
:modal::backdrop, :popover-open::backdrop { display: block; position: fixed; inset: 0; }
:modal::backdrop { background-color: rgba(0, 0, 0, 0.1); }
:popover-open::backdrop { pointer-events: none !important; }
:fullscreen:not(:root) { position: fixed !important; inset: 0 !important; margin: 0 !important; box-sizing: border-box !important;
  width: 100% !important; height: 100% !important; min-width: 0 !important; min-height: 0 !important; max-width: 100% !important;
  max-height: 100% !important; transform: none !important; object-fit: contain; user-select: text; }
:fullscreen:not(:root)::backdrop { display: block; position: fixed; inset: 0; background-color: black; }
[inert] { -lilyframe-inert: inert; }
dialog:modal:not([inert]) { -lilyframe-inert: auto; }
audio:not([controls]) { display: none; }
html { line-height: normal; }
[dir]:dir(ltr), bdi:dir(ltr) { direction: ltr; }
[dir]:dir(rtl), bdi:dir(rtl) { direction: rtl; }
q::before { content: open-quote; }
q::after { content: close-quote; }
address, blockquote, center, div, figure, figcaption, footer, form, header, hr, legend, listing, main, p, plaintext,
pre, summary, xmp, article, aside, h1, h2, h3, h4, h5, h6, hgroup, nav, section, search, table, caption, colgroup, col,
thead, tbody, tfoot, tr, td, th, dir, dd, dl, dt, menu, ol, ul, li, bdi, output, [dir="ltr" i], [dir="rtl" i],
[dir="auto" i] { unicode-bidi: isolate; }
bdo, bdo[dir] { unicode-bidi: isolate-override; }
textarea[dir="auto" i], pre[dir="auto" i] { unicode-bidi: plaintext; }
body { margin: 8px; }
video { object-fit: contain; }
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
fieldset { margin-left: 2px; margin-right: 2px; padding: 0.35em 0.75em 0.625em; border: 2px groove;
  min-inline-size: min-content; }
legend { padding-inline: 2px; }
legend[align=center i] { justify-self: center; }
legend[align=right i] { justify-self: end; }
b, strong, th { font-weight: bolder; }
u, ins { text-decoration: underline; }
abbr[title], acronym[title] { text-decoration: dotted underline; }
i, cite, em, var, address, dfn { font-style: italic; }
big { font-size: larger; }
small { font-size: smaller; }
ruby { display: ruby; text-indent: 0; }
rt { display: ruby-text; text-indent: 0; line-height: normal; text-emphasis: none; }
ruby > rt { font-size: 50%; }
s, strike, del { text-decoration: line-through; }
sub { vertical-align: sub; font-size: smaller; }
sup { vertical-align: super; font-size: smaller; }
pre, listing, xmp, plaintext, code, kbd, samp, tt { font-family: monospace; }
pre, listing, xmp, plaintext { white-space: pre; }
nobr { white-space: nowrap; }
svg:not(:root) { overflow: hidden; }
a:any-link { color: light-dark(#0000ee, #9e9eff); text-decoration: underline; cursor: pointer; }
hr { color: gray; }
mark { background-color: yellow; color: black; }
input, textarea, select, button { margin: 0; font: 13.333px Arial; color: light-dark(#000000, #ffffff); letter-spacing: normal;
  word-spacing: normal; line-height: normal; text-transform: none; text-indent: 0; text-shadow: none; text-rendering: auto;
  display: inline-block; text-align: start; appearance: auto; }
input { padding-block: 1px; padding-inline: 2px; background-color: light-dark(#ffffff, #3b3b3b); border: 2px solid light-dark(#767676, #858585); }
textarea { padding: 2px; background-color: light-dark(#ffffff, #3b3b3b); border: 1px solid light-dark(#767676, #858585); font-family: monospace; }
button { padding-block: 1px; padding-inline: 6px; border: 2px outset light-dark(#000000, #ffffff); background-color: light-dark(#f0f0f0, #6b6b6b); text-align: center; box-sizing: border-box; }
input[type="submit" i], input[type="button" i], input[type="reset" i] { padding-block: 1px; padding-inline: 6px; background-color: light-dark(#f0f0f0, #6b6b6b);
  border: 2px outset light-dark(#000000, #ffffff); text-align: center; box-sizing: border-box; white-space: pre; }select, button, input[type="submit" i], input[type="button" i], input[type="reset" i] { cursor: default; }
a:any-link:focus-visible { outline-offset: 1px; }
input[type="hidden" i] { display: none; }
input[type="search" i] { box-sizing: border-box; }
input[type="image" i] { padding: initial; border: initial; background-color: transparent; cursor: pointer; }
input[type="file" i] { overflow: hidden; padding: initial; border: initial; background-color: transparent; white-space: pre; cursor: default; }
input[type="file" i]::file-selector-button {
  font-family: Arial; font-weight: normal; font-style: normal; line-height: normal;
  letter-spacing: normal; word-spacing: normal; text-transform: none;
  color: CanvasText; background-color: light-dark(#efefef, #6b6b6b);
  box-sizing: border-box; border: 2px outset currentColor; padding-block: 1px; padding-inline: 6px; margin-inline-end: 4px;
}
input[type="date" i], input[type="datetime-local" i], input[type="month" i], input[type="time" i], input[type="week" i] { font-family: monospace; padding: 0; padding-inline-start: 1px; white-space: pre; cursor: default; }
input[type="date" i]:disabled, input[type="datetime-local" i]:disabled, input[type="month" i]:disabled, input[type="time" i]:disabled, input[type="week" i]:disabled { color: light-dark(rgb(84, 84, 84), rgb(170, 170, 170)); background-color: light-dark(rgba(239, 239, 239, 0.3), rgba(59, 59, 59, 0.3)); }
select { display: inline-block; box-sizing: border-box; padding: 0; border: 1px solid light-dark(#767676, #858585); background-color: light-dark(#ffffff, #3b3b3b); white-space: pre; }
select[multiple], select[size]:not([size="0"]):not([size="1"]) { padding: 0; vertical-align: text-bottom; overflow-x: hidden; overflow-y: scroll; }
optgroup, option { display: block; line-height: normal; white-space: pre; }
optgroup { font-weight: bold; }
option { font-weight: normal; padding-block: 0 1px; padding-inline: 2px; min-block-size: 1.2em; }
option:checked { background: light-dark(#cecece, #545454); color: CanvasText; }
optgroup > option { padding-inline-start: 20px; }
select:disabled { color: light-dark(rgba(16, 16, 16, 0.3), rgba(255, 255, 255, 0.3)); border-color: light-dark(rgba(118, 118, 118, 0.3), rgba(98, 98, 98, 0.7));
  background-color: light-dark(#ffffff, rgba(59, 59, 59, 0.7)); }
input[type="checkbox" i] { margin: 3px 3px 3px 4px; box-sizing: border-box; padding: initial; border: initial; }
input[type="radio" i] { margin: 3px 3px 0px 5px; box-sizing: border-box; padding: initial; border: initial; }
input[type="range" i] { margin: 2px; padding: initial; border: initial; background-color: transparent; }
input[type="color" i] { inline-size: 50px; block-size: 27px; border: 1px solid light-dark(#767676, #858585); padding-block: 1px; padding-inline: 2px; box-sizing: border-box;
  background-color: light-dark(#efefef, #6b6b6b); }
progress { display: inline-block; box-sizing: border-box; inline-size: 10em; block-size: 1em; vertical-align: -0.2em; }
meter { display: inline-block; box-sizing: border-box; inline-size: 5em; block-size: 1em; vertical-align: -0.2em; }
marquee { display: inline-block; width: -webkit-fill-available; overflow: hidden; text-align: initial; white-space: nowrap; }
marquee[direction="up" i], marquee[direction="down" i] { overflow: visible hidden; white-space: initial; }
:focus-visible { outline: auto 1px light-dark(#101010, #99c8ff); }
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
math mmultiscripts > mprescripts ~ :nth-child(even) { math-shift: inherit; }
@counter-style arabic-indic { system: numeric; symbols: "٠" "١" "٢" "٣" "٤" "٥" "٦" "٧" "٨" "٩"; }
@counter-style persian { system: numeric; symbols: "۰" "۱" "۲" "۳" "۴" "۵" "۶" "۷" "۸" "۹"; }
@counter-style devanagari { system: numeric; symbols: "०" "१" "२" "३" "४" "५" "६" "७" "८" "९"; }
@counter-style bengali { system: numeric; symbols: "০" "১" "২" "৩" "৪" "৫" "৬" "৭" "৮" "৯"; }
@counter-style gurmukhi { system: numeric; symbols: "੦" "੧" "੨" "੩" "੪" "੫" "੬" "੭" "੮" "੯"; }
@counter-style gujarati { system: numeric; symbols: "૦" "૧" "૨" "૩" "૪" "૫" "૬" "૭" "૮" "૯"; }
@counter-style oriya { system: numeric; symbols: "୦" "୧" "୨" "୩" "୪" "୫" "୬" "୭" "୮" "୯"; }
@counter-style tamil { system: numeric; symbols: "௦" "௧" "௨" "௩" "௪" "௫" "௬" "௭" "௮" "௯"; }
@counter-style telugu { system: numeric; symbols: "౦" "౧" "౨" "౩" "౪" "౫" "౬" "౭" "౮" "౯"; }
@counter-style kannada { system: numeric; symbols: "೦" "೧" "೨" "೩" "೪" "೫" "೬" "೭" "೮" "೯"; }
@counter-style malayalam { system: numeric; symbols: "൦" "൧" "൨" "൩" "൪" "൫" "൬" "൭" "൮" "൯"; }
@counter-style thai { system: numeric; symbols: "๐" "๑" "๒" "๓" "๔" "๕" "๖" "๗" "๘" "๙"; }
@counter-style lao { system: numeric; symbols: "໐" "໑" "໒" "໓" "໔" "໕" "໖" "໗" "໘" "໙"; }
@counter-style tibetan { system: numeric; symbols: "༠" "༡" "༢" "༣" "༤" "༥" "༦" "༧" "༨" "༩"; }
@counter-style myanmar { system: numeric; symbols: "၀" "၁" "၂" "၃" "၄" "၅" "၆" "၇" "၈" "၉"; }
@counter-style cambodian { system: numeric; symbols: "០" "១" "២" "៣" "៤" "៥" "៦" "៧" "៨" "៩"; }
@counter-style khmer { system: numeric; symbols: "០" "១" "២" "៣" "៤" "៥" "៦" "៧" "៨" "៩"; }
@counter-style mongolian { system: numeric; symbols: "᠐" "᠑" "᠒" "᠓" "᠔" "᠕" "᠖" "᠗" "᠘" "᠙"; }
@counter-style armenian { system: additive; range: 1 9999; additive-symbols: 9000 "Ք", 8000 "Փ", 7000 "Ւ", 6000 "Ց", 5000 "Ր", 4000 "Տ", 3000 "Վ", 2000 "Ս", 1000 "Ռ", 900 "Ջ", 800 "Պ", 700 "Չ", 600 "Ո", 500 "Շ", 400 "Ն", 300 "Յ", 200 "Մ", 100 "Ճ", 90 "Ղ", 80 "Ձ", 70 "Հ", 60 "Կ", 50 "Ծ", 40 "Խ", 30 "Լ", 20 "Ի", 10 "Ժ", 9 "Թ", 8 "Ը", 7 "Է", 6 "Զ", 5 "Ե", 4 "Դ", 3 "Գ", 2 "Բ", 1 "Ա"; }
@counter-style upper-armenian { system: additive; range: 1 9999; additive-symbols: 9000 "Ք", 8000 "Փ", 7000 "Ւ", 6000 "Ց", 5000 "Ր", 4000 "Տ", 3000 "Վ", 2000 "Ս", 1000 "Ռ", 900 "Ջ", 800 "Պ", 700 "Չ", 600 "Ո", 500 "Շ", 400 "Ն", 300 "Յ", 200 "Մ", 100 "Ճ", 90 "Ղ", 80 "Ձ", 70 "Հ", 60 "Կ", 50 "Ծ", 40 "Խ", 30 "Լ", 20 "Ի", 10 "Ժ", 9 "Թ", 8 "Ը", 7 "Է", 6 "Զ", 5 "Ե", 4 "Դ", 3 "Գ", 2 "Բ", 1 "Ա"; }
@counter-style lower-armenian { system: additive; range: 1 9999; additive-symbols: 9000 "ք", 8000 "փ", 7000 "ւ", 6000 "ց", 5000 "ր", 4000 "տ", 3000 "վ", 2000 "ս", 1000 "ռ", 900 "ջ", 800 "պ", 700 "չ", 600 "ո", 500 "շ", 400 "ն", 300 "յ", 200 "մ", 100 "ճ", 90 "ղ", 80 "ձ", 70 "հ", 60 "կ", 50 "ծ", 40 "խ", 30 "լ", 20 "ի", 10 "ժ", 9 "թ", 8 "ը", 7 "է", 6 "զ", 5 "ե", 4 "դ", 3 "գ", 2 "բ", 1 "ա"; }
@counter-style georgian { system: additive; range: 1 19999; additive-symbols: 10000 "ჵ", 9000 "ჰ", 8000 "ჯ", 7000 "ჴ", 6000 "ხ", 5000 "ჭ", 4000 "წ", 3000 "ძ", 2000 "ც", 1000 "ჩ", 900 "შ", 800 "ყ", 700 "ღ", 600 "ქ", 500 "ფ", 400 "ჳ", 300 "ტ", 200 "ს", 100 "რ", 90 "ჟ", 80 "პ", 70 "ო", 60 "ჲ", 50 "ნ", 40 "მ", 30 "ლ", 20 "კ", 10 "ი", 9 "თ", 8 "ჱ", 7 "ზ", 6 "ვ", 5 "ე", 4 "დ", 3 "გ", 2 "ბ", 1 "ა"; }
@counter-style hebrew { system: additive; range: 1 10999; additive-symbols: 10000 "י׳", 9000 "ט׳", 8000 "ח׳", 7000 "ז׳", 6000 "ו׳", 5000 "ה׳", 4000 "ד׳", 3000 "ג׳", 2000 "ב׳", 1000 "א׳", 400 "ת", 300 "ש", 200 "ר", 100 "ק", 90 "צ", 80 "פ", 70 "ע", 60 "ס", 50 "נ", 40 "מ", 30 "ל", 20 "כ", 19 "יט", 18 "יח", 17 "יז", 16 "טז", 15 "טו", 10 "י", 9 "ט", 8 "ח", 7 "ז", 6 "ו", 5 "ה", 4 "ד", 3 "ג", 2 "ב", 1 "א"; }
@counter-style hiragana { system: alphabetic; symbols: "あ" "い" "う" "え" "お" "か" "き" "く" "け" "こ" "さ" "し" "す" "せ" "そ" "た" "ち" "つ" "て" "と" "な" "に" "ぬ" "ね" "の" "は" "ひ" "ふ" "へ" "ほ" "ま" "み" "む" "め" "も" "や" "ゆ" "よ" "ら" "り" "る" "れ" "ろ" "わ" "ゐ" "ゑ" "を" "ん"; suffix: "、"; }
@counter-style hiragana-iroha { system: alphabetic; symbols: "い" "ろ" "は" "に" "ほ" "へ" "と" "ち" "り" "ぬ" "る" "を" "わ" "か" "よ" "た" "れ" "そ" "つ" "ね" "な" "ら" "む" "う" "ゐ" "の" "お" "く" "や" "ま" "け" "ふ" "こ" "え" "て" "あ" "さ" "き" "ゆ" "め" "み" "し" "ゑ" "ひ" "も" "せ" "す"; suffix: "、"; }
@counter-style katakana { system: alphabetic; symbols: "ア" "イ" "ウ" "エ" "オ" "カ" "キ" "ク" "ケ" "コ" "サ" "シ" "ス" "セ" "ソ" "タ" "チ" "ツ" "テ" "ト" "ナ" "ニ" "ヌ" "ネ" "ノ" "ハ" "ヒ" "フ" "ヘ" "ホ" "マ" "ミ" "ム" "メ" "モ" "ヤ" "ユ" "ヨ" "ラ" "リ" "ル" "レ" "ロ" "ワ" "ヰ" "ヱ" "ヲ" "ン"; suffix: "、"; }
@counter-style katakana-iroha { system: alphabetic; symbols: "イ" "ロ" "ハ" "ニ" "ホ" "ヘ" "ト" "チ" "リ" "ヌ" "ル" "ヲ" "ワ" "カ" "ヨ" "タ" "レ" "ソ" "ツ" "ネ" "ナ" "ラ" "ム" "ウ" "ヰ" "ノ" "オ" "ク" "ヤ" "マ" "ケ" "フ" "コ" "エ" "テ" "ア" "サ" "キ" "ユ" "メ" "ミ" "シ" "ヱ" "ヒ" "モ" "セ" "ス"; suffix: "、"; }
@counter-style cjk-earthly-branch { system: fixed; symbols: "子" "丑" "寅" "卯" "辰" "巳" "午" "未" "申" "酉" "戌" "亥"; suffix: "、"; fallback: cjk-decimal; }
@counter-style cjk-heavenly-stem { system: fixed; symbols: "甲" "乙" "丙" "丁" "戊" "己" "庚" "辛" "壬" "癸"; suffix: "、"; fallback: cjk-decimal; }"#;
