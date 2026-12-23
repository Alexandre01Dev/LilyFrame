//! Windows's decoders for the media core (lilyframe-host/src/media): pictures and sound by Media Foundation's transforms
//! (IMFTransform), on the CPU; the sound's output and its clock are wasapi.rs's.
//!
//! No Media Engine and no source reader: they load their files themselves (without the page's cookies, its CORS or the
//! refusal of private addresses) and leave nothing to a Media Source. A transform is given samples and nothing else, never
//! an address. Which ones there are is asked of the system (MFTEnumEx): HEVC, VP9 and others come with extensions that a
//! machine may not have.
//!
//! COM by hand (media.rs's `windows`), each method at its index in the Windows SDK's headers. A bitstream is copied into
//! buffers of Media Foundation's; the sizes of what a decoder gives back are checked before a byte of it is read.

use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};

use lilyframe_host::media::codecs::parameter_sets;
use lilyframe_host::media::player::{Colour, Decoder, Matrix, Output, Picture, Platform, Sink};
use lilyframe_host::media::{Codec, SECOND, Sample, Shape, Ticks, Track, allowed_picture};

use super::windows::{Com, Guid, Hresult, Ptr, proc, started};

/// A media type's subtype made of a number (a FOURCC, a WAVE format's tag).
const fn kind(n: u32) -> Guid {
    Guid(n, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71])
}
const fn four(s: &[u8; 4]) -> Guid {
    kind(u32::from_le_bytes(*s))
}

const VIDEO: Guid = four(b"vids");
const AUDIO: Guid = four(b"auds");
const NV12: Guid = four(b"NV12");
const P010: Guid = four(b"P010");
const PCM: Guid = kind(1);
const FLOAT: Guid = kind(3);

const VIDEO_DECODERS: Guid = Guid(0xd6c0_2d4b, 0x6833, 0x45b4, [0x97, 0x1a, 0x05, 0xa4, 0xb0, 0x4b, 0xab, 0x91]);
const AUDIO_DECODERS: Guid = Guid(0x9ea7_3fb4, 0xef7a, 0x4559, [0x8d, 0x5d, 0x71, 0x9d, 0x8f, 0x04, 0x26, 0xc7]);
const IID_IMF_TRANSFORM: Guid = Guid(0xbf94_c121, 0x5b05, 0x4e6f, [0x80, 0x00, 0xba, 0x59, 0x89, 0x61, 0x41, 0x4d]);

const MAJOR_TYPE: Guid = Guid(0x48eb_a18e, 0xf8c9, 0x4687, [0xbf, 0x11, 0x0a, 0x74, 0xc9, 0xf9, 0x6a, 0x8f]);
const SUBTYPE: Guid = Guid(0xf7e3_4c9a, 0x42e8, 0x4714, [0xb7, 0x4b, 0xcb, 0x29, 0xd7, 0x2c, 0x35, 0xe5]);
const FRAME_SIZE: Guid = Guid(0x1652_c33d, 0xd6b2, 0x4012, [0xb8, 0x34, 0x72, 0x03, 0x08, 0x49, 0xa3, 0x7d]);
const INTERLACE_MODE: Guid = Guid(0xe272_4bb8, 0xe676, 0x4806, [0xb4, 0xb2, 0xa8, 0xd6, 0xef, 0xb4, 0x4c, 0xcd]);
const YUV_MATRIX: Guid = Guid(0x3e23_d450, 0x2c75, 0x4d25, [0xa0, 0x0e, 0xb9, 0x16, 0x70, 0xd1, 0x23, 0x27]);
const NOMINAL_RANGE: Guid = Guid(0xc21b_8ee5, 0xb956, 0x4071, [0x8d, 0xaf, 0x32, 0x5e, 0xdf, 0x5c, 0xab, 0x11]);
const APERTURE: Guid = Guid(0xd738_8766, 0x18fe, 0x48c6, [0xa1, 0x77, 0xee, 0x89, 0x48, 0x67, 0xc8, 0xc4]);
const DEFAULT_STRIDE: Guid = Guid(0x644b_4e48, 0x1e02, 0x4516, [0xb0, 0xeb, 0xc0, 0x1c, 0xa9, 0xd4, 0x9a, 0xc6]);
const LOW_LATENCY: Guid = Guid(0x9c27_891a, 0xed7a, 0x40e1, [0x88, 0xe8, 0xb2, 0x27, 0x27, 0xa0, 0x24, 0xee]);
const CHANNELS: Guid = Guid(0x37e4_8bf5, 0x645e, 0x4c5b, [0x89, 0xde, 0xad, 0xa9, 0xe2, 0x9b, 0x69, 0x6a]);
const RATE: Guid = Guid(0x5fae_eae7, 0x0290, 0x4c31, [0x9e, 0x8a, 0xc5, 0x34, 0xf6, 0x8d, 0x9d, 0xba]);
const BYTES_A_SECOND: Guid = Guid(0x1aab_75c8, 0xcfef, 0x451c, [0xab, 0x95, 0xac, 0x03, 0x4b, 0x8e, 0x17, 0x31]);
const BLOCK: Guid = Guid(0x322d_e230, 0x9eeb, 0x43bd, [0xab, 0x7a, 0xff, 0x41, 0x22, 0x51, 0x54, 0x1d]);
const BITS: Guid = Guid(0xf2de_b57f, 0x40fa, 0x4764, [0xaa, 0x33, 0xed, 0x4f, 0x2d, 0x1f, 0xf6, 0x69]);
const USER_DATA: Guid = Guid(0xb6bc_765f, 0x4c3b, 0x40a4, [0xbd, 0x51, 0x25, 0x35, 0xb6, 0x6f, 0xe0, 0x9d]);
const AAC_PAYLOAD: Guid = Guid(0xbfba_be79, 0x7434, 0x4d1c, [0x94, 0xf0, 0x72, 0xa3, 0xb9, 0xe1, 0x71, 0x88]);

const NOT_ACCEPTING: Hresult = 0xC00D_36B5_u32 as i32;
const STREAM_CHANGE: Hresult = 0xC00D_6D61_u32 as i32;
const NEED_MORE_INPUT: Hresult = 0xC00D_6D72_u32 as i32;

/// `MFT_MESSAGE_TYPE`.
const FLUSH: u32 = 0;
const DRAIN: u32 = 1;
const BEGIN_STREAMING: u32 = 0x1000_0000;
const START_OF_STREAM: u32 = 0x1000_0003;

/// The largest buffer a decoder is lent for one picture (8K's, ten bits) or one packet's sound.
const MOST_OUTPUT: u32 = 128 << 20;

fn hex(hr: Hresult) -> String {
    format!("0x{:08X}", hr as u32)
}

/// Media Foundation's own unit: 100 ns.
fn hns(t: Ticks) -> i64 {
    (i128::from(t) * 10_000_000 / i128::from(SECOND)) as i64
}
fn ticks_of(hns: i64) -> Ticks {
    (i128::from(hns) * i128::from(SECOND) / 10_000_000).clamp(i128::from(i64::MIN / 4), i128::from(i64::MAX / 4)) as i64
}

#[repr(C)]
struct RegisteredType {
    major: Guid,
    sub: Guid,
}

type Create = unsafe extern "system" fn(*mut Ptr) -> Hresult;
type CreateBuffer = unsafe extern "system" fn(u32, u32, *mut Ptr) -> Hresult;
type Enumerate = unsafe extern "system" fn(Guid, u32, *const RegisteredType, *const RegisteredType, *mut *mut Ptr, *mut u32) -> Hresult;
type Free = unsafe extern "system" fn(Ptr);

/// mfplat.dll's functions, found together at the first media.
struct Api {
    media_type: Create,
    sample: Create,
    buffer: CreateBuffer,
    enumerate: Enumerate,
    free: Free,
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        if !started() {
            return None;
        }
        // SAFETY: each function under its type, as mfapi.h and combaseapi.h declare it.
        unsafe {
            Some(Api {
                media_type: std::mem::transmute::<Ptr, Create>(proc("mfplat.dll", c"MFCreateMediaType")?),
                sample: std::mem::transmute::<Ptr, Create>(proc("mfplat.dll", c"MFCreateSample")?),
                buffer: std::mem::transmute::<Ptr, CreateBuffer>(proc("mfplat.dll", c"MFCreateAlignedMemoryBuffer")?),
                enumerate: std::mem::transmute::<Ptr, Enumerate>(proc("mfplat.dll", c"MFTEnumEx")?),
                free: std::mem::transmute::<Ptr, Free>(proc("ole32.dll", c"CoTaskMemFree")?),
            })
        }
    })
    .as_ref()
    .ok_or_else(|| "no Media Foundation on this system".into())
}

/// An object a function made, by its answer.
fn made(hr: Hresult, object: Ptr, what: &str) -> Result<Com, String> {
    // (Held at once: whatever the answer, a reference given is given back.)
    let object = (!object.is_null()).then(|| Com(object));
    match object {
        Some(o) if hr >= 0 => Ok(o),
        _ => Err(format!("{what}: {}", hex(hr))),
    }
}

/// IMFAttributes's methods, on a media type or a transform's own.
impl Com {
    fn number(&self, key: &Guid) -> Option<u32> {
        let mut v = 0;
        // SAFETY: GetUINT32 is method 7 of IMFAttributes.
        let hr = unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut u32) -> Hresult>(7)(self.0, key, &mut v) };
        (hr >= 0).then_some(v)
    }
    fn set_number(&self, key: &Guid, v: u32) -> Hresult {
        // SAFETY: SetUINT32 is method 21.
        unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, u32) -> Hresult>(21)(self.0, key, v) }
    }
    fn pair(&self, key: &Guid) -> Option<(u32, u32)> {
        let mut v = 0u64;
        // SAFETY: GetUINT64 is method 8.
        let hr = unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut u64) -> Hresult>(8)(self.0, key, &mut v) };
        (hr >= 0).then_some(((v >> 32) as u32, v as u32))
    }
    fn set_pair(&self, key: &Guid, a: u32, b: u32) -> Hresult {
        // SAFETY: SetUINT64 is method 22.
        unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, u64) -> Hresult>(22)(self.0, key, u64::from(a) << 32 | u64::from(b)) }
    }
    fn guid(&self, key: &Guid) -> Option<Guid> {
        let mut v = kind(0);
        // SAFETY: GetGUID is method 10.
        let hr = unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut Guid) -> Hresult>(10)(self.0, key, &mut v) };
        (hr >= 0).then_some(v)
    }
    fn set_guid(&self, key: &Guid, v: &Guid) -> Hresult {
        // SAFETY: SetGUID is method 24.
        unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *const Guid) -> Hresult>(24)(self.0, key, v) }
    }
    /// A blob of exactly sixteen bytes.
    fn sixteen(&self, key: &Guid) -> Option<[u8; 16]> {
        let (mut b, mut n) = ([0u8; 16], 0u32);
        // SAFETY: GetBlob is method 15; it writes no more than the size given.
        let hr = unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut u8, u32, *mut u32) -> Hresult>(15)(self.0, key, b.as_mut_ptr(), 16, &mut n) };
        (hr >= 0 && n == 16).then_some(b)
    }
    fn set_bytes(&self, key: &Guid, b: &[u8]) -> Hresult {
        // SAFETY: SetBlob is method 26; it copies the bytes given.
        unsafe { self.method::<unsafe extern "system" fn(Ptr, *const Guid, *const u8, u32) -> Hresult>(26)(self.0, key, b.as_ptr(), b.len() as u32) }
    }
}

/// The subtype a codec's samples are given under. None: not decoded here.
fn subtype(codec: Codec) -> Option<Guid> {
    Some(match codec {
        Codec::H264 => four(b"H264"),
        Codec::Hevc => four(b"HEVC"),
        Codec::Vp9 => four(b"VP90"),
        Codec::Av1 => four(b"AV01"),
        Codec::Aac => kind(0x1610),
        Codec::Mp3 => kind(0x55),
        Codec::Opus => kind(0x704F),
        // (Vorbis: no transform of Windows's. FLAC: its own never came back from the second packet of the core's tone.
        // VP8: not tried on a film yet, so not said.)
        Codec::Vp8 | Codec::Vorbis | Codec::Flac | Codec::Pcm => return None,
    })
}

/// What a transform answered when asked for what it decoded.
enum Given {
    Sample(Com),
    /// It wants more first.
    Nothing,
    /// Its output's type changed: it is to be chosen again.
    Changed,
}

/// A decoder of the system's (a synchronous IMFTransform, one stream in, one out).
struct Transform {
    api: &'static Api,
    mft: Com,
    /// What its output buffers are made with: their size and alignment; none when it gives its own.
    lent: Option<(u32, u32)>,
}
// SAFETY: made in the multithreaded apartment, used by one thread at a time.
unsafe impl Send for Transform {}

/// The transforms of the system that decode `codec`, the preferred first.
fn transforms(api: &'static Api, codec: Codec) -> Vec<Com> {
    let Some(sub) = subtype(codec) else { return Vec::new() };
    let (category, major) = if codec.is_video() { (VIDEO_DECODERS, VIDEO) } else { (AUDIO_DECODERS, AUDIO) };
    let input = RegisteredType { major, sub };
    let (mut list, mut n): (*mut Ptr, u32) = (std::ptr::null_mut(), 0);
    // Synchronous ones, this process's too, sorted (MFT_ENUM_FLAG_SYNCMFT | LOCALMFT | SORTANDFILTER).
    // SAFETY: out pointers to locals; the list's `n` references become ours, its memory is given back.
    unsafe {
        let hr = (api.enumerate)(category, 0x51, &input, std::ptr::null(), &mut list, &mut n);
        if hr < 0 || list.is_null() {
            return Vec::new();
        }
        let all = std::slice::from_raw_parts(list, n as usize).iter().filter(|p| !p.is_null()).map(|p| Com(*p)).collect();
        (api.free)(list.cast());
        all
    }
}

impl Transform {
    fn new(codec: Codec) -> Result<Transform, String> {
        let api = api()?;
        let mut why = "no decoder on this system".to_owned();
        for activate in transforms(api, codec) {
            let mut mft = std::ptr::null_mut();
            // SAFETY: IMFActivate::ActivateObject is method 33, after IMFAttributes's.
            let hr = unsafe { activate.method::<unsafe extern "system" fn(Ptr, *const Guid, *mut Ptr) -> Hresult>(33)(activate.0, &IID_IMF_TRANSFORM, &mut mft) };
            match made(hr, mft, "a decoder") {
                Ok(mft) => return Ok(Transform { api, mft, lent: None }),
                Err(e) => why = e,
            }
        }
        Err(why)
    }

    fn message(&self, m: u32) -> Hresult {
        // SAFETY: ProcessMessage is method 23.
        unsafe { self.mft.method::<unsafe extern "system" fn(Ptr, u32, usize) -> Hresult>(23)(self.mft.0, m, 0) }
    }

    fn media_type(&self, major: &Guid, sub: &Guid) -> Result<Com, String> {
        let mut t = std::ptr::null_mut();
        // SAFETY: an out pointer to a local.
        let t = made(unsafe { (self.api.media_type)(&mut t) }, t, "a media type")?;
        t.set_guid(&MAJOR_TYPE, major);
        t.set_guid(&SUBTYPE, sub);
        Ok(t)
    }

    fn set_input(&self, t: &Com) -> Result<(), String> {
        // SAFETY: SetInputType is method 15.
        match unsafe { self.mft.method::<unsafe extern "system" fn(Ptr, u32, Ptr, u32) -> Hresult>(15)(self.mft.0, 0, t.0, 0) } {
            hr if hr < 0 => Err(format!("a stream its decoder refuses: {}", hex(hr))),
            _ => Ok(()),
        }
    }

    /// Chooses its output among those it offers: the first of the best `rank`.
    fn choose(&mut self, rank: impl Fn(&Com) -> Option<u32>) -> Result<Com, String> {
        let mut best: Option<(u32, Com)> = None;
        for i in 0..64 {
            let mut t = std::ptr::null_mut();
            // SAFETY: GetOutputAvailableType is method 14.
            let hr = unsafe { self.mft.method::<unsafe extern "system" fn(Ptr, u32, u32, *mut Ptr) -> Hresult>(14)(self.mft.0, 0, i, &mut t) };
            let Ok(t) = made(hr, t, "an output") else { break };
            if let Some(r) = rank(&t)
                && best.as_ref().is_none_or(|b| r < b.0)
            {
                best = Some((r, t));
            }
        }
        let (_, t) = best.ok_or("a decoder without an output this host reads")?;
        // SAFETY: SetOutputType is method 16; GetOutputStreamInfo, method 7, fills three numbers.
        unsafe {
            let hr = self.mft.method::<unsafe extern "system" fn(Ptr, u32, Ptr, u32) -> Hresult>(16)(self.mft.0, 0, t.0, 0);
            if hr < 0 {
                return Err(format!("an output refused: {}", hex(hr)));
            }
            let mut info = [0u32; 3];
            let hr = self.mft.method::<unsafe extern "system" fn(Ptr, u32, *mut [u32; 3]) -> Hresult>(7)(self.mft.0, 0, &mut info);
            if hr < 0 {
                return Err(format!("an output not described: {}", hex(hr)));
            }
            // (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.)
            self.lent = if info[0] & 0x100 != 0 {
                None
            } else if info[1] > MOST_OUTPUT || info[2] > 4096 {
                return Err("an output too large".into());
            } else {
                Some((info[1].max(1), info[2].saturating_sub(1)))
            };
        }
        Ok(t)
    }

    /// A sample of its own memory, `size` bytes of it.
    fn sample(&self, size: u32, alignment: u32) -> Result<(Com, Com), String> {
        let (mut b, mut s) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: out pointers to locals; AddBuffer is method 42 of IMFSample.
        unsafe {
            let b = made((self.api.buffer)(size, alignment, &mut b), b, "a buffer")?;
            let s = made((self.api.sample)(&mut s), s, "a sample")?;
            let hr = s.method::<unsafe extern "system" fn(Ptr, Ptr) -> Hresult>(42)(s.0, b.0);
            if hr < 0 { Err(format!("a sample not filled: {}", hex(hr))) } else { Ok((s, b)) }
        }
    }

    /// Gives it a coded sample. False: it takes no more before what it holds is asked for.
    fn give(&self, bytes: &[u8], at: i64, lasts: i64, sync: bool) -> Result<bool, String> {
        let size = u32::try_from(bytes.len()).ok().filter(|n| (1..=MOST_OUTPUT).contains(n)).ok_or("an empty sample")?;
        let (sample, buffer) = self.sample(size, 0)?;
        // SAFETY: IMFMediaBuffer's Lock, Unlock and SetCurrentLength are methods 3, 4 and 6: a buffer of `size` bytes at
        // least, filled with as many. IMFSample's SetSampleTime and SetSampleDuration are methods 36 and 38.
        unsafe {
            let (mut p, mut most): (*mut u8, u32) = (std::ptr::null_mut(), 0);
            let hr = buffer.method::<unsafe extern "system" fn(Ptr, *mut *mut u8, *mut u32, *mut u32) -> Hresult>(3)(buffer.0, &mut p, &mut most, std::ptr::null_mut());
            if hr < 0 || p.is_null() || most < size {
                return Err(format!("a buffer not lent: {}", hex(hr)));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            buffer.method::<unsafe extern "system" fn(Ptr) -> Hresult>(4)(buffer.0);
            buffer.method::<unsafe extern "system" fn(Ptr, u32) -> Hresult>(6)(buffer.0, size);
            sample.method::<unsafe extern "system" fn(Ptr, i64) -> Hresult>(36)(sample.0, at);
            sample.method::<unsafe extern "system" fn(Ptr, i64) -> Hresult>(38)(sample.0, lasts);
            if sync {
                // MFSampleExtension_CleanPoint.
                sample.set_number(&Guid(0x9cdf_01d8, 0xa0f0, 0x43ba, [0xb0, 0x77, 0xea, 0xa0, 0x6c, 0xbd, 0x72, 0x8a]), 1);
            }
            // ProcessInput is method 24.
            match self.mft.method::<unsafe extern "system" fn(Ptr, u32, Ptr, u32) -> Hresult>(24)(self.mft.0, 0, sample.0, 0) {
                NOT_ACCEPTING => Ok(false),
                hr if hr < 0 => Err(format!("a sample refused: {}", hex(hr))),
                _ => Ok(true),
            }
        }
    }

    /// Asks it for what it decoded.
    fn take(&self) -> Result<Given, String> {
        /// `MFT_OUTPUT_DATA_BUFFER`.
        #[repr(C)]
        struct OutputBuffer {
            stream: u32,
            sample: Ptr,
            status: u32,
            events: Ptr,
        }
        let ours = match self.lent {
            Some((size, alignment)) => Some(self.sample(size, alignment)?.0),
            None => None,
        };
        let mut out = OutputBuffer { stream: 0, sample: ours.as_ref().map_or(std::ptr::null_mut(), |s| s.0), status: 0, events: std::ptr::null_mut() };
        let mut status = 0;
        // SAFETY: ProcessOutput is method 25: one buffer, as said. What it gives of its own becomes ours.
        let hr = unsafe { self.mft.method::<unsafe extern "system" fn(Ptr, u32, u32, *mut OutputBuffer, *mut u32) -> Hresult>(25)(self.mft.0, 0, 1, &mut out, &mut status) };
        if !out.events.is_null() {
            drop(Com(out.events));
        }
        let given = match ours {
            Some(s) => Some(s),
            None => (!out.sample.is_null()).then(|| Com(out.sample)),
        };
        match (hr, given) {
            (NEED_MORE_INPUT, _) => Ok(Given::Nothing),
            (STREAM_CHANGE, _) => Ok(Given::Changed),
            (hr, _) if hr < 0 => Err(format!("not decoded: {}", hex(hr))),
            (_, Some(s)) => Ok(Given::Sample(s)),
            (_, None) => Ok(Given::Nothing),
        }
    }
}

/// A decoded sample's time.
fn time_of(sample: &Com) -> Option<i64> {
    let mut t = 0i64;
    // SAFETY: GetSampleTime is method 35 of IMFSample.
    let hr = unsafe { sample.method::<unsafe extern "system" fn(Ptr, *mut i64) -> Hresult>(35)(sample.0, &mut t) };
    (hr >= 0).then_some(t)
}

/// Runs `f` with a decoded sample's bytes.
fn read<T>(sample: &Com, f: impl FnOnce(&[u8]) -> Result<T, String>) -> Result<T, String> {
    let mut b = std::ptr::null_mut();
    // SAFETY: ConvertToContiguousBuffer is method 41 of IMFSample; Lock and Unlock are methods 3 and 4 of IMFMediaBuffer:
    // the bytes are read between them, as many as it says it holds.
    unsafe {
        let hr = sample.method::<unsafe extern "system" fn(Ptr, *mut Ptr) -> Hresult>(41)(sample.0, &mut b);
        let b = made(hr, b, "a decoded buffer")?;
        let (mut p, mut most, mut size): (*mut u8, u32, u32) = (std::ptr::null_mut(), 0, 0);
        let hr = b.method::<unsafe extern "system" fn(Ptr, *mut *mut u8, *mut u32, *mut u32) -> Hresult>(3)(b.0, &mut p, &mut most, &mut size);
        if hr < 0 || p.is_null() {
            return Err(format!("a decoded buffer not read: {}", hex(hr)));
        }
        let out = f(std::slice::from_raw_parts(p, size.min(most) as usize));
        b.method::<unsafe extern "system" fn(Ptr) -> Hresult>(4)(b.0);
        out
    }
}

// ---- Pictures ----

/// A picture of ours: its luma, then its chroma of half its size (NV12), without the decoder's margins.
struct Pixels {
    width: usize,
    height: usize,
    bytes: Vec<u8>,
    colour: Colour,
}

impl Pixels {
    /// The bytes of a chroma row: a pair for two columns.
    fn chroma(&self) -> usize {
        self.width.next_multiple_of(2)
    }
}

impl Picture for Pixels {
    fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }
    fn colour(&self) -> Colour {
        self.colour
    }
    fn rgba(&self) -> Option<Vec<u8>> {
        // In 16.16 fixed point, as apple.rs has it.
        let rows = self.colour.rows().map(|r| [r[0], r[1], r[2], r[3] * 255.0 + 0.5].map(|v| (v * 65536.0) as i32));
        let (w, cw) = (self.width, self.chroma());
        let (luma, chroma) = self.bytes.split_at_checked(w * self.height)?;
        let mut out = vec![255u8; w * self.height * 4];
        for (y, (line, l)) in out.chunks_exact_mut(w * 4).zip(luma.chunks_exact(w)).enumerate() {
            let c = chroma.get(y / 2 * cw..)?.get(..cw)?;
            for ((px, l), c) in line.chunks_mut(8).zip(l.chunks(2)).zip(c.chunks_exact(2)) {
                let (u, v) = (i32::from(c[0]), i32::from(c[1]));
                let add = rows.map(|r| r[1] * u + r[2] * v + r[3]);
                for (px, l) in px.chunks_exact_mut(4).zip(l) {
                    for i in 0..3 {
                        px[i] = ((rows[i][0] * i32::from(*l) + add[i]) >> 16).clamp(0, 255) as u8;
                    }
                }
            }
        }
        Some(out)
    }
    fn luma(&self) -> Option<Vec<u8>> {
        self.bytes.get(..self.width * self.height).map(<[u8]>::to_vec)
    }
}

/// How a decoder lays its pictures out.
#[derive(Clone, Copy, Debug)]
struct Layout {
    /// The whole of it: the bytes of a row, and the rows of its luma.
    stride: usize,
    rows: usize,
    /// What is seen of it.
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    /// Its samples have ten bits (P010).
    deep: bool,
    colour: Colour,
}

impl Layout {
    /// From an output's type; what the type does not say, the track does.
    fn of(t: &Com, track: &Track) -> Result<Layout, String> {
        let Shape::Video { width, height, .. } = track.shape else { return Err("no pictures".into()) };
        let (w, h) = t.pair(&FRAME_SIZE).ok_or("pictures of no size")?;
        // (A decoder's margins may take a picture of the largest size a little further.)
        if w == 0 || h == 0 || !allowed_picture(w, h) && !allowed_picture(w.saturating_sub(64), h.saturating_sub(64)) {
            return Err(format!("pictures of {w} by {h}"));
        }
        let deep = t.guid(&SUBTYPE) == Some(P010);
        let least = w as usize * if deep { 2 } else { 1 };
        let stride = t.number(&DEFAULT_STRIDE).map_or(least, |s| s as usize);
        if !(least..=least + 4096).contains(&stride) {
            return Err("pictures of an unknown layout".into());
        }
        // `MFVideoArea`: two offsets (a fraction, then a whole number), a size.
        let seen = t.sixteen(&APERTURE).and_then(|b| {
            let offset = |i: usize| i16::from_le_bytes([b[i + 2], b[i + 3]]);
            let size = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
            let all = [i32::from(offset(0)), i32::from(offset(4)), size(8), size(12)];
            let [x, y, sw, sh] = all.map(|v| u32::try_from(v).unwrap_or(u32::MAX));
            (sw > 0 && sh > 0 && x.checked_add(sw)? <= w && y.checked_add(sh)? <= h).then_some((x & !1, y & !1, sw, sh))
        });
        let (left, top, width, height) = seen.unwrap_or((0, 0, width.clamp(1, w), height.clamp(1, h)));
        // `MFVideoTransferMatrix`, `MFNominalRange`. A VP9's own numbers (ISO 23001-8) are in its vpcC.
        let said = match (track.codec, track.setup.get(9)) {
            (Codec::Vp9, Some(1)) => Some(Matrix::Bt709),
            (Codec::Vp9, Some(5 | 6)) => Some(Matrix::Bt601),
            (Codec::Vp9, Some(9)) => Some(Matrix::Bt2020),
            (Codec::Vp9, _) => None,
            _ => match t.number(&YUV_MATRIX) {
                Some(1) => Some(Matrix::Bt709),
                Some(2) => Some(Matrix::Bt601),
                Some(4 | 5) => Some(Matrix::Bt2020),
                _ => None,
            },
        };
        // (Not said: as its size's television had it.)
        let matrix = said.unwrap_or(if height >= 720 { Matrix::Bt709 } else { Matrix::Bt601 });
        let full = t.number(&NOMINAL_RANGE) == Some(1);
        Ok(Layout {
            stride,
            rows: h as usize,
            left: left as usize,
            top: top as usize,
            width: width as usize,
            height: height as usize,
            deep,
            colour: Colour { matrix, full },
        })
    }

    /// What is seen of a decoded picture, copied.
    fn copy(&self, b: &[u8]) -> Result<Pixels, String> {
        let short = || "a picture cut short".to_owned();
        let unit = if self.deep { 2 } else { 1 };
        let pairs = self.width.next_multiple_of(2);
        let mut bytes = Vec::with_capacity(self.width * self.height + pairs * self.height.div_ceil(2));
        let mut row = |start: usize, n: usize| {
            let from = b.get(start..).and_then(|b| b.get(..n * unit)).ok_or_else(short)?;
            if self.deep {
                // (The eight high bits of each.)
                bytes.extend(from.chunks_exact(2).map(|s| s[1]));
            } else {
                bytes.extend_from_slice(from);
            }
            Ok::<_, String>(())
        };
        for y in 0..self.height {
            row((self.top + y) * self.stride + self.left * unit, self.width)?;
        }
        for y in 0..self.height.div_ceil(2) {
            row((self.rows + self.top / 2 + y) * self.stride + self.left * unit, pairs.min(self.stride / unit - self.left))?;
        }
        Ok(Pixels { width: self.width, height: self.height, bytes, colour: self.colour })
    }
}

/// A picture given to the decoder, until it comes back.
#[derive(Clone, Copy)]
struct Waiting {
    /// Its time as the decoder has it.
    at: i64,
    pts: Ticks,
    duration: Ticks,
    show: bool,
}

struct Pictures {
    transform: Transform,
    track: Track,
    sink: Arc<dyn Sink>,
    layout: Option<Layout>,
    /// H.264, HEVC: the bytes of a unit's length. None: the samples are given as they are.
    length: Option<usize>,
    /// What goes before each picture that stands alone: H.264's and HEVC's parameter sets, each after a start code; an
    /// AV1's sequence header, which its container may keep apart.
    sets: Vec<u8>,
    waiting: VecDeque<Waiting>,
    /// The samples since the last that stands alone, to be decoded again after a flush: a transform that is drained forgets
    /// the pictures the next are made from.
    group: Vec<(Arc<[u8]>, i64, i64)>,
    /// Their bytes, and the most of them.
    weight: usize,
    most: usize,
    /// It was drained since.
    drained: bool,
}

/// The most of a group kept to be decoded again. A longer one is not drained before its end.
const MOST_GROUP: usize = 2048;
const MOST_GROUP_BYTES: usize = 32 << 20;

const START_CODE: [u8; 4] = [0, 0, 0, 1];

impl Pictures {
    fn new(track: &Track, sink: Arc<dyn Sink>) -> Result<Pictures, String> {
        let Shape::Video { width, height, .. } = track.shape else { return Err("no pictures".into()) };
        let sub = subtype(track.codec).ok_or("not decoded here")?;
        // The bytes of a unit's length: in avcC's fifth byte, in hvcC's twenty-second.
        let place = match track.codec {
            Codec::H264 => Some(4),
            Codec::Hevc => Some(21),
            _ => None,
        };
        let (length, sets) = match place {
            Some(i) => {
                let length = usize::from(track.setup.get(i).ok_or("a stream without its configuration")? & 3) + 1;
                // (An avc3 or an hev1 keeps its sets among its pictures.)
                let sets = parameter_sets(track.codec, &track.setup).unwrap_or_default();
                (Some(length), sets.iter().flat_map(|s| START_CODE.iter().chain(s.iter())).copied().collect())
            }
            // (After av1C's four bytes.)
            None if track.codec == Codec::Av1 => (None, track.setup.get(4..).unwrap_or_default().to_vec()),
            None => (None, Vec::new()),
        };
        let transform = Transform::new(track.codec)?;
        // Its pictures as soon as they can be shown, in the order they are shown in: it would keep a dozen otherwise, and
        // the player counts those it waits for.
        let mut own = std::ptr::null_mut();
        // SAFETY: GetAttributes is method 8 of IMFTransform.
        let hr = unsafe { transform.mft.method::<unsafe extern "system" fn(Ptr, *mut Ptr) -> Hresult>(8)(transform.mft.0, &mut own) };
        if let Ok(own) = made(hr, own, "a decoder's settings") {
            own.set_number(&LOW_LATENCY, 1);
        }
        let input = transform.media_type(&VIDEO, &sub)?;
        input.set_pair(&FRAME_SIZE, width, height);
        // MFVideoInterlace_MixedInterlaceOrProgressive.
        input.set_number(&INTERLACE_MODE, 7);
        transform.set_input(&input)?;
        let mut p = Pictures { transform, track: track.clone(), sink, layout: None, length, sets, waiting: VecDeque::new(), group: Vec::new(), weight: 0, most: MOST_GROUP_BYTES, drained: false };
        p.choose()?;
        p.transform.message(BEGIN_STREAMING);
        p.transform.message(START_OF_STREAM);
        Ok(p)
    }

    fn choose(&mut self) -> Result<(), String> {
        let t = self.transform.choose(|t| match t.guid(&SUBTYPE)? {
            NV12 => Some(0),
            P010 => Some(1),
            _ => None,
        })?;
        self.layout = Some(Layout::of(&t, &self.track)?);
        Ok(())
    }

    /// Hands over what is decoded.
    fn pull(&mut self) -> Result<(), String> {
        // (More changes in a row than any stream has: a decoder that turns in circles.)
        let mut changes = 0;
        loop {
            match self.transform.take()? {
                Given::Nothing => return Ok(()),
                Given::Changed => {
                    changes += 1;
                    if changes > 8 {
                        return Err("a decoder that never settles".into());
                    }
                    self.choose()?;
                }
                Given::Sample(s) => self.picture(&s),
            }
        }
    }

    fn picture(&mut self, sample: &Com) {
        let at = time_of(sample);
        let i = self.waiting.iter().position(|w| Some(w.at) == at);
        // (One of a time never given: its place is the oldest's.)
        let Some(this) = self.waiting.remove(i.unwrap_or(0)) else { return };
        // They come in the order they are shown in: those before this one will not.
        let gone: Vec<Waiting> = self.waiting.iter().filter(|w| w.pts < this.pts).copied().collect();
        self.waiting.retain(|w| w.pts >= this.pts);
        for w in gone {
            self.lost(w, "a picture not decoded");
        }
        if this.show {
            let picture = match &self.layout {
                Some(l) => read(sample, |b| l.copy(b)),
                None => Err("a picture of no layout".into()),
            };
            self.sink.picture(this.pts, this.duration, picture.map(|p| Arc::new(p) as Arc<dyn Picture>));
        }
    }

    fn lost(&self, w: Waiting, why: &str) {
        if w.show {
            self.sink.picture(w.pts, w.duration, Err(why.into()));
        }
    }

    /// A sample as the decoder reads it: H.264's and HEVC's units after start codes, the parameter sets before each
    /// picture that stands alone. None: a length that goes beyond the sample.
    fn stream(&self, bytes: &[u8], sync: bool) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(bytes.len() + self.sets.len() + 64);
        if sync {
            out.extend_from_slice(&self.sets);
        }
        let Some(length) = self.length else {
            out.extend_from_slice(bytes);
            return Some(out);
        };
        let mut rest = bytes;
        while !rest.is_empty() {
            let (n, after) = rest.split_at_checked(length)?;
            let n = n.iter().fold(0usize, |v, b| v << 8 | usize::from(*b));
            let (unit, after) = after.split_at_checked(n)?;
            if !unit.is_empty() {
                out.extend_from_slice(&START_CODE);
                out.extend_from_slice(unit);
            }
            rest = after;
        }
        Some(out)
    }

    fn give(&mut self, bytes: &[u8], (at, lasts): (i64, i64), sync: bool) -> Result<(), String> {
        let bytes = self.stream(bytes, sync).ok_or("a picture cut short")?;
        let mut given = self.transform.give(&bytes, at, lasts, sync)?;
        if !given {
            // (It is full: what it holds is taken first.)
            self.pull()?;
            given = self.transform.give(&bytes, at, lasts, sync)?;
        }
        if given { self.pull() } else { Err("a decoder that takes nothing".into()) }
    }

    /// After a flush in the middle of a group: the group again, for the pictures that follow to be made from. None of it is
    /// shown again.
    fn again(&mut self) {
        let group = std::mem::take(&mut self.group);
        for (i, (bytes, at, lasts)) in group.iter().enumerate() {
            self.waiting.push_back(Waiting { at: *at, pts: ticks_of(*at), duration: 0, show: false });
            let _ = self.give(bytes, (*at, *lasts), i == 0);
        }
        self.group = group;
    }
}

impl Decoder for Pictures {
    fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
        let when = (hns(s.pts), hns(s.duration.max(1)));
        let drained = std::mem::take(&mut self.drained);
        if s.sync {
            (self.group, self.weight) = (Vec::new(), 0);
        } else if drained {
            self.again();
        }
        self.weight += s.bytes.len();
        if (s.sync || (1..MOST_GROUP).contains(&self.group.len())) && self.weight <= self.most {
            self.group.push((s.bytes.clone(), when.0, when.1));
        } else {
            self.group = Vec::new();
        }
        self.waiting.push_back(Waiting { at: when.0, pts: s.pts, duration: s.duration, show });
        let done = self.give(&s.bytes, when, s.sync);
        // (The one refused is counted by the player.)
        if done.is_err()
            && let Some(i) = self.waiting.iter().rposition(|w| w.pts == s.pts)
        {
            self.waiting.remove(i);
        }
        done
    }

    fn flush(&mut self) {
        // (Drained, a group that is not kept could not go on: a 4K film would show nothing until the next, or be given up.
        // The few pictures it still holds come with the next samples.)
        if !self.group.is_empty() {
            self.end();
        }
    }

    fn end(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        self.transform.message(DRAIN);
        let _ = self.pull();
        for w in std::mem::take(&mut self.waiting) {
            self.lost(w, "a picture kept by its decoder");
        }
        self.drained = true;
        self.transform.message(FLUSH);
        self.transform.message(START_OF_STREAM);
    }
}

// ---- Sound ----

/// A packet's sound: when it starts, and its samples, left and right.
pub(super) type Heard = (Ticks, Vec<[f32; 2]>);

/// How a decoder writes its samples.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Written {
    float: bool,
    bits: u32,
    channels: usize,
    rate: u32,
}

impl Written {
    fn of(t: &Com) -> Option<Written> {
        let float = match t.guid(&SUBTYPE)? {
            FLOAT => true,
            PCM => false,
            _ => return None,
        };
        let w = Written { float, bits: t.number(&BITS)?, channels: t.number(&CHANNELS)? as usize, rate: t.number(&RATE)? };
        w.sound().then_some(w)
    }
    fn sound(&self) -> bool {
        (if self.float { self.bits == 32 } else { matches!(self.bits, 8 | 16 | 24 | 32) }) && (1..=32).contains(&self.channels) && (4000..=384_000).contains(&self.rate)
    }

    /// Its samples mixed down to left and right.
    fn stereo(&self, b: &[u8], out: &mut Vec<[f32; 2]>) {
        let size = self.bits as usize / 8;
        let one = |s: &[u8]| match (self.float, s) {
            (true, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
            // (WAV's eight bits have no sign.)
            (false, &[a]) => (f32::from(a) - 128.0) / 128.0,
            (false, &[a, b]) => f32::from(i16::from_le_bytes([a, b])) / 32768.0,
            (false, &[a, b, c]) => i32::from_le_bytes([0, a, b, c]) as f32 / 2_147_483_648.0,
            (false, &[a, b, c, d]) => i32::from_le_bytes([a, b, c, d]) as f32 / 2_147_483_648.0,
            _ => 0.0,
        };
        // What each channel gives to each side (WAVE's order: left, right, centre, low, then those behind).
        const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
        let gains: Vec<[f32; 2]> = (0..self.channels)
            .map(|c| match (self.channels, c) {
                (1, _) => [1.0, 1.0],
                (_, 0) => [1.0, 0.0],
                (_, 1) => [0.0, 1.0],
                (4, 2) => [HALF, 0.0],
                (4, 3) => [0.0, HALF],
                (_, 2) => [HALF, HALF],
                (6.., 3) => [0.0, 0.0],
                (n, c) if (c - usize::from(n >= 6)).is_multiple_of(2) => [0.0, HALF],
                _ => [HALF, 0.0],
            })
            .collect();
        // (No louder than one channel at its loudest.)
        let most = gains.iter().map(|g| g[0]).sum::<f32>().max(1.0);
        out.extend(b.chunks_exact(size * self.channels).map(|frame| {
            let mut s = [0.0f32; 2];
            for (v, g) in frame.chunks_exact(size).map(one).zip(&gains) {
                let v = if v.is_finite() { v } else { 0.0 };
                s[0] += v * g[0];
                s[1] += v * g[1];
            }
            s.map(|v| v / most)
        }));
    }
}

/// Coded packets to samples, left and right, at the rate their decoder gives.
pub(super) struct Sound {
    /// None: the packets are samples already.
    transform: Option<Transform>,
    pub(super) track: Track,
    written: Written,
    /// The time of the next sample given out. None: the next packet's own says it.
    pub(super) next: Option<Ticks>,
}

impl Sound {
    pub(super) fn new(track: &Track) -> Result<Sound, String> {
        let Shape::Audio { rate, channels, bits } = track.shape else { return Err("no sound".into()) };
        if track.codec == Codec::Pcm {
            let written = Written { float: *track.setup == *b"f", bits: bits.into(), channels: channels.into(), rate };
            return if written.sound() { Ok(Sound { transform: None, track: track.clone(), written, next: None }) } else { Err("samples of an unknown form".into()) };
        }
        let sub = subtype(track.codec).ok_or("not decoded here")?;
        let transform = Transform::new(track.codec)?;
        let input = transform.media_type(&AUDIO, &sub)?;
        input.set_number(&RATE, rate);
        input.set_number(&CHANNELS, channels.into());
        // (What follows a WAVEFORMATEX in each format's own structure.)
        let setup: Vec<u8> = match track.codec {
            Codec::Aac => {
                input.set_number(&BITS, 16);
                input.set_number(&AAC_PAYLOAD, 0);
                // HEAACWAVEINFO: raw frames, a profile not said, then the AudioSpecificConfig.
                [&[0, 0, 0xFE, 0, 0, 0, 0, 0, 0, 0, 0, 0], &track.setup[..]].concat()
            }
            Codec::Mp3 => {
                input.set_number(&BLOCK, 1);
                input.set_number(&BYTES_A_SECOND, 16_000);
                // MPEGLAYER3WAVEFORMAT: its id, no padding said, a frame's size, one a block, no delay.
                vec![1, 0, 2, 0, 0, 0, 0, 4, 1, 0, 0, 0]
            }
            _ => track.setup.to_vec(),
        };
        if !setup.is_empty() {
            input.set_bytes(&USER_DATA, &setup);
        }
        transform.set_input(&input)?;
        let mut s = Sound { transform: Some(transform), track: track.clone(), written: Written { float: true, bits: 32, channels: 2, rate }, next: None };
        s.choose()?;
        if let Some(t) = &s.transform {
            t.message(BEGIN_STREAMING);
            t.message(START_OF_STREAM);
        }
        Ok(s)
    }

    pub(super) fn rate(&self) -> u32 {
        self.written.rate
    }

    fn choose(&mut self) -> Result<(), String> {
        let Some(t) = &mut self.transform else { return Ok(()) };
        // Floats first; the stream's own rate before another, then as many channels as it has.
        let Shape::Audio { channels, .. } = self.track.shape else { return Err("no sound".into()) };
        let t = t.choose(|t| {
            let w = Written::of(t)?;
            Some(u32::from(!w.float) * 100 + u32::from(w.channels != usize::from(channels)) * 10 + u32::from(w.bits != 32))
        })?;
        self.written = Written::of(&t).ok_or("samples of an unknown form")?;
        Ok(())
    }

    pub(super) fn reset(&mut self) {
        self.next = None;
        if let Some(t) = &self.transform {
            t.message(FLUSH);
            t.message(START_OF_STREAM);
        }
    }

    /// A packet's samples, and when they start. None: it gave none (the first of some codecs only primes the next).
    pub(super) fn decode(&mut self, s: &Sample) -> Result<Option<Heard>, String> {
        let done = self.packet(s);
        if done.is_err() {
            self.reset();
        }
        done
    }

    fn packet(&mut self, s: &Sample) -> Result<Option<Heard>, String> {
        let mut out = Vec::new();
        let mut first = None;
        // A hole, or another place: what is decoded next does not follow. (A decoder holds a packet or two.)
        if self.transform.is_some() && self.next.is_some_and(|n| (n - s.pts).abs() > SECOND / 5) {
            self.reset();
        }
        if self.transform.is_none() {
            self.written.stereo(&s.bytes, &mut out);
            first = Some(s.pts);
        } else {
            let (at, lasts) = (hns(s.pts), hns(s.duration.max(1)));
            let mut given = false;
            // (Asked again when it was full, or when its form changed: a few turns.)
            for _ in 0..64 {
                let Some(t) = &self.transform else { break };
                if !given {
                    given = t.give(&s.bytes, at, lasts, true)?;
                }
                match t.take()? {
                    Given::Nothing if given => break,
                    Given::Nothing => return Err("a decoder that takes nothing".into()),
                    Given::Changed => {
                        let was = self.written;
                        self.choose()?;
                        if was.rate != self.written.rate {
                            // (What was decoded at another rate is not joined to what follows.)
                            out.clear();
                            first = None;
                        }
                    }
                    Given::Sample(sample) => {
                        if first.is_none() {
                            first = time_of(&sample).map(ticks_of);
                        }
                        read(&sample, |b| {
                            self.written.stereo(b, &mut out);
                            Ok(())
                        })?;
                        // (Two seconds of sound in one packet: none of these codecs has it.)
                        if out.len() > 2 * 384_000 {
                            return Err("a packet of too much sound".into());
                        }
                    }
                }
            }
        }
        if out.is_empty() {
            return Ok(None);
        }
        let lasts = out.len() as i64 * SECOND / i64::from(self.written.rate);
        // (Packets joined by their own times click, WebM rounding them to the millisecond: one follows the other, but for a
        // hole.)
        let at = match (self.next, first) {
            (Some(n), Some(f)) if (n - f).abs() > SECOND / 50 => f,
            (Some(n), _) => n,
            (None, f) => f.unwrap_or(s.pts + s.duration - lasts),
        };
        self.next = Some(at + lasts);
        Ok(Some((at, out)))
    }
}

/// This system's decoders.
pub struct Foundation;

impl Platform for Foundation {
    fn decodes(&self, codec: Codec) -> bool {
        // (Asked of the system once each: a page asks often.)
        static KNOWN: [OnceLock<bool>; 7] = [const { OnceLock::new() }; 7];
        let i = match codec {
            Codec::Pcm => return true,
            Codec::H264 => 0,
            Codec::Hevc => 1,
            Codec::Vp9 => 2,
            Codec::Aac => 3,
            Codec::Mp3 => 4,
            Codec::Opus => 5,
            Codec::Av1 => 6,
            Codec::Vp8 | Codec::Vorbis | Codec::Flac => return false,
        };
        *KNOWN[i].get_or_init(|| api().is_ok_and(|api| !transforms(api, codec).is_empty()))
    }
    fn decoder(&self, track: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
        Ok(Box::new(Pictures::new(track, sink)?))
    }
    fn output(&self) -> Result<Box<dyn Output>, String> {
        Ok(Box::new(super::wasapi::Speaker::new()?))
    }
}

#[cfg(test)]
pub(super) mod tests;
