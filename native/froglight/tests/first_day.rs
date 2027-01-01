//! What a project meets the first day, through the built froglight (a hidden window, scripted input): each test a small site
//! and what its page says on the console. Needs the bridge in FROG_JSBRIDGE and the engine in FROG_ENGINE; without them it
//! says so and passes.
use std::path::{Path, PathBuf};
use std::process::Command;

/// A site's files in a temporary folder of its own, removed with it.
struct Site(PathBuf);

impl Site {
    fn new(name: &str, files: &[(&str, &str)]) -> Site {
        let folder = std::env::temp_dir().join(format!("froglight-first-day-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        for (path, text) in files {
            let file = folder.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        // (As the system names it: without the `\\?\` Windows puts before, which no address has.)
        Site(PathBuf::from(std::fs::canonicalize(folder).unwrap().to_string_lossy().trim_start_matches(r"\\?\")))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// froglight with these arguments and this environment, in a hidden window of 600 by 400; None when the bridge and the
/// engine are not both named.
fn froglight(arguments: &[&str], environment: &[(&str, &str)]) -> Option<Command> {
    if std::env::var_os("FROG_JSBRIDGE").is_none() || std::env::var_os("FROG_ENGINE").is_none() {
        eprintln!("FROG_JSBRIDGE and FROG_ENGINE not both set: froglight not run");
        return None;
    }
    let mut command = Command::new(env!("CARGO_BIN_EXE_froglight"));
    command.args(arguments).args(["--size", "600x400", "--hidden"]).envs(environment.iter().copied());
    Some(command)
}

/// What it said until it ended, well.
fn said(mut command: Command) -> String {
    let out = command.output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{:?}: {text}", out.status);
    text
}

/// What a site's page said, given these steps.
fn page_says(site: &Site, steps: &[&str]) -> Option<String> {
    let folder = site.path().to_string_lossy();
    froglight(&[&["--site", &folder, "--exit-after", "6", "--wait", "300"], steps].concat(), &[]).map(said)
}

/// A project built by Vite with its default settings: every address from the root, in its page, between its modules, asked
/// for by its scripts. The page's module starts, and each module runs once, whichever way it is named.
#[test]
fn a_build_whose_addresses_start_at_the_root_starts() {
    let site = Site::new(
        "root",
        &[
            ("index.html", "<!doctype html><link rel=modulepreload crossorigin href=\"/assets/chunk.js\"><link rel=stylesheet href=\"/assets/s.css\"><p id=out>no</p><script type=module crossorigin src=\"/assets/index.js\"></script>"),
            ("assets/s.css", "p { color: rgb(1, 2, 3) }"),
            ("assets/chunk.js", "globalThis.ran = (globalThis.ran || 0) + 1; export const name = 'chunk';"),
            ("assets/index.js", "import { name } from './chunk.js'; import { later } from '/assets/other.js';
                const lazy = await import('/assets/lazy.js'), data = await (await fetch('/data.json')).json(), missing = (await fetch('/none.json')).status;
                console.log('PROBE', name, later, lazy.name, ran, data.n, missing, getComputedStyle(document.getElementById('out')).color, new URL('./x.png', import.meta.url).href.endsWith('/assets/x.png'));"),
            ("assets/other.js", "import { name } from '/assets/chunk.js'; export const later = 'other ' + name;"),
            ("assets/lazy.js", "import { name as first } from '../assets/chunk.js'; export const name = 'lazy ' + first;"),
            ("data.json", "{\"n\":7}"),
        ],
    );
    let Some(text) = page_says(&site, &[]) else { return };
    assert!(text.contains("PROBE chunk other chunk lazy chunk 1 7 404 rgb(1, 2, 3) true"), "{text}");
}

/// An application of one file reads its data: the `.lfb` made of a site holds what its page fetches, and the build names what it
/// leaves out.
#[test]
fn a_bundle_holds_the_files_its_page_fetches() {
    let site = Site::new(
        "bundle",
        &[
            ("index.html", "<!doctype html><p>page</p><script>
                const files = ['data.json', 'sub/words.txt', 'a.csv', 'late.css', 'part.html', 'told.yaml'];
                Promise.all(files.map(async (f) => (await (await fetch(f)).text()).trim() || 'empty')).then((all) => console.log('PROBE', all.join('|')), (e) => console.log('PROBE failed', e));</script>"),
            ("data.json", "{\"n\":7}"),
            ("sub/words.txt", "words"),
            ("a.csv", "1;2"),
            ("late.css", "p{}"),
            ("part.html", "<i>part</i>"),
            ("told.yaml", "n: 8"),
            ("asked.md", "notes"),
            ("deploy.yml", "key: secret"),
            ("drawing.psd", "x"),
        ],
    );
    let folder = site.path().to_string_lossy();
    let bundles = Site::new("bundle-made", &[]);
    let bundle = bundles.path().join("app.lfb");
    let bundle = bundle.to_string_lossy();
    let Some(build) = froglight(&["--site", &folder, "--app", "--carry", "asked.md", "--build", &bundle], &[]) else { return };
    let built = said(build);
    assert!(built.contains("not in the bundle: drawing.psd"), "{built}");
    assert!(built.contains("(--carry <name> takes one): deploy.yml\n"), "{built}");
    assert!(built.contains("can read: a.csv, asked.md, data.json, sub/words.txt, told.yaml\n"), "{built}");
    let bytes = std::fs::read(&*bundle).unwrap();
    assert!(!bytes.windows(11).any(|w| w == b"key: secret"), "a file its page does not name");
    let text = said(froglight(&[&bundle, "--exit-after", "3", "--wait", "300"], &[]).unwrap());
    assert!(text.contains("PROBE {\"n\":7}|words|1;2|p{}|<i>part</i>|n: 8"), "{text}");
}

/// How many pixels of a picture (a BMP) are of this colour, give or take what a screen's profile does to it.
fn pixels(picture: &Path, colour: [u8; 3]) -> usize {
    let bytes = std::fs::read(picture).unwrap();
    let word = |at: usize| i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (start, width, height) = (word(10) as usize, word(18) as usize, word(22).unsigned_abs() as usize);
    let each = u16::from_le_bytes([bytes[28], bytes[29]]) as usize / 8;
    let row = (width * each).div_ceil(4) * 4;
    let near = |p: &[u8]| (0..3).all(|k| p[2 - k].abs_diff(colour[k]) <= 12);
    (0..height).map(|y| bytes[start + y * row..][..width * each].chunks(each).filter(|p| near(p)).count()).sum()
}

/// A page without a script answers its user all the same, whatever they do first: its `details`, its lists, its popovers and its
/// labels; and starts no engine for a user who only reads.
#[test]
fn a_page_without_a_script_answers_its_user() {
    const PAGE: &str = "<!doctype html><style>
        body { margin: 0; font: 16px sans-serif; height: 3000px } body > * { position: absolute; left: 10px; margin: 0 }
        i { display: block; width: 50px; height: 50px } .on { display: none; left: 300px; top: 10px; width: 50px; height: 50px; background: #f00 }
        #box:checked ~ .on, body:has(option.b:checked) .on, a:focus ~ .on { display: block }</style>
        <p style='top:10px'>Plain words</p>
        <details style='top:50px'><summary>More</summary><i style='background:#f00'></i></details>
        <label for=box style='top:150px'>the box</label><input type=checkbox id=box style='top:150px;left:200px'>
        <select style='top:200px;width:100px;height:24px'><option>Lily<option class=b>Mint</select>
        <button popovertarget=pop style='top:250px;width:100px;height:30px'>Show</button><div popover id=pop style='left:300px;top:10px;border:0;padding:0'><i style='background:#f00'></i></div>
        <a href='#far' style='top:300px'>Far</a><p id=far style='top:2000px'>far</p><div class=on></div>";
    let site = Site::new("still", &[("index.html", PAGE)]);
    let folder = site.path().to_string_lossy();
    let ran = |name: &str, steps: &[&str]| {
        let shot = site.path().join(format!("{name}.bmp"));
        let text = said(froglight(&[&["--site", &folder], steps, &["--wait", "300", "--capture", &shot.to_string_lossy()]].concat(), &[])?);
        Some((text, pixels(&shot, [255, 0, 0])))
    };
    let Some((read, red)) = ran("read", &["--click", "40,18", "--wheel-at", "300,300,1"]) else { return };
    assert!(red == 0 && !read.contains("scripts:"), "an engine for a user who reads: {read}");
    for (name, steps) in [
        ("details", vec!["--click", "40,60"]),
        ("label", vec!["--click", "40,160"]),
        ("list", vec!["--click", "50,212", "--wait", "200", "--key", "Down", "--key", "Enter"]),
        ("popover", vec!["--click", "50,265"]),
        ("tab", vec!["--key", "Tab", "--key", "Tab", "--key", "Tab", "--key", "Tab", "--key", "Tab"]),
    ] {
        let (text, red) = ran(name, &steps).unwrap();
        assert!(red >= 2000, "{name}: {red} pixels: {text}");
        // (A box is ticked by the page itself.)
        assert_eq!(text.contains("scripts: a world made"), name != "label", "{name}: {text}");
    }
    // The world made for the `details` leaves what was ticked before it.
    let (text, red) = ran("both", &["--click", "40,160", "--click", "40,60"]).unwrap();
    assert!(red >= 4500 && text.contains("scripts: a world made"), "both: {red} pixels: {text}");
    let (text, _) = ran("fragment", &["--click", "20,310"]).unwrap();
    assert!(!text.contains("captured scrolled 0.0"), "{text}");
}

/// A link of a page without a script opens the other page, at its fragment, from a site's folder and from the bundle made of it,
/// where the way back is there too.
#[test]
fn a_link_of_a_page_without_a_script_opens_the_other_page() {
    let site = Site::new(
        "link",
        &[
            ("index.html", "<!doctype html><body style='margin:0'><a href='sub/two.html?a=1#part' style='font-size:20px'>go</a>"),
            ("sub/two.css", "#part { margin-top: 1500px; height: 900px; color: rgb(1, 2, 3) }"),
            ("sub/two.html", "<!doctype html><link rel=stylesheet href=two.css><body style='margin:0'><p style='height:60px'></p><a id=back href='../three.html'>on</a><p id=part>part</p>
                <script>setTimeout(() => { console.log('PROBE two', location.search, scrollY > 1000, getComputedStyle(part).color); back.click(); }, 300)</script>"),
            ("three.html", "<!doctype html><p>three</p><script>console.log('PROBE three', location.pathname.split('/').pop())</script>"),
        ],
    );
    let folder = site.path().to_string_lossy();
    let bundles = Site::new("link-made", &[]);
    let bundle = bundles.path().join("app.lfb");
    let bundle = bundle.to_string_lossy();
    let Some(build) = froglight(&["--site", &folder, "--app", "--build", &bundle], &[]) else { return };
    said(build);
    for from in [vec!["--site", &folder], vec![&bundle]] {
        let text = said(froglight(&[&from[..], &["--click", "10,12", "--wait", "300", "--exit-after", "4"]].concat(), &[]).unwrap());
        assert!(text.contains("PROBE two ?a=1 true rgb(1, 2, 3)") && text.contains("PROBE three three.html"), "{from:?}: {text}");
    }
}

/// An animation along the scroll moves in a page without a script.
#[test]
fn an_animation_follows_the_scroll_without_a_script() {
    let site = Site::new("along", &[("index.html", "<!doctype html><style>body { margin: 0; height: 3000px } @keyframes g { from { width: 0 } to { width: 100% } }
        div { position: fixed; top: 0; left: 0; height: 30px; background: #f00; animation: g linear both; animation-timeline: scroll() }</style><div></div>")]);
    let shot = site.path().join("shot.bmp");
    let Some(run) = froglight(&["--site", &site.path().to_string_lossy(), "--wheel-at", "300,200,8", "--wait", "500", "--capture", &shot.to_string_lossy()], &[]) else { return };
    let text = said(run);
    assert!(pixels(&shot, [255, 0, 0]) > 3000, "{text}");
}

/// A script that makes the page longer reads its new height and scrolls there at once.
#[test]
fn a_script_scrolls_to_what_it_just_added() {
    let site = Site::new("grown", &[("index.html", "<!doctype html><body style='margin:0'><div id=d></div><script>
        setTimeout(() => { d.style.height = '3000px'; scrollTo(0, 2000); console.log('PROBE', scrollY, document.documentElement.scrollHeight); }, 300)</script>")]);
    let Some(text) = page_says(&site, &[]) else { return };
    assert!(text.contains("PROBE 2000 3000"), "{text}");
}

/// A form with a wrong value is kept, whichever way it is sent, and says so under the field; once right, it opens the page it
/// names with what it holds. In a page without a script too.
#[test]
fn a_form_is_kept_until_it_is_right_then_opens_its_page() {
    let form = "<!doctype html><style>body { margin: 0 } input, button { display: block; width: 200px; height: 40px; margin: 0; box-sizing: border-box; border: 0; background: #fff }
        input:invalid { background: #f00 }</style><form action=two.html><input name=mail type=email required><button name=b value=ok>go</button></form>";
    let two = ("two.html", "<!doctype html><script>console.log('PROBE two', location.search)</script>");
    let scripted = format!("{form}<script>addEventListener('invalid', (e) => console.log('PROBE invalid', e.target.name, e.target.matches(':invalid')), true); addEventListener('submit', () => console.log('PROBE submit'))</script>");
    for (name, html) in [("form-scripted", &*scripted), ("form", form)] {
        let site = Site::new(name, &[("index.html", html), two]);
        let shot = site.path().join("shot.bmp");
        let folder = site.path().to_string_lossy();
        let Some(run) = froglight(&["--site", &folder, "--click", "100,60", "--wait", "500", "--shot", &shot.to_string_lossy(), "--exit-after", "3"], &[]) else { return };
        let text = said(run);
        assert!(!text.contains("PROBE submit") && !text.contains("PROBE two"), "{name}: {text}");
        assert_eq!(text.matches("PROBE invalid mail true").count(), (name == "form-scripted") as usize, "{name}: {text}");
        assert!(pixels(&shot, [255, 0, 0]) > 4000, "{name}: the field is not drawn wrong: {text}");
        // (The mark of its message.)
        assert!(pixels(&shot, [232, 113, 10]) > 150, "{name}: no message: {text}");
        let text = page_says(&site, &["--click", "100,20", "--type-text", "a@b.fr", "--key", "Enter", "--wait", "600"]).unwrap();
        assert!(text.contains("PROBE two ?mail=a%40b.fr&b=ok"), "{name}: {text}");
    }
}

/// `alert`, `confirm` and `prompt` ask the user and give the script their answer, however long they take; in a run nobody
/// watches they are said in the console, and nothing waits.
#[test]
fn a_script_asks_its_user() {
    let site = Site::new("asks", &[("index.html", "<!doctype html><title>Notes</title><script>
        console.log('PROBE', alert('Hello'), confirm('Delete?'), prompt('Name?', 'me'));
        setTimeout(() => console.log('PROBE later', confirm('Again?')), 50);</script>")]);
    let folder = site.path().to_string_lossy();
    for (answer, first, later) in [(Some("Ann"), "undefined true Ann", "true"), (Some(""), "undefined false null", "false"), (None, "undefined false null", "false")] {
        let env: Vec<(&str, &str)> = answer.map(|a| ("LILYFRAME_DIALOG_ANSWER", a)).into_iter().collect();
        let Some(run) = froglight(&["--site", &folder, "--wait", "300", "--exit-after", "3"], &env) else { return };
        let text = said(run);
        assert!(text.contains(&format!("PROBE {first}")) && text.contains(&format!("PROBE later {later}")), "{answer:?}: {text}");
        match answer {
            Some(_) => assert!(text.contains(r#"title: "Notes", text: "Name?""#) && text.contains(r#"value: Some("me")"#), "{text}"),
            None => assert!(text.contains("confirm: Delete?") && text.contains("prompt: Name?"), "{text}"),
        }
    }
}

/// A file input opens the system's dialog on the user's click, in a page without a script too, shows what was chosen, and
/// gives it to the page's scripts; its form is right from then on.
#[test]
fn a_file_input_takes_the_users_file() {
    let input = "<!doctype html><style>body { margin: 0 } input { display: block; width: 400px; height: 40px; background: #f00 } input:valid { background: #0f0 }</style><input type=file required id=f accept='.txt'>";
    let script = "<script>
        for (const type of ['input', 'change', 'cancel']) f.addEventListener(type, () => console.log('PROBE', type, f.files.length));
        f.addEventListener('change', async () => {
            const [file] = f.files, part = file.slice(4, 9);
            console.log('PROBE file', file.name, file.size, file.type, f.value, file.lastModified > 1e12, f.files instanceof FileList, f.files.item(1));
            console.log('PROBE text', await file.text(), '|', await part.text(), '|', new FormData(document.createElement('form')).has('f'));
            const reader = new FileReader();
            reader.onload = () => console.log('PROBE read', reader.result);
            reader.readAsDataURL(part);
        });
        f.click();
        console.log('PROBE unasked');</script>";
    let steps = |shot: &std::path::Path| ["--click", "60,20", "--wait", "500", "--shot", &shot.to_string_lossy(), "--exit-after", "3"].map(str::to_owned);
    for (name, html) in [("file-scripted", format!("{input}{script}")), ("file", input.to_owned())] {
        let site = Site::new(name, &[("index.html", &html), ("note.txt", "The first note.")]);
        let (shot, note) = (site.path().join("shot.bmp"), site.path().join("note.txt"));
        let folder = site.path().to_string_lossy();
        for (answer, green) in [(note.to_string_lossy(), true), ("".into(), false)] {
            let steps = steps(&shot);
            let args: Vec<&str> = ["--site", &folder].into_iter().chain(steps.iter().map(String::as_str)).collect();
            let Some(run) = froglight(&args, &[("LILYFRAME_DIALOG_ANSWER", &answer)]) else { return };
            let text = said(run);
            assert_eq!(text.matches("dialog Files(").count(), 1, "{name}: {text}");
            assert!((pixels(&shot, [0, 255, 0]) > 4000) == green && (pixels(&shot, [255, 0, 0]) > 4000) != green, "{name} {answer}: {text}");
            if name == "file" {
                continue;
            }
            for said in if green {
                &["PROBE unasked", "PROBE input 1", "PROBE change 1", "PROBE file note.txt 15 text/plain C:\\fakepath\\note.txt true true null", "PROBE text The first note. | first | false", "PROBE read data:application/octet-stream;base64,Zmlyc3Q="][..]
            } else {
                &["PROBE unasked", "PROBE cancel 0"][..]
            } {
                assert!(text.contains(said), "{said}: {text}");
            }
        }
    }
}

/// The line around the control that has the focus is drawn at Tab, and leaves with it, where a rule changes `outline` alone.
#[test]
fn the_focus_line_is_drawn_at_tab() {
    let page = "<!doctype html><style>button { position: absolute; top: 20px; width: 120px; height: 40px; border: 0; background: #ddd; outline: none }
        button:focus-visible { outline: 4px solid #f00 }</style><button style='left: 20px'>one</button><button style='left: 200px'>two</button>";
    let site = Site::new("focus-line", &[("index.html", page)]);
    let folder = site.path().to_string_lossy();
    let mut lines = Vec::new();
    for tabs in 0..3 {
        let shot = site.path().join(format!("{tabs}.bmp")).to_string_lossy().into_owned();
        let mut args = vec!["--site", &folder, "--wait", "300"];
        args.extend(["--key", "Tab", "--wait", "200"].repeat(tabs));
        args.extend(["--shot", &shot, "--exit-after", "5"]);
        let Some(run) = froglight(&args, &[]) else { return };
        let text = said(run);
        lines.push((pixels(std::path::Path::new(&shot), [255, 0, 0]), text));
    }
    let red: Vec<usize> = lines.iter().map(|l| l.0).collect();
    assert!(red[0] == 0 && red[1] > 1000 && red[2] == red[1], "{red:?}: {}", lines[1].1);
}

/// The browser's own line goes around a list, a check box and a button alike, from Tab and from a script; a page that gives
/// `outline` another value has that one alone.
#[test]
fn the_browsers_focus_line_leaves_when_the_page_has_its_own() {
    const OWN: [u8; 3] = [16, 16, 16];
    let page = |control: &str, script: &str| {
        let controls: String = ["", "class=none", "class=red"].map(|c| control.replace('*', &format!("{c} autocomplete=off"))).concat();
        format!("<!doctype html><style>body {{ margin: 0 }} body > * {{ position: absolute; top: 20px; width: 60px; height: 30px; color: transparent }}
            body > :nth-of-type(1) {{ left: 20px }} body > :nth-of-type(2) {{ left: 120px }} body > :nth-of-type(3) {{ left: 220px }}
            .none {{ outline: none }} .red:focus-visible {{ outline: 4px solid #f00; outline-offset: 4px }}</style>{controls}{script}")
    };
    let seen = |name: &str, html: String, tabs: usize| -> Option<(bool, bool)> {
        let site = Site::new(name, &[("index.html", &html)]);
        let shot = site.path().join("shot.bmp");
        let (folder, shot_at) = (site.path().to_string_lossy(), shot.to_string_lossy());
        let mut args = vec!["--site", &folder, "--wait", "400"];
        args.extend(["--key", "Tab", "--wait", "100"].repeat(tabs));
        args.extend(["--wait", "200", "--shot", &shot_at, "--exit-after", "4"]);
        said(froglight(&args, &[])?);
        Some((pixels(&shot, OWN) > 200, pixels(&shot, [255, 0, 0]) > 1000))
    };
    let expected = [(true, false), (false, false), (false, true)];
    let controls = [("list", "<select *><option>a</option></select>"), ("box", "<input type=checkbox *>"), ("button", "<button *></button>")];
    std::thread::scope(|each| {
        for (kind, control) in controls {
            let (page, seen) = (&page, &seen);
            each.spawn(move || {
                for (nth, expected) in expected.iter().enumerate() {
                    let Some(tabbed) = seen(&format!("ring-tab-{kind}-{nth}"), page(control, ""), nth + 1) else { return };
                    assert_eq!(tabbed, *expected, "Tab, {kind} {nth}");
                    let script = format!("<script>document.querySelectorAll('body > :not(script)')[{nth}].focus()</script>");
                    assert_eq!(seen(&format!("ring-script-{kind}-{nth}"), page(control, &script), 0), Some(*expected), "script, {kind} {nth}");
                }
            });
        }
    });
}

/// A bundle is the application its page's manifest says, its name and its title bar with it, `--app` said or not as it is built;
/// a page whose manifest asks for a browser's tab, or that has none, is a page.
#[test]
fn a_bundle_is_the_application_its_manifest_says() {
    let page = "<!doctype html><link rel=manifest href=app.json><p id=p style='height: env(titlebar-area-height, 7px)'></p><script>console.log('PROBE', p.offsetHeight)</script>";
    let bundles = Site::new("app-made", &[]);
    for (name, manifest, app) in [
        ("window", "{\"name\":\"Pond notes\",\"display\":\"standalone\",\"display_override\":[\"window-controls-overlay\"]}", true),
        ("tab", "{\"name\":\"Pond notes\",\"display\":\"browser\"}", false),
        ("silent", "{\"name\":\"Pond notes\"}", false),
    ] {
        let site = Site::new(&format!("app-{name}"), &[("index.html", page), ("app.json", manifest)]);
        let bundle = bundles.path().join(format!("{name}.lfb")).to_string_lossy().into_owned();
        let Some(build) = froglight(&["--site", &site.path().to_string_lossy(), "--build", &bundle], &[]) else { return };
        said(build);
        let text = said(froglight(&[&bundle, "--exit-after", "2", "--wait", "300"], &[]).unwrap());
        assert_eq!(text.contains("app Pond notes (dev.froglight.pond-notes); name taken"), app, "{name}: {text}");
        assert_eq!(!text.contains("PROBE 7\n"), app, "{name}: {text}");
    }
}

/// The inspector opened in a bundle is the inspector: its page has the name of the application's.
#[test]
fn the_inspector_opens_in_a_bundle() {
    let site = Site::new("inspected", &[("index.html", "<!doctype html><style>body { margin: 0; background: #f00 }</style>")]);
    let (bundle, shot) = (site.path().join("app.lfb"), site.path().join("shot.bmp"));
    let (bundle, shot_at) = (bundle.to_string_lossy(), shot.to_string_lossy());
    let Some(build) = froglight(&["--site", &site.path().to_string_lossy(), "--size", "900x600", "--build", &bundle], &[]) else { return };
    said(build);
    let text = said(froglight(&[&bundle, "--inspector", "keys", "--wait", "300", "--key", "F12", "--wait", "1500", "--shot", &shot_at, "--exit-after", "4"], &[]).unwrap());
    let (red, white) = (pixels(&shot, [255, 0, 0]), pixels(&shot, [255, 255, 255]));
    let whole = std::fs::metadata(&shot).unwrap().len() as usize / 4;
    assert!(red > whole / 10 && red < whole * 6 / 10 && white < whole / 10, "{red} red and {white} white of {whole}: {text}");
}

/// The text a right click on macOS is about, with the page's own menu or none.
#[cfg(target_os = "macos")]
const POND: &str = "<!doctype html><html lang=en><style>body { margin: 0; font: 20px Helvetica } body > * { position: absolute; left: 0; margin: 0 } input { top: 60px; width: 400px; height: 40px; border: 0; padding: 0; font: inherit }</style>
    <p style='top: 0; font-size: 40px'>The green frog</p><input id=f value='The green frgo jumps'>
    <a href='leaf.html' style='top: 120px'>A leaf</a><div style='top: 200px; width: 90px; height: 90px; background: #ccc'></div>
    <img src='leaf.svg' style='top: 200px; left: 200px; width: 90px; height: 90px'><p id=e contenteditable style='top: 320px; width: 300px'>One frgo here</p>
    <iframe srcdoc=\"<body style='margin: 0; font: 20px Helvetica'>In a frame\" style='top: 120px; left: 350px; width: 200px; height: 60px; border: 0'></iframe>
    <script>
        const says = () => console.log('PROBE', f.value, '|', getSelection().toString());
        f.addEventListener('beforeinput', (e) => console.log('PROBE before', e.inputType, e.data));
        f.addEventListener('input', says);
        e.addEventListener('input', () => console.log('PROBE edited', e.textContent));
        addEventListener('contextmenu', (e) => { if (e.target.tagName === 'DIV') e.preventDefault(); });
        addEventListener('keydown', (e) => { if (e.key === 'c') { console.log('PROBE copies', e.metaKey, getSelection().toString()); e.preventDefault(); } });
    </script>";

/// A right click opens the system's menu for the text there, its word selected; what the user chooses is the page's edit,
/// undone with Command and Z. The page may cancel it, and an application do without.
#[cfg(target_os = "macos")]
#[test]
fn a_right_click_opens_the_systems_menu_for_a_text() {
    const LEAF: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='90' height='90'><rect width='90' height='90' fill='green'/></svg>";
    let site = Site::new("menu", &[("index.html", POND), ("leaf.svg", LEAF)]);
    let has = |text: &str, all: &[&str]| all.iter().for_each(|said| assert!(text.contains(said), "{said}: {text}"));

    let Some(text) = page_says(&site, &["--context", "100,20,Copy", "--wait", "300"]) else { return };
    has(&text, &["context: \"green\" of \"The green frog\"", "[Copy]", "[_rvMenuItemAction]", "[_searchWithGoogleFromMenu:]", "PROBE copies true green"]);
    assert!(!["[Cut]", "[Paste]", "[SelectAll]", "[_changeSpellingFromMenu:]", "[submenuAction:]\ncontext: -\ncontext: -"].iter().any(|not| text.contains(not)), "{text}");

    let text = page_says(&site, &["--context", "105,80,_changeSpellingFromMenu:", "--wait", "400", "--chord", "meta+z", "--wait", "300"]).unwrap();
    has(&text, &["context: \"frgo\" of \"The green frgo jumps\"", "[Cut]", "[Copy]", "[Paste]", "[SelectAll]", "[_ignoreSpellingFromMenu:]", "[_learnSpellingFromMenu:]"]);
    // (The first suggestion is the user's dictionaries' choice.)
    let first = text.lines().find(|l| l.starts_with("context: ") && l.contains('[')).unwrap();
    let word = first.strip_prefix("context: ").and_then(|l| l.strip_suffix(" [_changeSpellingFromMenu:]")).unwrap_or_else(|| panic!("the suggestions come first: {text}"));
    has(&text, &[&format!("PROBE before insertReplacementText {word}\n"), &format!("PROBE The green {word} jumps |"), "PROBE before historyUndo", "PROBE The green frgo jumps |"]);

    let text = page_says(&site, &["--context", "75,330,_changeSpellingFromMenu:", "--wait", "300"]).unwrap();
    has(&text, &["context: \"frgo\" of", &format!("PROBE edited One {word} here")]);
    has(&page_says(&site, &["--context", "410,132"]).unwrap(), &["context: \"frame\" of \"In a frame\"", "[Copy]"]);

    let (folder, saved) = (site.path().to_string_lossy(), site.path().join("saved.svg"));
    let args = ["--site", &folder, "--wait", "300", "--context", "240,240,SaveImage", "--exit-after", "4"];
    let text = said(froglight(&args, &[("LILYFRAME_DIALOG_ANSWER", &saved.to_string_lossy())]).unwrap());
    has(&text, &["2 items", "[CopyImage]", "[SaveImage]"]);
    assert_eq!(std::fs::read_to_string(&saved).ok().as_deref(), Some(LEAF), "{text}");

    let text = page_says(&site, &["--context", "20,130"]).unwrap();
    has(&text, &["1 items", "[CopyLink]"]);
    assert!(page_says(&site, &["--context", "40,240"]).unwrap().contains("context: no menu"), "the page's own");
    assert!(page_says(&site, &["--context", "500,350"]).unwrap().contains(", 0 items"), "nothing there");
    assert!(page_says(&site, &["--no-context-menu", "--context", "100,20"]).unwrap().contains("context: no menu"));
}

/// The word a harder press asks the definition of, where the page draws it, as it is; and a misspelled word is underlined
/// in the field the user is in, unless it says `spellcheck=false`.
#[cfg(target_os = "macos")]
#[test]
fn a_word_is_defined_and_checked_where_it_is_drawn() {
    let site = Site::new("words", &[("index.html", POND)]);
    let Some(text) = page_says(&site, &["--look-up", "100,20", "--look-up", "105,80", "--look-up", "500,350"]) else { return };
    assert!(text.contains("look up: \"green\" at 80.0,") && text.contains("Helvetica.ttc#0 at 40"), "{text}");
    assert!(text.contains("look up: \"frgo\" at ") && text.contains("look up: no word"), "{text}");

    for (name, field, underlined) in [("on", "<input id=f", true), ("off", "<input id=f spellcheck=false", false)] {
        let site = Site::new(&format!("spelling-{name}"), &[("index.html", &POND.replace("<input id=f", field))]);
        let shot = site.path().join("shot.bmp");
        let (folder, shot_at) = (site.path().to_string_lossy(), shot.to_string_lossy());
        let args = ["--site", &folder, "--wait", "300", "--click", "5,80", "--wait", "3000", "--shot", &shot_at, "--exit-after", "5"];
        let text = said(froglight(&args, &[("FROG_SPELLING", "1")]).unwrap());
        let red = pixels(&shot, [0xFB, 0x2D, 0x1D]);
        assert_eq!(red > 4, underlined, "{name}: {red} red: {text}");
    }
}
