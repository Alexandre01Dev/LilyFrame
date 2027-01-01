//! A blob: URL's picture is given back once its URL is revoked and no img has it any more.
use super::*;

/// The blob: addresses the host was given a picture of (`true`) or told to let go of, in order, each once in a row.
fn told(w: &World) -> Vec<(bool, String)> {
    let of = |(op, arg): &(String, String)| match op.as_str() {
        "image.put" => Some((true, arg.split('\n').next()?.to_owned())),
        "image.revoke" => Some((false, arg.clone())),
        _ => None,
    };
    let mut told: Vec<_> = w.host.asked.iter().filter_map(of).filter(|(_, url)| url.starts_with("blob:")).collect();
    told.dedup();
    told
}

#[test]
fn a_revoked_blobs_picture_goes_once_no_img_has_it() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let urls = settle(
        &w,
        "const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7gP9i18U1AAAAABJRU5ErkJggg=='), (c) => c.charCodeAt(0));
         const make = () => URL.createObjectURL(new Blob([png], { type: 'image/png' })), wait = () => new Promise((r) => setTimeout(r, 40));
         const i = document.createElement('img'); document.body.append(i);
         const shown = make(); i.src = shown; await wait(); URL.revokeObjectURL(shown); await wait();
         const next = make(); await wait(); i.src = next; await wait();
         const never = make(); URL.revokeObjectURL(never); await wait();
         return [shown, next, never, i.naturalWidth + 'x' + i.naturalHeight].join(' ');",
    );
    let said = w.eval(&format!("JSON.parse({})", crate::json::quote(&urls)));
    let [shown, next, never, size] = said.split(' ').collect::<Vec<_>>()[..] else { panic!("{said}") };
    assert_eq!(size, "2x2");
    let told = told(&w);
    let when = |put: bool, url: &str| told.iter().position(|(p, u)| *p == put && u == url);
    assert!(when(false, shown) > when(true, next), "while the img had it, it stayed: {told:?}");
    assert!(when(true, next).is_some() && when(false, next).is_none(), "the one shown stays: {told:?}");
    assert!(when(false, never) > when(true, never) && when(true, never).is_some(), "one no img ever had goes at once: {told:?}");
}
