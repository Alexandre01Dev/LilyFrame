//! Three fingers moved on a precision touchpad, for an Electron window's `swipe` (`BrowserWindow`'s event, which Chromium
//! gives on macOS alone). Windows makes no message of it for a window: the fingers are read from the touchpad's own
//! reports (raw input; HID's digitizers page, a touchpad), by a thread with a window that is never shown. Nothing is
//! started on a computer without one. The system does what its user chose for three fingers too (its settings,
//! Touchpad): it is theirs to turn off.

use std::sync::atomic::{AtomicU8, Ordering};

/// How far the fingers go for a swipe, of the touchpad's width or height.
const FAR: f64 = 0.12;

/// What fingers do on the touchpad, a report after another.
#[derive(Default)]
pub struct Fingers {
    /// Where the three were when they were all down.
    from: Option<(f64, f64)>,
    /// Said, or another gesture (four fingers): nothing more until they all leave.
    over: bool,
}

impl Fingers {
    /// Where the fingers down are now, each of 0 to 1 across the touchpad and down it: the way three of them went, once.
    pub fn at(&mut self, fingers: &[(f64, f64)]) -> Option<&'static str> {
        match fingers.len() {
            0 => *self = Fingers::default(),
            3 if !self.over => {
                let mean = |of: fn(&(f64, f64)) -> f64| fingers.iter().map(of).sum::<f64>() / 3.0;
                let at = (mean(|f| f.0), mean(|f| f.1));
                let from = *self.from.get_or_insert(at);
                let (dx, dy) = (at.0 - from.0, at.1 - from.1);
                if dx.abs().max(dy.abs()) >= FAR {
                    self.over = true;
                    return Some(match (dy.abs() >= dx.abs(), dy > 0.0, dx > 0.0) {
                        (true, true, _) => "down",
                        (true, false, _) => "up",
                        (false, _, true) => "right",
                        (false, _, false) => "left",
                    });
                }
            }
            4.. => self.over = true,
            // (Two of them: the third not down yet, or lifted; where it began is measured from the three again.)
            _ => self.from = None,
        }
        None
    }
}

const WAYS: [&str; 4] = ["up", "right", "down", "left"];
/// The way of the last swipe not taken yet, its place in `WAYS` plus one; 0 for none.
static SWIPED: AtomicU8 = AtomicU8::new(0);

/// The way three fingers went since the last call.
pub fn swiped() -> Option<&'static str> {
    WAYS.get(usize::from(SWIPED.swap(0, Ordering::Relaxed)).wrapping_sub(1)).copied()
}

/// Reads the touchpad from now on, when there is one.
pub fn start() {
    if raw::touchpad_there() {
        let _ = std::thread::Builder::new().name("touchpad".into()).spawn(raw::read);
    }
}

mod raw {
    use super::{Fingers, SWIPED, WAYS};
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    type Handle = *mut c_void;

    #[repr(C)]
    struct RawInputDevice {
        usage_page: u16,
        usage: u16,
        flags: u32,
        target: Handle,
    }
    #[repr(C)]
    struct RawInputDeviceList {
        device: Handle,
        kind: u32,
    }
    #[repr(C)]
    struct RawInputHeader {
        kind: u32,
        size: u32,
        device: Handle,
        param: usize,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Msg {
        window: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: [i32; 2],
        private: u32,
    }
    /// HIDP_VALUE_CAPS, of which one usage's place, its finger's collection and its bounds are read.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ValueCaps {
        usage_page: u16,
        report: u8,
        alias: u8,
        bits: u16,
        collection: u16,
        link: [u16; 2],
        range: u8,
        flags: [u8; 5],
        sizes: [u16; 7],
        units: [u32; 2],
        least: i32,
        most: i32,
        physical: [i32; 2],
        usage: u16,
        rest: [u16; 7],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetRawInputDeviceList(list: *mut RawInputDeviceList, count: *mut u32, size: u32) -> u32;
        fn GetRawInputDeviceInfoW(device: Handle, what: u32, data: *mut c_void, size: *mut u32) -> u32;
        fn RegisterRawInputDevices(devices: *const RawInputDevice, count: u32, size: u32) -> i32;
        fn GetRawInputData(input: Handle, what: u32, data: *mut c_void, size: *mut u32, header: u32) -> u32;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: *mut c_void) -> Handle;
        fn GetMessageW(msg: *mut Msg, window: Handle, first: u32, last: u32) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn GetForegroundWindow() -> Handle;
        fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    }
    #[link(name = "hid")]
    unsafe extern "system" {
        fn HidP_GetCaps(prepared: *const c_void, caps: *mut u16) -> i32;
        fn HidP_GetValueCaps(kind: i32, caps: *mut ValueCaps, count: *mut u16, prepared: *const c_void) -> i32;
        fn HidP_GetUsageValue(kind: i32, page: u16, collection: u16, usage: u16, value: *mut u32, prepared: *const c_void, report: *const u8, length: u32) -> i32;
        fn HidP_GetUsages(kind: i32, page: u16, collection: u16, usages: *mut u16, count: *mut u32, prepared: *const c_void, report: *const u8, length: u32) -> i32;
    }

    const HID: u32 = 2;
    const DIGITIZERS: u16 = 0x0D;
    const TOUCHPAD: u16 = 0x05;
    const TIP: u16 = 0x42;
    const HOW_MANY: u16 = 0x54;
    const DESKTOP: u16 = 0x01;
    const X: u16 = 0x30;
    const Y: u16 = 0x31;
    const INPUT: i32 = 0;
    const DONE: i32 = 0x0011_0000;
    const RIDI_DEVICEINFO: u32 = 0x2000_000B;
    const RIDI_PREPARSEDDATA: u32 = 0x2000_0005;
    const RID_INPUT: u32 = 0x1000_0003;
    const RIDEV_INPUTSINK: u32 = 0x100;
    const WM_INPUT: u32 = 0xFF;
    const HWND_MESSAGE: Handle = -3isize as Handle;

    pub fn touchpad_there() -> bool {
        let size = size_of::<RawInputDeviceList>() as u32;
        let mut count = 0u32;
        // SAFETY: the count alone is asked for, then as many are given room; each device's 32 bytes of RID_DEVICE_INFO,
        // which begins with its size, are read as numbers.
        unsafe {
            GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size);
            let mut list: Vec<RawInputDeviceList> = Vec::with_capacity(count as usize);
            let got = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size);
            if got == u32::MAX || got as usize > list.capacity() {
                return false;
            }
            list.set_len(got as usize);
            list.iter().filter(|d| d.kind == HID).any(|d| {
                let mut info = [0u32; 8];
                info[0] = 32;
                let mut size = 32u32;
                let read = GetRawInputDeviceInfoW(d.device, RIDI_DEVICEINFO, info.as_mut_ptr().cast(), &mut size);
                read != u32::MAX && read > 0 && info[5] == u32::from(DIGITIZERS) | u32::from(TOUCHPAD) << 16
            })
        }
    }

    /// A touchpad: how its reports are read, and its fingers' collections with their bounds.
    struct Pad {
        device: Handle,
        prepared: Vec<u64>,
        fingers: Vec<(u16, [(i32, i32); 2])>,
        /// The fingers of a frame still coming (some touchpads give a few a report), and how many it has.
        coming: Vec<Option<(f64, f64)>>,
        of: usize,
        state: Fingers,
    }

    impl Pad {
        fn of(device: Handle) -> Option<Pad> {
            // SAFETY: each call is given room of the size it is told, asked for first where it is not known.
            unsafe {
                let mut size = 0u32;
                GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, std::ptr::null_mut(), &mut size);
                let mut prepared = vec![0u64; size.div_ceil(8) as usize];
                if size == 0 || GetRawInputDeviceInfoW(device, RIDI_PREPARSEDDATA, prepared.as_mut_ptr().cast(), &mut size) == u32::MAX {
                    return None;
                }
                let mut caps = [0u16; 32];
                if HidP_GetCaps(prepared.as_ptr().cast(), caps.as_mut_ptr()) != DONE {
                    return None;
                }
                let mut count = caps[24];
                let mut values: Vec<ValueCaps> = Vec::with_capacity(count as usize);
                if HidP_GetValueCaps(INPUT, values.as_mut_ptr(), &mut count, prepared.as_ptr().cast()) != DONE || count as usize > values.capacity() {
                    return None;
                }
                values.set_len(count as usize);
                let bounds = |collection: u16, usage: u16| {
                    values.iter().find(|v| v.usage_page == DESKTOP && v.collection == collection && v.usage == usage && v.most > v.least).map(|v| (v.least, v.most))
                };
                let fingers: Vec<_> = values
                    .iter()
                    .filter(|v| v.usage_page == DESKTOP && v.usage == X)
                    .filter_map(|v| Some((v.collection, [bounds(v.collection, X)?, bounds(v.collection, Y)?])))
                    .collect();
                (!fingers.is_empty()).then(|| Pad { device, prepared, fingers, coming: Vec::new(), of: 0, state: Fingers::default() })
            }
        }

        fn report(&mut self, report: &[u8]) -> Option<&'static str> {
            let prepared = self.prepared.as_ptr().cast();
            let value = |page: u16, collection: u16, usage: u16| {
                let mut v = 0u32;
                // SAFETY: the report is read through its own description, to its length.
                (unsafe { HidP_GetUsageValue(INPUT, page, collection, usage, &mut v, prepared, report.as_ptr(), report.len() as u32) } == DONE).then_some(v)
            };
            // (The first report of a frame says how many fingers it has, the next ones 0.)
            match value(DIGITIZERS, 0, HOW_MANY)? as usize {
                0 if self.coming.is_empty() => return self.state.at(&[]),
                0 => {}
                n => {
                    self.of = n;
                    self.coming.clear();
                }
            }
            for &(collection, bounds) in &self.fingers {
                if self.coming.len() == self.of {
                    break;
                }
                let mut usages = [0u16; 16];
                let mut count = usages.len() as u32;
                // SAFETY: as above, with room for `count` usages.
                let down = unsafe { HidP_GetUsages(INPUT, DIGITIZERS, collection, usages.as_mut_ptr(), &mut count, prepared, report.as_ptr(), report.len() as u32) } == DONE
                    && usages[..(count as usize).min(16)].contains(&TIP);
                let place = |usage: u16, (least, most): (i32, i32)| Some((f64::from(value(DESKTOP, collection, usage)? as i32) - f64::from(least)) / (f64::from(most) - f64::from(least)));
                self.coming.push(if down { place(X, bounds[0]).zip(place(Y, bounds[1])) } else { None });
            }
            if self.coming.len() < self.of {
                return None;
            }
            let fingers: Vec<(f64, f64)> = self.coming.drain(..).flatten().collect();
            self.state.at(&fingers)
        }
    }

    pub fn read() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let mut pads: Vec<Pad> = Vec::new();
        // SAFETY: a window of this thread's, whose messages alone are read; the input's data is given room of the size it says.
        unsafe {
            let window = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            let device = RawInputDevice { usage_page: DIGITIZERS, usage: TOUCHPAD, flags: RIDEV_INPUTSINK, target: window };
            if window.is_null() || RegisterRawInputDevices(&device, 1, size_of::<RawInputDevice>() as u32) == 0 {
                return;
            }
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_INPUT {
                    let header = size_of::<RawInputHeader>();
                    let mut size = 0u32;
                    GetRawInputData(msg.lparam as Handle, RID_INPUT, std::ptr::null_mut(), &mut size, header as u32);
                    let mut data = vec![0u64; size.div_ceil(8) as usize];
                    let got = GetRawInputData(msg.lparam as Handle, RID_INPUT, data.as_mut_ptr().cast(), &mut size, header as u32);
                    if got != u32::MAX && got as usize > header + 8 {
                        let bytes = std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), got as usize);
                        let of = &*data.as_ptr().cast::<RawInputHeader>();
                        let number = |at: usize| u32::from_ne_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
                        let (length, reports) = (number(header), number(header + 4));
                        if of.kind == HID && length > 0 {
                            if !pads.iter().any(|p| p.device == of.device)
                                && let Some(pad) = Pad::of(of.device)
                            {
                                pads.push(pad);
                            }
                            if let Some(pad) = pads.iter_mut().find(|p| p.device == of.device) {
                                for report in bytes[header + 8..].chunks_exact(length).take(reports) {
                                    if let Some(way) = pad.report(report)
                                        && ours_in_front()
                                    {
                                        SWIPED.store(WAYS.iter().position(|w| *w == way).map_or(0, |n| n as u8 + 1), Ordering::Relaxed);
                                        lilyframe_host::plugins::wake();
                                    }
                                }
                            }
                        }
                    }
                }
                DispatchMessageW(&msg);
            }
        }
    }

    /// Whether the window the user is in is this process's.
    fn ours_in_front() -> bool {
        let mut process = 0u32;
        // SAFETY: a window's process asked, whichever it is.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
        process == std::process::id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three fingers moved by `by` in ten steps from the middle: the ways said.
    fn moved(state: &mut Fingers, by: (f64, f64), fingers: usize) -> Vec<&'static str> {
        (0..=10)
            .filter_map(|n| {
                let at = |k: usize| (0.3 + 0.15 * k as f64 + by.0 * f64::from(n) / 10.0, 0.5 + by.1 * f64::from(n) / 10.0);
                state.at(&(0..fingers).map(at).collect::<Vec<_>>())
            })
            .collect()
    }

    #[test]
    fn three_fingers_say_their_way_once() {
        for (by, way) in [((0.0, 0.3), "down"), ((0.02, -0.3), "up"), ((0.3, 0.1), "right"), ((-0.3, 0.0), "left")] {
            let mut state = Fingers::default();
            assert_eq!(moved(&mut state, by, 3), [way]);
            assert!(moved(&mut state, by, 3).is_empty(), "until they leave");
            state.at(&[]);
            assert_eq!(moved(&mut state, by, 3), [way]);
        }
    }

    #[test]
    fn two_fingers_or_four_say_nothing() {
        let mut state = Fingers::default();
        assert!(moved(&mut state, (0.0, 0.4), 2).is_empty(), "a scroll");
        state.at(&[]);
        assert!(moved(&mut state, (0.0, 0.05), 3).is_empty(), "hardly moved");
        state.at(&[]);
        // (The fourth finger down a moment later, or the first of four up a moment sooner.)
        assert!(moved(&mut state, (0.0, 0.05), 3).is_empty());
        assert!(moved(&mut state, (0.0, 0.4), 4).is_empty());
        assert!(moved(&mut state, (0.0, 0.4), 3).is_empty());
    }

    #[test]
    fn the_last_way_is_taken_once() {
        SWIPED.store(3, Ordering::Relaxed);
        assert_eq!((swiped(), swiped()), (Some("down"), None));
        let _ = raw::touchpad_there();
    }
}
