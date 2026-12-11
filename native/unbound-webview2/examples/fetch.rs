//! net.rs alone: `fetch <url>...` prints each answer's status, size and time (UNBOUND_WEBVIEW2_HTTP1=1: no HTTP/2).
fn main() {
    for url in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        match EmbeddedBrowserWebView::net::fetch(&url, "GET", &[], &[]) {
            Ok(f) => println!("{url}: {} {} {} bytes, {:.0} ms, ended at {}", f.status, f.reason, f.body.len(), t.elapsed().as_secs_f64() * 1000.0, f.url),
            Err(e) => println!("{url}: {e} after {:.0} ms", t.elapsed().as_secs_f64() * 1000.0),
        }
    }
}
