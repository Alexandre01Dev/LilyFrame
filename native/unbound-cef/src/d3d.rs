//! Windows: a Direct3D 11 texture shared with the app (`on_accelerated_paint`), as CEF's windowless browsers hand
//! their frames: B8G8R8A8, shared through an NT handle (D3D11_RESOURCE_MISC_SHARED_NTHANDLE) without a keyed mutex,
//! which the app opens on its own device (OBS: `gs_texture_open_nt_shared`, ID3D11Device1::OpenSharedResource1).
//!
//! d3d11.dll is loaded when the first texture is made (the crate links nothing more); its COM interfaces are called
//! through their vtables, whose slots are counted from the Windows SDK's d3d11.h and dxgi1_2.h: ID3D11Device's
//! CreateTexture2D 5, ID3D11DeviceContext's Map 14, Unmap 15, CopyResource 47 and Flush 111, IDXGIResource1's
//! CreateSharedHandle 13.
//!
//! A frame of pixels goes through a staging texture of the same size, made at the first and kept: written by the CPU
//! (Map), then copied into the shared one on the GPU (CopyResource). A frame FrogLight left in a texture of its own
//! (`engine_share_framebuffer`: a named NT handle with a keyed mutex) is opened by its name (ID3D11Device1's
//! OpenSharedResourceByName, slot 49) and copied on the GPU, taken with key 1 and given back with key 0
//! (IDXGIKeyedMutex's AcquireSync 8, ReleaseSync 9): nothing goes through the CPU.
//!
//! Windows's per-process "GPU Process Memory\Dedicated Usage" counter (Task Manager's "Dedicated GPU memory") grows by a
//! texture each time the app opens one made in its own process, and never comes down: 2.5 GB in 35 s in OBS at 800 x
//! 600 and 30 frames a second. It is that counter's accounting, not memory: the same process's "Local Usage" (47 MB)
//! and "Total Committed" (78 MB) and the adapter's "Dedicated Usage" stay flat over that time. Measure those.
//!
//! The device and its context are used on the thread that paints (CEF's UI thread) only.

use std::ffi::c_void;

const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const D3D11_BIND_SHADER_RESOURCE: u32 = 0x8;
const D3D11_BIND_RENDER_TARGET: u32 = 0x20;
const D3D11_RESOURCE_MISC_SHARED: u32 = 0x2;
const D3D11_RESOURCE_MISC_SHARED_NTHANDLE: u32 = 0x800;
const D3D11_CREATE_DEVICE_BGRA_SUPPORT: u32 = 0x20;
const D3D_DRIVER_TYPE_HARDWARE: u32 = 1;
const D3D11_SDK_VERSION: u32 = 7;
const DXGI_SHARED_RESOURCE_READ: u32 = 0x8000_0000;
const DXGI_SHARED_RESOURCE_WRITE: u32 = 1;
const D3D11_USAGE_STAGING: u32 = 3;
const D3D11_CPU_ACCESS_WRITE: u32 = 0x10000;
const D3D11_MAP_WRITE: u32 = 2;

#[repr(C)]
struct Mapped {
    data: *mut u8,
    row_pitch: u32,
    depth_pitch: u32,
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const IID_IDXGI_RESOURCE1: Guid = Guid(0x3096_1379, 0x4609, 0x4a41, [0x99, 0x8e, 0x54, 0xfe, 0x56, 0x7e, 0xe0, 0xc1]);
const IID_ID3D11_DEVICE1: Guid = Guid(0xa04b_fb29, 0x08ef, 0x43d6, [0xa4, 0x9c, 0xa9, 0xbd, 0xbd, 0xcb, 0xe6, 0x86]);
const IID_ID3D11_TEXTURE2D: Guid = Guid(0x6f15_aaf2, 0xd208, 0x4e89, [0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c]);
const IID_IDXGI_KEYED_MUTEX: Guid = Guid(0x9d8e_1289, 0xd7b3, 0x465f, [0x81, 0x26, 0x25, 0x0e, 0x34, 0x9a, 0xf8, 0x5d]);
/// How long a frame FrogLight published is waited for on its keyed mutex (it gave it back before saying so).
const ACQUIRE_MS: u32 = 100;

#[repr(C)]
struct Texture2dDesc {
    width: u32,
    height: u32,
    mip_levels: u32,
    array_size: u32,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    usage: u32,
    bind_flags: u32,
    cpu_access_flags: u32,
    misc_flags: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn GetProcAddress(module: isize, name: *const u8) -> usize;
    fn CloseHandle(h: isize) -> i32;
}

type CreateDevice = unsafe extern "system" fn(
    adapter: *mut c_void,
    driver: u32,
    software: isize,
    flags: u32,
    levels: *const u32,
    level_count: u32,
    sdk: u32,
    device: *mut *mut c_void,
    level: *mut u32,
    context: *mut *mut c_void,
) -> i32;

/// The function at `slot` of the COM object `at`'s vtable.
unsafe fn method(at: *mut c_void, slot: usize) -> usize {
    unsafe { (*(at as *const *const usize)).add(slot).read() }
}

/// `at` as its interface `iid` (QueryInterface), or null.
unsafe fn com_query(at: *mut c_void, iid: &Guid) -> *mut c_void {
    unsafe {
        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 = std::mem::transmute(method(at, 0));
        let mut out = std::ptr::null_mut();
        if query(at, iid, &mut out) < 0 { std::ptr::null_mut() } else { out }
    }
}

unsafe fn com_release(at: *mut c_void) {
    if !at.is_null() {
        unsafe {
            let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(at, 2));
            f(at);
        }
    }
}

/// A device of the default adapter (OBS's own, unless its settings name another) and its immediate context.
pub struct Device {
    device: *mut c_void,
    context: *mut c_void,
}

impl Device {
    pub fn new() -> Result<Device, String> {
        unsafe {
            let name: Vec<u16> = "d3d11.dll\0".encode_utf16().collect();
            let module = LoadLibraryW(name.as_ptr());
            if module == 0 {
                return Err("d3d11.dll was not loaded".into());
            }
            let create = GetProcAddress(module, c"D3D11CreateDevice".as_ptr() as *const u8);
            if create == 0 {
                return Err("d3d11.dll has no D3D11CreateDevice".into());
            }
            let create: CreateDevice = std::mem::transmute(create);
            let (mut device, mut context, mut level) = (std::ptr::null_mut(), std::ptr::null_mut(), 0u32);
            let hr = create(
                std::ptr::null_mut(),
                D3D_DRIVER_TYPE_HARDWARE,
                0,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                std::ptr::null(),
                0,
                D3D11_SDK_VERSION,
                &mut device,
                &mut level,
                &mut context,
            );
            if hr < 0 || device.is_null() || context.is_null() {
                return Err(format!("D3D11CreateDevice failed ({hr:#x})"));
            }
            Ok(Device { device, context })
        }
    }

    /// A texture of `width` x `height` shared through an NT handle.
    pub fn shared_texture(&self, width: u32, height: u32) -> Result<SharedTexture, String> {
        unsafe {
            let desc = Texture2dDesc {
                width,
                height,
                mip_levels: 1,
                array_size: 1,
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                sample_count: 1,
                sample_quality: 0,
                usage: 0,
                bind_flags: D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET,
                cpu_access_flags: 0,
                misc_flags: D3D11_RESOURCE_MISC_SHARED | D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
            };
            let create: unsafe extern "system" fn(*mut c_void, *const Texture2dDesc, *const c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(method(self.device, 5));
            let mut texture = std::ptr::null_mut();
            let hr = create(self.device, &desc, std::ptr::null(), &mut texture);
            if hr < 0 || texture.is_null() {
                return Err(format!("CreateTexture2D {width}x{height} failed ({hr:#x})"));
            }
            let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 = std::mem::transmute(method(texture, 0));
            let mut resource = std::ptr::null_mut();
            let hr = query(texture, &IID_IDXGI_RESOURCE1, &mut resource);
            if hr < 0 || resource.is_null() {
                com_release(texture);
                return Err(format!("the texture is no IDXGIResource1 ({hr:#x})"));
            }
            let share: unsafe extern "system" fn(*mut c_void, *const c_void, u32, *const u16, *mut isize) -> i32 =
                std::mem::transmute(method(resource, 13));
            let mut handle = 0isize;
            let hr = share(resource, std::ptr::null(), DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE, std::ptr::null(), &mut handle);
            com_release(resource);
            if hr < 0 || handle == 0 {
                com_release(texture);
                return Err(format!("CreateSharedHandle failed ({hr:#x})"));
            }
            Ok(SharedTexture { texture, staging: std::cell::Cell::new(std::ptr::null_mut()), handle, width, height })
        }
    }

    /// `pixels` (BGRA, `width * 4` a row, the top row first) written into `texture`, and the work sent to the GPU, so
    /// that the app's device reads the frame.
    pub fn upload(&self, texture: &SharedTexture, pixels: &[u8]) {
        assert!(pixels.len() >= (texture.width * texture.height * 4) as usize);
        unsafe {
            let map: unsafe extern "system" fn(*mut c_void, *mut c_void, u32, u32, u32, *mut Mapped) -> i32 = std::mem::transmute(method(self.context, 14));
            let unmap: unsafe extern "system" fn(*mut c_void, *mut c_void, u32) = std::mem::transmute(method(self.context, 15));
            let copy: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) = std::mem::transmute(method(self.context, 47));
            if texture.staging.get().is_null() {
                let desc = Texture2dDesc {
                    width: texture.width,
                    height: texture.height,
                    mip_levels: 1,
                    array_size: 1,
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    sample_count: 1,
                    sample_quality: 0,
                    usage: D3D11_USAGE_STAGING,
                    bind_flags: 0,
                    cpu_access_flags: D3D11_CPU_ACCESS_WRITE,
                    misc_flags: 0,
                };
                let create: unsafe extern "system" fn(*mut c_void, *const Texture2dDesc, *const c_void, *mut *mut c_void) -> i32 =
                    std::mem::transmute(method(self.device, 5));
                let mut staging = std::ptr::null_mut();
                if create(self.device, &desc, std::ptr::null(), &mut staging) < 0 || staging.is_null() {
                    return;
                }
                texture.staging.set(staging);
            }
            let staging = texture.staging.get();
            let mut mapped = Mapped { data: std::ptr::null_mut(), row_pitch: 0, depth_pitch: 0 };
            if map(self.context, staging, 0, D3D11_MAP_WRITE, 0, &mut mapped) < 0 || mapped.data.is_null() {
                return;
            }
            let row = texture.width as usize * 4;
            for y in 0..texture.height as usize {
                std::ptr::copy_nonoverlapping(pixels.as_ptr().add(y * row), mapped.data.add(y * mapped.row_pitch as usize), row);
            }
            unmap(self.context, staging, 0);
            copy(self.context, texture.texture, staging);
            let flush: unsafe extern "system" fn(*mut c_void) = std::mem::transmute(method(self.context, 111));
            flush(self.context);
        }
    }

    /// The texture another process shares under `name` with a keyed mutex (FrogLight's `engine_share_framebuffer`).
    pub fn open_named(&self, name: &str) -> Result<NamedTexture, String> {
        unsafe {
            let device1 = com_query(self.device, &IID_ID3D11_DEVICE1);
            if device1.is_null() {
                return Err("the device is no ID3D11Device1".into());
            }
            let open: unsafe extern "system" fn(*mut c_void, *const u16, u32, *const Guid, *mut *mut c_void) -> i32 =
                std::mem::transmute(method(device1, 49));
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let mut texture = std::ptr::null_mut();
            let hr = open(device1, wide.as_ptr(), DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE, &IID_ID3D11_TEXTURE2D, &mut texture);
            com_release(device1);
            if hr < 0 || texture.is_null() {
                return Err(format!("{name} was not opened ({hr:#x})"));
            }
            let mutex = com_query(texture, &IID_IDXGI_KEYED_MUTEX);
            if mutex.is_null() {
                com_release(texture);
                return Err(format!("{name} has no keyed mutex"));
            }
            Ok(NamedTexture { name: name.to_string(), texture, mutex })
        }
    }

    /// `from`'s frame copied into `to` on the GPU: taken with key 1 (FrogLight gave it so), given back with key 0 (for
    /// FrogLight's next frame). Whether it was copied.
    pub fn copy_named(&self, from: &NamedTexture, to: &SharedTexture) -> bool {
        unsafe {
            let acquire: unsafe extern "system" fn(*mut c_void, u64, u32) -> i32 = std::mem::transmute(method(from.mutex, 8));
            let release: unsafe extern "system" fn(*mut c_void, u64) -> i32 = std::mem::transmute(method(from.mutex, 9));
            // S_OK only: WAIT_TIMEOUT and WAIT_ABANDONED are successes too.
            if acquire(from.mutex, 1, ACQUIRE_MS) != 0 {
                return false;
            }
            let copy: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) = std::mem::transmute(method(self.context, 47));
            copy(self.context, to.texture, from.texture);
            release(from.mutex, 0);
            let flush: unsafe extern "system" fn(*mut c_void) = std::mem::transmute(method(self.context, 111));
            flush(self.context);
            true
        }
    }

}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            com_release(self.context);
            com_release(self.device);
        }
    }
}

pub struct SharedTexture {
    texture: *mut c_void,
    /// For frames of pixels only: made at the first (`upload`).
    staging: std::cell::Cell<*mut c_void>,
    pub handle: isize,
    pub width: u32,
    pub height: u32,
}

impl Drop for SharedTexture {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
            com_release(self.staging.get());
            com_release(self.texture);
        }
    }
}

/// A texture of another process's, opened by its name, and its keyed mutex.
pub struct NamedTexture {
    pub name: String,
    texture: *mut c_void,
    mutex: *mut c_void,
}

impl Drop for NamedTexture {
    fn drop(&mut self) {
        unsafe {
            com_release(self.mutex);
            com_release(self.texture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a machine with a GPU: a shared texture made, written, and its handle opened as a texture again.
    #[test]
    fn a_texture_is_shared() {
        let Ok(device) = Device::new() else {
            eprintln!("(no Direct3D 11 device here: skipped)");
            return;
        };
        let texture = device.shared_texture(64, 32).unwrap();
        assert_ne!(texture.handle, 0);
        device.upload(&texture, &vec![0x80; 64 * 32 * 4]);
        // Another texture, another handle.
        let other = device.shared_texture(16, 16).unwrap();
        assert_ne!(other.handle, texture.handle);
    }

    /// On a machine with a GPU: a texture shared under a name with a keyed mutex, as FrogLight's engine makes one
    /// (engine_share_framebuffer), opened by its name and copied while the writer has given it with key 1, and not
    /// while the writer holds it.
    #[test]
    fn a_named_texture_is_copied_once_given() {
        let Ok(device) = Device::new() else {
            eprintln!("(no Direct3D 11 device here: skipped)");
            return;
        };
        unsafe {
            let desc = Texture2dDesc {
                width: 32,
                height: 16,
                mip_levels: 1,
                array_size: 1,
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                sample_count: 1,
                sample_quality: 0,
                usage: 0,
                bind_flags: D3D11_BIND_SHADER_RESOURCE | D3D11_BIND_RENDER_TARGET,
                cpu_access_flags: 0,
                misc_flags: D3D11_RESOURCE_MISC_SHARED_NTHANDLE | 0x100, // D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX
            };
            let create: unsafe extern "system" fn(*mut c_void, *const Texture2dDesc, *const c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(method(device.device, 5));
            let mut written = std::ptr::null_mut();
            assert!(create(device.device, &desc, std::ptr::null(), &mut written) >= 0);
            let resource = com_query(written, &IID_IDXGI_RESOURCE1);
            let share: unsafe extern "system" fn(*mut c_void, *const c_void, u32, *const u16, *mut isize) -> i32 =
                std::mem::transmute(method(resource, 13));
            let name = format!("Local\\unbound-cef-test-{}-gpu-32x16", std::process::id());
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let mut handle = 0isize;
            assert!(share(resource, std::ptr::null(), DXGI_SHARED_RESOURCE_READ | DXGI_SHARED_RESOURCE_WRITE, wide.as_ptr(), &mut handle) >= 0);
            com_release(resource);
            let writer = com_query(written, &IID_IDXGI_KEYED_MUTEX);
            let acquire: unsafe extern "system" fn(*mut c_void, u64, u32) -> i32 = std::mem::transmute(method(writer, 8));
            let release: unsafe extern "system" fn(*mut c_void, u64) -> i32 = std::mem::transmute(method(writer, 9));
            let target = device.shared_texture(32, 16).unwrap();
            let opened = device.open_named(&name).unwrap();
            // The writer holds it (key 0): not copied.
            assert_eq!(acquire(writer, 0, 0), 0);
            assert!(!device.copy_named(&opened, &target));
            // Given with key 1: copied, and given back with key 0, which the writer takes again.
            release(writer, 1);
            assert!(device.copy_named(&opened, &target));
            assert_eq!(acquire(writer, 0, 0), 0);
            release(writer, 0);
            assert!(device.open_named("Local\\unbound-cef-no-such-texture").is_err());
            drop(opened);
            com_release(writer);
            com_release(written);
            CloseHandle(handle);
        }
    }
}
