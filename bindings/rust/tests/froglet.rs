//! Pages and scripts in Froglet: the ones of bindings/examples, copied elsewhere, built by the frog of `$LILYFRAME_FROG` or of
//! the PATH. Without a frog, nothing of it is checked.

mod common;

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::{LONG, click, color, options, said};
use lilyframe_embed::{Error, Event, Page, Picture, Script, ViewOptions, record};

record! {
    #[derive(Debug, Clone, PartialEq)]
    struct Item { name: String, count: i64, rank: Rank }
}

record! {
    #[derive(Debug, Clone, PartialEq)]
    enum Rank { Common = "common", Rare = "rare", Epic = "epic" }
}

record! {
    #[derive(Debug, PartialEq)]
    struct Hit { damage: i64, critical: bool }
}

/// The examples' files in a folder of the test's own, gone with this.
struct Files(PathBuf);

impl Files {
    fn copied(test: &str) -> Option<Files> {
        let on_path = |paths| std::env::split_paths(&paths).any(|p| p.join("frog").is_file() || p.join("frog.exe").is_file());
        // (An empty one says that there is none.)
        let named = std::env::var_os("LILYFRAME_FROG").map(|frog| !frog.is_empty());
        if !named.unwrap_or_else(|| std::env::var_os("PATH").is_some_and(on_path)) {
            // (Not by eprintln: a test that passes keeps what that says to itself.)
            let _ = writeln!(io::stderr(), "{test}: not checked: no frog here ($LILYFRAME_FROG, or on the PATH)");
            return None;
        }
        // (It names the library.)
        options();
        let folder = std::env::temp_dir().join(format!("lilyframe-rust-{}-{test}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for name in ["hud.fletx", "hud.moss", "rules.flet"] {
            let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples").join(name);
            fs::write(folder.join(name), fs::read(own).unwrap()).unwrap();
        }
        Some(Files(folder))
    }

    fn change(&self, name: &str, before: &str, after: &str) {
        let text = fs::read_to_string(self.0.join(name)).unwrap();
        assert!(text.contains(before), "{name} has no {before}");
        fs::write(self.0.join(name), text.replacen(before, after, 1)).unwrap();
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hud(files: &Files, watch: bool) -> Page {
    let options = ViewOptions { width: 300, height: 260, transparent: true, watch, ..options() };
    Page::open(files.0.join("hud.fletx"), options).unwrap()
}

/// The colour of the health bar.
fn bar(page: &Page) -> [u8; 4] {
    let mut picture = Picture::new();
    page.wait_idle(LONG).unwrap();
    page.refresh(&mut picture).unwrap();
    color(&picture, 20.0, 49.0)
}

fn says<T>(answer: Result<T, Error>, words: &[&str]) {
    let error = answer.err().expect("an error").to_string();
    assert!(words.iter().all(|word| error.contains(word)), "{error}: {words:?}");
}

#[test]
fn a_page() {
    let Some(files) = Files::copied("a_page") else { return };
    let hud = hud(&files, false);
    assert_eq!((hud.get::<i64>("health").unwrap(), hud.get::<Vec<Item>>("items").unwrap()), (100, vec![]));
    let (healths, used) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
    let (told, own) = (healths.clone(), used.clone());
    hud.on_value("health", move |json| told.borrow_mut().push(json.to_owned()));
    hud.define("price", |item: String| if item == "Sword" { 250 } else { 12 }).unwrap();
    hud.define("use", move |item: String| own.borrow_mut().push(item)).unwrap();

    let sword = Item { name: "Sword".into(), count: 1, rank: Rank::Epic };
    let potion = Item { name: "Potion".into(), count: 5, rank: Rank::Common };
    hud.set("health", 25).unwrap();
    hud.set("items", [&sword, &potion]).unwrap();
    assert_eq!(hud.get::<Vec<Item>>("items").unwrap(), [sword.clone(), potion]);
    assert_eq!(bar(&hud), [0xf5, 0xa5, 0x24, 0xff]);
    hud.set_style("color.low", "#00ff00").unwrap();
    assert_eq!(bar(&hud), [0, 0xff, 0, 0xff]);
    assert_eq!((hud.call::<i64>("heal", 50).unwrap(), hud.get::<i64>("health").unwrap()), (75, 75));
    assert_eq!(bar(&hud), [0xe5, 0x48, 0x4d, 0xff]);
    assert_eq!(*healths.borrow(), ["75"]);
    click(&hud, 40.0, 80.0);
    click(&hud, 40.0, 118.0);
    hud.wait_idle(LONG).unwrap();
    assert_eq!(*used.borrow(), ["Sword", "Potion"]);
    let about = hud.describe().unwrap().unwrap();
    assert_eq!(about.get("values").unwrap().items().unwrap()[1].get("type").unwrap().as_text(), Some("List<Item>"));

    says(hud.set("helth", 1), &["the page has no value helth: health?"]);
    says(hud.get::<i64>("helth"), &["the page has no value helth: health?"]);
    says(hud.set("health", "x"), &["health", "Int", "\"x\""]);
    says(hud.set_json("items", r#"[{"name":"Bow","count":1,"rank":"rare"},{"name":"Bow"}]"#), &["items[1]", "count"]);
    says(hud.set_json("items", r#"[{"name":"Bow","count":1,"rank":"gold"}]"#), &["items[0].rank", "gold"]);
    says(hud.call::<i64>("heal", ()), &["heal(amount: Int)"]);
    says(hud.call::<i64>("hel", 1), &["hel", "heal?"]);
    says(hud.set_style("color.lo", "red"), &["color.lo", "color.low"]);
}

#[test]
fn a_script() {
    let Some(files) = Files::copied("a_script") else { return };
    let rules = Script::open(files.0.join("rules.flet")).unwrap();
    let dice = Rc::new(Cell::new(1));
    let own = dice.clone();
    rules.define("random", move |_: i64| own.get()).unwrap();
    assert_eq!(rules.call::<Hit>("strike", (10, 3)).unwrap(), Hit { damage: 7, critical: false });
    assert_eq!(rules.call::<Hit>("strike", 10).unwrap(), Hit { damage: 10, critical: false }, "the armor has a default");
    dice.set(0);
    rules.set("level", 2).unwrap();
    assert_eq!(rules.call::<Hit>("strike", (10, 3)).unwrap(), Hit { damage: 34, critical: true });
    assert_eq!((rules.call::<i64>("levelUp", ()).unwrap(), rules.get::<i64>("level").unwrap()), (3, 3));
    said(&rules, |e| matches!(e, Event::Console { text, .. } if text == "level 3").then_some(()));

    // The script waits for the dice: what fails there is thrown there.
    rules.define("random", |_: i64| Err::<i64, _>("the dice are lost")).unwrap();
    says(rules.call::<Hit>("strike", 10), &["the dice are lost"]);
    let texts = [("half.flet", "export fun half(of: Int): Int {\n    return off / 2;\n}\n")];
    says(Script::from_sources(&texts), &["half.flet:2:12", "off"]);
    let texts = [(
        "half.flet",
        "export fun half(of: Int): Int {\n    if (of < 0) { throw Error(\"Half\", \"below zero\"); }\n    return of / 2;\n}\n",
    )];
    let half = Script::from_sources(&texts).unwrap();
    says(half.call::<i64>("half", -1), &["below zero"]);
    assert_eq!(half.call::<i64>("half", 4).unwrap(), 2, "it goes on after an error");
}

#[test]
fn a_page_that_is_saved() {
    let Some(files) = Files::copied("a_page_that_is_saved") else { return };
    let hud = hud(&files, true);
    let again = |e: Event| matches!(e, Event::Loaded { again: true, .. }).then_some(());
    hud.set("health", 25).unwrap();
    assert_eq!(bar(&hud), [0xf5, 0xa5, 0x24, 0xff]);
    files.change("hud.moss", "#f5a524", "#0000ff");
    said(&hud, again);
    assert_eq!((bar(&hud), hud.get::<i64>("health").unwrap()), ([0, 0, 0xff, 0xff], 25), "the values are kept");

    files.change("hud.fletx", "{health()}", "{helth()}");
    let mistake = said(&hud, |e| if let Event::Diagnostic(d) = e { Some(d) } else { None });
    assert!(mistake.error && mistake.line > 1 && mistake.column > 1, "{mistake:?}");
    assert!(
        mistake.to_string().contains(&format!("hud.fletx:{}:{}: {} ", mistake.line, mistake.column, mistake.code)),
        "{mistake}"
    );
    assert_eq!(hud.call::<i64>("heal", 1).unwrap(), 26, "the page goes on");
    files.change("hud.fletx", "{helth()}", "{health()}");
    said(&hud, again);
}
