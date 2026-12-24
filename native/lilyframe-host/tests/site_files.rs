//! H2 and V1 of the security audit of 2026-11-25: every file the content names is read from its site only, by the one
//! rule of confinement (`site::resolve` / `within_root`: by component, links and junctions resolved, no alternate
//! stream). `<script src="../outside/secret.js">` ran a file of anywhere (and its text, or its first line in an error,
//! went to the page; whether it was there, by its load and error events); a bundle's iframe read any file its record
//! named; a page navigated out of its site by `..%2f` or a junction. A file outside answers as a missing one does: no
//! oracle. Each way out is tried: `../`, `..%2f`, `%2e%2e`, an absolute path (both slashes, `/C:/`, `file:`), a share
//! (UNC, refused before the disk is touched), `\\?\`, an alternate data stream, a junction in the site leading out
//! (made with `mklink /J`, removed with `rmdir`).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::live::LiveSite;
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A world that asks `script.load` for each of `asked` during the page's first scripts (as the bridge does for a
/// `<script src>`, a module, `import()` or a worker's script), the answers kept.
#[derive(Clone, Default)]
struct Loads {
    asked: Vec<String>,
    answers: Rc<RefCell<Vec<Option<String>>>>,
}

impl JsWorld for Loads {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_run" {
            for src in &self.asked {
                self.answers.borrow_mut().push(host_op("script.load", &lilyframe_host::json::quote(src)));
            }
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

const CANARY: &str = "OUTSIDE-CANARY";

/// `base/site` (the site: its page, `ok.js`, `frame.html`, `ok.js:hidden` on Windows, `link`: a junction or a link to
/// `base/outside`) and `base/outside` (`secret.js`, `frame.html`, `secret.html`, each with the canary).
struct Sites {
    base: PathBuf,
    site: PathBuf,
    outside: PathBuf,
}

impl Sites {
    fn new(name: &str, page: &str) -> Sites {
        let base = std::env::temp_dir().join(format!("lilyframe-host-files-{name}-{}", std::process::id()));
        Sites::remove(&base);
        let (site, outside) = (base.join("site"), base.join("outside"));
        std::fs::create_dir_all(&site).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        let plain = |p: PathBuf| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"));
        let (base, site, outside) = (plain(base.clone()), plain(base.join("site")), plain(base.join("outside")));
        std::fs::write(site.join("index.html"), page).unwrap();
        std::fs::write(site.join("ok.js"), "var OK = 'IN-SITE';").unwrap();
        std::fs::write(site.join("frame.html"), "<!doctype html><p>in the site</p>").unwrap();
        std::fs::write(outside.join("secret.js"), format!("var SECRET = '{CANARY}';")).unwrap();
        std::fs::write(outside.join("frame.html"), format!("<!doctype html><title>{CANARY}</title><p>{CANARY}</p>")).unwrap();
        std::fs::write(outside.join("secret.html"), format!("<!doctype html><title>{CANARY}</title><p>{CANARY}</p>")).unwrap();
        let link = site.join("link");
        #[cfg(windows)]
        {
            // An alternate data stream of a file of the site's, with the canary.
            std::fs::write(site.join("ok.js:hidden"), format!("var ADS = '{CANARY}';")).unwrap();
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()]).output();
            assert!(made.is_ok_and(|o| o.status.success()), "the junction was made");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        assert!(link.join("secret.js").is_file(), "the junction leads out of the site");
        Sites { base, site, outside }
    }

    /// The junction first, by itself (`rmdir`: never what it leads to), then the rest.
    fn remove(base: &Path) {
        let link = base.join("site").join("link");
        #[cfg(windows)]
        if std::fs::symlink_metadata(&link).is_ok() {
            let _ = std::process::Command::new("cmd").args(["/c", "rmdir", &link.to_string_lossy()]).output();
        }
        #[cfg(unix)]
        let _ = std::fs::remove_file(&link);
        // (Never the folder while the junction stands: it is left as it is then.)
        if std::fs::symlink_metadata(&link).is_err() {
            let _ = std::fs::remove_dir_all(base);
        } else {
            eprintln!("{}: the junction could not be removed, the folder is left", link.display());
        }
    }

    fn root(&self) -> String {
        self.site.to_string_lossy().into_owned()
    }

    /// The ways out of the site a page writes, each naming `name` in `base/outside` (existing or not).
    fn ways_out(&self, name: &str) -> Vec<String> {
        let abs = self.outside.join(name).to_string_lossy().into_owned();
        let slashes = abs.replace('\\', "/");
        let mut out = vec![
            format!("../outside/{name}"),
            format!("..%2foutside/{name}"),
            format!("..%2Foutside%2F{name}"),
            format!("%2e%2e/outside/{name}"),
            format!("%2E%2E%2Foutside%2F{name}"),
            format!("./../outside/{name}"),
            format!("sub/../../outside/{name}"),
            format!("/../outside/{name}"),
            format!("link/{name}"),
            format!("./link/{name}"),
            abs.clone(),
            slashes.clone(),
            format!("/{slashes}"),
            format!("file:///{slashes}"),
        ];
        if cfg!(windows) {
            let share = format!(r"\\127.0.0.1\{}$\{}", &abs[..1], &abs[3..]);
            out.extend([share.clone(), share.replace('\\', "/"), format!(r"\\?\{abs}"), format!("//?/{slashes}"), format!(r"\\.\{abs}")]);
        }
        out
    }
}

impl Drop for Sites {
    fn drop(&mut self) {
        Sites::remove(&self.base);
    }
}

fn draw(view: &mut lilyframe_host::view::View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

/// H2: a page's `<script src>` outside its site is not read, whichever way it is written; its text never reaches the
/// page, and `script.load` answers it as it answers a missing file (nothing), as it does a module, `import()` or a
/// worker's script naming it. The site's own script is read. So is one in an svg, by its `href` or `xlink:href`.
#[test]
fn a_pages_scripts_are_read_from_its_site_only() {
    let sites = Sites::new("scripts", "");
    let mut srcs = vec!["ok.js".to_string()];
    srcs.extend(sites.ways_out("secret.js"));
    srcs.extend(sites.ways_out("missing.js"));
    if cfg!(windows) {
        srcs.push("ok.js:hidden".into());
        srcs.push("ok.js::$DATA".into());
    }
    let tags = |word: &str| -> String { srcs.iter().map(|s| format!("<script {word}=\"{}\"></script>", s.replace('"', "&quot;"))).collect() };
    let of_svgs = format!("<svg><script href=in-svg.js></script><script xlink:href=in-svg-x.js></script><script>1 &lt; <![CDATA[2]]></script>{}{}</svg>", tags("href"), tags("xlink:href"));
    for name in ["in-svg.js", "in-svg-x.js"] {
        std::fs::write(sites.site.join(name), format!("var SVG = '{name}';")).unwrap();
    }
    std::fs::write(sites.site.join("index.html"), format!("<!doctype html><html><body><p>p</p>{}{of_svgs}<script>1</script></body></html>", tags("src"))).unwrap();
    let mut opened = lilyframe_host::open_site(&sites.root(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    // What the page was compiled with: its own script, nothing of outside.
    assert_eq!(dom.sources.get("ok.js").map(String::as_str), Some("var OK = 'IN-SITE';"));
    for (src, text) in &dom.sources {
        assert!(!text.contains(CANARY), "{src} was read from outside the site");
    }
    assert_eq!(dom.sources.get("in-svg.js").map(String::as_str), Some("var SVG = 'in-svg.js';"));
    assert_eq!(dom.sources.get("in-svg-x.js").map(String::as_str), Some("var SVG = 'in-svg-x.js';"));
    // (And the text of one, read as markup in there, is given the bridge as any script's.)
    assert!(dom.document.contains(r#""t":"script","a":{},"r":"1 < 2""#), "{}", dom.document);
    assert_eq!(dom.sources.len(), 3, "{:?}", dom.sources.keys().collect::<Vec<_>>());
    // What the bridge asks for them, and for the same files by their addresses (a module, import(), a worker).
    let outside = sites.outside.to_string_lossy().replace('\\', "/");
    let site = sites.site.to_string_lossy().replace('\\', "/");
    let mut asked = srcs.clone();
    asked.extend([
        format!("file:///{outside}/secret.js"),
        format!("/{outside}/secret.js"),
        format!("file:///{site}/link/secret.js"),
        format!("/{site}/link/secret.js"),
        format!("file:///{site}/..%2foutside/secret.js"),
        format!("/{site}/%2e%2e/outside/secret.js"),
        format!("file:///{outside}/missing.js"),
        format!("/{site}/link/missing.js"),
        // A name that only ends as the page's script does: not that script.
        format!("file:///{outside}/ok.js"),
        format!("/{outside}/ok.js"),
        format!("file:///{site}/ok.js"),
    ]);
    let mut world = Loads { asked: asked.clone(), ..Loads::default() };
    let _scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let answers = world.answers.borrow();
    assert_eq!(answers.len(), asked.len());
    for (src, answer) in asked.iter().zip(answers.iter()) {
        let ours = src == "ok.js" || src.ends_with("/site/ok.js");
        if ours {
            assert_eq!(answer.as_deref(), Some("var OK = 'IN-SITE';"), "{src}");
        } else {
            // Outside, existing or not: the same answer, none.
            assert_eq!(answer, &None, "{src} was served");
        }
    }
}

/// V1: an iframe's page is read from the page's site only, whatever file its record names (a bundle's record is the
/// bundle's word: an absolute path anywhere); one outside fails as one missing does.
#[test]
fn an_iframes_page_is_read_from_the_site_only() {
    let sites = Sites::new("frames", "<!doctype html><html><body><p>p</p><iframe src=\"frame.html\" style=\"width:200px;height:60px\"></iframe></body></html>");
    let root = sites.root();
    let open = |file: &str| LiveSite::open_frame(&root, &root, None, Some(file), "", false, 200.0, 60.0, None).map(|live| live.is_some());
    assert_eq!(open(&sites.site.join("frame.html").to_string_lossy()), Ok(true), "the site's own page");
    // The message names the file (`{file}: why`): why is the same for all.
    let error_of = |file: &str| open(file).expect_err(file).rsplit(": ").next().unwrap().to_string();
    let missing = error_of(&sites.site.join("missing.html").to_string_lossy());
    let mut files = vec![
        sites.outside.join("frame.html").to_string_lossy().into_owned(),
        sites.outside.join("missing.html").to_string_lossy().into_owned(),
        sites.site.join("link").join("frame.html").to_string_lossy().into_owned(),
        format!("{}\\..\\outside\\frame.html", root),
    ];
    if cfg!(windows) {
        files.push(format!("{}:hidden", sites.site.join("frame.html").to_string_lossy()));
    }
    for file in &files {
        assert_eq!(error_of(file), missing, "{file}: refused as a missing file is");
    }
    // Through a page: its iframe's record made to name a file outside, as a hostile bundle's would.
    let mut opened = lilyframe_host::open_site(&root, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: root.clone(), directory: root.clone() });
    let n = (0..opened.view.page.nodes.len()).find(|&n| opened.view.page.nodes[n].iframe.is_some()).expect("the iframe");
    opened.view.page.nodes[n].iframe.as_mut().unwrap().file = Some(sites.outside.join("frame.html").to_string_lossy().into_owned());
    for _ in 0..2 {
        draw(&mut opened.view);
    }
    assert!(opened.view.iframe_view(n).is_none(), "the iframe showed a page from outside the site");
    let error = opened.view.iframe_error(n).expect("why it shows nothing");
    assert!(!error.contains(CANARY) && error.ends_with(&missing), "{error}");
}

/// The page itself (the one a page navigated to, which FrogLight opens in its place) is the site's too; and what
/// FrogLight takes for one of its pages (`files::site_page`) is by the same rule.
#[test]
fn a_page_navigated_to_is_one_of_the_site() {
    let sites = Sites::new("pages", "<!doctype html><p>index</p>");
    std::fs::create_dir_all(sites.site.join("sub")).unwrap();
    std::fs::write(sites.site.join("sub").join("b.html"), "<!doctype html><p>b</p>").unwrap();
    let root = sites.root();
    let opened = |page: &str| LiveSite::open(&root, page, 400.0, 300.0).map(|_| ());
    assert_eq!(opened("index.html"), Ok(()));
    assert_eq!(opened("sub/b.html"), Ok(()));
    let tail = |r: Result<(), String>| r.expect_err("refused").rsplit(": ").next().unwrap().to_string();
    let missing = tail(opened("missing.html"));
    let outside = sites.outside.join("secret.html").to_string_lossy().into_owned();
    let mut pages = vec!["../outside/secret.html".to_string(), "link/secret.html".into(), outside.clone(), outside.replace('\\', "/")];
    if cfg!(windows) {
        pages.push("index.html:hidden".into());
    }
    for page in &pages {
        assert_eq!(tail(opened(page)), missing, "{page}: refused as a missing page is");
    }
    let site = sites.site.to_string_lossy().replace('\\', "/");
    let page_of = |url: String| lilyframe_host::files::site_page(&root, &url);
    assert_eq!(page_of(format!("file:///{site}/sub/b.html")).as_deref(), Some("sub/b.html"));
    assert_eq!(page_of(format!("file:///{site}/index.html")).as_deref(), Some("index.html"));
    for url in [
        format!("file:///{site}/..%2foutside/secret.html"),
        format!("file:///{site}/%2e%2e/outside/secret.html"),
        format!("file:///{site}/../outside/secret.html"),
        format!("file:///{site}/link/secret.html"),
        format!("file:///{site}/sub/..%2F..%2Foutside/secret.html"),
        format!("file:///{site}"),
        format!("file://127.0.0.1/{}", site.replacen(':', "$", 1)),
        "https://attacker.example/x".into(),
    ] {
        assert_eq!(page_of(url.clone()), None, "{url}");
    }
    // An alternate stream on Windows; elsewhere a file's name like any other.
    let colon = page_of(format!("file:///{site}/index.html:hidden"));
    assert_eq!(colon.as_deref(), if cfg!(windows) { None } else { Some("index.html:hidden") });
}
