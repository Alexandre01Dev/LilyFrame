//! A page of the web is untrusted: a long value, a long sheet or a long text is read in time of its length, never of its
//! square (a sheet of 200 KB must not hold the page for a minute). Each piece below is written 4,000, 16,000 and 64,000
//! bytes long, and what four times the length costs is compared, in instructions where the system counts them.
use lilyframe_compiler::compiler::{CompileOptions, compile_dom};
use lilyframe_compiler::html;

/// What the process spent so far: instructions on macOS, else nanoseconds.
#[cfg(target_os = "macos")]
fn spent() -> u64 {
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
    }
    // RUSAGE_INFO_V4: a uuid of 16 bytes, then 64-bit counts, `ri_instructions` the 30th of them.
    let mut info = [0u64; 64];
    // SAFETY: the structure is 296 bytes, the buffer 512.
    let code = unsafe { proc_pid_rusage(std::process::id() as i32, 4, info.as_mut_ptr()) };
    assert_eq!(code, 0);
    info[INSTRUCTIONS]
}

#[cfg(target_os = "macos")]
const INSTRUCTIONS: usize = 31;

#[cfg(not(target_os = "macos"))]
fn spent() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

fn cost(page: &str) -> u64 {
    let before = spent();
    let options = CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() };
    std::hint::black_box(compile_dom(html::parse(page, false), options));
    spent() - before
}

/// Pieces of a sheet, repeated.
const SHEET: &[&str] = &[
    "/**/", "/*", "a{}", "a{color:red}", "p{color:red}", "a,", "p,", "p ", "p>", "p+", "p~", "*", ".a", "#a", "[a]", "[a=b]", "::before", ":hover", "(", "[", "{", ")", "]", "}", "\"",
    "'", "\\", "\\\n", "\"\"", "@", "@a;", "@media x{", "@media screen{}", "@media screen{p{color:red}}", "@media (min-width:1px) and ", "@import 'a';", ":is(", ":not(", ":is(p)", ":nth-child(1)",
    ":nth-child(1 of p)", "@layer a{}", "@layer a,b;", "@layer a{", "@supports (a:b){}", "@supports (color:red){p{color:red}}", "@supports not ", "@container (min-width:1px){p{color:red}}",
    "@scope (p){a{color:red}}", "@font-face{}", "@font-face{font-family:a;src:url(a)}", "@keyframes a{0%{color:red}}", "@property --a{syntax:'*';inherits:false}", "@counter-style a{symbols:a}",
    "@page{}", "@namespace a 'b';", "<!--", "-->", ";", ":", "!", "p{color:red;}", "p{&{color:red}}", "p{&{", "p{a{color:red}}", "p{--a:b}", "p{--a:var(--a)}", "p{color:var(--a)}", "url(", "url(a)", "a(", "é", "\u{0}",
    "p:first-child{color:red}", "p::before{content:'a'}", ".a .a{color:red}", "p:has(a){color:red}",
];

/// Values, each a declaration written up to where it repeats, what repeats, and its end.
const VALUES: &[(&str, &str, &str)] = &[
    ("", "color:red;", ""),
    ("", "--a:b;", ""),
    ("", "--a:var(--a);", ""),
    ("", ";", ""),
    ("", "a", ":b"),
    ("color:", "a", ""),
    ("color:", "a ", ""),
    ("color:", "(", ""),
    ("color:", "rgb(", ""),
    ("color:", "color-mix(in srgb,red,", ""),
    ("color:", "var(--a,", ""),
    ("color:", "light-dark(red,", ""),
    ("--a:", "a ", ""),
    ("--a:", "(", ""),
    ("--a:", "var(--b) ", ""),
    ("font-family:", "a,", "b"),
    ("font-family:", "a ", ""),
    ("font-family:", "'a',", "b"),
    ("font:1px ", "a,", "b"),
    ("font-feature-settings:", "'liga',", "'kern'"),
    ("font-variation-settings:", "'wght' 1,", "'wdth' 1"),
    ("transition:", "color 1s,", "width 1s"),
    ("transition-property:", "color,", "width"),
    ("animation:", "a 1s,", "b 1s"),
    ("animation-name:", "a,", "b"),
    ("will-change:", "a,", "b"),
    ("background:", "url(a),", "red"),
    ("background-image:", "linear-gradient(red,blue),", "none"),
    ("background-image:linear-gradient(", "red,", "blue)"),
    ("background-image:image-set(", "url(a) 1x,", "url(b) 2x)"),
    ("background-position:", "0 0,", "1px 1px"),
    ("background-size:", "auto,", "1px"),
    ("mask:", "url(a),", "none"),
    ("box-shadow:", "0 0 red,", "0 0 blue"),
    ("text-shadow:", "0 0 red,", "0 0 blue"),
    ("transform:", "rotate(1deg) ", ""),
    ("transform:", "translate(1px,1px)", ""),
    ("filter:", "blur(1px) ", ""),
    ("backdrop-filter:", "blur(1px) ", ""),
    ("width:calc(", "1px + ", "1px)"),
    ("width:", "calc(", ""),
    ("width:", "min(1px,", ""),
    ("width:min(", "1px,", "1px)"),
    ("width:calc(", "1px*", "1)"),
    ("width:calc(", "-", "1px)"),
    ("width:calc(", "sibling-index()*", "1px)"),
    ("width:calc(", "sibling-count()*", "1px)"),
    ("width:calc(", "sibling-", "1px)"),
    ("--a:", "sibling-index() ", ""),
    ("width:", "1", "px"),
    ("width:0.", "1", "px"),
    ("margin:", "1px ", ""),
    ("display:grid;grid-template-columns:", "1px ", ""),
    ("display:grid;grid-template-columns:", "[a] 1px ", ""),
    ("display:grid;grid-template-columns:", "repeat(1,1px) ", ""),
    ("display:grid;grid-template-columns:", "minmax(1px,1fr) ", ""),
    ("display:grid;grid-template-areas:'", "a ", "'"),
    ("display:grid;grid-template-areas:", "'a' ", ""),
    ("display:grid;grid-template-areas:'", ". ", "'"),
    ("content:", "'a' ", ""),
    ("content:'", "a", "'"),
    ("content:'", "\\61 ", "'"),
    ("content:", "counter(a) ", ""),
    ("content:", "attr(a) ", ""),
    ("quotes:", "'a' 'b' ", ""),
    ("counter-reset:", "a 1 ", ""),
    ("counter-increment:", "a ", ""),
    ("counter-reset:", "reversed(a) ", ""),
    ("clip-path:polygon(", "0 0,", "1px 1px)"),
    ("clip-path:path('M0 0", "L1 1", "')"),
    ("clip-path:path('M0 0", "a1 1 0 0 0 1 1", "')"),
    ("clip-path:shape(from 0 0,", "line to 1px 1px,", "close)"),
    ("offset-path:path('M0 0", "L1 1", "')"),
    ("float:left;width:9px;height:9px;shape-outside:polygon(", "0 0,", "1px 1px)"),
    ("transition-timing-function:linear(", "0,", "1)"),
    ("transition-timing-function:", "ease,", "linear"),
    ("cursor:", "url(a),", "auto"),
    ("container-name:", "a ", ""),
    ("position-try-fallbacks:", "flip-block,", "flip-inline"),
    ("anchor-name:", "--a,", "--b"),
    ("text-decoration:", "underline ", ""),
    ("list-style-type:'", "a", "'"),
    ("text-overflow:'", "a", "'"),
    ("hyphenate-character:'", "a", "'"),
    ("tab-size:", "1", ""),
    ("border-radius:", "1px ", ""),
    ("border-radius:1px/", "1px ", ""),
    ("aspect-ratio:", "1/", "1"),
];

/// Pieces of markup, repeated in the body.
const MARKUP: &[&str] = &[
    "a", " ", "a ", "é", "\u{1F600}", "\u{5D0}", "字", "&", "&amp;", "&amp", "&#1;", "&#x", "&notit;", "<", "<!", "<!-->", "<!--", "<!---->", "</", "</p>", "</b>", "<p>", "<p>a", "<p>a</p>", "<b>",
    "<b>a", "<b>a</b>", "<b><p>", "</b></p>", "<br>", "<hr>", "<img>", "<img src=a>", "<a href=a>a</a>", "<a>", "<i class=a>a</i>", "<li>", "<li>a", "<ul><li>a</ul>", "<ol start=1><li>a</ol>",
    "<table>", "<table><tr><td>a</table>", "<tr><td>a", "<td>", "<td>a", "<col>", "<caption>a", "<input>", "<input type=radio>", "<input type=checkbox checked>", "<button>a</button>", "<button>",
    "<select><option>a</select>", "<option>", "<option>a", "<textarea>", "<textarea>a</textarea>", "<label>a</label>", "<label for=a>a</label>", "<form>", "<form></form>", "<fieldset><legend>a</fieldset>",
    "<details><summary>a</summary>b</details>", "<dialog open>a</dialog>", "<svg>", "<svg></svg>", "<svg><path d='M0 0L1 1'/></svg>", "<svg><g>", "<math>", "<math><mi>a</mi></math>",
    "<math><mfrac><mi>a</mi><mi>b</mi></mfrac></math>", "<ruby>a<rt>b</ruby>", "<rt>", "<style></style>", "<style>p{color:red}</style>", "<script></script>", "<script>", "<title>", "<template>", "<template></template>",
    "<iframe></iframe>", "<video></video>", "<picture><source srcset=a><img src=b></picture>", "<slot>", "<center>", "<font color=red>", "<font color=red>a</font>", "<nobr>", "<wbr>", "<q>a</q>", "<sub>", "<meter></meter>",
    "<progress></progress>", "<object>", "<object></object>", "<map><area></map>", "<frameset>", "<body a=b>", "<html a=b>", "<head>", "<div id=a></div>", "<div style=color:red></div>", "<div style='display:grid'>a</div>",
    "<div style='float:left'>a</div>", "<div style='position:absolute'>a</div>", "<div style='display:contents'>a</div>", "\n", "\r", "\t", "\u{0}", "\u{200B}", "\u{202E}", "\u{301}",
];

/// Attributes, repeated in one start tag (`#`: a number that counts them).
const ATTRIBUTES: &[&str] = &["a# ", "a#=b ", "a=b ", "data-a#=b ", "class=a ", "=", "\"", "/", "a", "a=\"", "a#='&amp;' "];

/// `piece` repeated up to `length` bytes, a `#` in it the count.
fn long(piece: &str, length: usize) -> String {
    let mut out = String::with_capacity(length + piece.len());
    for i in 0.. {
        if out.len() >= length {
            return out;
        }
        if piece.len() > 1 && piece.starts_with(|c: char| c.is_ascii_alphabetic()) && piece.contains('#') { out += &piece.replace('#', &i.to_string()) } else { out += piece }
    }
    out
}

/// What was once read in the square of its length: a value that counts siblings, asked of `@supports`; the first letters
/// on a first line, each with its text cut.
#[test]
fn what_took_the_square_of_its_length_does_not() {
    let page = |css: &str, body: &str| format!("<!doctype html><style>{css}</style><body>{body}");
    let letters = |n: usize| page("i{display:inline-block}i::first-letter{color:red}p::first-line{color:blue}", &format!("<p>{}</p>", "<i>ab</i><b>c</b>".repeat(n / 17)));
    let supports = |n: usize, name: &str| page(&format!("@supports (width:calc({}1px)){{p{{width:7px}}}}", long(name, n)), "<p>a</p>");
    cost(&letters(100));
    for (what, of) in [
        ("sibling-index()", &(|n| supports(n, "sibling-index()*")) as &dyn Fn(usize) -> String),
        ("sibling-count()", &|n| supports(n, "sibling-count()*")),
        ("a name like theirs", &|n| supports(n, "sibling-foo()*")),
        ("first letters", &letters),
    ] {
        let [short, eight] = [32_000, 256_000].map(|length| cost(&of(length)));
        assert!(eight < 20 * short, "{what}: {short} for 32,000 bytes, {eight} for eight times as many");
    }
}

/// Every piece: some minutes, so asked for by name (`cargo test --release --test long_input -- --ignored`).
#[test]
#[ignore]
fn a_long_page_is_compiled_in_time_of_its_length() {
    std::thread::Builder::new().stack_size(64 << 20).spawn(every_piece).unwrap().join().unwrap();
}

fn every_piece() {
    // What the first pages set up once (the machine's fonts, the browser's sheet) is not the pieces'.
    let small = |page: &str| (0..3).map(|_| cost(page)).min().unwrap();
    let page = |head: &str, body: &str| format!("<!doctype html>{head}<body a>{body}");
    let empty = small(&page("<style>p{color:red}</style>", "<p>a</p>"));
    let (mut slow, mut most) = (Vec::new(), Vec::new());
    let mut try_one = |what: String, of: &dyn Fn(usize) -> String| {
        let mut before = 0u64;
        for length in [4_000usize, 16_000, 64_000] {
            let own = cost(&of(length)).saturating_sub(empty);
            // (Four times the length: four times the cost, sixteen of a square; what costs little is let be.)
            if before > 0 && own > 8 * before && own > LITTLE {
                slow.push(format!("{own:>14} for {length} bytes, {before} for a quarter: {what}"));
                break;
            }
            before = own.max(LITTLE / 16);
            most.push((own / length as u64, length, what.clone()));
        }
    };
    const LITTLE: u64 = 100_000_000;
    for piece in SHEET {
        try_one(format!("a sheet of {piece:?}"), &|n| page(&format!("<style>{}</style>", long(piece, n)), "<p class=a id=a>a<a>b</a></p>"));
    }
    for (start, piece, end) in VALUES {
        try_one(format!("the style {start}{piece}…{end}"), &|n| page("<style>p{color:red}</style>", &format!("<p style=\"{start}{}{end}\">a</p>", long(piece, n))));
    }
    for piece in MARKUP {
        try_one(format!("a body of {piece:?}"), &|n| page("", &long(piece, n)));
    }
    for piece in ATTRIBUTES {
        try_one(format!("a tag of {piece:?}"), &|n| page("", &format!("<p {}>a</p>", long(piece, n))));
    }
    most.sort_by(|a, b| b.cmp(a));
    for (each, length, what) in most.iter().filter(|m| m.1 == 64_000).take(25) {
        println!("{each:>8} a byte, {length} bytes: {what}");
    }
    assert!(slow.is_empty(), "{} pieces, in more than the time of their length (an empty page: {empty}):\n{}", slow.len(), slow.join("\n"));
}
