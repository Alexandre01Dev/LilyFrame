//! A page of a private window, or one its server sends `no-store`: nothing of it is put away in a file (a process of its
//! own: what is told holds for all of it).

use lilyframe_host::images;

#[test]
fn a_process_told_so_puts_no_picture_away() {
    // (A GIF's head, which says its size.)
    let mut gif = [&b"GIF89a"[..], &[5, 0, 7, 0, 0, 0, 0, 0x2C, 0, 0, 0, 0, 5, 0, 7, 0]].concat();
    gif.resize(1 << 20, 0);
    let kept = |name: &str, no_store: bool| {
        let url = format!("https://rest.test/{name}");
        assert_eq!(images::keep_answered_image(Some(&url), &images::answered_image_key(&url, no_store, "https://p.test"), gif.clone(), no_store, no_store).as_deref(), Ok("[5,7]"));
        url
    };
    let in_memory = |url: &str| images::web_image_bytes(url).unwrap().on_heap();
    // One of an answer that says `no-store`, among others: it alone stays.
    let (plain, secret) = (kept("plain.gif", false), kept("secret.gif", true));
    #[cfg(unix)]
    assert_eq!(images::put_web_images_away(), 1 << 20);
    #[cfg(unix)]
    assert!(!in_memory(&plain));
    assert!(in_memory(&secret));
    // Told so, the process puts nothing away.
    images::never_on_disk();
    let after = kept("after.gif", false);
    assert_eq!(images::put_web_images_away(), 0);
    assert!(in_memory(&after) && images::web_image_bytes(&plain).unwrap().len() == 1 << 20);
}
