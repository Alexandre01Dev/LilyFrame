//! Videos through the platform's player, as the C# host's `LilyVideoPlayer` plays them: on Windows, Media Foundation's
//! Media Engine (the engine Edge's media pipeline also stands on) in frame-server mode. With a Direct3D 11 device (video
//! support, multithread-protected) behind a DXGI device manager it decodes on the GPU (DXVA) and draws each picture into
//! a GPU texture, copied by the GPU into one the CPU reads; without one it decodes on the CPU and draws through WIC. The
//! same calls in the same order as the C#, so both hosts show the same pictures. COM by hand (no crate): each interface
//! a pointer to its table, each method at its index in the Windows SDK's headers. Elsewhere: no player (the video shows
//! its poster).

use lilyframe_host::video::VideoPlayer;

#[cfg(target_os = "macos")]
mod apple;
#[cfg(target_os = "macos")]
pub mod gl;
#[cfg(target_os = "macos")]
pub mod metal;
#[cfg(windows)]
mod foundation;
#[cfg(windows)]
mod wasapi;

/// Gives the views this system's decoders, for the media core of `lilyframe_host::media`: over VideoToolbox and
/// AudioToolbox on macOS, over Media Foundation's transforms and WASAPI on Windows. None of them is loaded before a page
/// plays something, or asks what is played.
pub fn start() {
    #[cfg(target_os = "macos")]
    lilyframe_host::media::element::set_platform(std::sync::Arc::new(apple::Apple));
    #[cfg(windows)]
    lilyframe_host::media::element::set_platform(std::sync::Arc::new(foundation::Foundation));
}

/// Whether this host has a player at all.
pub const PLAYS: bool = cfg!(any(windows, target_os = "macos"));

/// Audio never requests a GPU or a frame texture.
pub fn open_audio(address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn VideoPlayer>> {
    #[cfg(windows)]
    return Some(Box::new(windows::MediaEngineVideo::open(address, muted, looping, autoplay, false)?));
    #[cfg(target_os = "macos")]
    return Some(Box::new(lilyframe_host::media::film::Film::open(address, false, muted, looping, autoplay)?));
    #[cfg(not(any(windows, target_os = "macos")))]
    open(address, muted, looping, autoplay)
}

#[cfg(windows)]
pub fn open(address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn VideoPlayer>> {
    let hardware = std::env::var("FROGLIGHT_VIDEO_CPU").is_err();
    let video = windows::MediaEngineVideo::open(address, muted, looping, autoplay, hardware)?;
    Some(Box::new(Player { video, address: address.to_string(), flags: (muted, looping, autoplay), on_cpu: !hardware, pictures: 0 }))
}

/// A video decoded on the GPU that falls back on the CPU: a GPU decoder that reports an error before its first picture
/// (seen with sixteen FrogLights decoding at once) is replaced by one on the CPU, which the C# host does not do.
#[cfg(windows)]
struct Player {
    video: windows::MediaEngineVideo,
    address: String,
    flags: (bool, bool, bool),
    on_cpu: bool,
    pictures: u32,
}

#[cfg(windows)]
impl Player {
    fn fall_back(&mut self) {
        if self.on_cpu || self.pictures > 0 || !self.video.failed() {
            return;
        }
        self.on_cpu = true;
        let (muted, looping, autoplay) = self.flags;
        eprintln!("froglight: {}: the GPU's decoder failed ({}), decoded on the CPU", self.address, self.video.error_text());
        if let Some(v) = windows::MediaEngineVideo::open(&self.address, muted, looping, autoplay, false) {
            self.video = v;
        }
    }
}

#[cfg(windows)]
impl VideoPlayer for Player {
    fn video_size(&self) -> Option<(u32, u32)> {
        self.video.video_size()
    }
    fn duration(&self) -> f64 {
        self.video.duration()
    }
    fn current_time(&self) -> f64 {
        self.video.current_time()
    }
    fn paused(&self) -> bool {
        self.video.paused()
    }
    fn muted(&self) -> bool {
        self.video.muted()
    }
    fn volume(&self) -> f64 {
        self.video.volume()
    }
    fn failed(&self) -> bool {
        // A GPU decoder's error is not the video's while the CPU is still to be tried.
        self.video.failed() && (self.on_cpu || self.pictures > 0)
    }
    fn read_frame(&mut self, rgba: &mut Vec<u8>) -> Option<(u32, u32)> {
        self.fall_back();
        let size = self.video.read_frame(rgba);
        self.pictures += size.is_some() as u32;
        size
    }
}

#[cfg(target_os = "macos")]
pub fn open(address: &str, muted: bool, looping: bool, autoplay: bool) -> Option<Box<dyn VideoPlayer>> {
    Some(Box::new(lilyframe_host::media::film::Film::open(address, true, muted, looping, autoplay)?))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn open(_: &str, _: bool, _: bool, _: bool) -> Option<Box<dyn VideoPlayer>> {
    None
}

/// The address as the Media Engine takes it: a local file's `file:` URL (as .NET's `Uri.AbsoluteUri` writes it:
/// forward slashes, spaces, `%`, `#` and what is not ASCII percent-encoded); None for anything else (a web address,
/// a URL, a share: the video audit's E2, the engine would open them itself, outside the host's policy).
pub fn url_of(address: &str) -> Option<String> {
    let b = address.as_bytes();
    let drive = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') && !address[2..].contains(':');
    if !drive {
        return None;
    }
    let path = address.replace('\\', "/");
    let mut out = String::from("file:///");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'.' | b'-' | b'_' | b'~' | b'!' | b'$' | b'&' | b'\''
            | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=' | b'@' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    Some(out)
}

#[cfg(windows)]
mod windows {
    use super::VideoPlayer;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU32, Ordering};

    pub(super) type Hresult = i32;
    pub(super) type Ptr = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct Guid(pub(super) u32, pub(super) u16, pub(super) u16, pub(super) [u8; 8]);

    const IID_IUNKNOWN: Guid = Guid(0x0000_0000, 0x0000, 0x0000, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const CLSID_MF_MEDIA_ENGINE_CLASS_FACTORY: Guid =
        Guid(0xB443_92DA, 0x499B, 0x446b, [0xA4, 0xCB, 0x00, 0x5F, 0xEA, 0xD0, 0xE6, 0xD5]);
    const IID_IMF_MEDIA_ENGINE_CLASS_FACTORY: Guid =
        Guid(0x4D64_5ACE, 0x26AA, 0x4688, [0x9B, 0xE1, 0xDF, 0x35, 0x16, 0x99, 0x0B, 0x93]);
    const IID_IMF_MEDIA_ENGINE_NOTIFY: Guid = Guid(0xfee7_c112, 0xe776, 0x42b5, [0x9b, 0xbf, 0x00, 0x48, 0x52, 0x4e, 0x2b, 0xd5]);
    const MF_MEDIA_ENGINE_CALLBACK: Guid = Guid(0xc603_81b8, 0x83a4, 0x41f8, [0xa3, 0xd0, 0xde, 0x05, 0x07, 0x68, 0x49, 0xa9]);
    const MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT: Guid =
        Guid(0x5066_893c, 0x8cf9, 0x42bc, [0x8b, 0x8a, 0x47, 0x22, 0x12, 0xe5, 0x27, 0x26]);
    const MF_MEDIA_ENGINE_DXGI_MANAGER: Guid = Guid(0x0657_02da, 0x1094, 0x486d, [0x86, 0x17, 0xee, 0x7c, 0xc4, 0xee, 0x46, 0x48]);
    const IID_ID3D10_MULTITHREAD: Guid = Guid(0x9B7E_4E00, 0x342C, 0x4106, [0xA1, 0x9F, 0x4F, 0x27, 0x04, 0xF6, 0x89, 0xF0]);
    const CLSID_WIC_IMAGING_FACTORY: Guid = Guid(0xcaca_f262, 0x9370, 0x4615, [0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a]);
    const IID_IWIC_IMAGING_FACTORY: Guid = Guid(0xec5e_c8a9, 0xc395, 0x4314, [0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70]);
    const GUID_WIC_PIXEL_FORMAT_32BPP_BGRA: Guid =
        Guid(0x6fdd_c324, 0x4e03, 0x4bfe, [0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0f]);

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    /// MFARGB: blue, green, red, alpha.
    #[repr(C)]
    struct Argb([u8; 4]);

    #[repr(C)]
    #[derive(Default)]
    struct Texture2dDesc {
        width: u32,
        height: u32,
        mip_levels: u32,
        array_size: u32,
        format: i32,
        sample_count: u32,
        sample_quality: u32,
        usage: i32,
        bind_flags: u32,
        cpu_access_flags: u32,
        misc_flags: u32,
    }

    #[repr(C)]
    struct MappedSubresource {
        data: *mut u8,
        row_pitch: u32,
        depth_pitch: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> Ptr;
        fn GetProcAddress(module: Ptr, name: *const u8) -> Ptr;
    }

    /// A function of a system library, loaded at run time (so that FrogLight runs where Media Foundation is missing).
    pub(super) fn proc(library: &str, name: &std::ffi::CStr) -> Option<Ptr> {
        let wide: Vec<u16> = library.encode_utf16().chain(Some(0)).collect();
        // SAFETY: plain Win32 calls with null-terminated strings.
        unsafe {
            let module = LoadLibraryW(wide.as_ptr());
            if module.is_null() {
                return None;
            }
            let f = GetProcAddress(module, name.as_ptr().cast());
            (!f.is_null()).then_some(f)
        }
    }

    /// A COM interface pointer, released when dropped.
    pub(super) struct Com(pub(super) Ptr);

    impl Com {
        /// The method at `index` of the interface's table.
        ///
        /// # Safety
        /// The pointer is a live COM object whose table has that method with the signature `F`.
        pub(super) unsafe fn method<F: Copy>(&self, index: usize) -> F {
            // A function pointer, as the table's entries are (F3).
            const { assert!(size_of::<F>() == size_of::<Ptr>()) };
            // SAFETY: the caller's guarantee; a COM object starts with its table's address.
            unsafe {
                let table = *(self.0 as *const *const Ptr);
                std::mem::transmute_copy(&*table.add(index))
            }
        }

        /// IUnknown::QueryInterface.
        pub(super) fn query(&self, iid: &Guid) -> Option<Com> {
            let mut out: Ptr = std::ptr::null_mut();
            // SAFETY: QueryInterface is method 0 of every interface.
            let hr = unsafe {
                let qi: unsafe extern "system" fn(Ptr, *const Guid, *mut Ptr) -> Hresult = self.method(0);
                qi(self.0, iid, &mut out)
            };
            (hr >= 0 && !out.is_null()).then_some(Com(out))
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: IUnknown::Release is method 2 of every interface.
                unsafe {
                    let release: unsafe extern "system" fn(Ptr) -> u32 = self.method(2);
                    release(self.0);
                }
            }
        }
    }

    /// The Media Engine's events (IMFMediaEngineNotify, implemented here): each one bumps a version; an error is kept.
    #[repr(C)]
    struct Notify {
        table: *const NotifyTable,
        references: AtomicU32,
        version: AtomicU32,
        /// The last error's HRESULT (0: none).
        error: AtomicU32,
    }

    #[repr(C)]
    struct NotifyTable {
        query_interface: unsafe extern "system" fn(*mut Notify, *const Guid, *mut Ptr) -> Hresult,
        add_ref: unsafe extern "system" fn(*mut Notify) -> u32,
        release: unsafe extern "system" fn(*mut Notify) -> u32,
        event_notify: unsafe extern "system" fn(*mut Notify, u32, usize, u32) -> Hresult,
    }

    static NOTIFY_TABLE: NotifyTable = NotifyTable { query_interface: notify_query, add_ref: notify_add_ref, release: notify_release, event_notify };

    unsafe extern "system" fn notify_query(this: *mut Notify, iid: *const Guid, out: *mut Ptr) -> Hresult {
        // SAFETY: COM passes a live object, a GUID and an out pointer.
        unsafe {
            if *iid == IID_IUNKNOWN || *iid == IID_IMF_MEDIA_ENGINE_NOTIFY {
                notify_add_ref(this);
                *out = this.cast();
                0
            } else {
                *out = std::ptr::null_mut();
                0x8000_4002_u32 as i32 // E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn notify_add_ref(this: *mut Notify) -> u32 {
        // SAFETY: a live object.
        unsafe { (*this).references.fetch_add(1, Ordering::AcqRel) + 1 }
    }

    unsafe extern "system" fn notify_release(this: *mut Notify) -> u32 {
        // SAFETY: a live object; the last reference frees the box it was made in.
        unsafe {
            let left = (*this).references.fetch_sub(1, Ordering::AcqRel) - 1;
            if left == 0 {
                drop(Box::from_raw(this));
            }
            left
        }
    }

    unsafe extern "system" fn event_notify(this: *mut Notify, event: u32, _param1: usize, param2: u32) -> Hresult {
        // SAFETY: a live object.
        unsafe {
            // MF_MEDIA_ENGINE_EVENT_ERROR: param2 the HRESULT.
            if event == 5 {
                (*this).error.store(param2.max(1), Ordering::Release);
            }
            (*this).version.fetch_add(1, Ordering::AcqRel);
        }
        0
    }

    /// A Direct3D 11 device for video (BGRA, video support, multithread-protected) behind a DXGI device manager.
    struct D3d {
        device: Com,
        context: Com,
        multithread: Com,
        manager: Com,
    }

    thread_local! {
        /// D3D11 devices made on this thread (a test's check that every video shares one).
        pub(super) static DEVICES_MADE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        /// The device every video of this thread decodes with (the window's thread opens them all): made once, the
        /// first time one is asked for (the video audit's E3: one a video, made on the window's thread, took up to
        /// 3.8 s each). None until made; a device that could not be made is asked for again next time.
        static SHARED: std::cell::RefCell<Option<std::rc::Rc<D3d>>> = const { std::cell::RefCell::new(None) };
    }

    impl D3d {
        /// The thread's shared device.
        fn shared() -> Option<std::rc::Rc<D3d>> {
            SHARED.with(|s| {
                let mut s = s.borrow_mut();
                if s.is_none() {
                    *s = D3d::create().map(std::rc::Rc::new);
                }
                s.clone()
            })
        }

        fn create() -> Option<D3d> {
            DEVICES_MADE.with(|d| d.set(d.get() + 1));
            type CreateDevice =
                unsafe extern "system" fn(Ptr, i32, Ptr, u32, Ptr, u32, u32, *mut Ptr, *mut i32, *mut Ptr) -> Hresult;
            type CreateManager = unsafe extern "system" fn(*mut u32, *mut Ptr) -> Hresult;
            let create: CreateDevice = unsafe { std::mem::transmute(proc("d3d11.dll", c"D3D11CreateDevice")?) };
            let manager_of: CreateManager = unsafe { std::mem::transmute(proc("mfplat.dll", c"MFCreateDXGIDeviceManager")?) };
            const BGRA_SUPPORT: u32 = 0x20;
            const VIDEO_SUPPORT: u32 = 0x800;
            let (mut device, mut context, mut level): (Ptr, Ptr, i32) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
            // SAFETY: D3D11CreateDevice with out pointers to locals.
            let hr = unsafe {
                create(
                    std::ptr::null_mut(),
                    1, // HARDWARE
                    std::ptr::null_mut(),
                    BGRA_SUPPORT | VIDEO_SUPPORT,
                    std::ptr::null_mut(),
                    0,
                    7,
                    &mut device,
                    &mut level,
                    &mut context,
                )
            };
            if hr < 0 || device.is_null() || context.is_null() {
                return None;
            }
            let (device, context) = (Com(device), Com(context));
            let multithread = device.query(&IID_ID3D10_MULTITHREAD)?;
            // SAFETY: ID3D10Multithread::SetMultithreadProtected is method 5.
            unsafe {
                let protect: unsafe extern "system" fn(Ptr, i32) -> i32 = multithread.method(5);
                protect(multithread.0, 1);
            }
            let (mut token, mut manager): (u32, Ptr) = (0, std::ptr::null_mut());
            // SAFETY: out pointers to locals.
            if unsafe { manager_of(&mut token, &mut manager) } < 0 || manager.is_null() {
                return None;
            }
            let manager = Com(manager);
            // SAFETY: IMFDXGIDeviceManager::ResetDevice is method 7.
            let hr = unsafe {
                let reset: unsafe extern "system" fn(Ptr, Ptr, u32) -> Hresult = manager.method(7);
                reset(manager.0, device.0, token)
            };
            (hr >= 0).then_some(D3d { device, context, multithread, manager })
        }

        /// ID3D10Multithread::Enter / Leave (methods 3 and 4): the engine uses the device on its own threads.
        fn lock(&self, enter: bool) {
            // SAFETY: Enter and Leave take no arguments.
            unsafe {
                let f: unsafe extern "system" fn(Ptr) = self.multithread.method(if enter { 3 } else { 4 });
                f(self.multithread.0);
            }
        }
    }

    /// COM and Media Foundation, started once for the process at the first media. False: this system has none.
    pub(super) fn started() -> bool {
        type Startup = unsafe extern "system" fn(u32, u32) -> Hresult;
        type CoInit = unsafe extern "system" fn(Ptr, u32) -> Hresult;
        static STARTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *STARTED.get_or_init(|| {
            // COM's multithreaded apartment held by a thread of its own, parked for the process (F1): the window's
            // thread stays in no apartment (free to enter a single-threaded one later, for a file dialog or a drag)
            // and is in the MTA implicitly for the engine's calls. Then Media Foundation.
            let (tx, rx) = std::sync::mpsc::channel::<Hresult>();
            let keeper = std::thread::Builder::new().name("froglight-com-mta".into()).spawn(move || {
                // SAFETY: COM on this thread, which never leaves it.
                let hr = unsafe {
                    match proc("ole32.dll", c"CoInitializeEx") {
                        Some(init) => std::mem::transmute::<Ptr, CoInit>(init)(std::ptr::null_mut(), 0), // COINIT_MULTITHREADED
                        None => -1,
                    }
                };
                let _ = tx.send(hr);
                loop {
                    std::thread::park();
                }
            });
            if keeper.is_err() || !rx.recv().is_ok_and(|hr| hr >= 0) {
                return false;
            }
            // SAFETY: Media Foundation started once for the process.
            unsafe {
                let Some(startup) = proc("mfplat.dll", c"MFStartup") else { return false };
                let startup: Startup = std::mem::transmute(startup);
                startup(0x0002_0070, 0) >= 0
            }
        })
    }

    pub struct MediaEngineVideo {
        engine: Com,
        notify: *mut Notify,
        d3d: Option<std::rc::Rc<D3d>>,
        target: Option<(Com, Com, u32, u32)>,
        wic: Option<Com>,
        bitmap: Option<(Com, u32, u32)>,
    }

    impl MediaEngineVideo {
        // IMFMediaEngine's methods (IUnknown's three first).
        const SET_SOURCE: usize = 6;
        const GET_CURRENT_TIME: usize = 16;
        const SET_CURRENT_TIME: usize = 17;
        const GET_DURATION: usize = 19;
        const IS_PAUSED: usize = 20;
        const GET_PLAYBACK_RATE: usize = 23;
        const SET_PLAYBACK_RATE: usize = 24;
        const SET_AUTO_PLAY: usize = 29;
        const SET_LOOP: usize = 31;
        const PLAY: usize = 32;
        const PAUSE: usize = 33;
        const GET_MUTED: usize = 34;
        const SET_MUTED: usize = 35;
        const GET_VOLUME: usize = 36;
        const SET_VOLUME: usize = 37;
        const HAS_VIDEO: usize = 38;
        const GET_NATIVE_VIDEO_SIZE: usize = 40;
        const SHUTDOWN: usize = 42;
        const TRANSFER_VIDEO_FRAME: usize = 43;
        const ON_VIDEO_STREAM_TICK: usize = 44;

        pub fn open(address: &str, muted: bool, looping: bool, autoplay: bool, hardware: bool) -> Option<MediaEngineVideo> {
            type CreateAttributes = unsafe extern "system" fn(*mut Ptr, u32) -> Hresult;
            type CoCreate = unsafe extern "system" fn(*const Guid, Ptr, u32, *const Guid, *mut Ptr) -> Hresult;
            type AllocString = unsafe extern "system" fn(*const u16) -> *mut u16;
            type FreeString = unsafe extern "system" fn(*mut u16);
            if !started() {
                return None;
            }
            // SAFETY: each call's arguments are live locals or objects made here; method indices are the SDK's.
            unsafe {
                let create_attributes: CreateAttributes = std::mem::transmute(proc("mfplat.dll", c"MFCreateAttributes")?);
                let mut attributes: Ptr = std::ptr::null_mut();
                if create_attributes(&mut attributes, 3) < 0 || attributes.is_null() {
                    return None;
                }
                let attributes = Com(attributes);
                let set_unknown: unsafe extern "system" fn(Ptr, *const Guid, Ptr) -> Hresult = attributes.method(27);
                let set_u32: unsafe extern "system" fn(Ptr, *const Guid, u32) -> Hresult = attributes.method(21);
                // The GPU, when it can: the engine decodes with its video device.
                let d3d = if hardware { D3d::shared() } else { None };
                if let Some(d3d) = &d3d
                    && set_unknown(attributes.0, &MF_MEDIA_ENGINE_DXGI_MANAGER, d3d.manager.0) < 0
                {
                    return None;
                }
                let notify = Box::into_raw(Box::new(Notify {
                    table: &NOTIFY_TABLE,
                    references: AtomicU32::new(1),
                    version: AtomicU32::new(0),
                    error: AtomicU32::new(0),
                }));
                // Frame-server mode: pictures handed over on request, in 32-bit BGRA (DXGI_FORMAT_B8G8R8A8_UNORM).
                if set_unknown(attributes.0, &MF_MEDIA_ENGINE_CALLBACK, notify.cast()) < 0
                    || set_u32(attributes.0, &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, 87) < 0
                {
                    notify_release(notify);
                    return None;
                }
                let co_create: Option<CoCreate> = proc("ole32.dll", c"CoCreateInstance").map(|f| std::mem::transmute(f));
                let mut factory: Ptr = std::ptr::null_mut();
                let made = co_create.is_some_and(|create| {
                    create(&CLSID_MF_MEDIA_ENGINE_CLASS_FACTORY, std::ptr::null_mut(), 1, &IID_IMF_MEDIA_ENGINE_CLASS_FACTORY, &mut factory) >= 0
                });
                if !made || factory.is_null() {
                    notify_release(notify);
                    return None;
                }
                let factory = Com(factory);
                let create: unsafe extern "system" fn(Ptr, u32, Ptr, *mut Ptr) -> Hresult = factory.method(3);
                let mut engine: Ptr = std::ptr::null_mut();
                if create(factory.0, 0, attributes.0, &mut engine) < 0 || engine.is_null() {
                    notify_release(notify);
                    return None;
                }
                let video = MediaEngineVideo { engine: Com(engine), notify, d3d, target: None, wic: None, bitmap: None };
                let set_bool = |index: usize, v: bool| -> bool {
                    let f: unsafe extern "system" fn(Ptr, i32) -> Hresult = video.engine.method(index);
                    f(video.engine.0, v as i32) >= 0
                };
                // F2: a page that asked for no sound gets none (no player when the engine cannot say so), and a video
                // plays by itself only muted, as Chromium's autoplay policy lets a page without the user's gesture.
                if !set_bool(Self::SET_MUTED, muted) && muted {
                    return None;
                }
                set_bool(Self::SET_LOOP, looping);
                set_bool(Self::SET_AUTO_PLAY, autoplay && muted);
                let url: Vec<u16> = super::url_of(address)?.encode_utf16().chain(Some(0)).collect();
                let alloc: AllocString = std::mem::transmute(proc("oleaut32.dll", c"SysAllocString")?);
                let free: FreeString = std::mem::transmute(proc("oleaut32.dll", c"SysFreeString")?);
                let bstr = alloc(url.as_ptr());
                if bstr.is_null() {
                    return None;
                }
                let set_source: unsafe extern "system" fn(Ptr, *mut u16) -> Hresult = video.engine.method(Self::SET_SOURCE);
                let hr = set_source(video.engine.0, bstr);
                free(bstr);
                (hr >= 0).then_some(video)
            }
        }

        /// The error the engine reported, as its HRESULT.
        pub fn error_text(&self) -> String {
            // SAFETY: the notify object lives while the player holds its reference.
            format!("0x{:08X}", unsafe { (*self.notify).error.load(Ordering::Acquire) })
        }

        fn get_bool(&self, index: usize) -> bool {
            // SAFETY: a BOOL getter of the engine's table.
            unsafe {
                let f: unsafe extern "system" fn(Ptr) -> i32 = self.engine.method(index);
                f(self.engine.0) != 0
            }
        }

        fn get_f64(&self, index: usize) -> f64 {
            // SAFETY: a double getter of the engine's table.
            unsafe {
                let f: unsafe extern "system" fn(Ptr) -> f64 = self.engine.method(index);
                f(self.engine.0)
            }
        }

        // On the GPU: the picture drawn into a texture there, copied by the GPU into one the CPU reads, read once.
        fn read_gpu_frame(&mut self, rgba: &mut Vec<u8>, width: u32, height: u32) -> bool {
            let Some(d3d) = &self.d3d else { return false };
            if !self.target.as_ref().is_some_and(|t| (t.2, t.3) == (width, height)) {
                self.target = None;
                let mut description = Texture2dDesc {
                    width,
                    height,
                    mip_levels: 1,
                    array_size: 1,
                    format: 87, // B8G8R8A8_UNORM
                    sample_count: 1,
                    usage: 0,               // DEFAULT
                    bind_flags: 0x20 | 0x8, // RENDER_TARGET | SHADER_RESOURCE
                    ..Default::default()
                };
                // SAFETY: ID3D11Device::CreateTexture2D is method 5.
                unsafe {
                    let create: unsafe extern "system" fn(Ptr, *const Texture2dDesc, Ptr, *mut Ptr) -> Hresult = d3d.device.method(5);
                    let mut target: Ptr = std::ptr::null_mut();
                    if create(d3d.device.0, &description, std::ptr::null_mut(), &mut target) < 0 || target.is_null() {
                        return false;
                    }
                    let target = Com(target);
                    description.usage = 3; // STAGING
                    description.bind_flags = 0;
                    description.cpu_access_flags = 0x20000; // READ
                    let mut staging: Ptr = std::ptr::null_mut();
                    if create(d3d.device.0, &description, std::ptr::null_mut(), &mut staging) < 0 || staging.is_null() {
                        return false;
                    }
                    self.target = Some((target, Com(staging), width, height));
                }
            }
            let Some((target, staging, _, _)) = &self.target else { return false };
            let destination = Rect { right: width as i32, bottom: height as i32, ..Default::default() };
            let border = Argb([0, 0, 0, 255]);
            // SAFETY: TransferVideoFrame (43), then the context's Map (14), Unmap (15) and CopyResource (47).
            unsafe {
                let transfer: unsafe extern "system" fn(Ptr, Ptr, Ptr, *const Rect, *const Argb) -> Hresult =
                    self.engine.method(Self::TRANSFER_VIDEO_FRAME);
                if transfer(self.engine.0, target.0, std::ptr::null_mut(), &destination, &border) < 0 {
                    return false;
                }
                let (stride, size) = (width as usize * 4, width as usize * 4 * height as usize);
                rgba.resize(size, 0);
                d3d.lock(true);
                let copy: unsafe extern "system" fn(Ptr, Ptr, Ptr) = d3d.context.method(47);
                copy(d3d.context.0, staging.0, target.0);
                let map: unsafe extern "system" fn(Ptr, Ptr, u32, i32, u32, *mut MappedSubresource) -> Hresult = d3d.context.method(14);
                let mut mapped = MappedSubresource { data: std::ptr::null_mut(), row_pitch: 0, depth_pitch: 0 };
                let ok = map(d3d.context.0, staging.0, 0, 1, 0, &mut mapped) >= 0;
                if ok {
                    for y in 0..height as usize {
                        let from = std::slice::from_raw_parts(mapped.data.add(y * mapped.row_pitch as usize), stride);
                        rgba[y * stride..(y + 1) * stride].copy_from_slice(from);
                    }
                    let unmap: unsafe extern "system" fn(Ptr, Ptr, u32) = d3d.context.method(15);
                    unmap(d3d.context.0, staging.0, 0);
                }
                d3d.lock(false);
                ok
            }
        }

        // On the CPU: the picture drawn into a WIC bitmap, its pixels copied out.
        fn read_cpu_frame(&mut self, rgba: &mut Vec<u8>, width: u32, height: u32) -> bool {
            type CoCreate = unsafe extern "system" fn(*const Guid, Ptr, u32, *const Guid, *mut Ptr) -> Hresult;
            // SAFETY: WIC's factory (CreateBitmap, method 17) and bitmap (CopyPixels, method 7); the engine's
            // TransferVideoFrame (43).
            unsafe {
                if self.wic.is_none() {
                    let create: CoCreate = match proc("ole32.dll", c"CoCreateInstance") {
                        Some(f) => std::mem::transmute(f),
                        None => return false,
                    };
                    let mut wic: Ptr = std::ptr::null_mut();
                    if create(&CLSID_WIC_IMAGING_FACTORY, std::ptr::null_mut(), 1, &IID_IWIC_IMAGING_FACTORY, &mut wic) < 0 || wic.is_null() {
                        return false;
                    }
                    self.wic = Some(Com(wic));
                }
                if !self.bitmap.as_ref().is_some_and(|b| (b.1, b.2) == (width, height)) {
                    let Some(wic) = &self.wic else { return false };
                    let create: unsafe extern "system" fn(Ptr, u32, u32, *const Guid, i32, *mut Ptr) -> Hresult = wic.method(17);
                    let mut bitmap: Ptr = std::ptr::null_mut();
                    if create(wic.0, width, height, &GUID_WIC_PIXEL_FORMAT_32BPP_BGRA, 1, &mut bitmap) < 0 || bitmap.is_null() {
                        return false;
                    }
                    self.bitmap = Some((Com(bitmap), width, height));
                }
                let Some((bitmap, _, _)) = &self.bitmap else { return false };
                let destination = Rect { right: width as i32, bottom: height as i32, ..Default::default() };
                let border = Argb([0, 0, 0, 255]);
                let transfer: unsafe extern "system" fn(Ptr, Ptr, Ptr, *const Rect, *const Argb) -> Hresult =
                    self.engine.method(Self::TRANSFER_VIDEO_FRAME);
                if transfer(self.engine.0, bitmap.0, std::ptr::null_mut(), &destination, &border) < 0 {
                    return false;
                }
                let (stride, size) = (width * 4, width * 4 * height);
                rgba.resize(size as usize, 0);
                let copy: unsafe extern "system" fn(Ptr, Ptr, u32, u32, *mut u8) -> Hresult = bitmap.method(7);
                copy(bitmap.0, std::ptr::null_mut(), stride, size, rgba.as_mut_ptr()) >= 0
            }
        }
    }

    /// BGRA to opaque RGBA in place.
    fn to_rgba(pixels: &mut [u8]) {
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
    }

    impl VideoPlayer for MediaEngineVideo {
        fn playback_rate(&self) -> f64 {
            self.get_f64(Self::GET_PLAYBACK_RATE)
        }

        fn audio_command(&mut self, command: lilyframe_host::video::AudioCommand) -> bool {
            use lilyframe_host::video::AudioCommand::*;
            // SAFETY: IMFMediaEngine in mfmediaengine.h. Play and Pause have no
            // argument, SetMuted takes BOOL, the three numeric setters take double.
            unsafe {
                let number = |method, value| {
                    let f: unsafe extern "system" fn(Ptr, f64) -> Hresult = self.engine.method(method);
                    f(self.engine.0, value) >= 0
                };
                match command {
                    Play | Pause => {
                        let method = if command == Play { Self::PLAY } else { Self::PAUSE };
                        let f: unsafe extern "system" fn(Ptr) -> Hresult = self.engine.method(method);
                        f(self.engine.0) >= 0
                    }
                    Muted(muted) => {
                        let f: unsafe extern "system" fn(Ptr, i32) -> Hresult = self.engine.method(Self::SET_MUTED);
                        f(self.engine.0, i32::from(muted)) >= 0
                    }
                    Seek(at) if at.is_finite() && at >= 0.0 => number(Self::SET_CURRENT_TIME, at),
                    Volume(v) if (0.0..=1.0).contains(&v) => number(Self::SET_VOLUME, v),
                    Rate(rate) if (0.25..=4.0).contains(&rate) => number(Self::SET_PLAYBACK_RATE, rate),
                    _ => false,
                }
            }
        }

        fn video_size(&self) -> Option<(u32, u32)> {
            if !self.get_bool(Self::HAS_VIDEO) {
                return None;
            }
            let (mut w, mut h) = (0u32, 0u32);
            // SAFETY: GetNativeVideoSize with out pointers to locals.
            let hr = unsafe {
                let f: unsafe extern "system" fn(Ptr, *mut u32, *mut u32) -> Hresult = self.engine.method(Self::GET_NATIVE_VIDEO_SIZE);
                f(self.engine.0, &mut w, &mut h)
            };
            (hr >= 0 && w > 0 && h > 0).then_some((w, h))
        }

        fn duration(&self) -> f64 {
            self.get_f64(Self::GET_DURATION)
        }

        fn current_time(&self) -> f64 {
            self.get_f64(Self::GET_CURRENT_TIME)
        }

        fn paused(&self) -> bool {
            self.get_bool(Self::IS_PAUSED)
        }

        fn muted(&self) -> bool {
            self.get_bool(Self::GET_MUTED)
        }

        fn volume(&self) -> f64 {
            self.get_f64(Self::GET_VOLUME)
        }

        fn failed(&self) -> bool {
            // SAFETY: the notify object lives while the player holds its reference.
            unsafe { (*self.notify).error.load(Ordering::Acquire) != 0 }
        }

        fn read_frame(&mut self, rgba: &mut Vec<u8>) -> Option<(u32, u32)> {
            let mut presentation = 0i64;
            // SAFETY: OnVideoStreamTick with an out pointer to a local: S_OK (0) when there is a new picture.
            let hr = unsafe {
                let f: unsafe extern "system" fn(Ptr, *mut i64) -> Hresult = self.engine.method(Self::ON_VIDEO_STREAM_TICK);
                f(self.engine.0, &mut presentation)
            };
            if hr != 0 {
                return None;
            }
            let (width, height) = self.video_size().filter(|&(w, h)| lilyframe_host::video::fits(w, h))?;
            let read = if self.d3d.is_some() { self.read_gpu_frame(rgba, width, height) } else { self.read_cpu_frame(rgba, width, height) };
            if !read {
                return None;
            }
            to_rgba(&mut rgba[..(width * height * 4) as usize]);
            Some((width, height))
        }
    }

    impl Drop for MediaEngineVideo {
        fn drop(&mut self) {
            // SAFETY: Shutdown (42) before the engine's last reference goes; then our reference to the notify object.
            unsafe {
                let shutdown: unsafe extern "system" fn(Ptr) -> Hresult = self.engine.method(Self::SHUTDOWN);
                shutdown(self.engine.0);
                self.target = None;
                self.bitmap = None;
                notify_release(self.notify);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::url_of;

    #[cfg(windows)]
    #[test]
    fn local_pcm_audio_obeys_playback_commands_without_a_video_frame() {
        use lilyframe_host::video::{AudioCommand::*, local_audio_file, local_file};
        use std::time::{Duration, Instant};
        // Two seconds of silent 8 kHz mono PCM, kept with the build artifacts.
        let file = std::env::current_exe().unwrap().with_file_name("lilyframe-silent-audio.wav");
        let mut bytes = b"RIFF\x24\x7d\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\0\x7d\0\0".to_vec();
        bytes.resize(44 + 32_000, 0);
        std::fs::write(&file, &bytes).unwrap();
        let path = file.to_str().unwrap();
        assert!(local_file(path).is_err(), "WAV must stay off the video path");
        let checked = local_audio_file(path).unwrap();
        let mut player = super::open_audio(checked.to_str().unwrap(), true, false, false).unwrap();
        let wait = |condition: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !condition() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(condition());
        };
        wait(&|| player.duration() > 0.0 || player.failed());
        assert!(!player.failed());
        assert_eq!(player.video_size(), None);
        assert!((player.duration() - 2.0).abs() < 0.01);
        assert!(player.paused() && player.muted());
        assert!(player.audio_command(Volume(0.5)));
        assert!((player.volume() - 0.5).abs() < 0.01);
        assert!(player.audio_command(Seek(0.75)));
        wait(&|| (player.current_time() - 0.75).abs() < 0.05);
        assert!(player.audio_command(Play));
        wait(&|| player.current_time() > 0.80);
        assert!(player.audio_command(Pause));
        wait(&|| player.paused());
        assert!(player.audio_command(Rate(1.5)));
        wait(&|| (player.playback_rate() - 1.5).abs() < 0.01);
        assert!(player.audio_command(Muted(false)));
        assert!(!player.muted());
        assert!(!player.audio_command(Seek(f64::NAN)));
        assert!(!player.audio_command(Volume(1.5)));
    }

    #[test]
    fn a_file_becomes_its_url() {
        assert_eq!(url_of("C:\\Users\\a b\\clip.mp4").as_deref(), Some("file:///C:/Users/a%20b/clip.mp4"));
        assert_eq!(url_of("C:/x/é#.mp4").as_deref(), Some("file:///C:/x/%C3%A9%23.mp4"));
        // E2: nothing but a local file (the engine would fetch, open a share or another scheme itself).
        for refused in [
            "https://example.com/v.mp4",
            "HTTP://127.0.0.1:8080/v.mp4",
            "file:///C:/x.mp4",
            "file://127.0.0.1/D$/x.mp4",
            "data:/../../x.mp4",
            "DATA:x/../x.mp4",
            r"\\host\share\x.mp4",
            r"\\?\C:\x.mp4",
            "//host/x.mp4",
            "C:..\\x.mp4",
            "x.mp4",
            "/x.mp4",
            "C:/x.mp4:stream",
        ] {
            assert_eq!(url_of(refused), None, "{refused}");
        }
    }

    /// E2: an address that is not a local file never reaches the engine, which would fetch it itself: a listener on the
    /// address it names hears nothing.
    #[cfg(windows)]
    #[test]
    fn the_engine_is_given_no_web_address() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        for address in [format!("http://127.0.0.1:{port}/clip.mp4"), format!("HTTPS://127.0.0.1:{port}/clip.mp4"), format!("file://127.0.0.1:{port}/clip.mp4")] {
            assert!(super::open(&address, true, false, false).is_none(), "{address}");
        }
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(1500) {
            assert!(listener.accept().is_err(), "the engine connected");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Hostile files made here (none from the corpus): empty, a header and noise, a cut box, a lying box size, a WebM
    /// header and noise. The engine reads each without a crash or a panic (an error, or no picture), and players opened
    /// and closed again give their handles back.
    #[cfg(windows)]
    #[test]
    fn hostile_files_neither_crash_nor_leak() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetProcessHandleCount(process: isize, count: *mut u32) -> i32;
        }
        let handles = || {
            let mut n = 0u32;
            // SAFETY: the current process's pseudo-handle; a writable count.
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut n) };
            n
        };
        let dir = std::env::temp_dir().join(format!("froglight-media-hostile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut noise = vec![0u8; 64 << 10];
        let mut x = 0x2545_F491u32;
        for b in noise.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *b = x as u8;
        }
        let mut header_noise = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec();
        header_noise.extend_from_slice(&noise);
        let mut lying = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2\xff\xff\xff\xffmoov".to_vec();
        lying.extend_from_slice(&noise[..4096]);
        let mut webm = b"\x1a\x45\xdf\xa3".to_vec();
        webm.extend_from_slice(&noise);
        let files: [(&str, Vec<u8>); 5] = [
            ("empty.mp4", Vec::new()),
            ("noise.mp4", header_noise),
            ("cut.mp4", b"\0\0\0\x18ftypis".to_vec()),
            ("lying.mp4", lying),
            ("noise.webm", webm),
        ];
        let mut first = None;
        for round in 0..3 {
            for (name, bytes) in &files {
                let path = dir.join(name);
                std::fs::write(&path, bytes).unwrap();
                for hardware in [true, false] {
                    let Some(mut video) = super::windows::MediaEngineVideo::open(&path.to_string_lossy(), true, false, false, hardware) else {
                        continue;
                    };
                    use lilyframe_host::video::VideoPlayer;
                    let mut rgba = Vec::new();
                    let start = std::time::Instant::now();
                    while start.elapsed() < std::time::Duration::from_millis(600) && !video.failed() {
                        if let Some((w, h)) = video.read_frame(&mut rgba) {
                            assert!(lilyframe_host::video::fits(w, h) && rgba.len() >= (w * h * 4) as usize, "{name}: a picture its size does not describe");
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                }
            }
            if round == 0 {
                first = Some(handles());
            }
        }
        let (before, after) = (first.unwrap(), handles());
        assert!(after <= before + 200, "handles grew from {before} to {after} over two more rounds");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// E3's rest: several videos decode with one D3D11 device, made once (not at each opening on the window's thread).
    #[cfg(windows)]
    #[test]
    fn every_video_shares_one_device() {
        let Some(clip) = test_clip() else { return };
        let before = super::windows::DEVICES_MADE.with(|d| d.get());
        let videos: Vec<_> = (0..3).filter_map(|_| super::windows::MediaEngineVideo::open(&clip, true, false, false, true)).collect();
        assert_eq!(videos.len(), 3);
        let made = super::windows::DEVICES_MADE.with(|d| d.get()) - before;
        assert!(made <= 1, "{made} devices for 3 videos");
    }

    /// F2: a video plays by itself only muted (Chromium's autoplay policy without the user's gesture); asked for sound,
    /// it stays paused.
    #[cfg(windows)]
    #[test]
    fn autoplay_plays_muted_only() {
        use lilyframe_host::video::VideoPlayer;
        let Some(clip) = test_clip() else { return };
        let mut rgba = Vec::new();
        let mut paused = |muted: bool| {
            let mut v = super::windows::MediaEngineVideo::open(&clip, muted, false, true, false).expect("a player");
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_millis(2500) && (v.paused() || v.video_size().is_none()) && !v.failed() {
                let _ = v.read_frame(&mut rgba);
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            (v.paused(), v.muted())
        };
        assert_eq!(paused(false), (true, false), "with sound: paused");
        assert_eq!(paused(true), (false, true), "muted: it plays");
    }

    /// The clip the tests decode: `LILYFRAME_TEST_CLIP`, else the corpus's beside this repository; None (skipped) without.
    #[cfg(windows)]
    fn test_clip() -> Option<String> {
        let clip = std::env::var("LILYFRAME_TEST_CLIP")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../conformance-data/sites/video/clip.mp4").to_string());
        if std::path::Path::new(&clip).exists() {
            Some(clip)
        } else {
            eprintln!("no clip ({clip}): skipped");
            None
        }
    }

    /// A real clip decoded by Media Foundation, as the C# host decodes it: its metadata, then a picture
    /// (`LILYFRAME_TEST_CLIP`, else the corpus's when it is beside this repository; skipped without one).
    #[cfg(windows)]
    #[test]
    fn the_platform_player_gives_a_picture() {
        let clip = std::env::var("LILYFRAME_TEST_CLIP")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../conformance-data/sites/video/clip.mp4").to_string());
        let clip = clip.as_str();
        if !std::path::Path::new(clip).exists() {
            eprintln!("no clip ({clip}): skipped");
            return;
        }
        for cpu in [false, true] {
            let Some(mut video) = super::windows::MediaEngineVideo::open(clip, true, false, false, !cpu) else {
                panic!("no player (cpu {cpu})")
            };
            use lilyframe_host::video::VideoPlayer;
            let mut rgba = Vec::new();
            let start = std::time::Instant::now();
            let mut got = None;
            while start.elapsed() < std::time::Duration::from_secs(10) && got.is_none() {
                got = video.read_frame(&mut rgba);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let (w, h) = got.unwrap_or_else(|| panic!("no picture in 10 s (cpu {cpu}, failed {})", video.failed()));
            assert_eq!(video.video_size(), Some((w, h)));
            assert!(video.duration() > 1.0, "its length {}", video.duration());
            assert!(video.paused());
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            assert!(rgba.chunks(4).any(|p| p[0] > 200 && p[1] < 80), "a red bar somewhere (cpu {cpu})");
        }
    }
}
