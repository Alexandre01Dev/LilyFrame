//! Windows's sound output for the media core: WASAPI in shared mode, and the clock the pictures follow, which is what the
//! device says it has played (IAudioClock), not the computer's time.
//!
//! The sound to come is kept by its times. A thread of its own, waked by the device at each of its periods, writes what
//! is due: a hole is a silence of its length, so the device's own count is the media's time. A pause empties the device
//! at once; what it had not played is still here, and is played when it goes on.
//!
//! Nothing is opened before the first sound is played. The sound goes to the system's default output, to another one
//! when it changes. A device that is taken away is a failure the player hears of: it makes another output.
//!
//! At a rate other than 1, voices keep their pitch (`Stretch`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use lilyframe_host::media::player::{Clock, Output};
use lilyframe_host::media::{SECOND, Sample, Ticks, Track};

use super::foundation::{Heard, Sound};
use super::windows::{Com, Guid, Hresult, Ptr, proc, started};

const CLSID_DEVICES: Guid = Guid(0xBCDE_0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
const IID_DEVICES: Guid = Guid(0xA956_64D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
const IID_AUDIO_CLIENT: Guid = Guid(0x1CB9_AD4C, 0xDBFA, 0x4c32, [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2]);
const IID_RENDER_CLIENT: Guid = Guid(0xF294_ACFC, 0x3146, 0x4483, [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2]);
const IID_AUDIO_CLOCK: Guid = Guid(0xCD63_314F, 0x3FBA, 0x4a1b, [0x81, 0x2C, 0xEF, 0x96, 0x35, 0x87, 0x28, 0xE7]);

/// The most sound kept ahead, in seconds: the player asks for less.
const MOST_AHEAD: i64 = 30;
/// The most pieces of it that do not follow one another.
const MOST_RUNS: usize = 1024;
/// What is kept of the sound played, for a pause to go on from: more than the device's own buffer.
const BEHIND: Ticks = SECOND / 2;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(security: Ptr, manual: i32, initial: i32, name: *const u16) -> Ptr;
    fn SetEvent(event: Ptr) -> i32;
    fn WaitForSingleObject(object: Ptr, ms: u32) -> u32;
    fn CloseHandle(object: Ptr) -> i32;
    fn QueryPerformanceCounter(count: *mut i64) -> i32;
    fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
}

/// How often the default output is looked at, in milliseconds of sound.
const LOOK_EVERY: u32 = 1000;

/// `WAVEFORMATEX`, packed as mmreg.h has it.
#[repr(C, packed)]
struct WaveFormat {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_a_second: u32,
    block: u16,
    bits: u16,
    extra: u16,
}

/// The default output device. None: there is none.
fn default_device() -> Result<Com, String> {
    type CoCreate = unsafe extern "system" fn(*const Guid, Ptr, u32, *const Guid, *mut Ptr) -> Hresult;
    if !started() {
        return Err("no COM on this system".into());
    }
    let create = proc("ole32.dll", c"CoCreateInstance").ok_or("no COM on this system")?;
    let (mut all, mut device) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: CoCreateInstance under its type; IMMDeviceEnumerator::GetDefaultAudioEndpoint is method 4 (eRender, eConsole).
    unsafe {
        let create: CoCreate = std::mem::transmute(create);
        let all = made(create(&CLSID_DEVICES, std::ptr::null_mut(), 23, &IID_DEVICES, &mut all), all, "no sound devices")?;
        let hr = all.method::<unsafe extern "system" fn(Ptr, i32, i32, *mut Ptr) -> Hresult>(4)(all.0, 0, 0, &mut device);
        made(hr, device, "no sound device")
    }
}

/// A device's name for the system.
fn name_of(device: &Com) -> Option<Vec<u16>> {
    type Free = unsafe extern "system" fn(Ptr);
    let free = proc("ole32.dll", c"CoTaskMemFree")?;
    let mut p: *mut u16 = std::ptr::null_mut();
    // SAFETY: IMMDevice::GetId is method 5: a string that ends with a zero, ours to give back.
    unsafe {
        let hr = device.method::<unsafe extern "system" fn(Ptr, *mut *mut u16) -> Hresult>(5)(device.0, &mut p);
        if hr < 0 || p.is_null() {
            return None;
        }
        let name = (0..1024).map(|i| *p.add(i)).take_while(|c| *c != 0).collect();
        std::mem::transmute::<Ptr, Free>(free)(p.cast());
        Some(name)
    }
}

fn made(hr: Hresult, object: Ptr, what: &str) -> Result<Com, String> {
    let object = (!object.is_null()).then(|| Com(object));
    match object {
        Some(o) if hr >= 0 => Ok(o),
        _ => Err(format!("{what}: 0x{:08X}", hr as u32)),
    }
}

fn check(hr: Hresult, what: &str) -> Result<(), String> {
    if hr < 0 { Err(format!("{what}: 0x{:08X}", hr as u32)) } else { Ok(()) }
}

/// The device, opened for one rate, stereo floats: Windows makes its own of them.
struct Device {
    client: Com,
    render: Com,
    clock: Com,
    /// What the clock counts in a second.
    frequency: u64,
    rate: u32,
    /// The frames its buffer holds.
    size: u32,
    name: Option<Vec<u16>>,
}
// SAFETY: free-threaded objects, made in the multithreaded apartment; used under the output's lock.
unsafe impl Send for Device {}

impl Device {
    fn open(rate: u32, event: Ptr) -> Result<Device, String> {
        let device = default_device()?;
        let format = WaveFormat { tag: 3, channels: 2, rate, bytes_a_second: rate * 8, block: 8, bits: 32, extra: 0 };
        // SAFETY: each interface's methods at their index in audioclient.h: IMMDevice::Activate 3; IAudioClient::Initialize
        // 3, GetBufferSize 4, SetEventHandle 13, GetService 14; IAudioClock::GetFrequency 3. Out pointers to locals.
        unsafe {
            let mut p = std::ptr::null_mut();
            let hr = device.method::<unsafe extern "system" fn(Ptr, *const Guid, u32, Ptr, *mut Ptr) -> Hresult>(3)(device.0, &IID_AUDIO_CLIENT, 23, std::ptr::null_mut(), &mut p);
            let client = made(hr, p, "no sound client")?;
            // Shared; waked by events, any rate taken (AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUTOCONVERTPCM,
            // SRC_DEFAULT_QUALITY); a buffer of 40 ms at least.
            let initialize = client.method::<unsafe extern "system" fn(Ptr, i32, u32, i64, i64, *const WaveFormat, *const Guid) -> Hresult>(3);
            check(initialize(client.0, 0, 0x8804_0000, 400_000, 0, &format, std::ptr::null()), "a sound device not opened")?;
            check(client.method::<unsafe extern "system" fn(Ptr, Ptr) -> Hresult>(13)(client.0, event), "a sound device without events")?;
            let mut size = 0;
            check(client.method::<unsafe extern "system" fn(Ptr, *mut u32) -> Hresult>(4)(client.0, &mut size), "a sound device without a buffer")?;
            let service = |iid: &Guid| {
                let mut p = std::ptr::null_mut();
                made(client.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut Ptr) -> Hresult>(14)(client.0, iid, &mut p), p, "a sound device's service")
            };
            let (render, clock) = (service(&IID_RENDER_CLIENT)?, service(&IID_AUDIO_CLOCK)?);
            let mut frequency = 0u64;
            check(clock.method::<unsafe extern "system" fn(Ptr, *mut u64) -> Hresult>(3)(clock.0, &mut frequency), "a sound device without a clock")?;
            if frequency == 0 || size == 0 {
                return Err("a sound device without a clock".into());
            }
            Ok(Device { client, render, clock, frequency, rate, size, name: name_of(&device) })
        }
    }

    /// Start, Stop, Reset: methods 10, 11 and 12 of IAudioClient, without arguments.
    fn start(&self) -> Hresult {
        self.call(10)
    }
    /// Silent at once: what it had not played is let go, its clock back at zero.
    fn stop(&self) -> Hresult {
        self.call(11);
        self.call(12)
    }
    fn call(&self, method: usize) -> Hresult {
        // SAFETY: one of the three above.
        unsafe { self.client.method::<unsafe extern "system" fn(Ptr) -> Hresult>(method)(self.client.0) }
    }

    /// The frames played since it started, as its clock says it, brought to now.
    fn played(&self) -> Option<f64> {
        let (mut at, mut when, mut now, mut frequency) = (0u64, 0u64, 0i64, 0i64);
        // SAFETY: IAudioClock::GetPosition is method 4: a position, and the counter's time it is of, in 100 ns.
        let hr = unsafe { self.clock.method::<unsafe extern "system" fn(Ptr, *mut u64, *mut u64) -> Hresult>(4)(self.clock.0, &mut at, &mut when) };
        // SAFETY: two numbers of this process.
        unsafe {
            QueryPerformanceCounter(&mut now);
            QueryPerformanceFrequency(&mut frequency);
        }
        if hr < 0 {
            return None;
        }
        let since = if at == 0 || when == 0 || frequency <= 0 { 0.0 } else { now as f64 / frequency as f64 - when as f64 / 1e7 };
        Some((at as f64 / self.frequency as f64 + since.clamp(0.0, 0.1)) * f64::from(self.rate))
    }

    /// Fills its buffer. The frames written.
    fn fill(&self, state: &mut State) -> Result<(), String> {
        let mut padding = 0;
        // SAFETY: IAudioClient::GetCurrentPadding is method 6; IAudioRenderClient::GetBuffer and ReleaseBuffer, methods 3
        // and 4: as many frames of two floats as asked for, written before they are given back.
        unsafe {
            check(self.client.method::<unsafe extern "system" fn(Ptr, *mut u32) -> Hresult>(6)(self.client.0, &mut padding), "a sound device gone")?;
            let n = self.size.saturating_sub(padding);
            if n == 0 {
                return Ok(());
            }
            let mut p: *mut u8 = std::ptr::null_mut();
            check(self.render.method::<unsafe extern "system" fn(Ptr, u32, *mut *mut u8) -> Hresult>(3)(self.render.0, n, &mut p), "a sound buffer not lent")?;
            if p.is_null() {
                return Err("a sound buffer not lent".into());
            }
            std::ptr::write_bytes(p, 0, n as usize * 8);
            let out = std::slice::from_raw_parts_mut(p.cast::<[f32; 2]>(), n as usize);
            state.write(self.rate, out);
            check(self.render.method::<unsafe extern "system" fn(Ptr, u32, u32) -> Hresult>(4)(self.render.0, n, 0), "a sound buffer not taken")
        }
    }
}

/// Samples that follow one another.
struct Run {
    /// The time of the first there was.
    at: Ticks,
    rate: u32,
    /// Those let go since, once played.
    gone: i64,
    samples: VecDeque<[f32; 2]>,
}

impl Run {
    fn time(&self, i: i64) -> Ticks {
        self.at + (i128::from(i) * i128::from(SECOND) / i128::from(self.rate)) as i64
    }
    fn end(&self) -> Ticks {
        self.time(self.gone + self.samples.len() as i64)
    }
    fn get(&self, i: i64) -> Option<[f32; 2]> {
        self.samples.get(usize::try_from(i - self.gone).ok()?).copied()
    }
    /// The sound at a time, None out of it. `whole`: a sample of its own for each of the device's.
    fn heard(&self, t: Ticks, whole: bool) -> Option<[f32; 2]> {
        let place = i128::from(t - self.at) * i128::from(self.rate);
        let second = i128::from(SECOND);
        if whole {
            return self.get((place + second / 2).div_euclid(second) as i64);
        }
        let (i, part) = (place.div_euclid(second) as i64, place.rem_euclid(second) as f32 / SECOND as f32);
        let b = self.get(i)?;
        let (a, c) = (self.get(i - 1).unwrap_or(b), self.get(i + 1).unwrap_or(b));
        let d = self.get(i + 2).unwrap_or(c);
        // (Catmull and Rom's curve through the four around it.)
        Some([0, 1].map(|s| {
            let (a, b, c, d) = (a[s], b[s], c[s], d[s]);
            b + 0.5 * part * (c - a + part * (2.0 * a - 5.0 * b + 4.0 * c - d + part * (3.0 * (b - c) + d - a)))
        }))
    }
}

/// Sound played faster or slower at its own pitch (WSOLA): pieces of it, taken at the pace asked for, are laid half over
/// one another, each moved a little to where it best goes on from the one before.
struct Stretch {
    /// Half a piece.
    half: usize,
    /// The furthest a piece is moved.
    far: i64,
    /// The pieces laid.
    laid: i64,
    /// Where the last was taken.
    last: i64,
    /// Its second half, going out.
    tail: Vec<[f32; 2]>,
    ready: VecDeque<[f32; 2]>,
}

impl Stretch {
    fn new(rate: u32) -> Stretch {
        // Twenty milliseconds of sound, moved by ten at most: longer than a low voice's period.
        let half = rate as usize / 100;
        Stretch { half, far: half as i64, laid: 0, last: 0, tail: vec![[0.0; 2]; half], ready: VecDeque::new() }
    }

    /// The next of the sound, taken at `pace` times its own; `sound` gives a stretch of it, from a sample on.
    fn next(&mut self, pace: f64, sound: &mut dyn FnMut(i64, usize) -> Vec<[f32; 2]>) -> [f32; 2] {
        if let Some(s) = self.ready.pop_front() {
            return s;
        }
        let half = self.half;
        let due = (self.laid as f64 * half as f64 * pace).round() as i64;
        let at = if self.laid == 0 {
            due
        } else {
            let mono = |v: Vec<[f32; 2]>| v.iter().map(|s| s[0] + s[1]).collect::<Vec<f32>>();
            let (wanted, near) = (mono(sound(self.last + half as i64, half)), mono(sound(due - self.far, half + 2 * self.far as usize)));
            due - self.far + best(&wanted, &near) as i64
        };
        let piece = sound(at, 2 * half);
        for (i, (new, old)) in piece.iter().zip(&self.tail).enumerate() {
            let come = if self.laid == 0 { 1.0 } else { rise(i, half) };
            self.ready.push_back([0, 1].map(|s| new[s] * come + old[s]));
        }
        self.tail = piece[half..].iter().enumerate().map(|(i, s)| s.map(|v| v * (1.0 - rise(i, half)))).collect();
        (self.last, self.laid) = (at, self.laid + 1);
        self.ready.pop_front().unwrap_or_default()
    }
}

/// How loud a piece is as it comes in: with the one going out, always 1.
fn rise(i: usize, half: usize) -> f32 {
    0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / half as f32).cos()
}

/// Where in `near` `wanted` is found best: looked for coarsely, then around the best place.
fn best(wanted: &[f32], near: &[f32]) -> usize {
    let most = near.len().saturating_sub(wanted.len());
    let like = |at: usize, step: usize| {
        let (mut both, mut own) = (0.0f32, 1e-6f32);
        for (a, b) in wanted.iter().zip(&near[at..]).step_by(step) {
            both += a * b;
            own += b * b;
        }
        both / own.sqrt()
    };
    let choose = |all: &mut dyn Iterator<Item = usize>, step: usize| {
        // (Silence is like everything: its own place, then.)
        all.fold((most / 2, like(most / 2, step)), |best, at| {
            let l = like(at, step);
            if l > best.1 + 1e-6 { (at, l) } else { best }
        })
        .0
    };
    let near_by = choose(&mut (0..=most).step_by(4), 4);
    let (from, to) = (near_by.saturating_sub(4), (near_by + 4).min(most));
    (from..=to).fold((near_by, like(near_by, 1)), |best, at| {
        let l = like(at, 1);
        if l > best.1 { (at, l) } else { best }
    })
    .0
}

/// The sound of a sample of the device's.
fn heard(runs: &VecDeque<Run>, t: Ticks, rate: u32) -> Option<[f32; 2]> {
    // (In the order of their times: the last to have started by then, or the one before where it is over. A sample's time
    // is rounded to the nearest.)
    let started = runs.partition_point(|r| r.at <= t + SECOND / i64::from(rate.max(1)));
    runs.range(..started).rev().take(3).find_map(|r| r.heard(t, r.rate == rate))
}

enum Going {
    Stopped,
    /// Asked for; the device starts in a moment.
    Asked,
    Device,
    /// No device could be opened: the time goes on without a sound.
    Silent(Instant),
}

struct State {
    going: Going,
    rate: f64,
    /// The media's time where it last started, or stopped.
    at: Ticks,
    /// The latest time told since.
    told: Ticks,
    device: Option<Device>,
    /// The frames written since it started.
    written: i64,
    runs: VecDeque<Run>,
    /// Since it started, at a rate other than 1.
    stretch: Option<Stretch>,
    /// The frames written since the default output was last looked at.
    looked: u32,
    /// How loud it is to be, and is.
    volume: f32,
    gain: f32,
    /// Goes up at each start and stop asked for.
    turn: u64,
    failed: Option<String>,
    quit: bool,
}

impl State {
    fn now(&mut self) -> Ticks {
        let gone = match &self.going {
            Going::Stopped | Going::Asked => return self.at,
            Going::Silent(since) => since.elapsed().as_secs_f64(),
            Going::Device => match &self.device {
                Some(d) => d.played().map_or(0.0, |n| n.min(self.written as f64)) / f64::from(d.rate),
                None => 0.0,
            },
        };
        // (Two clocks' readings brought together may go back by a hair: the time does not.)
        self.told = self.told.max(self.at + (gone * self.rate * SECOND as f64) as Ticks);
        self.told
    }

    /// Writes the sound that follows what was written.
    fn write(&mut self, rate: u32, out: &mut [[f32; 2]]) {
        // (A step of volume clicks: it goes there in a hundredth of a second.)
        let step = 100.0 / rate as f32;
        let time = |n: i64| (i128::from(n) * i128::from(SECOND) / i128::from(rate.max(1))) as i64;
        let (at, pace, runs) = (self.at, self.rate, &self.runs);
        let mut stretch = (pace != 1.0).then(|| self.stretch.take().unwrap_or_else(|| Stretch::new(rate)));
        for (i, frame) in out.iter_mut().enumerate() {
            self.gain += (self.volume - self.gain).clamp(-step, step);
            let sound = match &mut stretch {
                Some(s) => s.next(pace, &mut |from, n| (from..from + n as i64).map(|i| heard(runs, at + time(i), rate).unwrap_or_default()).collect()),
                None => heard(runs, at + time(self.written + i as i64), rate).unwrap_or_default(),
            };
            *frame = sound.map(|v| (v * self.gain).clamp(-1.0, 1.0));
        }
        self.stretch = stretch;
        self.written += out.len() as i64;
        // What is played long ago.
        let played = self.now().min(self.at + ((self.written as f64 / f64::from(rate.max(1))) * self.rate * SECOND as f64) as i64) - BEHIND;
        while let Some(first) = self.runs.front_mut() {
            if first.end() <= played {
                self.runs.pop_front();
                continue;
            }
            let i = (i128::from(played - first.at) * i128::from(first.rate) / i128::from(SECOND)) as i64 - first.gone;
            if i > 0 {
                let n = (i as usize).min(first.samples.len());
                first.samples.drain(..n);
                first.gone += n as i64;
            }
            break;
        }
    }

    fn give(&mut self, (at, samples): Heard, rate: u32) {
        match self.runs.back_mut() {
            Some(last) if last.rate == rate && (last.end() - at).abs() < SECOND / 1000 => last.samples.extend(samples),
            _ => {
                // (What was there from that time on is not heard any more: packets that all have one time take each other's
                // place.)
                while let Some(last) = self.runs.back_mut().filter(|r| r.end() > at) {
                    let n = (i128::from(at - last.at) * i128::from(last.rate) / i128::from(SECOND)) as i64 - last.gone;
                    last.samples.truncate(usize::try_from(n).unwrap_or(0));
                    if !last.samples.is_empty() {
                        break;
                    }
                    self.runs.pop_back();
                }
                self.runs.push_back(Run { at, rate, gone: 0, samples: samples.into() });
            }
        }
    }

    /// The sound kept, in all its pieces.
    fn kept(&self) -> Ticks {
        self.runs.iter().map(|r| r.samples.len() as i64 * (SECOND / i64::from(r.rate))).sum()
    }
    fn wants(&self) -> bool {
        self.kept() < MOST_AHEAD * SECOND && self.runs.len() < MOST_RUNS
    }

    fn fail(&mut self, why: String) {
        self.at = self.now();
        self.device = None;
        self.going = Going::Silent(Instant::now());
        self.failed = Some(why);
    }
}

struct Shared {
    state: Mutex<State>,
    /// Set by the device at each of its periods, and at each change.
    event: Ptr,
}
// SAFETY: an event's handle is used from any thread.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: ours, closed once, its device let go.
        self.state.get_mut().unwrap_or_else(PoisonError::into_inner).device = None;
        unsafe { CloseHandle(self.event) };
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn wake(&self) {
        // SAFETY: an event that lives with this.
        unsafe { SetEvent(self.event) };
    }

    /// The device's own thread.
    fn run(&self) {
        // (Before the other threads: "Audio" in the multimedia class scheduler.)
        type Characteristics = unsafe extern "system" fn(*const u16, *mut u32) -> Ptr;
        if let Some(f) = proc("avrt.dll", c"AvSetMmThreadCharacteristicsW") {
            let name: Vec<u16> = "Audio\0".encode_utf16().collect();
            let mut task = 0;
            // SAFETY: a null-terminated name, an out pointer to a local. The thread keeps it until its end.
            unsafe { std::mem::transmute::<Ptr, Characteristics>(f)(name.as_ptr(), &mut task) };
        }
        let mut turn = 0;
        loop {
            let mut s = self.lock();
            if s.quit {
                if let Some(d) = s.device.take() {
                    d.stop();
                }
                return;
            }
            if s.turn != turn {
                turn = s.turn;
                if let Some(d) = &s.device {
                    d.stop();
                }
                if matches!(s.going, Going::Asked) {
                    // At the rate of its sound: Windows brings it to the device's.
                    let rate = s.runs.front().map_or(48_000, |r| r.rate);
                    if s.device.as_ref().is_none_or(|d| d.rate != rate) {
                        s.device = None;
                        // (Opening takes a while: whoever asks for the time does not wait for it.)
                        drop(s);
                        let device = Device::open(rate, self.event);
                        s = self.lock();
                        match device {
                            Ok(d) => s.device = Some(d),
                            Err(why) => eprintln!("video: no sound: {why}"),
                        }
                        if s.turn != turn {
                            // (Asked for something else meanwhile.)
                            continue;
                        }
                    }
                    (s.written, s.looked, s.stretch) = (0, 0, None);
                    match s.device.take() {
                        Some(d) => {
                            let done = d.fill(&mut s).and_then(|()| check(d.start(), "a sound device not started"));
                            s.device = Some(d);
                            s.going = Going::Device;
                            if let Err(why) = done {
                                s.fail(why);
                            }
                        }
                        None => s.going = Going::Silent(Instant::now()),
                    }
                }
            } else if matches!(s.going, Going::Device)
                && let Some(d) = s.device.take()
            {
                let was = s.written;
                let done = d.fill(&mut s);
                s.looked = s.looked.saturating_add((s.written - was) as u32);
                let look = s.looked >= d.rate / 1000 * LOOK_EVERY;
                let name = d.name.clone();
                s.device = Some(d);
                if let Err(why) = done {
                    s.fail(why);
                } else if look {
                    s.looked = 0;
                    drop(s);
                    // (Another default output: the sound goes on there from where it is. None left: this one says so.)
                    let other = default_device().ok().and_then(|d| name_of(&d)).is_some_and(|n| Some(&n) != name.as_ref());
                    s = self.lock();
                    if other && s.turn == turn {
                        s.at = s.now();
                        if let Some(d) = s.device.take() {
                            d.stop();
                        }
                        s.going = Going::Asked;
                        s.turn += 1;
                        continue;
                    }
                }
            }
            let playing = matches!(s.going, Going::Device);
            drop(s);
            // SAFETY: an event that lives with this. (A device that says nothing more is asked how it is.)
            unsafe { WaitForSingleObject(self.event, if playing { 200 } else { u32::MAX }) };
        }
    }
}

struct Played(Arc<Shared>);
impl Clock for Played {
    fn now(&self) -> Ticks {
        self.0.lock().now()
    }
}

pub(super) struct Speaker {
    shared: Arc<Shared>,
    sound: Option<Sound>,
}

impl Speaker {
    /// Err: this machine has no sound device.
    pub(super) fn new() -> Result<Speaker, String> {
        default_device()?;
        // SAFETY: an event of this process, reset by who waits for it.
        let event = unsafe { CreateEventW(std::ptr::null_mut(), 0, 0, std::ptr::null()) };
        if event.is_null() {
            return Err("no event".into());
        }
        let state = State {
            going: Going::Stopped,
            rate: 0.0,
            at: 0,
            told: 0,
            device: None,
            written: 0,
            runs: VecDeque::new(),
            stretch: None,
            looked: 0,
            volume: 1.0,
            gain: 1.0,
            turn: 0,
            failed: None,
            quit: false,
        };
        let shared = Arc::new(Shared { state: Mutex::new(state), event });
        let own = shared.clone();
        std::thread::Builder::new().name("media-sound".into()).spawn(move || own.run()).map_err(|e| e.to_string())?;
        Ok(Speaker { shared, sound: None })
    }
}

impl Output for Speaker {
    fn clock(&self) -> Arc<dyn Clock> {
        Arc::new(Played(self.shared.clone()))
    }
    fn set_rate(&mut self, rate: f64, at: Ticks) {
        let mut s = self.shared.lock();
        let was = matches!(s.going, Going::Stopped);
        (s.at, s.told, s.rate) = (at, at, rate);
        if rate > 0.0 {
            s.going = Going::Asked;
        } else if was {
            return;
        } else {
            s.going = Going::Stopped;
        }
        s.turn += 1;
        drop(s);
        self.shared.wake();
    }
    fn set_volume(&mut self, volume: f32, muted: bool) {
        let mut s = self.shared.lock();
        s.volume = if muted { 0.0 } else { volume.clamp(0.0, 1.0) };
        if matches!(s.going, Going::Stopped) {
            s.gain = s.volume;
        }
    }
    fn enqueue(&mut self, track: &Track, sample: &Sample) -> Result<(), String> {
        if self.sound.as_ref().is_none_or(|s| s.track != *track) {
            // (Its next sample follows the last one of the track before: a change of quality is not heard.)
            let next = self.sound.take().and_then(|s| s.next);
            let mut s = Sound::new(track)?;
            s.next = next.filter(|n| (n - sample.pts).abs() < SECOND / 50);
            self.sound = Some(s);
        }
        let Some(sound) = &mut self.sound else { return Ok(()) };
        // (A packet that is not decoded leaves a silence of its length, as in a browser.)
        let Ok(Some(heard)) = sound.decode(sample) else { return Ok(()) };
        self.shared.lock().give(heard, sound.rate());
        Ok(())
    }
    fn wants(&self) -> bool {
        self.shared.lock().wants()
    }
    fn flush(&mut self) {
        if let Some(s) = &mut self.sound {
            s.reset();
        }
        self.shared.lock().runs.clear();
    }
    fn failed(&self) -> Option<String> {
        self.shared.lock().failed.clone()
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.shared.lock().quit = true;
        self.shared.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(runs: Vec<Run>) -> State {
        State {
            going: Going::Asked,
            rate: 1.0,
            at: 0,
            told: 0,
            device: None,
            written: 0,
            runs: runs.into(),
            stretch: None,
            looked: 0,
            volume: 1.0,
            gain: 1.0,
            turn: 0,
            failed: None,
            quit: false,
        }
    }
    fn ramp(at: Ticks, rate: u32, from: i32, n: i32) -> Run {
        Run { at, rate, gone: 0, samples: (from..from + n).map(|i| [i as f32 / 1e6, -i as f32 / 1e6]).collect() }
    }

    /// At its own rate each sample is written once, from a time between two samples too; a hole is a silence of its length.
    #[test]
    fn each_sample_is_written_once_and_a_hole_is_silent() {
        for start in [0, SECOND / 48_000 / 2, 12_345] {
            let mut s = state(vec![ramp(0, 48_000, 1, 1000), ramp(SECOND / 48_000 * 1500, 48_000, 5000, 1000)]);
            s.at = start;
            let mut out = Vec::new();
            // (In uneven pieces, as a device asks for them.)
            for n in [480, 7, 513, 1000, 300] {
                let mut piece = vec![[0.0; 2]; n];
                s.write(48_000, &mut piece);
                out.extend(piece);
            }
            let heard: Vec<i32> = out.iter().map(|f| (f[0] * 1e6).round() as i32).collect();
            let first = heard[0];
            assert!(first == 1 || first == 2, "{first}");
            let skip = (first - 1) as usize;
            assert!(heard[..1000 - skip].iter().enumerate().all(|(i, v)| *v == first + i as i32), "from {start}");
            assert!(heard[1000 - skip..1500 - skip].iter().all(|v| *v == 0));
            assert!(heard[1500 - skip..2300 - skip].iter().enumerate().all(|(i, v)| *v == 5000 + i as i32), "from {start}");
        }
    }

    /// Another sampling rate than the device's: the sound is where its time is.
    #[test]
    fn another_sampling_rate_keeps_its_time() {
        let mut s = state(vec![ramp(0, 44_100, 0, 44_100)]);
        let mut out = vec![[0.0; 2]; 12_000];
        s.write(48_000, &mut out);
        for (i, f) in out.iter().enumerate().skip(1) {
            let want = i as f32 / 48_000.0 * 44_100.0 / 1e6;
            assert!((f[0] - want).abs() < 2e-6, "{i}: {} for {want}", f[0]);
            assert_eq!(f[0], -f[1]);
        }
    }

    /// Faster or slower, a tone keeps its pitch and its strength, and the one after it comes at its time.
    #[test]
    fn a_rate_keeps_the_pitch() {
        for pace in [0.5, 0.75, 1.25, 1.5, 2.0, 3.0] {
            // Two seconds of 220 Hz, then of 660.
            let tone = |hz: f64, from: usize| (from..from + 96_000).map(move |i| [(std::f64::consts::TAU * hz * i as f64 / 48_000.0).sin() as f32 * 0.5; 2]);
            let mut s = state(vec![Run { at: 0, rate: 48_000, gone: 0, samples: tone(220.0, 0).chain(tone(660.0, 96_000)).collect() }]);
            s.rate = pace;
            let mut out = Vec::new();
            for _ in 0..(3.9 / pace * 100.0) as usize {
                let mut piece = vec![[0.0; 2]; 480];
                s.write(48_000, &mut piece);
                out.extend(piece.iter().map(|f| f[0]));
            }
            let part = |from: f64, to: f64| &out[(from / pace * 48_000.0) as usize..(to / pace * 48_000.0) as usize];
            // (By tenths of a second: joined to the nearest sample, a long tone's phase drifts, which nobody hears.)
            let share = |pcm: &[f32], hz: f64| pcm.chunks_exact(4800).map(|p| crate::media::foundation::tests::share(p, hz, 48_000.0)).fold(1.0, f64::min);
            let (first, second) = (share(part(0.2, 1.8), 220.0), share(part(2.2, 3.7), 660.0));
            let loud = part(0.2, 3.7).iter().fold(0.0f32, |m, v| m.max(v.abs()));
            println!("at {pace}: {first:.3} of 220 Hz, {second:.3} of 660, {loud:.3} at the loudest");
            assert!(first > 0.95 && second > 0.95, "at {pace}: {first}, {second}");
            assert!((0.48..0.56).contains(&loud), "at {pace}: {loud}");
        }
    }

    /// A film whose packets all have one time, or are each apart, does not fill the memory.
    #[test]
    fn a_hostile_film_s_sound_is_bounded() {
        let packet = || vec![[0.1f32; 2]; 1024];
        let mut s = state(Vec::new());
        for _ in 0..10_000 {
            s.give((0, packet()), 48_000);
        }
        assert_eq!(s.runs.iter().map(|r| r.samples.len()).sum::<usize>(), 1024);
        // Pieces of less than a second count too.
        let mut s = state(Vec::new());
        let mut n = 0i64;
        while s.wants() && n < 100_000 {
            s.give((n * SECOND, vec![[0.1; 2]; 40_000]), 48_000);
            n += 1;
        }
        assert_eq!(n, 36);
        let mut s = state(Vec::new());
        let mut n = 0i64;
        while s.wants() && n < 100_000 {
            s.give((n * SECOND, vec![[0.1; 2]; 10]), 48_000);
            n += 1;
        }
        assert_eq!(n as usize, MOST_RUNS);
    }

    /// The default output is another: the sound goes there, its time going on. (Told by a name that is not the device's:
    /// the machine's own settings are left alone.)
    #[test]
    fn the_sound_follows_the_default_output() {
        let Ok(mut speaker) = Speaker::new() else { return println!("no sound device: passed over") };
        speaker.set_volume(0.0, true);
        speaker.shared.lock().give((0, vec![[0.0; 2]; 6 * 48_000]), 48_000);
        let clock = speaker.clock();
        speaker.set_rate(1.0, 0);
        let until = Instant::now() + std::time::Duration::from_secs(10);
        let mut last = 0;
        let mut reach = |t: f64| {
            while clock.now() < (t * SECOND as f64) as i64 {
                assert!(Instant::now() < until);
                let now = clock.now();
                assert!(now >= last && now - last < SECOND / 4, "from {last} to {now}");
                last = now;
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
        };
        reach(0.3);
        let turn = {
            let mut s = speaker.shared.lock();
            s.device.as_mut().expect("a device").name = Some(vec![1]);
            s.turn
        };
        reach(2.5);
        let s = speaker.shared.lock();
        assert_eq!(s.turn, turn + 1, "opened again, once");
        assert!(matches!(s.going, Going::Device) && s.failed.is_none());
        assert_ne!(s.device.as_ref().expect("a device").name, Some(vec![1]));
    }

    /// Packets that follow are one run; what was played is let go.
    #[test]
    fn the_sound_kept_is_bounded() {
        let mut s = state(Vec::new());
        let packet = |i: i64| (i * 1024 * SECOND / 48_000, vec![[0.1f32; 2]; 1024]);
        for i in 0..200 {
            s.give(packet(i), 48_000);
        }
        assert_eq!((s.runs.len(), s.kept() / SECOND), (1, 4));
        s.going = Going::Silent(Instant::now() - std::time::Duration::from_secs(3));
        let mut out = vec![[0.0; 2]; 3 * 48_000];
        s.write(48_000, &mut out);
        let left = s.runs[0].samples.len() as i64;
        assert!((left - (200 * 1024 - 48_000 * 5 / 2)).abs() < 4_800, "{left}");
    }
}
