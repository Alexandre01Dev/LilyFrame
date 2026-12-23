//! A page of HTML bound to a program: values, functions and styles, both ways.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::thread;
use std::time::Duration;

use common::{LONG, click, options, said};
use lilyframe_embed::json::Value;
use lilyframe_embed::{Answer, Error, Event, Page, Picture, Status, Threaded, ViewOptions, record};

const MENU: &str = r#"<!doctype html><style>:root{--accent:#f00} body{margin:0;background:var(--accent)}
button{position:absolute;left:0;top:60px}</style>
<b data-value="health"></b><button data-call="use" data-with='["Sword"]'>Use</button>
<script>
lilyframe.values.level = 3;
lilyframe.provide({
    heal(amount) { return lilyframe.values.health += amount; },
    async cost(item, count) { return (await lilyframe.app.price(item, count)).gold; },
    fail() { throw new Error("no luck"); },
    nothing() {},
});
</script>"#;

record! {
    struct Price { gold: i64 }
}

fn menu() -> Page {
    Page::from_sources(&[("menu.html", MENU)], ViewOptions { width: 300, height: 200, ..options() }).unwrap()
}

fn status<T>(answer: Result<T, Error>) -> Status {
    answer.err().expect("an error").status()
}

/// The sentence of a call of the page's that fails.
fn failed(page: &Page, function: &str, arguments: impl lilyframe_embed::Arguments) -> String {
    let error = page.call::<i64>(function, arguments).unwrap_err();
    assert_eq!(error.status(), Status::CallFailed, "{error}");
    error.to_string()
}

#[test]
fn values_and_functions_of_the_page() {
    let page = menu();
    let healths = Rc::new(RefCell::new(Vec::new()));
    let told = healths.clone();
    page.on_value("health", move |json| told.borrow_mut().push(json.to_owned()));

    page.set("health", 10).unwrap();
    assert_eq!(page.call::<i64>("heal", 5).unwrap(), 15);
    assert_eq!((page.get::<i64>("health").unwrap(), page.get::<f64>("level").unwrap()), (15, 3.0));
    page.wait_idle(LONG).unwrap();
    assert_eq!(*healths.borrow(), ["15"], "the page's change is told, the program's own is not");
    page.call::<()>("nothing", ()).unwrap();
    page.send("heal", 1).unwrap();
    said(&page, |e| (e == Event::Value { name: "health".into(), json: "16".into() }).then_some(()));

    page.set_json("bag", r#" [{"name": "Bow"}] "#).unwrap();
    assert_eq!(page.get_json("bag").unwrap(), r#"[{"name":"Bow"}]"#);
    assert_eq!(page.get::<Value>("bag").unwrap().items().unwrap()[0].get("name").unwrap().as_text(), Some("Bow"));
    assert_eq!(page.call_json("heal", "[4]").unwrap(), "20");
    page.send_json("heal", "[1]").unwrap();
    let call = page.start("heal", "[1]").unwrap();
    said(&page, |e| (e == Event::Returned(call)).then_some(()));
    assert_eq!(page.result(call, Duration::ZERO).unwrap(), "22");

    assert!(failed(&page, "fail", ()).contains("no luck"));
    assert!(failed(&page, "nobody", ()).contains("nobody"));
    assert!(page.get::<String>("health").unwrap_err().to_string().contains("health: 22 is no alloc::string::String"));
    assert_eq!(status(page.get::<i64>("nobody")), Status::InvalidArgument);
    assert_eq!(status(page.set_json("health", "[1,")), Status::InvalidArgument);
    assert_eq!(status(page.call_json("heal", "5")), Status::InvalidArgument);
    assert!(page.describe().unwrap().is_none(), "a page of HTML has no types");
}

#[test]
fn functions_of_the_program() {
    let page = menu();
    page.define("price", |item: String, count: Option<i64>| Price { gold: item.len() as i64 * count.unwrap_or(1) }).unwrap();
    assert_eq!((page.call::<i64>("cost", "Sword").unwrap(), page.call::<i64>("cost", ("Sword", 2)).unwrap()), (5, 10));
    page.define_json("price", |arguments| Ok(format!(r#"{{"gold": {}}}"#, arguments.len()))).unwrap();
    assert_eq!(page.call::<i64>("cost", "Bow").unwrap(), r#"["Bow",null]"#.len() as i64);

    // What goes wrong in it is the page's error.
    page.define("price", |_: String| Err::<Price, _>("sold out")).unwrap();
    assert!(failed(&page, "cost", "Sword").contains("sold out"));
    page.define("price", |item: String| -> Price { panic!("no {item}\0 here") }).unwrap();
    assert!(failed(&page, "cost", "Sword").contains("price panicked: no Sword"));
    assert!(failed(&page, "cost", "Shield").contains("no Shield"), "it goes on after a panic");
    page.define("price", |_: i64| 1).unwrap();
    assert!(failed(&page, "cost", "Sword").contains("argument 1: \"Sword\" is no i64"));
    page.define_json("price", |_| Ok("{".into())).unwrap();
    assert!(failed(&page, "cost", "Sword").contains("not JSON"));

    // An answer that comes later, from another thread, and one that never comes.
    page.define("price", |answer: Answer, item: String| {
        thread::spawn(move || answer.send(Price { gold: item.len() as i64 }));
    })
    .unwrap();
    assert_eq!(page.call::<i64>("cost", "Potion").unwrap(), 6);
    page.define("price", |answer: Answer| answer.send(Err::<(), _>("not today"))).unwrap();
    assert!(failed(&page, "cost", ()).contains("not today"));
    page.define("price", |_: Answer, _: String| {}).unwrap();
    assert!(failed(&page, "cost", "Sword").contains("no answer"));

    // Taken back, the call is an event, answered by its number.
    page.undefine("price").unwrap();
    let call = page.start("cost", r#"["Sword"]"#).unwrap();
    let ask = said(&page, |e| match e {
        Event::Call { name, arguments, ask } if name == "price" => {
            assert_eq!(arguments, r#"["Sword",null]"#);
            Some(ask.unwrap())
        }
        _ => None,
    });
    page.answer(ask, Ok(r#"{"gold": 9}"#)).unwrap();
    assert_eq!(page.result(call, LONG).unwrap(), "9");

    // An attribute of the page's, with nobody waiting for an answer.
    let used = Rc::new(RefCell::new(Vec::new()));
    let own = used.clone();
    page.define("use", move |_: Answer, item: String| own.borrow_mut().push(item)).unwrap();
    click(&page, 10.0, 70.0);
    page.wait_idle(LONG).unwrap();
    assert_eq!(*used.borrow(), ["Sword"]);
}

#[test]
fn a_style() {
    let page = menu();
    let mut picture = Picture::new();
    let mut corner = |page: &Page| {
        page.wait_idle(LONG).unwrap();
        page.refresh(&mut picture).unwrap();
        common::color(&picture, 200.0, 150.0)
    };
    assert_eq!(corner(&page), [0xff, 0, 0, 0xff]);
    page.set_style("--accent", "#00ff00").unwrap();
    assert_eq!(corner(&page), [0, 0xff, 0, 0xff]);
    page.set_style("--accent", "").unwrap();
    assert_eq!(corner(&page), [0xff, 0, 0, 0xff]);
    assert_eq!(status(page.set_style("accent", "red")), Status::InvalidArgument);
}

#[test]
fn from_inside_a_function_and_a_listener() {
    let page = Rc::new(menu());
    let (own, answers) = (Rc::downgrade(&page), Rc::new(RefCell::new(Vec::new())));
    let told = answers.clone();
    page.define("price", move |_: Value| {
        let page = own.upgrade().unwrap();
        page.set("seen", true).unwrap();
        told.borrow_mut().extend([status(page.update()), status(page.call_json("heal", "[1]")), status(page.close())]);
        // (It takes itself back while it runs.)
        page.undefine("price").unwrap();
        Price { gold: 1 }
    })
    .unwrap();
    assert_eq!(page.call::<i64>("cost", "Sword").unwrap(), 1);
    assert_eq!(*answers.borrow(), [Status::Busy; 3]);
    assert!(page.get::<bool>("seen").unwrap());

    // What it changes itself comes after what it is told, not inside it.
    let (own, seen) = (Rc::downgrade(&page), Rc::new(RefCell::new(Vec::new())));
    let (told, inside) = (seen.clone(), Cell::new(false));
    page.on_value("health", move |json| {
        assert!(!inside.replace(true));
        told.borrow_mut().push(json.to_owned());
        if json == "1" {
            assert_eq!(own.upgrade().unwrap().call::<i64>("heal", 1).unwrap(), 2);
        }
        inside.set(false);
    });
    page.set("health", 0).unwrap();
    page.call::<i64>("heal", 1).unwrap();
    page.wait_idle(LONG).unwrap();
    assert_eq!(*seen.borrow(), ["1", "2"]);
}

/// What functions and listeners own is let go with them, and not before.
#[test]
fn what_is_given_is_let_go() {
    let (page, owned) = (menu(), Rc::new(()));
    let give = |page: &Page, name: &str| {
        let own = owned.clone();
        page.define(name, move || drop(own.clone())).unwrap();
    };
    give(&page, "a");
    give(&page, "a");
    give(&page, "b");
    let own = owned.clone();
    page.on_value("health", move |_| drop(own.clone()));
    assert_eq!(Rc::strong_count(&owned), 4);
    page.undefine("a").unwrap();
    assert_eq!(Rc::strong_count(&owned), 3);
    let own = owned.clone();
    assert_eq!(status(page.define("not a name", move || drop(own.clone()))), Status::InvalidArgument);
    assert_eq!(Rc::strong_count(&owned), 3);

    // Let go of inside a function of another page's: it ends after that one's turn.
    let (other, slot) = (menu(), Rc::new(RefCell::new(Some(page))));
    let (own, count) = (slot.clone(), Rc::downgrade(&owned));
    other
        .define("price", move |_: Value| {
            drop(own.take());
            Price { gold: count.strong_count() as i64 }
        })
        .unwrap();
    assert_eq!(other.call::<i64>("cost", ()).unwrap(), 2, "its function is kept: the library may call it still");
    assert_eq!(Rc::strong_count(&owned), 1);
}

fn threaded() -> Page<Threaded> {
    let page = Page::threaded(ViewOptions { width: 300, height: 200, ..options() }).unwrap();
    page.show_sources(&[("menu.html", MENU)]).unwrap();
    page.wait_loaded(LONG).unwrap();
    page
}

#[test]
fn a_page_on_a_thread_of_its_own() {
    let page = Arc::new(threaded());
    let healths = Arc::new(Mutex::new(Vec::new()));
    let (own, here) = (healths.clone(), thread::current().id());
    page.on_change("health", move |health: i64| own.lock().unwrap().push(health));
    page.define("price", move |_: String| Price { gold: (thread::current().id() != here).into() }).unwrap();
    assert_eq!(page.call::<i64>("cost", "Sword").unwrap(), 1, "it is called on the page's thread");
    page.set("health", 1).unwrap();
    let elsewhere = page.clone();
    assert_eq!(thread::spawn(move || elsewhere.call::<i64>("heal", 1).unwrap()).join().unwrap(), 2);
    page.wait_idle(LONG).unwrap();
    assert_eq!(*healths.lock().unwrap(), [2]);

    // A function that is running when it is taken back is let go once it has returned.
    let (started, starts) = mpsc::channel();
    let owned = Arc::new(());
    let own = owned.clone();
    page.define("price", move |_: String| {
        started.send(()).unwrap();
        thread::sleep(Duration::from_millis(100));
        Price { gold: Arc::strong_count(&own) as i64 }
    })
    .unwrap();
    let call = page.start("cost", r#"["Sword"]"#).unwrap();
    starts.recv().unwrap();
    page.undefine("price").unwrap();
    assert_eq!(Arc::strong_count(&owned), 1);
    assert_eq!(page.result(call, LONG).unwrap(), "2");
}

#[test]
fn a_page_let_go_inside_its_own_function() {
    let slot: Arc<Mutex<Option<Page<Threaded>>>> = Arc::default();
    let own: Weak<_> = Arc::downgrade(&slot);
    let owned = Arc::new(());
    let kept = owned.clone();
    let page = threaded();
    page.define("price", move |_: Value| {
        let _ = &kept;
        drop(own.upgrade().and_then(|slot| slot.lock().unwrap().take()));
    })
    .unwrap();
    page.send("cost", ()).unwrap();
    *slot.lock().unwrap() = Some(page);
    let start = std::time::Instant::now();
    while Arc::strong_count(&owned) > 1 {
        if let Some(page) = &*slot.lock().unwrap() {
            // (It was called before it was there to take.)
            page.send("cost", ()).unwrap();
        }
        assert!(start.elapsed() < LONG, "the page did not end");
        thread::sleep(Duration::from_millis(5));
    }
}
