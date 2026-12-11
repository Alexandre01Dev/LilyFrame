//! The smallest WebView2 app: one window, a page and its style sheet served by the app (WebResourceRequested), one
//! message each way (WebMessageReceived, PostWebMessageAsJson) and one script run (ExecuteScript). Built against
//! Microsoft's loader, as any WebView2 app is: it runs on Edge's runtime, or on unbound-webview2 when
//! WEBVIEW2_BROWSER_EXECUTABLE_FOLDER names its folder.
//!
//! Prints MINIMAL_* lines with the milliseconds since main; MINIMAL_EXIT=1 ends it once the script answered.
//! MINIMAL_SECOND=1: then the app navigates the web view to a second page (Navigate), whose script goes to a third
//! (`location.href`, a navigation the page starts); MINIMAL_EXIT ends it once the third page said it is there.
//! MINIMAL_URL=<address of the web>: the web view opens that page instead (no filter of the app takes it); MINIMAL_EXIT
//! ends it once it is loaded, and the page's title is printed.

use std::sync::mpsc;
use std::time::Instant;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::{w, Result, HSTRING, PWSTR};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;

const PAGE: &str = r#"<!doctype html>
<html><head><title>minimal</title><link rel="stylesheet" href="style.css"></head>
<body><h1 id="h">WebView2, minimal</h1><p id="p">waiting for the app</p>
<script>
try {
  window.chrome.webview.addEventListener('message', function (e) {
    document.getElementById('p').textContent = 'the app said: ' + e.data.text;
    window.chrome.webview.postMessage({ step: 'got', text: e.data.text });
  });
  window.chrome.webview.postMessage({ step: 'hello', title: document.title });
} catch (e) {
  console.error('minimal page: ' + (e && e.stack || e) + ' window.chrome=' + typeof window.chrome + ' same global=' + (window === globalThis));
}
</script></body></html>"#;

/// The second page: the app navigated to it; it says so, then goes to the third itself.
const PAGE2: &str = r#"<!doctype html>
<html><head><title>second</title><link rel="stylesheet" href="style.css"></head>
<body><h1>second page</h1>
<script>
window.chrome.webview.postMessage({ step: 'second', title: document.title });
setTimeout(function () { location.href = 'three.html'; }, 50);
</script></body></html>"#;

/// The third page, which the second went to.
const PAGE3: &str = r#"<!doctype html>
<html><head><title>third</title></head>
<body><h1>third page</h1>
<script>window.chrome.webview.postMessage({ step: 'third', title: document.title });</script></body></html>"#;

const CSS: &str = "body { font-family: sans-serif; background: #203040; color: #e0f0ff; margin: 24px }\nh1 { color: #9fd }\n";

fn ms(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64() * 1000.0
}

fn win(e: webview2_com::Error) -> windows::core::Error {
    match e {
        webview2_com::Error::WindowsError(e) => e,
        _ => windows::core::Error::from(E_POINTER),
    }
}

unsafe extern "system" fn proc_(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn main() -> Result<()> {
    let t0 = Instant::now();
    let exit = std::env::var_os("MINIMAL_EXIT").is_some_and(|v| v != "0");
    let second = std::env::var_os("MINIMAL_SECOND").is_some_and(|v| v != "0");
    let web_page = std::env::var("MINIMAL_URL").ok().filter(|u| !u.is_empty());
    let web = web_page.is_some();
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };

    let hwnd = unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: module.into(), lpszClassName: w!("minimal webview2"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("minimal webview2"),
            w!("WebView2, minimal"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            720,
            480,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        hwnd
    };

    let environment = {
        let (tx, rx) = mpsc::channel();
        CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
            Box::new(|handler| unsafe { CreateCoreWebView2Environment(&handler).map_err(webview2_com::Error::WindowsError) }),
            Box::new(move |code, environment| {
                code?;
                let _ = tx.send(environment.ok_or_else(|| windows::core::Error::from(E_POINTER)));
                Ok(())
            }),
        )
        .map_err(win)?;
        rx.recv().map_err(|_| windows::core::Error::from(E_POINTER))??
    };
    let version = unsafe {
        let mut v = PWSTR::null();
        environment.BrowserVersionString(&mut v)?;
        take_pwstr(v)
    };
    println!("MINIMAL_ENVIRONMENT {:.1} ms runtime {version}", ms(t0));

    let controller = {
        let (tx, rx) = mpsc::channel();
        let env = environment.clone();
        CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| unsafe { env.CreateCoreWebView2Controller(hwnd, &handler).map_err(webview2_com::Error::WindowsError) }),
            Box::new(move |code, controller| {
                code?;
                let _ = tx.send(controller.ok_or_else(|| windows::core::Error::from(E_POINTER)));
                Ok(())
            }),
        )
        .map_err(win)?;
        rx.recv().map_err(|_| windows::core::Error::from(E_POINTER))??
    };
    println!("MINIMAL_CONTROLLER {:.1} ms", ms(t0));

    let webview = unsafe {
        let mut rect = RECT::default();
        let _ = GetClientRect(hwnd, &mut rect);
        controller.SetBounds(rect)?;
        controller.SetIsVisible(true)?;
        controller.CoreWebView2()?
    };

    let mut token = 0i64;
    unsafe {
        webview.AddWebResourceRequestedFilter(w!("http://app.localhost/*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let env = environment.clone();
        webview.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                let (body, kind) = if uri.ends_with("/style.css") {
                    (CSS, "text/css")
                } else if uri.ends_with("/two.html") {
                    (PAGE2, "text/html; charset=utf-8")
                } else if uri.ends_with("/three.html") {
                    (PAGE3, "text/html; charset=utf-8")
                } else {
                    (PAGE, "text/html; charset=utf-8")
                };
                let stream = SHCreateMemStream(Some(body.as_bytes()));
                let response = env.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), &HSTRING::from(format!("Content-Type: {kind}")))?;
                args.SetResponse(&response)?;
                println!("MINIMAL_SERVED {:.1} ms {uri}", ms(t0));
                Ok(())
            })),
            &mut token,
        )?;

        webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let mut ok = Default::default();
                if let Some(args) = args {
                    args.IsSuccess(&mut ok)?;
                }
                println!("MINIMAL_LOADED {:.1} ms success={}", ms(t0), ok.as_bool());
                Ok(())
            })),
            &mut token,
        )?;

        // (A page of the web: its title, which comes once it is loaded, ends the run.)
        webview.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                let Some(view) = sender else { return Ok(()) };
                let mut title = PWSTR::null();
                view.DocumentTitle(&mut title)?;
                let title = take_pwstr(title);
                if web && !title.is_empty() {
                    println!("MINIMAL_WEB_TITLE {:.1} ms {title}", ms(t0));
                    if exit {
                        PostQuitMessage(0);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;

        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut json = PWSTR::null();
                args.WebMessageAsJson(&mut json)?;
                let json = take_pwstr(json);
                println!("MINIMAL_MESSAGE {:.1} ms {json}", ms(t0));
                if json.contains("\"hello\"") {
                    sender.PostWebMessageAsJson(w!(r#"{"text":"pong"}"#))?;
                } else if json.contains("\"second\"") {
                    println!("MINIMAL_SECOND {:.1} ms", ms(t0));
                } else if json.contains("\"third\"") {
                    println!("MINIMAL_THIRD {:.1} ms", ms(t0));
                    if exit {
                        PostQuitMessage(0);
                    }
                } else if json.contains("\"got\"") {
                    let view = sender.clone();
                    sender.ExecuteScript(
                        w!("document.getElementById('h').textContent + ' / ' + getComputedStyle(document.body).backgroundColor"),
                        &ExecuteScriptCompletedHandler::create(Box::new(move |code, result| {
                            println!("MINIMAL_SCRIPT {:.1} ms {:?} {result}", ms(t0), code);
                            println!("MINIMAL_READY {:.1} ms", ms(t0));
                            if second {
                                view.Navigate(w!("http://app.localhost/two.html"))?;
                            } else if exit {
                                PostQuitMessage(0);
                            }
                            Ok(())
                        })),
                    )?;
                }
                Ok(())
            })),
            &mut token,
        )?;

        match &web_page {
            Some(url) => webview.Navigate(&HSTRING::from(url.as_str()))?,
            None => webview.Navigate(w!("http://app.localhost/"))?,
        }
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = controller.Close();
    }
    Ok(())
}
