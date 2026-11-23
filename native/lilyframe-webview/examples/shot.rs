//! The native web view end to end, off screen, without any host: a page loaded, its picture saved as a BMP, then the
//! life cycle's commands (suspend, resume, unload) with the browser's memory measured after each.
//!   cargo run --release --example shot -- <page file or address> <out.bmp> [width height scale]
//! WebView2Loader.dll must be beside the example (target\release\examples) or on PATH.

use lilyframe_webview::*;
use std::ffi::CString;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let page = args.get(1).cloned().unwrap_or_else(|| "about:blank".into());
    let out = args.get(2).cloned().unwrap_or_else(|| "shot.bmp".into());
    let width: i32 = args.get(3).and_then(|a| a.parse().ok()).unwrap_or(800);
    let height: i32 = args.get(4).and_then(|a| a.parse().ok()).unwrap_or(600);
    let scale: f32 = args.get(5).and_then(|a| a.parse().ok()).unwrap_or(1.0);
    println!("process {}; browser memory before any view: {}", std::process::id(), memory());
    unsafe {
        let reason = lfwv_unavailable(std::ptr::null_mut());
        if !reason.is_null() {
            println!("unavailable: {}", std::ffi::CStr::from_ptr(reason).to_string_lossy());
            std::process::exit(2);
        }
        let started = Instant::now();
        let view = lfwv_view_new(std::ptr::null());
        lfwv_view_resize(view, width, height, scale);
        let is_file = std::path::Path::new(&page).exists();
        let text = CString::new(if is_file { std::path::absolute(&page).unwrap().to_string_lossy().into_owned() } else { page.clone() }).unwrap();
        let source = LfwvSource {
            abi: LFWV_ABI_VERSION,
            no_scrolling: 0,
            transparent: 0,
            reserved: 0,
            url: if is_file { std::ptr::null() } else { text.as_ptr() },
            file: if is_file { text.as_ptr() } else { std::ptr::null() },
            html: std::ptr::null(),
            base_directory: std::ptr::null(),
            root: std::ptr::null(),
        };
        lfwv_view_load(view, &source);
        let mut rgba = vec![0u8; (width as f32 * scale * height as f32 * scale * 4.0) as usize + 4096];
        let (mut w, mut h) = (0, 0);
        let mut loaded_at: Option<Instant> = None;
        let mut first_frame: Option<Duration> = None;
        let mut frames = 0;
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            pump(view, &mut loaded_at);
            match lfwv_view_frame(view, rgba.as_mut_ptr(), rgba.len(), &mut w, &mut h) {
                1 => {
                    frames += 1;
                    first_frame.get_or_insert(started.elapsed());
                }
                -1 => rgba.resize((w * h * 4) as usize, 0),
                _ => {}
            }
            if loaded_at.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) && frames > 0 && lfwv_view_animating(view) == 0 {
                break;
            }
            let error = lfwv_view_error(view, std::ptr::null_mut());
            if !error.is_null() {
                println!("error: {}", std::ffi::CStr::from_ptr(error).to_string_lossy());
                std::process::exit(1);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (mut sx, mut sy) = (0.0, 0.0);
        lfwv_view_scroll(view, &mut sx, &mut sy);
        println!("{frames} pictures, the first after {:?}, {w} x {h}, scroll {sx},{sy}", first_frame.unwrap_or_default());
        write_bmp(&out, &rgba, w as usize, h as usize);
        println!("saved {out}; browser memory shown: {}", memory());
        // A script and its result.
        let script = CString::new("document.title + ' / ' + location.href").unwrap();
        lfwv_view_execute(view, 7, script.as_ptr());
        wait_for(view, LFWV_EVENT_SCRIPT, Duration::from_secs(5));
        // Asleep.
        lfwv_view_suspend(view);
        wait_for(view, LFWV_EVENT_SUSPENDED, Duration::from_secs(10));
        std::thread::sleep(Duration::from_secs(3));
        println!("browser memory suspended: {}", memory());
        lfwv_view_resume(view);
        std::thread::sleep(Duration::from_secs(1));
        // Gone.
        lfwv_view_free(view);
        let gone = Instant::now();
        while gone.elapsed() < Duration::from_secs(10) && memory().starts_with("0 processes") == false {
            std::thread::sleep(Duration::from_millis(250));
        }
        println!("browser memory unloaded ({:.1} s after): {}", gone.elapsed().as_secs_f64(), memory());
    }
}

unsafe fn pump(view: *mut view::View, loaded_at: &mut Option<Instant>) -> Option<u32> {
    let mut event = LfwvEvent { kind: 0, flag: 0, id: 0, text: std::ptr::null(), length: 0 };
    let mut last = None;
    while unsafe { lfwv_view_poll(view, &mut event) } == 1 {
        let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(event.text as *const u8, event.length)) };
        let short: String = text.chars().take(120).collect();
        println!("event {} flag {} id {}: {short}", event.kind, event.flag, event.id);
        if event.kind == LFWV_EVENT_NAVIGATED {
            *loaded_at = Some(Instant::now());
        }
        last = Some(event.kind);
    }
    last
}

unsafe fn wait_for(view: *mut view::View, kind: u32, limit: Duration) {
    let start = Instant::now();
    let mut loaded = None;
    let mut event = LfwvEvent { kind: 0, flag: 0, id: 0, text: std::ptr::null(), length: 0 };
    while start.elapsed() < limit {
        while unsafe { lfwv_view_poll(view, &mut event) } == 1 {
            let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(event.text as *const u8, event.length)) };
            println!("event {} flag {} id {}: {}", event.kind, event.flag, event.id, text.chars().take(120).collect::<String>());
            if event.kind == kind {
                return;
            }
        }
        let _ = unsafe { pump(view, &mut loaded) };
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("no event {kind} within {limit:?}");
}

/// The private memory of this process's browser processes (WebView2's msedgewebview2.exe tree).
fn memory() -> String {
    let script = format!(
        "$all = Get-CimInstance Win32_Process; $ids = @({}); $found = $true; while ($found) {{ $found = $false; foreach ($p in $all) {{ if ($ids -contains $p.ParentProcessId -and -not ($ids -contains $p.ProcessId)) {{ $ids += $p.ProcessId; $found = $true }} }} }}; \
         $tree = $all | Where-Object {{ $ids -contains $_.ProcessId -and $_.Name -eq 'msedgewebview2.exe' }}; \
         $private = ($tree | ForEach-Object {{ (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue).PrivateMemorySize64 }} | Measure-Object -Sum).Sum; \
         $ws = ($tree | ForEach-Object {{ (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue).WorkingSet64 }} | Measure-Object -Sum).Sum; \
         '{{0}} processes, private {{1:N1}} MB, working set {{2:N1}} MB' -f @($tree).Count, ($private / 1MB), ($ws / 1MB)",
        std::process::id()
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|e| format!("not measured ({e})"))
}

fn write_bmp(path: &str, rgba: &[u8], w: usize, h: usize) {
    let size = 54 + w * h * 4;
    let mut bmp = Vec::with_capacity(size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(size as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(w as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(h as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    for px in rgba[..w * h * 4].chunks_exact(4) {
        bmp.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    std::fs::write(path, bmp).unwrap();
}
