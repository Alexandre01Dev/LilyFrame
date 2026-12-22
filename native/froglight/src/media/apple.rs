//! macOS's decoders and clock for the media core (lilyframe-host/src/media): pictures by VideoToolbox, in surfaces the
//! GPU reads as they are; sound decoded to PCM by AudioToolbox's converter and given to AVFoundation's sample buffer
//! renderer, whose synchronizer is the clock that everything follows.
//!
//! No AVPlayer: it loads its files itself (without the page's cookies, its CORS or the refusal of private addresses),
//! plays no WebM, and leaves nothing to a Media Source. The sound is decoded here rather than by the renderer so that
//! each codec goes one way, that a packet's samples are counted (WebM rounds its times to the millisecond: packets
//! joined by their own times click), and that a test hears it.
//!
//! The frameworks are opened at the first media played (dlopen): a page without any does not pay for them. A
//! bitstream is copied into the decoders' own memory; what they give back is only read.

use std::ffi::{CStr, c_char, c_void};
use std::sync::{Arc, OnceLock};

use lilyframe_host::media::player::{Clock, Colour, Decoder, Matrix, Output, Picture, Platform, Sink, Veil};
use lilyframe_host::media::codecs::{hevc_alpha, parameter_sets};
use lilyframe_host::media::{Codec, SECOND, Sample, Shape, Ticks, Track};

use crate::view_surface::{Id, class, msg};

type Cf = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

const VALID: u32 = 1;

impl CMTime {
    /// The core's own unit: a time scale of 32 bits holds it.
    const SCALE: i32 = 705_600_000;
    fn of(t: Ticks) -> CMTime {
        const { assert!(SECOND == CMTime::SCALE as i64) };
        CMTime { value: t, timescale: CMTime::SCALE, flags: VALID, epoch: 0 }
    }
    fn ticks(self) -> Ticks {
        if self.flags & VALID == 0 || self.timescale <= 0 {
            return 0;
        }
        (i128::from(self.value) * i128::from(SECOND) / i128::from(self.timescale)).clamp(i128::from(i64::MIN / 4), i128::from(i64::MAX / 4)) as i64
    }
}

#[repr(C)]
struct Timing {
    duration: CMTime,
    pts: CMTime,
    dts: CMTime,
}

/// `AudioStreamBasicDescription`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Asbd {
    rate: f64,
    format: u32,
    flags: u32,
    packet_bytes: u32,
    packet_frames: u32,
    frame_bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct PacketDescription {
    start: i64,
    frames: u32,
    bytes: u32,
}

#[repr(C)]
struct BufferList {
    count: u32,
    _aligned: u32,
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

#[repr(C)]
struct CallbackRecord {
    call: extern "C" fn(*mut c_void, *mut c_void, i32, u32, Cf, CMTime, CMTime),
    context: *mut c_void,
}

const fn four(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// The functions used, by framework, found together at the first media.
macro_rules! api {
    ($($path:literal { $(fn $name:ident($($arg:ty),*) $(-> $ret:ty)?;)* $(static $constant:ident;)* })*) => {
        #[allow(non_snake_case)]
        struct Api {
            $($($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* $($constant: Cf,)*)*
        }
        impl Api {
            fn open() -> Result<Api, String> {
                Ok(Api {
                    $(
                        // SAFETY: each function under its C type, as its header declares it.
                        $($name: unsafe { find(concat!($path, "\0"), concat!(stringify!($name), "\0"))? },)*
                        // SAFETY: a constant is a variable that holds a CFStringRef.
                        $($constant: unsafe { *find::<*const Cf>(concat!($path, "\0"), concat!(stringify!($constant), "\0"))? },)*
                    )*
                })
            }
        }
    };
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// # Safety
/// `T` is the C type of the function of that name, or a pointer to the variable's.
unsafe fn find<T: Copy>(path: &str, name: &str) -> Result<T, String> {
    const { assert!(size_of::<T>() == size_of::<*mut c_void>()) };
    // SAFETY: two strings that end with a zero; the pointer found is read as the pointer type the caller answers for.
    unsafe {
        let library = dlopen(path.as_ptr().cast(), 2 /* RTLD_NOW */);
        let p = if library.is_null() { library } else { dlsym(library, name.as_ptr().cast()) };
        if p.is_null() { Err(format!("{} is missing", &name[..name.len() - 1])) } else { Ok(std::mem::transmute_copy(&p)) }
    }
}

type InputProc = extern "C" fn(*mut c_void, *mut u32, *mut BufferList, *mut *mut PacketDescription, *mut c_void) -> i32;

api! {
    "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation" {
        fn CFRelease(Cf);
        fn CFRetain(Cf) -> Cf;
        fn CFEqual(Cf, Cf) -> u8;
        fn CFDataCreate(Cf, *const u8, isize) -> Cf;
        fn CFNumberCreate(Cf, isize, *const c_void) -> Cf;
        fn CFArrayCreate(Cf, *const Cf, isize, *const c_void) -> Cf;
        fn CFDictionaryCreate(Cf, *const Cf, *const Cf, isize, *const c_void, *const c_void) -> Cf;
        fn CFStringCreateWithCString(Cf, *const c_char, u32) -> Cf;
        static kCFBooleanTrue;
    }
    "/System/Library/Frameworks/CoreMedia.framework/CoreMedia" {
        fn CMVideoFormatDescriptionCreate(Cf, u32, i32, i32, Cf, *mut Cf) -> i32;
        fn CMVideoFormatDescriptionCreateFromH264ParameterSets(Cf, usize, *const *const u8, *const usize, i32, *mut Cf) -> i32;
        fn CMVideoFormatDescriptionCreateFromHEVCParameterSets(Cf, usize, *const *const u8, *const usize, i32, Cf, *mut Cf) -> i32;
        fn CMFormatDescriptionGetExtension(Cf, Cf) -> Cf;
        fn CMAudioFormatDescriptionCreate(Cf, *const Asbd, usize, *const c_void, usize, *const c_void, Cf, *mut Cf) -> i32;
        fn CMBlockBufferCreateWithMemoryBlock(Cf, *mut c_void, usize, Cf, *const c_void, usize, usize, u32, *mut Cf) -> i32;
        fn CMBlockBufferReplaceDataBytes(*const c_void, Cf, usize, usize) -> i32;
        fn CMSampleBufferCreateReady(Cf, Cf, Cf, isize, isize, *const Timing, isize, *const usize, *mut Cf) -> i32;
        fn CMAudioSampleBufferCreateReadyWithPacketDescriptions(Cf, Cf, Cf, isize, CMTime, *const PacketDescription, *mut Cf) -> i32;
        fn CMTimebaseGetTime(Cf) -> CMTime;
        static kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms;
        static kCMFormatDescriptionExtension_ContainsAlphaChannel;
        static kCMFormatDescriptionExtension_AlphaChannelMode;
        static kCMFormatDescriptionAlphaChannelMode_PremultipliedAlpha;
        static kCMFormatDescriptionAlphaChannelMode_StraightAlpha;
    }
    "/System/Library/Frameworks/CoreVideo.framework/CoreVideo" {
        fn CVPixelBufferGetIOSurface(Cf) -> *mut c_void;
        fn CVPixelBufferGetWidth(Cf) -> usize;
        fn CVPixelBufferGetHeight(Cf) -> usize;
        fn CVPixelBufferGetPixelFormatType(Cf) -> u32;
        fn CVPixelBufferLockBaseAddress(Cf, u64) -> i32;
        fn CVPixelBufferUnlockBaseAddress(Cf, u64) -> i32;
        fn CVPixelBufferGetBaseAddressOfPlane(Cf, usize) -> *const u8;
        fn CVPixelBufferGetBytesPerRowOfPlane(Cf, usize) -> usize;
        fn CVBufferCopyAttachment(Cf, Cf, *mut u32) -> Cf;
        static kCVPixelBufferPixelFormatTypeKey;
        static kCVPixelBufferIOSurfacePropertiesKey;
        static kCVImageBufferYCbCrMatrixKey;
        static kCVImageBufferColorPrimariesKey;
        static kCVImageBufferTransferFunctionKey;
        static kCVImageBufferYCbCrMatrix_ITU_R_601_4;
        static kCVImageBufferYCbCrMatrix_ITU_R_709_2;
        static kCVImageBufferYCbCrMatrix_ITU_R_2020;
        static kCVImageBufferAlphaChannelModeKey;
        static kCVImageBufferAlphaChannelMode_PremultipliedAlpha;
    }
    "/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox" {
        fn VTIsHardwareDecodeSupported(u32) -> u8;
        fn VTRegisterSupplementalVideoDecoderIfAvailable(u32);
        fn VTDecompressionSessionCreate(Cf, Cf, Cf, Cf, *const CallbackRecord, *mut Cf) -> i32;
        fn VTDecompressionSessionDecodeFrame(Cf, Cf, u32, *mut c_void, *mut u32) -> i32;
        fn VTDecompressionSessionFinishDelayedFrames(Cf) -> i32;
        fn VTDecompressionSessionWaitForAsynchronousFrames(Cf) -> i32;
        fn VTDecompressionSessionInvalidate(Cf);
    }
    "/System/Library/Frameworks/AudioToolbox.framework/AudioToolbox" {
        fn AudioFormatGetProperty(u32, u32, *const c_void, *mut u32, *mut c_void) -> i32;
        fn AudioConverterNew(*const Asbd, *const Asbd, *mut *mut c_void) -> i32;
        fn AudioConverterDispose(*mut c_void) -> i32;
        fn AudioConverterReset(*mut c_void) -> i32;
        fn AudioConverterSetProperty(*mut c_void, u32, u32, *const c_void) -> i32;
        fn AudioConverterFillComplexBuffer(*mut c_void, InputProc, *mut c_void, *mut u32, *mut BufferList, *mut PacketDescription) -> i32;
    }
}

// SAFETY: functions, and constants of the frameworks that nobody changes.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(Api::open).as_ref().map_err(Clone::clone)
}

/// A Core Foundation object of ours (+1), let go with it.
struct Owned(Cf, &'static Api);
// SAFETY: a counted reference, its count atomic; the objects kept here are used by one thread at a time, or only read.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the reference taken when it was made.
        unsafe { (self.1.CFRelease)(self.0) }
    }
}

impl Api {
    /// What a `Create` function gave.
    fn made(&'static self, status: i32, object: Cf, what: &str) -> Result<Owned, String> {
        if status == 0 && !object.is_null() { Ok(Owned(object, self)) } else { Err(format!("{what}: {status}")) }
    }

    fn dictionary(&'static self, pairs: &[(Cf, &Owned)]) -> Result<Owned, String> {
        let (keys, values): (Vec<Cf>, Vec<Cf>) = pairs.iter().map(|p| (p.0, p.1.0)).unzip();
        // SAFETY: two lists of as many live objects, retained by the dictionary.
        let d = unsafe { (self.CFDictionaryCreate)(std::ptr::null(), keys.as_ptr(), values.as_ptr(), keys.len() as isize, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks) };
        self.made(0, d, "a dictionary")
    }

    /// Bytes copied into a block of the framework's own.
    fn block(&'static self, bytes: &[u8]) -> Result<Owned, String> {
        let mut block = std::ptr::null();
        // SAFETY: memory asked of the default allocator at once (kCMBlockBufferAssureMemoryNow), then filled whole.
        unsafe {
            let status = (self.CMBlockBufferCreateWithMemoryBlock)(std::ptr::null(), std::ptr::null_mut(), bytes.len(), std::ptr::null(), std::ptr::null(), 0, bytes.len(), 1, &mut block);
            let block = self.made(status, block, "a block")?;
            match (self.CMBlockBufferReplaceDataBytes)(bytes.as_ptr().cast(), block.0, 0, bytes.len()) {
                0 => Ok(block),
                e => Err(format!("a block filled: {e}")),
            }
        }
    }
}

// ---- Pictures ----

/// A picture in the decoder's own surface.
struct Pixels(Owned);

/// Luma, chroma of half its size, then an alpha of the luma's (kCVPixelFormatType_420YpCbCr8VideoRange_8A_TriPlanar).
const WITH_ALPHA: u32 = four(b"v0a8");

impl Pixels {
    /// Runs `f` with a plane's bytes and the length of its rows, once it is known to hold `w` bytes a row, `h` rows. The
    /// buffer is locked by the caller.
    fn plane(&self, i: usize, w: usize, h: usize) -> Option<(&[u8], usize)> {
        let (b, api) = (self.0.0, self.0.1);
        // SAFETY: a locked buffer's plane, within the rows the buffer says it has.
        unsafe {
            let (p, stride) = ((api.CVPixelBufferGetBaseAddressOfPlane)(b, i), (api.CVPixelBufferGetBytesPerRowOfPlane)(b, i));
            (!p.is_null() && stride >= w).then(|| (std::slice::from_raw_parts(p, stride * h), stride))
        }
    }
    /// Runs `f` with the buffer's planes readable.
    fn locked<T>(&self, f: impl FnOnce() -> Option<T>) -> Option<T> {
        let (b, api) = (self.0.0, self.0.1);
        // SAFETY: a lock for reading, released once `f` is done with the planes.
        unsafe {
            if (api.CVPixelBufferLockBaseAddress)(b, 1) != 0 {
                return None;
            }
            let out = f();
            (api.CVPixelBufferUnlockBaseAddress)(b, 1);
            out
        }
    }
    fn kind(&self) -> u32 {
        // SAFETY: a pixel buffer that lives with this.
        unsafe { (self.0.1.CVPixelBufferGetPixelFormatType)(self.0.0) }
    }
}

impl Picture for Pixels {
    fn size(&self) -> (u32, u32) {
        let (b, api) = (self.0.0, self.0.1);
        // SAFETY: a pixel buffer that lives with this.
        unsafe { ((api.CVPixelBufferGetWidth)(b) as u32, (api.CVPixelBufferGetHeight)(b) as u32) }
    }
    fn surface(&self) -> *mut c_void {
        // SAFETY: as above; the surface lives as long as its pixel buffer.
        unsafe { (self.0.1.CVPixelBufferGetIOSurface)(self.0.0) }
    }
    fn colour(&self) -> Colour {
        let (b, api) = (self.0.0, self.0.1);
        // SAFETY: a pixel buffer, a key of the framework; what is copied is ours.
        unsafe {
            let said = (api.CVBufferCopyAttachment)(b, api.kCVImageBufferYCbCrMatrixKey, std::ptr::null_mut());
            let matrix = if said.is_null() {
                // (Not said: as its size's television had it.)
                if self.size().1 >= 720 { Matrix::Bt709 } else { Matrix::Bt601 }
            } else {
                let said = Owned(said, api);
                let is = |k| (api.CFEqual)(said.0, k) != 0;
                if is(api.kCVImageBufferYCbCrMatrix_ITU_R_601_4) {
                    Matrix::Bt601
                } else if is(api.kCVImageBufferYCbCrMatrix_ITU_R_2020) {
                    Matrix::Bt2020
                } else {
                    Matrix::Bt709
                }
            };
            Colour { matrix, full: self.kind() == four(b"420f") }
        }
    }
    fn rgba(&self) -> Option<Vec<u8>> {
        let (w, h) = self.size();
        let (w, h) = (w as usize, h as usize);
        // In 16.16 fixed point: one multiplication a factor, no float for each pixel.
        let rows = self.colour().rows().map(|r| [r[0], r[1], r[2], r[3] * 255.0 + 0.5].map(|v| (v * 65536.0) as i32));
        self.locked(|| {
            let (luma, ls) = self.plane(0, w, h)?;
            let (chroma, cs) = self.plane(1, w.next_multiple_of(2), h.div_ceil(2))?;
            let mut out = vec![255u8; w * h * 4];
            for (y, line) in out.chunks_exact_mut(w * 4).enumerate() {
                let (l, c) = (&luma[y * ls..][..w], &chroma[y / 2 * cs..][..w.next_multiple_of(2)]);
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
            if let Some(veil) = self.veil() {
                let (alpha, stride) = self.plane(2, w, h)?;
                for (y, line) in out.chunks_exact_mut(w * 4).enumerate() {
                    for (px, &a) in line.chunks_exact_mut(4).zip(&alpha[y * stride..]) {
                        px[3] = a;
                        if veil.premultiplied {
                            for c in &mut px[..3] {
                                *c = (u32::from(*c) * 255 + u32::from(a) / 2).checked_div(u32::from(a)).unwrap_or(0).min(255) as u8;
                            }
                        }
                    }
                }
            }
            Some(out)
        })
    }
    fn luma(&self) -> Option<Vec<u8>> {
        let (w, h) = self.size();
        let (w, h) = (w as usize, h as usize);
        self.locked(|| {
            let (luma, stride) = self.plane(0, w, h)?;
            Some(luma.chunks(stride).flat_map(|row| &row[..w]).copied().collect())
        })
    }
    fn veil(&self) -> Option<Veil> {
        if self.kind() != WITH_ALPHA {
            return None;
        }
        let (b, api) = (self.0.0, self.0.1);
        // SAFETY: a pixel buffer, a key of the framework; what is copied is ours.
        let premultiplied = unsafe {
            let said = (api.CVBufferCopyAttachment)(b, api.kCVImageBufferAlphaChannelModeKey, std::ptr::null_mut());
            !said.is_null() && (api.CFEqual)(Owned(said, api).0, api.kCVImageBufferAlphaChannelMode_PremultipliedAlpha) != 0
        };
        Some(Veil { surface: self.surface(), plane: 2, premultiplied })
    }
}

struct Session {
    api: &'static Api,
    session: Owned,
    format: Owned,
    /// What the session's callback is given: freed after the session's end.
    sink: *mut Arc<dyn Sink>,
}
// SAFETY: a session may be used from any thread; the sink is behind an Arc of a Send + Sync.
unsafe impl Send for Session {}

/// VideoToolbox's answer, on a thread of its own.
extern "C" fn decoded(context: *mut c_void, unseen: *mut c_void, status: i32, _flags: u32, image: Cf, pts: CMTime, duration: CMTime) {
    if !unseen.is_null() {
        return;
    }
    let Ok(api) = api() else { return };
    // SAFETY: the context is the session's `sink`, freed after the session was waited for and invalidated.
    let sink = unsafe { &*context.cast::<Arc<dyn Sink>>() };
    let picture: Result<Arc<dyn Picture>, String> = if status == 0 && !image.is_null() {
        // SAFETY: the picture is retained for as long as it is kept.
        Ok(Arc::new(Pixels(Owned(unsafe { (api.CFRetain)(image) }, api))))
    } else {
        Err(format!("a picture not decoded: {status}"))
    };
    sink.picture(pts.ticks(), duration.ticks(), picture);
}

/// The colours an H.264's or an HEVC's parameter sets name (their VUI), as CoreMedia reads them: each one's key and what
/// it is. (VideoToolbox guesses the ones not said from the others.)
fn stream_colours(api: &'static Api, track: &Track) -> Option<Vec<(Cf, Owned)>> {
    let sets = parameter_sets(track.codec, &track.setup)?;
    let (all, sizes): (Vec<*const u8>, Vec<usize>) = sets.iter().map(|s| (s.as_ptr(), s.len())).unzip();
    let none = std::ptr::null();
    let mut format = none;
    // SAFETY: two lists of as many sets, alive through the call; what the format holds is retained before it goes.
    unsafe {
        let status = match track.codec {
            Codec::H264 => (api.CMVideoFormatDescriptionCreateFromH264ParameterSets)(none, all.len(), all.as_ptr(), sizes.as_ptr(), 4, &mut format),
            _ => (api.CMVideoFormatDescriptionCreateFromHEVCParameterSets)(none, all.len(), all.as_ptr(), sizes.as_ptr(), 4, none, &mut format),
        };
        let format = api.made(status, format, "a stream's own format").ok()?;
        let keys = [api.kCVImageBufferYCbCrMatrixKey, api.kCVImageBufferColorPrimariesKey, api.kCVImageBufferTransferFunctionKey];
        let said = keys.map(|k| (k, (api.CMFormatDescriptionGetExtension)(format.0, k)));
        Some(said.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, Owned((api.CFRetain)(v), api))).collect())
    }
}

impl Session {
    fn new(api: &'static Api, track: &Track, sink: Arc<dyn Sink>) -> Result<Session, String> {
        let Shape::Video { width, height, .. } = track.shape else { return Err("no pictures".into()) };
        let (kind, atom) = match track.codec {
            Codec::H264 => (four(b"avc1"), c"avcC"),
            Codec::Hevc => (four(b"hvc1"), c"hvcC"),
            Codec::Vp9 => (four(b"vp09"), c"vpcC"),
            Codec::Av1 => (four(b"av01"), c"av1C"),
            _ => return Err("not decoded here".into()),
        };
        // SAFETY: each object made is kept until its use is over; sizes and kinds as the headers say.
        unsafe {
            let data = api.made(0, (api.CFDataCreate)(std::ptr::null(), track.setup.as_ptr(), track.setup.len() as isize), "data")?;
            let name = api.made(0, (api.CFStringCreateWithCString)(std::ptr::null(), atom.as_ptr(), 0x0800_0100), "a string")?;
            let atoms = api.dictionary(&[(name.0, &data)])?;
            // The colours its stream names, said in the format: the decoders put on their pictures what the format says, not
            // what the stream does, and a small film of BT.709 was shown as BT.601 (a red of 200, 40, 50 as 186, 22, 50).
            let matrix = |m| vec![(api.kCVImageBufferYCbCrMatrixKey, Owned((api.CFRetain)(m), api))];
            let colours = match (track.codec, track.setup.get(9)) {
                // (By the numbers of ISO 23001-8, as vpcC has it.)
                (Codec::Vp9, Some(1)) => matrix(api.kCVImageBufferYCbCrMatrix_ITU_R_709_2),
                (Codec::Vp9, Some(5 | 6)) => matrix(api.kCVImageBufferYCbCrMatrix_ITU_R_601_4),
                (Codec::Vp9, Some(9)) => matrix(api.kCVImageBufferYCbCrMatrix_ITU_R_2020),
                (Codec::H264 | Codec::Hevc, _) => stream_colours(api, track).unwrap_or_default(),
                _ => Vec::new(),
            };
            let mut said = vec![(api.kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms, &atoms)];
            said.extend(colours.iter().map(|(k, v)| (*k, v)));
            // (Without it, the decoder leaves the alpha's layer and answers with one that is all opaque.)
            let alpha = if track.codec == Codec::Hevc { hevc_alpha(&track.setup) } else { None };
            let mode = alpha.map(|premultiplied| if premultiplied { api.kCMFormatDescriptionAlphaChannelMode_PremultipliedAlpha } else { api.kCMFormatDescriptionAlphaChannelMode_StraightAlpha });
            let veiled = mode.map(|m| (Owned((api.CFRetain)(api.kCFBooleanTrue), api), Owned((api.CFRetain)(m), api)));
            if let Some((yes, mode)) = &veiled {
                said.extend([(api.kCMFormatDescriptionExtension_ContainsAlphaChannel, yes), (api.kCMFormatDescriptionExtension_AlphaChannelMode, mode)]);
            }
            let extensions = api.dictionary(&said)?;
            let mut format = std::ptr::null();
            let status = (api.CMVideoFormatDescriptionCreate)(std::ptr::null(), kind, width as i32, height as i32, extensions.0, &mut format);
            let format = api.made(status, format, "a picture format")?;
            // In the decoder's own layout, eight bits, in surfaces the GPU binds.
            let number = |n: u32| api.made(0, (api.CFNumberCreate)(std::ptr::null(), 3, (&raw const n).cast()), "a number");
            let kinds: &[u32] = if alpha.is_some() { &[WITH_ALPHA] } else { &[four(b"420v"), four(b"420f")] };
            let kinds = kinds.iter().map(|&k| number(k)).collect::<Result<Vec<_>, _>>()?;
            let list: Vec<Cf> = kinds.iter().map(|k| k.0).collect();
            let kinds = api.made(0, (api.CFArrayCreate)(std::ptr::null(), list.as_ptr(), list.len() as isize, &raw const kCFTypeArrayCallBacks), "a list")?;
            let none = api.dictionary(&[])?;
            let wanted = api.dictionary(&[(api.kCVPixelBufferPixelFormatTypeKey, &kinds), (api.kCVPixelBufferIOSurfacePropertiesKey, &none)])?;
            let sink = Box::into_raw(Box::new(sink));
            let record = CallbackRecord { call: decoded, context: sink.cast() };
            let mut session = std::ptr::null();
            let status = (api.VTDecompressionSessionCreate)(std::ptr::null(), format.0, std::ptr::null(), wanted.0, &record, &mut session);
            match api.made(status, session, "no decoder") {
                Ok(session) => Ok(Session { api, session, format, sink }),
                Err(why) => {
                    drop(Box::from_raw(sink));
                    Err(why)
                }
            }
        }
    }
}

impl Decoder for Session {
    fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
        let api = self.api;
        let block = api.block(&s.bytes)?;
        let timing = Timing { duration: CMTime::of(s.duration), pts: CMTime::of(s.pts), dts: CMTime::of(s.dts) };
        let size = s.bytes.len();
        // SAFETY: a sample of the block just made; the session keeps what it needs of it.
        unsafe {
            let mut sample = std::ptr::null();
            let status = (api.CMSampleBufferCreateReady)(std::ptr::null(), block.0, self.format.0, 1, 1, &timing, 1, &size, &mut sample);
            let sample = api.made(status, sample, "a sample")?;
            // Asynchronous; one that is not shown gives no picture back.
            let (flags, unseen) = if show { (1, std::ptr::null_mut()) } else { (1 | 2, std::ptr::dangling_mut()) };
            match (api.VTDecompressionSessionDecodeFrame)(self.session.0, sample.0, flags, unseen, std::ptr::null_mut()) {
                0 => Ok(()),
                e => Err(format!("a picture refused: {e}")),
            }
        }
    }
    fn flush(&mut self) {
        // SAFETY: a live session.
        unsafe {
            (self.api.VTDecompressionSessionFinishDelayedFrames)(self.session.0);
            (self.api.VTDecompressionSessionWaitForAsynchronousFrames)(self.session.0);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.flush();
        // SAFETY: no callback runs after the wait and the invalidation: the sink is let go once.
        unsafe {
            (self.api.VTDecompressionSessionInvalidate)(self.session.0);
            drop(Box::from_raw(self.sink));
        }
    }
}

// ---- Sound ----

/// Coded packets to PCM (32-bit floats, one or two channels), at the track's own rate.
struct Converter {
    api: &'static Api,
    converter: *mut c_void,
    track: Track,
    /// A packet's frame when it is PCM already.
    stride: Option<u32>,
    rate: u32,
    channels: u32,
    /// The time of the next sample given out. None: the next packet's own says it.
    next: Option<Ticks>,
    pcm: Vec<f32>,
}
// SAFETY: a converter is used by one thread at a time.
unsafe impl Send for Converter {}

/// The converter's own question for a packet: the one there is, then none.
struct Offered<'a> {
    bytes: &'a [u8],
    packets: u32,
    description: PacketDescription,
    given: bool,
}
const NO_MORE: i32 = i32::from_be_bytes(*b"more");

extern "C" fn offer(_: *mut c_void, packets: *mut u32, list: *mut BufferList, description: *mut *mut PacketDescription, context: *mut c_void) -> i32 {
    // SAFETY: called within `AudioConverterFillComplexBuffer`, whose caller's `Offered` outlives it.
    unsafe {
        let o = &mut *context.cast::<Offered>();
        if o.given {
            *packets = 0;
            return NO_MORE;
        }
        o.given = true;
        *packets = o.packets;
        (*list).data = o.bytes.as_ptr().cast_mut().cast();
        (*list).bytes = o.bytes.len() as u32;
        if !description.is_null() {
            *description = &mut o.description;
        }
        0
    }
}

impl Converter {
    fn new(api: &'static Api, track: &Track) -> Result<Converter, String> {
        let Shape::Audio { rate, channels, bits } = track.shape else { return Err("no sound".into()) };
        let channels = u32::from(channels);
        let mut from = Asbd { rate: f64::from(rate), channels, ..Asbd::default() };
        let mut stride = None;
        // (What `AudioFile` gives as each format's cookie, seen on files of each.)
        let cookie = match track.codec {
            Codec::Aac => {
                (from.format, from.packet_frames) = (four(b"aac "), 1024);
                elementary_stream(&track.setup)
            }
            Codec::Mp3 => {
                (from.format, from.packet_frames) = (four(b".mp3"), if rate >= 32_000 { 1152 } else { 576 });
                Vec::new()
            }
            Codec::Opus => {
                from.format = four(b"opus");
                track.setup.to_vec()
            }
            Codec::Vorbis => {
                from.format = four(b"vorb");
                track.setup.to_vec()
            }
            Codec::Flac => {
                from.format = four(b"flac");
                from.flags = match bits {
                    ..=16 => 1,
                    17..=20 => 2,
                    21..=24 => 3,
                    _ => 4,
                };
                from.packet_frames = track.setup.get(2..4).map_or(4096, |b| u32::from(b[0]) << 8 | u32::from(b[1]));
                let mut c = b"\0\0\0\x32dfLa\0\0\0\0\x80\0\0\x22".to_vec();
                c.extend_from_slice(&track.setup);
                c
            }
            Codec::Pcm => {
                let float = *track.setup == *b"f";
                let frame = channels * u32::from(bits) / 8;
                // kAudioFormatFlagIsFloat; IsSignedInteger (eight bits are not); IsPacked.
                from.flags = if float { 1 } else if bits > 8 { 4 } else { 0 } | 8;
                (from.format, from.packet_bytes, from.packet_frames, from.frame_bytes, from.bits) = (four(b"lpcm"), frame, 1, frame, u32::from(bits));
                stride = Some(frame);
                Vec::new()
            }
            _ => return Err("not decoded here".into()),
        };
        if track.codec == Codec::Aac {
            // (HE-AAC says its real rate and channels in its cookie: the best of what it is decoded as comes first.)
            #[repr(C)]
            struct Info {
                asbd: Asbd,
                cookie: *const c_void,
                size: u32,
            }
            let info = Info { asbd: from, cookie: cookie.as_ptr().cast(), size: cookie.len() as u32 };
            let mut list = [(Asbd::default(), 0u32); 8];
            let mut size = size_of_val(&list) as u32;
            // SAFETY: a list of `AudioFormatListItem` (its description, a layout's tag) of the size said.
            let status = unsafe { (api.AudioFormatGetProperty)(four(b"flst"), size_of::<Info>() as u32, (&raw const info).cast(), &mut size, list.as_mut_ptr().cast()) };
            if status == 0 && size as usize >= size_of_val(&list[0]) && (4000.0..=384e3).contains(&list[0].0.rate) && list[0].0.channels > 0 {
                from = list[0].0;
            }
        }
        // (More channels than two are mixed down: the renderer's own output is what the user hears with.)
        let (rate, out) = (from.rate as u32, from.channels.min(2));
        let to = Asbd { rate: from.rate, format: four(b"lpcm"), flags: 1 | 8, packet_bytes: 4 * out, packet_frames: 1, frame_bytes: 4 * out, channels: out, bits: 32, reserved: 0 };
        let mut converter = std::ptr::null_mut();
        // SAFETY: two descriptions; then properties of the sizes given.
        let status = unsafe { (api.AudioConverterNew)(&from, &to, &mut converter) };
        if status != 0 || converter.is_null() {
            return Err(format!("no decoder for this sound: {status}"));
        }
        let c = Converter { api, converter, track: track.clone(), stride, rate, channels: out, next: None, pcm: vec![0.0; 8192 * out as usize] };
        // SAFETY: as above.
        unsafe {
            if !cookie.is_empty() {
                (api.AudioConverterSetProperty)(converter, four(b"dmgc"), cookie.len() as u32, cookie.as_ptr().cast());
            }
            if from.channels > 2 {
                let yes = 1u32;
                (api.AudioConverterSetProperty)(converter, four(b"dmix"), 4, (&raw const yes).cast());
            }
        }
        Ok(c)
    }

    fn reset(&mut self) {
        self.next = None;
        // SAFETY: a live converter.
        unsafe { (self.api.AudioConverterReset)(self.converter) };
    }

    /// A packet's samples, and when they start. None: it gave none (the first of some codecs only primes the next).
    fn decode(&mut self, s: &Sample) -> Result<Option<(Ticks, Vec<f32>)>, String> {
        // A hole, or another place: what is decoded next does not follow.
        if self.next.is_some_and(|n| (n - s.pts).abs() > SECOND / 50) {
            self.reset();
        }
        let packets = self.stride.map_or(1, |f| (s.bytes.len() as u32) / f.max(1));
        let mut offered = Offered { bytes: &s.bytes, packets, description: PacketDescription { start: 0, frames: 0, bytes: s.bytes.len() as u32 }, given: false };
        let mut out = Vec::new();
        loop {
            let mut frames = self.pcm.len() as u32 / self.channels;
            let mut list = BufferList { count: 1, _aligned: 0, channels: self.channels, bytes: (self.pcm.len() * 4) as u32, data: self.pcm.as_mut_ptr().cast() };
            // SAFETY: a buffer of as many frames as said; `offered` lives through the call.
            let status = unsafe { (self.api.AudioConverterFillComplexBuffer)(self.converter, offer, (&raw mut offered).cast(), &mut frames, &mut list, std::ptr::null_mut()) };
            out.extend_from_slice(&self.pcm[..(frames * self.channels) as usize]);
            if status != 0 && status != NO_MORE {
                self.reset();
                return Err(format!("a packet not decoded: {status}"));
            }
            // (Two seconds of sound in one packet: none of these codecs has it.)
            if frames == 0 || status == NO_MORE || out.len() > 2 * 384_000 * 2 {
                break;
            }
        }
        if out.is_empty() {
            return Ok(None);
        }
        let lasts = (out.len() as u32 / self.channels) as i64 * SECOND / i64::from(self.rate);
        // (Fewer than it lasts at first: a decoder's own warming up, or Opus's pre-skip, taken off its start.)
        let at = self.next.unwrap_or(s.pts + s.duration - lasts);
        self.next = Some(at + lasts);
        Ok(Some((at, out)))
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: ours, once.
        unsafe { (self.api.AudioConverterDispose)(self.converter) };
    }
}

/// An AudioSpecificConfig in the descriptors around it (ISO/IEC 14496-1 §7.2.6.5), AAC's cookie.
fn elementary_stream(config: &[u8]) -> Vec<u8> {
    let descriptor = |tag: u8, body: &[u8]| {
        let n = body.len();
        let mut d = vec![tag, 0x80 | (n >> 21) as u8 & 0x7F, 0x80 | (n >> 14) as u8 & 0x7F, 0x80 | (n >> 7) as u8 & 0x7F, n as u8 & 0x7F];
        d.extend_from_slice(body);
        d
    };
    let mut decoder = vec![0x40, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    decoder.extend(descriptor(5, config));
    let mut stream = vec![0, 0, 0];
    stream.extend(descriptor(4, &decoder));
    stream.extend(descriptor(6, &[2]));
    descriptor(3, &stream)
}

/// The synchronizer's time.
struct Timebase(Owned);
impl Clock for Timebase {
    fn now(&self) -> Ticks {
        // SAFETY: a time base, read from any thread.
        unsafe { (self.0.1.CMTimebaseGetTime)(self.0.0) }.ticks()
    }
}

/// An `AVSampleBufferAudioRenderer` and its `AVSampleBufferRenderSynchronizer`.
struct Renderer {
    api: &'static Api,
    synchronizer: Id,
    renderer: Id,
    clock: Arc<Timebase>,
    converter: Option<Converter>,
    /// The PCM's description, for (rate, channels).
    format: Option<(u32, u32, Owned)>,
}
// SAFETY: both objects may be used from any one thread at a time (AVFoundation asks for no main thread here).
unsafe impl Send for Renderer {}

impl Renderer {
    fn new(api: &'static Api) -> Result<Renderer, String> {
        // SAFETY: the framework's classes come with it.
        unsafe { dlopen(c"/System/Library/Frameworks/AVFoundation.framework/AVFoundation".as_ptr(), 2) };
        let new = |name: &CStr| {
            let c = class(name);
            if c.is_null() { std::ptr::null_mut() } else { msg![Id; msg![Id; c, "alloc"], "init"] }
        };
        let (synchronizer, renderer) = (new(c"AVSampleBufferRenderSynchronizer"), new(c"AVSampleBufferAudioRenderer"));
        if synchronizer.is_null() || renderer.is_null() {
            return Err("no sound renderer".into());
        }
        // (The player itself starts the clock once enough sound is there: a sound shorter than what the renderer
        // would wait for would never start.)
        msg![(); synchronizer, "setDelaysRateChangeUntilHasSufficientMediaData:", 0 => i8];
        msg![(); synchronizer, "addRenderer:", renderer => Id];
        let timebase = msg![Id; synchronizer, "timebase"];
        // SAFETY: the synchronizer's own, retained for the clock.
        let clock = Arc::new(Timebase(Owned(unsafe { (api.CFRetain)(timebase) }, api)));
        Ok(Renderer { api, synchronizer, renderer, clock, converter: None, format: None })
    }

    fn give(&mut self, at: Ticks, pcm: &[f32], rate: u32, channels: u32) -> Result<(), String> {
        let api = self.api;
        // SAFETY: objects made and kept until used, a list of floats read as its bytes.
        unsafe {
            if self.format.as_ref().is_none_or(|f| (f.0, f.1) != (rate, channels)) {
                let asbd = Asbd { rate: f64::from(rate), format: four(b"lpcm"), flags: 1 | 8, packet_bytes: 4 * channels, packet_frames: 1, frame_bytes: 4 * channels, channels, bits: 32, reserved: 0 };
                let mut format = std::ptr::null();
                let status = (api.CMAudioFormatDescriptionCreate)(std::ptr::null(), &asbd, 0, std::ptr::null(), 0, std::ptr::null(), std::ptr::null(), &mut format);
                self.format = Some((rate, channels, api.made(status, format, "a sound format")?));
            }
            let Some((_, _, format)) = &self.format else { return Ok(()) };
            let block = api.block(std::slice::from_raw_parts(pcm.as_ptr().cast(), size_of_val(pcm)))?;
            let mut sample = std::ptr::null();
            let status = (api.CMAudioSampleBufferCreateReadyWithPacketDescriptions)(std::ptr::null(), block.0, format.0, (pcm.len() / channels as usize) as isize, CMTime::of(at), std::ptr::null(), &mut sample);
            let sample = api.made(status, sample, "a sound sample")?;
            msg![(); self.renderer, "enqueueSampleBuffer:", sample.0 => Cf];
        }
        Ok(())
    }
}

impl Output for Renderer {
    fn clock(&self) -> Arc<dyn Clock> {
        self.clock.clone()
    }
    fn set_rate(&mut self, rate: f64, at: Ticks) {
        msg![(); self.synchronizer, "setRate:time:", rate as f32 => f32, CMTime::of(at) => CMTime];
    }
    fn set_volume(&mut self, volume: f32, muted: bool) {
        msg![(); self.renderer, "setVolume:", volume => f32];
        msg![(); self.renderer, "setMuted:", i8::from(muted) => i8];
    }
    fn enqueue(&mut self, track: &Track, s: &Sample) -> Result<(), String> {
        if self.converter.as_ref().is_none_or(|c| c.track != *track) {
            // (Its next sample follows the last one of the track before: a change of quality is not heard.)
            let next = self.converter.take().and_then(|c| c.next);
            let mut c = Converter::new(self.api, track)?;
            c.next = next.filter(|n| (n - s.pts).abs() < SECOND / 50);
            self.converter = Some(c);
        }
        let Some(c) = &mut self.converter else { return Ok(()) };
        // (A packet that is not decoded leaves a silence of its length, as in a browser.)
        let Ok(Some((at, pcm))) = c.decode(s) else { return Ok(()) };
        let (rate, channels) = (c.rate, c.channels);
        self.give(at, &pcm, rate, channels)
    }
    fn wants(&self) -> bool {
        msg![i8; self.renderer, "isReadyForMoreMediaData"] != 0
    }
    fn flush(&mut self) {
        if let Some(c) = &mut self.converter {
            c.reset();
        }
        msg![(); self.renderer, "flush"];
    }
    fn failed(&self) -> Option<String> {
        // AVQueuedSampleBufferRenderingStatusFailed
        (msg![isize; self.renderer, "status"] == 2).then(|| "the sound renderer failed".into())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        msg![(); self.renderer, "flush"];
        msg![(); self.renderer, "release"];
        msg![(); self.synchronizer, "release"];
    }
}

/// This Mac's decoders.
pub struct Apple;

/// The one VideoToolbox decodes in hardware but only once asked to (VP9, AV1): asked once.
fn supplemental(api: &Api, kind: u32) -> bool {
    // SAFETY: a codec's four letters.
    unsafe {
        (api.VTRegisterSupplementalVideoDecoderIfAvailable)(kind);
        (api.VTIsHardwareDecodeSupported)(kind) != 0
    }
}

impl Platform for Apple {
    fn decodes(&self, codec: Codec) -> bool {
        match codec {
            Codec::H264 | Codec::Hevc | Codec::Aac | Codec::Mp3 | Codec::Opus | Codec::Vorbis | Codec::Flac | Codec::Pcm => true,
            Codec::Vp8 => false,
            Codec::Vp9 | Codec::Av1 => {
                static KNOWN: [OnceLock<bool>; 2] = [const { OnceLock::new() }; 2];
                let (i, kind) = if codec == Codec::Vp9 { (0, b"vp09") } else { (1, b"av01") };
                *KNOWN[i].get_or_init(|| api().is_ok_and(|api| supplemental(api, four(kind))))
            }
        }
    }
    fn decoder(&self, track: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
        let api = api()?;
        if matches!(track.codec, Codec::Vp9 | Codec::Av1) {
            self.decodes(track.codec);
        }
        Ok(Box::new(Session::new(api, track, sink)?))
    }
    fn output(&self) -> Result<Box<dyn Output>, String> {
        Ok(Box::new(Renderer::new(api()?)?))
    }
}

#[cfg(test)]
mod tests;
