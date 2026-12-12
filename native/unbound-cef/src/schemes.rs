//! The app's scheme handler factories (`cef_register_scheme_handler_factory`): an address of a scheme, and domain, one
//! was registered for is answered by the app's handler, as CEF's network service asks it, instead of the web. web.rs
//! asks here first for each address it fetches (a page, its files, its requests): the handler's answer comes back as
//! the web's would, its status, headers and bytes. OBS's own factory (`http://absolute/`, its local files) is never
//! asked: those pages are read from disk by FrogLight (browser.rs's `source_of`).
//!
//! The handler is driven as CEF drives it, each of its calls on CEF's IO thread: `create`, then `open` (or the older
//! `process_request`), `get_response_headers`, then `read` (or the older `read_response`) until it says it is done. A
//! call that answers later (its callback) is waited for here, on the asking thread, 30 s at most.

use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::objects::{data_of, object, slot, BASE};
use crate::refcount::{add_ref, has_member, release};
use crate::strings::{self, CefStringUtf16, Pairs};
use crate::vtables;

const N_REQUEST: usize = vtables::REQUEST.len();
const N_RESPONSE: usize = vtables::RESPONSE.len();
const N_CALLBACK: usize = vtables::CALLBACK.len();
const N_READ_CALLBACK: usize = vtables::RESOURCE_READ_CALLBACK.len();
const N_STREAM_READER: usize = vtables::STREAM_READER.len();

/// The longest a handler's callback is waited for.
const WAIT: Duration = Duration::from_secs(30);
/// How much a handler is asked to read at once.
const CHUNK: usize = 64 * 1024;

// ---- the registrations ----

struct Registered {
    scheme: String,
    /// Empty: every domain of the scheme.
    domain: String,
    factory: usize,
}

static FACTORIES: Mutex<Vec<Registered>> = Mutex::new(Vec::new());

fn factories() -> std::sync::MutexGuard<'static, Vec<Registered>> {
    FACTORIES.lock().unwrap_or_else(|e| e.into_inner())
}

/// `factory` answers `scheme_name`'s addresses of `domain_name` (every domain for an empty one); a null factory takes
/// the registration away. The library keeps the reference it is given.
#[no_mangle]
pub unsafe extern "C" fn cef_register_scheme_handler_factory(scheme_name: *const CefStringUtf16, domain_name: *const CefStringUtf16, factory: *mut c_void) -> i32 {
    let scheme = unsafe { strings::to_string(scheme_name) }.to_ascii_lowercase();
    let domain = unsafe { strings::to_string(domain_name) }.to_ascii_lowercase();
    if scheme.is_empty() {
        unsafe { release(factory) };
        return 0;
    }
    crate::process::trace(&format!("scheme handler factory {} for {scheme}://{domain}", if factory.is_null() { "taken away" } else { "registered" }));
    let mut all = factories();
    if let Some(i) = all.iter().position(|r| r.scheme == scheme && r.domain == domain) {
        let old = all.remove(i);
        unsafe { release(old.factory as *mut c_void) };
    }
    if !factory.is_null() {
        all.push(Registered { scheme, domain, factory: factory as usize });
    }
    1
}

#[no_mangle]
pub extern "C" fn cef_clear_scheme_handler_factories() -> i32 {
    let all = std::mem::take(&mut *factories());
    for r in all {
        unsafe { release(r.factory as *mut c_void) };
    }
    1
}

/// The factory for `scheme`'s address on `host` (one registered for that domain before one for every domain), with a
/// reference for the caller.
fn factory_for(scheme: &str, host: &str) -> Option<usize> {
    let all = factories();
    let found = all.iter().find(|r| r.scheme == scheme && r.domain == host).or_else(|| all.iter().find(|r| r.scheme == scheme && r.domain.is_empty()))?;
    unsafe { add_ref(found.factory as *mut c_void) };
    Some(found.factory)
}

/// An app's factory is registered for `url`.
pub fn handles(url: &str) -> bool {
    let Ok(u) = url::Url::parse(url) else { return false };
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let all = factories();
    all.iter().any(|r| r.scheme == u.scheme() && (r.domain.is_empty() || r.domain == host))
}

// ---- the answer ----

/// What the app's handler answered.
#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub url: String,
    pub status: i32,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address the handler sent the request on to (its `redirectUrl`), whose answer is the request's.
    pub redirect: Option<String>,
}

/// `url` asked of the app's handler, for the browser `asker` gives (its `cef_browser_t` and main frame, each with a
/// reference for the factory; none for a request of no browser's). None when no factory is registered for it, or
/// when the one registered declined it (it is then the web's, as in CEF); an error when the handler failed or
/// cancelled.
pub fn answer(url: &str, method: &str, headers: &[(String, String)], asker: Option<&dyn Fn() -> (usize, usize)>) -> Option<Result<Answer, String>> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let factory = factory_for(parsed.scheme(), &host)?;
    let request = new_request(url, method, headers);
    let scheme = parsed.scheme().to_owned();
    let (browser, frame) = asker.map_or((0, 0), |a| a());
    let handler = on_io(move || unsafe { create(factory, browser, frame, &scheme, request) }).unwrap_or(0);
    if handler == 0 {
        unsafe { release(request as *mut c_void) };
        return None;
    }
    let answered = unsafe { drive(handler, request, url) };
    on_io(move || unsafe {
        release(handler as *mut c_void);
        release(request as *mut c_void);
    });
    crate::process::trace(&match &answered {
        Ok(a) => format!("scheme handler: {url}: {} ({} bytes){}", a.status, a.body.len(), a.redirect.as_ref().map(|r| format!(", sent on to {r}")).unwrap_or_default()),
        Err(why) => format!("scheme handler: {url}: {why}"),
    });
    Some(answered)
}

#[cfg(test)]
thread_local! {
    /// A test's handlers are called on its own thread, whatever CEF's state in the other tests.
    static INLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` on CEF's IO thread and waits for it (here, before cef_initialize started CEF's threads).
fn on_io<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    #[cfg(test)]
    let inline = INLINE.with(|i| i.get());
    #[cfg(not(test))]
    let inline = false;
    if inline || !crate::process::running() {
        return Some(f());
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if !crate::process::post_own(crate::process::TID_IO, move || drop(tx.send(f()))) {
        return None;
    }
    rx.recv_timeout(WAIT).ok()
}

/// A member of one of the app's structures, if it has it.
unsafe fn member(at: usize, names: &[&str], name: &str) -> Option<usize> {
    let offset = BASE + 8 * slot(names, name);
    unsafe {
        if at == 0 || !has_member(at as *const c_void, offset, 8) {
            return None;
        }
        let f = ((at + offset) as *const usize).read();
        (f != 0).then_some(f)
    }
}

/// The factory's handler for `request` (0 when it declines); the factory's reference released, the browser's and the
/// frame's given to it.
unsafe fn create(factory: usize, browser: usize, frame: usize, scheme: &str, request: usize) -> usize {
    unsafe {
        let handler = match member(factory, vtables::SCHEME_HANDLER_FACTORY, "create") {
            Some(f) => {
                let f: unsafe extern "system" fn(usize, usize, usize, *const CefStringUtf16, usize) -> usize = std::mem::transmute(f);
                let units: Vec<u16> = scheme.encode_utf16().collect();
                let name = borrowed(&units);
                add_ref(request as *mut c_void);
                f(factory, browser, frame, &name, request)
            }
            None => {
                release(browser as *mut c_void);
                release(frame as *mut c_void);
                0
            }
        };
        release(factory as *mut c_void);
        handler
    }
}

fn borrowed(units: &[u16]) -> CefStringUtf16 {
    CefStringUtf16 { str: units.as_ptr() as *mut u16, length: units.len(), dtor: None }
}

/// The handler's answer: opened, its headers read, its bytes read to their end.
unsafe fn drive(handler: usize, request: usize, url: &str) -> Result<Answer, String> {
    unsafe {
        open(handler, request)?;
        let (mut answer, length) = response_of(handler)?;
        answer.url = url.to_owned();
        if answer.redirect.is_none() {
            answer.body = read_all(handler, length)?;
        }
        Ok(answer)
    }
}

fn cancel(handler: usize) {
    on_io(move || unsafe {
        if let Some(f) = member(handler, vtables::RESOURCE_HANDLER, "cancel") {
            let f: unsafe extern "system" fn(usize) = std::mem::transmute(f);
            f(handler);
        }
    });
}

/// `open`, or `process_request` for a handler of the older API: Ok once the handler goes on.
unsafe fn open(handler: usize, request: usize) -> Result<(), String> {
    let signal = Arc::new(Signal::default());
    let s = signal.clone();
    let (opened, handle) = on_io(move || unsafe {
        let Some(f) = member(handler, vtables::RESOURCE_HANDLER, "open") else { return (0, 0) };
        let f: unsafe extern "system" fn(usize, usize, *mut i32, usize) -> i32 = std::mem::transmute(f);
        let mut handle = 0;
        add_ref(request as *mut c_void);
        let opened = f(handler, request, &mut handle, callback(s));
        (opened, handle)
    })
    .ok_or("the IO thread did not answer")?;
    match (opened, handle) {
        (1, 1) => Ok(()),
        (1, _) => go_on(&signal, handler),
        (_, 1) => Err("the app's handler cancelled the request".into()),
        _ => {
            // (open said neither: the handler is of the older API.)
            let s = signal.clone();
            let processing = on_io(move || unsafe {
                let Some(f) = member(handler, vtables::RESOURCE_HANDLER, "process_request") else { return 0 };
                let f: unsafe extern "system" fn(usize, usize, usize) -> i32 = std::mem::transmute(f);
                add_ref(request as *mut c_void);
                f(handler, request, callback(s))
            });
            match processing {
                Some(1) => go_on(&signal, handler),
                _ => Err("the app's handler did not take the request".into()),
            }
        }
    }
}

/// The handler's callback waited for: Ok when it said go on.
fn go_on(signal: &Signal, handler: usize) -> Result<(), String> {
    match signal.wait() {
        Some(1) => Ok(()),
        Some(_) => Err("the app's handler cancelled the request".into()),
        None => {
            cancel(handler);
            Err(format!("the app's handler did not go on within {} s", WAIT.as_secs()))
        }
    }
}

/// `get_response_headers`: the answer's status and headers, and how long its body is said to be (-1: unknown).
unsafe fn response_of(handler: usize) -> Result<(Answer, i64), String> {
    let response = new_response();
    let (length, redirect) = on_io(move || unsafe {
        let mut length: i64 = -1;
        let mut redirect = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
        if let Some(f) = member(handler, vtables::RESOURCE_HANDLER, "get_response_headers") {
            let f: unsafe extern "system" fn(usize, usize, *mut i64, *mut CefStringUtf16) = std::mem::transmute(f);
            add_ref(response as *mut c_void);
            f(handler, response, &mut length, &mut redirect);
        }
        let to = strings::to_string(&redirect);
        if let Some(dtor) = redirect.dtor {
            dtor(redirect.str);
        }
        (length, to)
    })
    .ok_or("the IO thread did not answer")?;
    let r = unsafe { response_data(response as *mut c_void) }.lock().unwrap_or_else(|e| e.into_inner()).clone();
    unsafe { release(response as *mut c_void) };
    if r.error != 0 {
        return Err(format!("the app's handler answered error {}", r.error));
    }
    let mut headers = r.headers;
    if !r.mime.is_empty() && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
        let charset = if r.charset.is_empty() { String::new() } else { format!("; charset={}", r.charset) };
        headers.push(("Content-Type".into(), format!("{}{charset}", r.mime)));
    }
    let redirect = (!redirect.is_empty()).then_some(redirect);
    // (A handler that sets no status answers 200, as CEF takes it.)
    let status = match (r.status, &redirect) {
        (0, Some(_)) => 302,
        (0, None) => 200,
        (s, _) => s,
    };
    let reason = if r.status_text.is_empty() { reason_of(status).into() } else { r.status_text };
    Ok((Answer { url: String::new(), status, reason, headers, body: Vec::new(), redirect }, length))
}

fn reason_of(status: i32) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "",
    }
}

/// The handler's bytes, `read` (or `read_response`, the older API) until it says they are all there or `length` came.
unsafe fn read_all(handler: usize, length: i64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    // (The handler may write in the buffer after a timeout: it is let go only once it said it was done.)
    let buffer: &'static mut [u8] = Box::leak(vec![0u8; CHUNK].into_boxed_slice());
    let at = buffer.as_mut_ptr() as usize;
    let mut older = false;
    let result = loop {
        if length >= 0 && body.len() as i64 >= length {
            break Ok(());
        }
        let signal = Arc::new(Signal::default());
        let s = signal.clone();
        let read = on_io(move || unsafe {
            let mut n = 0;
            let name = if older { "read_response" } else { "read" };
            let Some(f) = member(handler, vtables::RESOURCE_HANDLER, name) else { return (0, -2) };
            let f: unsafe extern "system" fn(usize, usize, i32, *mut i32, usize) -> i32 = std::mem::transmute(f);
            let cb = if older { callback(s) } else { read_callback(s) };
            let more = f(handler, at, CHUNK as i32, &mut n, cb);
            (more, n)
        });
        let Some((more, n)) = read else { break Err("the IO thread did not answer".into()) };
        match (more, n) {
            (1, n) if n > 0 => body.extend_from_slice(&buffer[..n as usize]),
            (1, _) => match signal.wait() {
                // (read's callback says how much it wrote; read_response's says to ask again.)
                Some(n) if !older && n > 0 => body.extend_from_slice(&buffer[..n as usize]),
                Some(1) if older => {}
                Some(0) if !older => break Ok(()),
                Some(n) => break Err(format!("the app's handler failed to read ({n})")),
                None => {
                    cancel(handler);
                    // (Its buffer stays the handler's: it may still write in it.)
                    return Err(format!("the app's handler gave no bytes within {} s", WAIT.as_secs()));
                }
            },
            (_, 0) => break Ok(()),
            // (read is not implemented: the handler is of the older API.)
            (_, -2) if !older && body.is_empty() => older = true,
            (_, n) => break Err(format!("the app's handler failed to read ({n})")),
        }
    };
    drop(unsafe { Box::from_raw(buffer as *mut [u8]) });
    result.map(|()| body)
}

// ---- the callbacks ----

/// What a callback said: Some(1) go on (cef_callback_t's cont), Some(-1) cancel, a read's count (its cont).
#[derive(Default)]
struct Signal {
    said: Mutex<Option<i32>>,
    done: Condvar,
}

impl Signal {
    fn set(&self, v: i32) {
        *self.said.lock().unwrap_or_else(|e| e.into_inner()) = Some(v);
        self.done.notify_all();
    }

    fn wait(&self) -> Option<i32> {
        let said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        let (said, _) = self.done.wait_timeout_while(said, WAIT, |s| s.is_none()).unwrap_or_else(|e| e.into_inner());
        *said
    }
}

fn callback(signal: Arc<Signal>) -> usize {
    unsafe extern "system" fn cont(at: *mut c_void) {
        unsafe { data_of::<N_CALLBACK, Arc<Signal>>(at) }.set(1);
    }
    unsafe extern "system" fn cancel(at: *mut c_void) {
        unsafe { data_of::<N_CALLBACK, Arc<Signal>>(at) }.set(-1);
    }
    object::<N_CALLBACK, Arc<Signal>>(vtables::CALLBACK, vtables::CALLBACK_FLOAT, signal, &[
        ("cont", cont as *const () as usize),
        ("cancel", cancel as *const () as usize),
    ])
}

fn read_callback(signal: Arc<Signal>) -> usize {
    unsafe extern "system" fn cont(at: *mut c_void, bytes_read: i32) {
        unsafe { data_of::<N_READ_CALLBACK, Arc<Signal>>(at) }.set(bytes_read);
    }
    object::<N_READ_CALLBACK, Arc<Signal>>(vtables::RESOURCE_READ_CALLBACK, vtables::RESOURCE_READ_CALLBACK_FLOAT, signal, &[(
        "cont",
        cont as *const () as usize,
    )])
}

// ---- headers, as a request's and a response's ----

fn header_map_into(headers: &[(String, String)], map: *mut Pairs) {
    for (k, v) in headers {
        let (k, v): (Vec<u16>, Vec<u16>) = (k.encode_utf16().collect(), v.encode_utf16().collect());
        unsafe { strings::cef_string_multimap_append(map, &borrowed(&k), &borrowed(&v)) };
    }
}

fn header_map_from(map: *mut Pairs) -> Vec<(String, String)> {
    match unsafe { (map as *const Pairs).as_ref() } {
        Some(pairs) => pairs.iter().map(|(k, v)| (String::from_utf16_lossy(k), String::from_utf16_lossy(v))).collect(),
        None => Vec::new(),
    }
}

fn header_named<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

fn set_header(headers: &mut Vec<(String, String)>, name: String, value: String, overwrite: bool) {
    match headers.iter().position(|(k, _)| k.eq_ignore_ascii_case(&name)) {
        Some(i) if overwrite => headers[i].1 = value,
        Some(_) => {}
        None => headers.push((name, value)),
    }
}

// ---- cef_request_t ----

#[derive(Clone, Debug, Default)]
struct RequestData {
    url: String,
    method: String,
    referrer: String,
    referrer_policy: i32,
    headers: Vec<(String, String)>,
    flags: i32,
    first_party: String,
    identifier: u64,
}

type Request = Mutex<RequestData>;

unsafe fn request_data<'a>(at: *mut c_void) -> std::sync::MutexGuard<'a, RequestData> {
    unsafe { data_of::<N_REQUEST, Request>(at) }.lock().unwrap_or_else(|e| e.into_inner())
}

static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn new_request(url: &str, method: &str, headers: &[(String, String)]) -> usize {
    let data = RequestData {
        url: url.to_owned(),
        method: if method.is_empty() { "GET".into() } else { method.to_ascii_uppercase() },
        headers: headers.to_vec(),
        identifier: NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ..Default::default()
    };
    request(data)
}

fn request(data: RequestData) -> usize {
    unsafe extern "system" fn get_url(at: *mut c_void) -> *mut CefStringUtf16 {
        strings::userfree(&unsafe { request_data(at) }.url)
    }
    unsafe extern "system" fn set_url(at: *mut c_void, url: *const CefStringUtf16) {
        unsafe { request_data(at).url = strings::to_string(url) };
    }
    unsafe extern "system" fn get_method(at: *mut c_void) -> *mut CefStringUtf16 {
        strings::userfree(&unsafe { request_data(at) }.method)
    }
    unsafe extern "system" fn set_method(at: *mut c_void, method: *const CefStringUtf16) {
        unsafe { request_data(at).method = strings::to_string(method) };
    }
    unsafe extern "system" fn set_referrer(at: *mut c_void, url: *const CefStringUtf16, policy: i32) {
        unsafe {
            let mut r = request_data(at);
            r.referrer = strings::to_string(url);
            r.referrer_policy = policy;
        }
    }
    unsafe extern "system" fn get_referrer_url(at: *mut c_void) -> *mut CefStringUtf16 {
        strings::userfree(&unsafe { request_data(at) }.referrer)
    }
    unsafe extern "system" fn get_referrer_policy(at: *mut c_void) -> i32 {
        unsafe { request_data(at) }.referrer_policy
    }
    unsafe extern "system" fn set_post_data(_: *mut c_void, post_data: *mut c_void) {
        unsafe { release(post_data) };
    }
    unsafe extern "system" fn get_header_map(at: *mut c_void, map: *mut Pairs) {
        header_map_into(&unsafe { request_data(at) }.headers, map);
    }
    unsafe extern "system" fn set_header_map(at: *mut c_void, map: *mut Pairs) {
        unsafe { request_data(at).headers = header_map_from(map) };
    }
    unsafe extern "system" fn get_header_by_name(at: *mut c_void, name: *const CefStringUtf16) -> *mut CefStringUtf16 {
        let name = unsafe { strings::to_string(name) };
        strings::userfree(header_named(&unsafe { request_data(at) }.headers, &name).unwrap_or(""))
    }
    unsafe extern "system" fn set_header_by_name(at: *mut c_void, name: *const CefStringUtf16, value: *const CefStringUtf16, overwrite: i32) {
        unsafe { set_header(&mut request_data(at).headers, strings::to_string(name), strings::to_string(value), overwrite != 0) };
    }
    unsafe extern "system" fn set(at: *mut c_void, url: *const CefStringUtf16, method: *const CefStringUtf16, post_data: *mut c_void, map: *mut Pairs) {
        unsafe {
            let mut r = request_data(at);
            r.url = strings::to_string(url);
            r.method = strings::to_string(method);
            r.headers = header_map_from(map);
            release(post_data);
        }
    }
    unsafe extern "system" fn get_flags(at: *mut c_void) -> i32 {
        unsafe { request_data(at) }.flags
    }
    unsafe extern "system" fn set_flags(at: *mut c_void, flags: i32) {
        unsafe { request_data(at).flags = flags };
    }
    unsafe extern "system" fn get_first_party_for_cookies(at: *mut c_void) -> *mut CefStringUtf16 {
        strings::userfree(&unsafe { request_data(at) }.first_party)
    }
    unsafe extern "system" fn set_first_party_for_cookies(at: *mut c_void, url: *const CefStringUtf16) {
        unsafe { request_data(at).first_party = strings::to_string(url) };
    }
    unsafe extern "system" fn get_identifier(at: *mut c_void) -> u64 {
        unsafe { request_data(at) }.identifier
    }
    object::<N_REQUEST, Request>(vtables::REQUEST, vtables::REQUEST_FLOAT, Mutex::new(data), &[
        ("get_url", get_url as *const () as usize),
        ("set_url", set_url as *const () as usize),
        ("get_method", get_method as *const () as usize),
        ("set_method", set_method as *const () as usize),
        ("set_referrer", set_referrer as *const () as usize),
        ("get_referrer_url", get_referrer_url as *const () as usize),
        ("get_referrer_policy", get_referrer_policy as *const () as usize),
        ("set_post_data", set_post_data as *const () as usize),
        ("get_header_map", get_header_map as *const () as usize),
        ("set_header_map", set_header_map as *const () as usize),
        ("get_header_by_name", get_header_by_name as *const () as usize),
        ("set_header_by_name", set_header_by_name as *const () as usize),
        ("set", set as *const () as usize),
        ("get_flags", get_flags as *const () as usize),
        ("set_flags", set_flags as *const () as usize),
        ("get_first_party_for_cookies", get_first_party_for_cookies as *const () as usize),
        ("set_first_party_for_cookies", set_first_party_for_cookies as *const () as usize),
        ("get_identifier", get_identifier as *const () as usize),
    ])
}

#[no_mangle]
pub extern "C" fn cef_request_create() -> usize {
    request(RequestData { method: "GET".into(), identifier: NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed), ..Default::default() })
}

// ---- cef_response_t ----

#[derive(Clone, Debug, Default)]
struct ResponseData {
    error: i32,
    status: i32,
    status_text: String,
    mime: String,
    charset: String,
    headers: Vec<(String, String)>,
    url: String,
}

type Response = Mutex<ResponseData>;

unsafe fn response_data<'a>(at: *mut c_void) -> &'a Response {
    unsafe { data_of::<N_RESPONSE, Response>(at) }
}

fn with_response<R>(at: *mut c_void, f: impl FnOnce(&mut ResponseData) -> R) -> R {
    f(&mut unsafe { response_data(at) }.lock().unwrap_or_else(|e| e.into_inner()))
}

fn new_response() -> usize {
    unsafe extern "system" fn get_error(at: *mut c_void) -> i32 {
        with_response(at, |r| r.error)
    }
    unsafe extern "system" fn set_error(at: *mut c_void, error: i32) {
        with_response(at, |r| r.error = error);
    }
    unsafe extern "system" fn get_status(at: *mut c_void) -> i32 {
        with_response(at, |r| r.status)
    }
    unsafe extern "system" fn set_status(at: *mut c_void, status: i32) {
        with_response(at, |r| r.status = status);
    }
    unsafe extern "system" fn get_status_text(at: *mut c_void) -> *mut CefStringUtf16 {
        with_response(at, |r| strings::userfree(&r.status_text))
    }
    unsafe extern "system" fn set_status_text(at: *mut c_void, text: *const CefStringUtf16) {
        let text = unsafe { strings::to_string(text) };
        with_response(at, |r| r.status_text = text);
    }
    unsafe extern "system" fn get_mime_type(at: *mut c_void) -> *mut CefStringUtf16 {
        with_response(at, |r| strings::userfree(&r.mime))
    }
    unsafe extern "system" fn set_mime_type(at: *mut c_void, mime: *const CefStringUtf16) {
        let mime = unsafe { strings::to_string(mime) };
        with_response(at, |r| r.mime = mime);
    }
    unsafe extern "system" fn get_charset(at: *mut c_void) -> *mut CefStringUtf16 {
        with_response(at, |r| strings::userfree(&r.charset))
    }
    unsafe extern "system" fn set_charset(at: *mut c_void, charset: *const CefStringUtf16) {
        let charset = unsafe { strings::to_string(charset) };
        with_response(at, |r| r.charset = charset);
    }
    unsafe extern "system" fn get_header_by_name(at: *mut c_void, name: *const CefStringUtf16) -> *mut CefStringUtf16 {
        let name = unsafe { strings::to_string(name) };
        with_response(at, |r| strings::userfree(header_named(&r.headers, &name).unwrap_or("")))
    }
    unsafe extern "system" fn set_header_by_name(at: *mut c_void, name: *const CefStringUtf16, value: *const CefStringUtf16, overwrite: i32) {
        let (name, value) = unsafe { (strings::to_string(name), strings::to_string(value)) };
        with_response(at, |r| set_header(&mut r.headers, name, value, overwrite != 0));
    }
    unsafe extern "system" fn get_header_map(at: *mut c_void, map: *mut Pairs) {
        with_response(at, |r| header_map_into(&r.headers, map));
    }
    unsafe extern "system" fn set_header_map(at: *mut c_void, map: *mut Pairs) {
        let headers = header_map_from(map);
        with_response(at, |r| r.headers = headers);
    }
    unsafe extern "system" fn get_url(at: *mut c_void) -> *mut CefStringUtf16 {
        with_response(at, |r| strings::userfree(&r.url))
    }
    unsafe extern "system" fn set_url(at: *mut c_void, url: *const CefStringUtf16) {
        let url = unsafe { strings::to_string(url) };
        with_response(at, |r| r.url = url);
    }
    object::<N_RESPONSE, Response>(vtables::RESPONSE, vtables::RESPONSE_FLOAT, Mutex::new(ResponseData::default()), &[
        ("get_error", get_error as *const () as usize),
        ("set_error", set_error as *const () as usize),
        ("get_status", get_status as *const () as usize),
        ("set_status", set_status as *const () as usize),
        ("get_status_text", get_status_text as *const () as usize),
        ("set_status_text", set_status_text as *const () as usize),
        ("get_mime_type", get_mime_type as *const () as usize),
        ("set_mime_type", set_mime_type as *const () as usize),
        ("get_charset", get_charset as *const () as usize),
        ("set_charset", set_charset as *const () as usize),
        ("get_header_by_name", get_header_by_name as *const () as usize),
        ("set_header_by_name", set_header_by_name as *const () as usize),
        ("get_header_map", get_header_map as *const () as usize),
        ("set_header_map", set_header_map as *const () as usize),
        ("get_url", get_url as *const () as usize),
        ("set_url", set_url as *const () as usize),
    ])
}

#[no_mangle]
pub extern "C" fn cef_response_create() -> usize {
    new_response()
}

// ---- cef_stream_reader_t ----

/// A file read as a stream (`cef_stream_reader_create_for_file`): OBS's scheme handler serves its local files with
/// one, through the wrapper's CefStreamResourceHandler.
type Stream = Mutex<std::fs::File>;

fn with_stream<R>(at: *mut c_void, f: impl FnOnce(&mut std::fs::File) -> R) -> R {
    f(&mut unsafe { data_of::<N_STREAM_READER, Stream>(at) }.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A reader of the file at `path`, or 0 when it cannot be opened.
pub fn file_reader(path: &str) -> usize {
    use std::io::{Read, Seek, SeekFrom};
    unsafe extern "system" fn read(at: *mut c_void, ptr: *mut u8, size: usize, n: usize) -> usize {
        let Some(len) = size.checked_mul(n).filter(|l| *l > 0 && !ptr.is_null()) else { return 0 };
        let out = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        let mut done = 0;
        with_stream(at, |f| {
            while done < len {
                match f.read(&mut out[done..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => done += k,
                }
            }
        });
        // (Whole items, as fread counts them.)
        done / size
    }
    unsafe extern "system" fn seek(at: *mut c_void, offset: i64, whence: i32) -> i32 {
        let to = match whence {
            0 => SeekFrom::Start(offset.max(0) as u64),
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => return -1,
        };
        with_stream(at, |f| if f.seek(to).is_ok() { 0 } else { -1 })
    }
    unsafe extern "system" fn tell(at: *mut c_void) -> i64 {
        with_stream(at, |f| f.stream_position().map_or(-1, |p| p as i64))
    }
    unsafe extern "system" fn eof(at: *mut c_void) -> i32 {
        with_stream(at, |f| {
            let at = f.stream_position().unwrap_or(0);
            let len = f.metadata().map_or(0, |m| m.len());
            (at >= len) as i32
        })
    }
    unsafe extern "system" fn may_block(_: *mut c_void) -> i32 {
        1
    }
    let Ok(file) = std::fs::File::open(path) else { return 0 };
    object::<N_STREAM_READER, Stream>(vtables::STREAM_READER, vtables::STREAM_READER_FLOAT, Mutex::new(file), &[
        ("read", read as *const () as usize),
        ("seek", seek as *const () as usize),
        ("tell", tell as *const () as usize),
        ("eof", eof as *const () as usize),
        ("may_block", may_block as *const () as usize),
    ])
}

#[no_mangle]
pub unsafe extern "C" fn cef_stream_reader_create_for_file(file_name: *const CefStringUtf16) -> usize {
    let path = unsafe { strings::to_string(file_name) };
    let reader = file_reader(&path);
    if reader == 0 {
        crate::process::trace(&format!("cef_stream_reader_create_for_file: {path} cannot be read"));
    }
    reader
}

#[cfg(test)]
mod tests {
    use super::*;

    const N_FACTORY: usize = vtables::SCHEME_HANDLER_FACTORY.len();
    const N_HANDLER: usize = vtables::RESOURCE_HANDLER.len();

    /// How a test handler answers: its body, whether it opens later (from another thread), whether it is of the older
    /// API (process_request, read_response), the address it sends the request on to.
    #[derive(Clone, Default)]
    struct Plan {
        body: &'static [u8],
        later: bool,
        older: bool,
        redirect: Option<&'static str>,
        status: i32,
    }

    struct Handler {
        plan: Plan,
        at: Mutex<usize>,
        url: Mutex<String>,
    }

    unsafe fn handler_of<'a>(at: *mut c_void) -> &'a Handler {
        unsafe { data_of::<N_HANDLER, Handler>(at) }
    }

    unsafe fn call0(cb: usize, names: &[&str], name: &str) {
        unsafe {
            let f: unsafe extern "system" fn(usize) = std::mem::transmute(member(cb, names, name).unwrap());
            f(cb);
            release(cb as *mut c_void);
        }
    }

    unsafe extern "system" fn h_open(at: *mut c_void, request: usize, handle: *mut i32, cb: usize) -> i32 {
        unsafe {
            let h = handler_of(at);
            *h.url.lock().unwrap() = request_data(request as *mut c_void).url.clone();
            release(request as *mut c_void);
            if h.plan.older {
                release(cb as *mut c_void);
                *handle = 0;
                return 0;
            }
            if h.plan.later {
                *handle = 0;
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(30));
                    call0(cb, vtables::CALLBACK, "cont");
                });
                return 1;
            }
            release(cb as *mut c_void);
            *handle = 1;
            1
        }
    }

    unsafe extern "system" fn h_process_request(_: *mut c_void, request: usize, cb: usize) -> i32 {
        unsafe {
            release(request as *mut c_void);
            call0(cb, vtables::CALLBACK, "cont");
        }
        1
    }

    unsafe extern "system" fn h_headers(at: *mut c_void, response: usize, length: *mut i64, redirect: *mut CefStringUtf16) {
        unsafe {
            let h = handler_of(at);
            let r = response as *mut c_void;
            with_response(r, |r| {
                r.status = h.plan.status;
                r.mime = "text/html".into();
                r.headers.push(("X-Test".into(), "1".into()));
            });
            *length = h.plan.body.len() as i64;
            if let Some(to) = h.plan.redirect {
                let units: Vec<u16> = to.encode_utf16().collect();
                strings::put16(redirect, &units);
            }
            release(r);
        }
    }

    /// Reads the plan's body 5 bytes at a time; the second read of each pair answers later through its callback.
    unsafe extern "system" fn h_read(at: *mut c_void, out: *mut u8, _cap: i32, n: *mut i32, cb: usize) -> i32 {
        unsafe {
            let h = handler_of(at);
            if h.plan.older {
                release(cb as *mut c_void);
                *n = -2;
                return 0;
            }
            let mut done = h.at.lock().unwrap();
            let rest = &h.plan.body[*done..];
            if rest.is_empty() {
                release(cb as *mut c_void);
                *n = 0;
                return 0;
            }
            let take = rest.len().min(5);
            std::ptr::copy_nonoverlapping(rest.as_ptr(), out, take);
            *done += take;
            if *done % 10 == 0 {
                *n = 0;
                let cb = cb;
                std::thread::spawn(move || {
                    let f: unsafe extern "system" fn(usize, i32) = std::mem::transmute(member(cb, vtables::RESOURCE_READ_CALLBACK, "cont").unwrap());
                    f(cb, take as i32);
                    release(cb as *mut c_void);
                });
                return 1;
            }
            release(cb as *mut c_void);
            *n = take as i32;
            1
        }
    }

    unsafe extern "system" fn h_read_response(at: *mut c_void, out: *mut u8, _cap: i32, n: *mut i32, cb: usize) -> i32 {
        unsafe {
            release(cb as *mut c_void);
            let h = handler_of(at);
            let mut done = h.at.lock().unwrap();
            let rest = &h.plan.body[*done..];
            if rest.is_empty() {
                *n = 0;
                return 0;
            }
            std::ptr::copy_nonoverlapping(rest.as_ptr(), out, rest.len());
            *done += rest.len();
            *n = rest.len() as i32;
            1
        }
    }

    fn handler(plan: Plan) -> usize {
        object::<N_HANDLER, Handler>(vtables::RESOURCE_HANDLER, vtables::RESOURCE_HANDLER_FLOAT, Handler { plan, at: Mutex::new(0), url: Mutex::new(String::new()) }, &[
            ("open", h_open as *const () as usize),
            ("process_request", h_process_request as *const () as usize),
            ("get_response_headers", h_headers as *const () as usize),
            ("read", h_read as *const () as usize),
            ("read_response", h_read_response as *const () as usize),
        ])
    }

    /// A factory making a handler of its plan; none (it declines) for addresses ending in `/declined`.
    unsafe extern "system" fn f_create(at: *mut c_void, _browser: usize, _frame: usize, _scheme: *const CefStringUtf16, request: usize) -> usize {
        unsafe {
            let url = request_data(request as *mut c_void).url.clone();
            release(request as *mut c_void);
            if url.ends_with("/declined") {
                return 0;
            }
            handler(data_of::<N_FACTORY, Plan>(at).clone())
        }
    }

    fn register(scheme: &str, domain: &str, plan: Plan) {
        let factory = object::<N_FACTORY, Plan>(vtables::SCHEME_HANDLER_FACTORY, vtables::SCHEME_HANDLER_FACTORY_FLOAT, plan, &[("create", f_create as *const () as usize)]);
        let (s, d): (Vec<u16>, Vec<u16>) = (scheme.encode_utf16().collect(), domain.encode_utf16().collect());
        assert_eq!(unsafe { cef_register_scheme_handler_factory(&borrowed(&s), &borrowed(&d), factory as *mut c_void) }, 1);
    }

    static SERIAL: Mutex<()> = Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        INLINE.with(|i| i.set(true));
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn an_address_of_the_app_s_scheme_is_answered_by_its_handler() {
        let _serial = serial();
        cef_clear_scheme_handler_factories();
        register("app", "site", Plan { body: b"<p>hello from the app</p>", status: 0, ..Default::default() });
        register("later", "", Plan { body: b"later bytes", later: true, status: 201, ..Default::default() });
        register("old", "", Plan { body: b"older api", older: true, status: 200, ..Default::default() });

        let a = answer("app://site/index.html", "get", &[("Accept".into(), "*/*".into())], None).unwrap().unwrap();
        assert_eq!((a.status, a.reason.as_str(), a.body.as_slice()), (200, "OK", &b"<p>hello from the app</p>"[..]));
        assert!(a.headers.contains(&("Content-Type".into(), "text/html".into())) && a.headers.contains(&("X-Test".into(), "1".into())));
        assert_eq!(a.url, "app://site/index.html");

        let a = answer("later://any/x", "GET", &[], None).unwrap().unwrap();
        assert_eq!((a.status, a.body.as_slice()), (201, &b"later bytes"[..]), "opened later, read in part later");
        let a = answer("old://any/y", "GET", &[], None).unwrap().unwrap();
        assert_eq!(a.body, b"older api", "process_request and read_response");

        assert!(answer("app://other/index.html", "GET", &[], None).is_none(), "another domain is not the factory's");
        assert!(answer("app://site/declined", "GET", &[], None).is_none(), "a factory that makes no handler leaves it to the web");
        assert!(answer("https://example.com/", "GET", &[], None).is_none());
        assert!(handles("APP://site/a") && handles("later://x/") && !handles("app://else/"));
        cef_clear_scheme_handler_factories();
        assert!(answer("app://site/index.html", "GET", &[], None).is_none());
    }

    #[test]
    fn a_handler_s_redirect_is_said() {
        let _serial = serial();
        cef_clear_scheme_handler_factories();
        register("hop", "", Plan { redirect: Some("https://example.com/next"), ..Default::default() });
        let a = answer("hop://a/", "GET", &[], None).unwrap().unwrap();
        assert_eq!((a.status, a.redirect.as_deref()), (302, Some("https://example.com/next")));
        assert!(a.body.is_empty());
        cef_clear_scheme_handler_factories();
    }

    #[test]
    fn a_file_is_read_as_a_stream() {
        let path = std::env::temp_dir().join(format!("unbound-cef-stream-{}.txt", std::process::id()));
        std::fs::write(&path, b"0123456789").unwrap();
        let r = file_reader(path.to_str().unwrap());
        assert_ne!(r, 0);
        unsafe {
            let read: unsafe extern "system" fn(usize, *mut u8, usize, usize) -> usize = std::mem::transmute(member(r, vtables::STREAM_READER, "read").unwrap());
            let seek: unsafe extern "system" fn(usize, i64, i32) -> i32 = std::mem::transmute(member(r, vtables::STREAM_READER, "seek").unwrap());
            let tell: unsafe extern "system" fn(usize) -> i64 = std::mem::transmute(member(r, vtables::STREAM_READER, "tell").unwrap());
            let eof: unsafe extern "system" fn(usize) -> i32 = std::mem::transmute(member(r, vtables::STREAM_READER, "eof").unwrap());
            let mut buf = [0u8; 4];
            assert_eq!(read(r, buf.as_mut_ptr(), 1, 4), 4);
            assert_eq!(&buf, b"0123");
            assert_eq!((tell(r), eof(r)), (4, 0));
            assert_eq!(seek(r, -2, 2), 0);
            assert_eq!(read(r, buf.as_mut_ptr(), 1, 4), 2, "two bytes were left");
            assert_eq!(&buf[..2], b"89");
            assert_eq!(eof(r), 1);
            release(r as *mut c_void);
        }
        assert_eq!(file_reader("Z:/no/such/file"), 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_request_and_a_response_keep_what_they_are_given() {
        let r = new_request("app://site/", "post", &[("A".into(), "1".into())]);
        let at = r as *mut c_void;
        unsafe {
            let map = strings::cef_string_multimap_alloc();
            let get: unsafe extern "system" fn(*mut c_void, *mut Pairs) = std::mem::transmute(member(r, vtables::REQUEST, "get_header_map").unwrap());
            get(at, map);
            assert_eq!(header_map_from(map), vec![("A".to_owned(), "1".to_owned())]);
            strings::cef_string_multimap_free(map);
            assert_eq!(request_data(at).method, "POST");
            release(at);
        }
        let response = cef_response_create();
        with_response(response as *mut c_void, |r| set_header(&mut r.headers, "Cache-Control".into(), "no-store".into(), true));
        with_response(response as *mut c_void, |r| set_header(&mut r.headers, "cache-control".into(), "max-age=1".into(), false));
        assert_eq!(with_response(response as *mut c_void, |r| r.headers.clone()), vec![("Cache-Control".to_owned(), "no-store".to_owned())]);
        unsafe { release(response as *mut c_void) };
    }
}
