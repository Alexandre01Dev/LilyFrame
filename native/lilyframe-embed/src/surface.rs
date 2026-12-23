//! macOS: a view's pictures in IOSurfaces, which the graphics card reads where they are, and as Metal textures of the
//! engine's own device over them.
//!
//! A surface is written by the processor, under its lock, when the application asks for the newest picture
//! (`Pool::take`), and never while the application holds it: a slot held is shared (`Arc`), and only a slot that is not is
//! written. What the window server or a graphics card still reads (`IOSurfaceIsInUse`) is left alone too.

use std::ffi::{c_char, c_void};
use std::sync::{Arc, Mutex};

use crate::picture::{MAX_HELD, Rect, copy_rects};

type Id = *mut c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreateMutable(
        alloc: *const c_void,
        capacity: isize,
        keys: *const c_void,
        values: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(dict: *mut c_void, key: *const c_void, value: *const c_void);
    fn CFNumberCreate(alloc: *const c_void, kind: isize, value: *const c_void) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *const c_void;
    fn CGColorSpaceCopyPropertyList(space: *const c_void) -> *const c_void;
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceWidth: *const c_void;
    static kIOSurfaceHeight: *const c_void;
    static kIOSurfaceBytesPerElement: *const c_void;
    static kIOSurfacePixelFormat: *const c_void;
    static kIOSurfaceColorSpace: *const c_void;
    fn IOSurfaceSetValue(surface: *mut c_void, key: *const c_void, value: *const c_void);
    fn IOSurfaceCreate(properties: *const c_void) -> *mut c_void;
    fn IOSurfaceGetBytesPerRow(surface: *mut c_void) -> usize;
    fn IOSurfaceGetBaseAddress(surface: *mut c_void) -> *mut c_void;
    fn IOSurfaceLock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceIsInUse(surface: *mut c_void) -> u8;
}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_retain(object: Id) -> Id;
    fn objc_release(object: Id);
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

/// kCFNumberSInt32Type.
const CF_SINT32: isize = 3;
const MTL_PIXEL_FORMAT_BGRA8_UNORM: usize = 80;
const MTL_TEXTURE_USAGE_SHADER_READ: usize = 1;

/// A surface of the pool: 32-bit BGRA, premultiplied.
pub struct Slot {
    surface: *mut c_void,
    size: (u32, u32),
    /// The picture it holds: written only by the pool, while nobody else has the slot.
    number: Mutex<u64>,
    /// The Metal textures made over it, by device; retained both.
    textures: Mutex<Vec<(usize, usize)>>,
}

// SAFETY: an IOSurface and Metal's objects may be used from any thread; what is written of them goes by the locks above.
unsafe impl Send for Slot {}
// SAFETY: as above.
unsafe impl Sync for Slot {}

impl Slot {
    fn new(size: (u32, u32)) -> Option<Slot> {
        let (w, h, bytes, format) = (size.0 as i32, size.1 as i32, 4i32, i32::from_be_bytes(*b"BGRA"));
        // SAFETY: CoreFoundation objects made and released here; IOSurfaceCreate copies the properties.
        let surface = unsafe {
            let (keys, values) = (&raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
            let dict = CFDictionaryCreateMutable(std::ptr::null(), 0, keys, values);
            if dict.is_null() {
                return None;
            }
            for (key, value) in
                [(kIOSurfaceWidth, w), (kIOSurfaceHeight, h), (kIOSurfaceBytesPerElement, bytes), (kIOSurfacePixelFormat, format)]
            {
                let n = CFNumberCreate(std::ptr::null(), CF_SINT32, (&raw const value).cast());
                CFDictionarySetValue(dict, key, n);
                CFRelease(n);
            }
            let surface = IOSurfaceCreate(dict);
            CFRelease(dict);
            // Its colours are named, for what shows it as it is (Core Animation).
            let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            let named = if space.is_null() { std::ptr::null() } else { CGColorSpaceCopyPropertyList(space) };
            if !surface.is_null() && !named.is_null() {
                IOSurfaceSetValue(surface, kIOSurfaceColorSpace, named);
            }
            [space, named].into_iter().filter(|object| !object.is_null()).for_each(|object| CFRelease(object));
            surface
        };
        (!surface.is_null()).then(|| Slot { surface, size, number: Mutex::new(0), textures: Mutex::new(Vec::new()) })
    }

    pub fn raw(&self) -> *mut c_void {
        self.surface
    }

    pub fn stride(&self) -> usize {
        // SAFETY: a live surface.
        unsafe { IOSurfaceGetBytesPerRow(self.surface) }
    }

    fn in_use(&self) -> bool {
        // SAFETY: a live surface.
        unsafe { IOSurfaceIsInUse(self.surface) != 0 }
    }

    /// `rects` of a picture of the slot's size written over it; `swap`: its bytes are RGBA.
    fn write(&self, pixels: &[u8], rects: &[Rect], swap: bool) -> bool {
        // SAFETY: a live surface, locked while it is written, whose rows are as many and as long as the picture's.
        unsafe {
            if IOSurfaceLock(self.surface, 0, std::ptr::null_mut()) != 0 {
                return false;
            }
            let base = IOSurfaceGetBaseAddress(self.surface).cast::<u8>();
            let stride = self.stride();
            let fits = !base.is_null() && stride >= self.size.0 as usize * 4;
            if fits {
                copy_rects(pixels, self.size, base, stride, rects, swap);
            }
            IOSurfaceUnlock(self.surface, 0, std::ptr::null_mut()) == 0 && fits
        }
    }

    /// A texture of `device` over the surface, made once; None when the device refuses it.
    pub fn metal_texture(&self, device: Id) -> Option<Id> {
        let mut textures = self.textures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(&(_, texture)) = textures.iter().find(|(d, _)| *d == device as usize) {
            return Some(texture as Id);
        }
        // SAFETY: Metal's own methods with their own signatures, on the device the application vouches for; the descriptor
        // is the pool's, the texture (a `new…` method) is ours until it is released with the slot.
        let texture = unsafe {
            let _pool = Drain::new();
            let class = objc_getClass(c"MTLTextureDescriptor".as_ptr());
            let mut texture = std::ptr::null_mut();
            if !class.is_null() {
                type Describe = unsafe extern "C" fn(Id, *mut c_void, usize, usize, usize, u8) -> Id;
                type SetUsage = unsafe extern "C" fn(Id, *mut c_void, usize);
                type Make = unsafe extern "C" fn(Id, *mut c_void, Id, *mut c_void, usize) -> Id;
                let send = objc_msgSend as unsafe extern "C" fn();
                let describe = std::mem::transmute::<unsafe extern "C" fn(), Describe>(send);
                let set_usage = std::mem::transmute::<unsafe extern "C" fn(), SetUsage>(send);
                let make = std::mem::transmute::<unsafe extern "C" fn(), Make>(send);
                let selector = sel_registerName(c"texture2DDescriptorWithPixelFormat:width:height:mipmapped:".as_ptr());
                let (w, h) = (self.size.0 as usize, self.size.1 as usize);
                let descriptor = describe(class, selector, MTL_PIXEL_FORMAT_BGRA8_UNORM, w, h, 0);
                if !descriptor.is_null() {
                    set_usage(descriptor, sel_registerName(c"setUsage:".as_ptr()), MTL_TEXTURE_USAGE_SHADER_READ);
                    let selector = sel_registerName(c"newTextureWithDescriptor:iosurface:plane:".as_ptr());
                    texture = make(device, selector, descriptor, self.surface, 0);
                }
            }
            texture
        };
        if texture.is_null() {
            return None;
        }
        // SAFETY: a live object, kept for as long as its textures are.
        unsafe { objc_retain(device) };
        textures.push((device as usize, texture as usize));
        Some(texture)
    }
}

/// An autorelease pool, for a thread that may have none.
pub struct Drain(*mut c_void);

impl Drain {
    pub fn new() -> Drain {
        // SAFETY: popped by the drop, on this thread (a raw pointer inside: it goes to no other).
        Drain(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for Drain {
    fn drop(&mut self) {
        // SAFETY: the pool pushed.
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let _pool = Drain::new();
        let textures = self.textures.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: what this slot retained, let go once.
        unsafe {
            for (device, texture) in textures.drain(..) {
                objc_release(texture as Id);
                objc_release(device as Id);
            }
            CFRelease(self.surface);
        }
    }
}

/// The surfaces of a view: as many as the application holds, and one to write in.
#[derive(Default)]
pub struct Pool {
    slots: Vec<Arc<Slot>>,
}

impl Pool {
    /// A surface that holds the picture `number`; `changed(n)`: where that picture is not the one numbered `n`.
    pub fn take(
        &mut self,
        pixels: &[u8],
        size: (u32, u32),
        number: u64,
        swap: bool,
        changed: impl Fn(u64) -> Vec<Rect>,
    ) -> Option<Arc<Slot>> {
        let holds = |s: &Slot| *s.number.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // (Slots of another size, not held: gone. Those held go once they are given back.)
        self.slots.retain(|s| s.size == size);
        if let Some(slot) = self.slots.iter().find(|s| holds(s) == number) {
            return Some(slot.clone());
        }
        let free = |s: &&Arc<Slot>| Arc::strong_count(s) == 1 && !s.in_use();
        let slot = match self.slots.iter().filter(free).max_by_key(|s| holds(s)) {
            Some(slot) => slot.clone(),
            None => {
                let slot = Arc::new(Slot::new(size)?);
                if self.slots.len() > MAX_HELD + 1 {
                    // (All in use by a graphics card: the oldest is left to it.)
                    self.slots.remove(0);
                }
                self.slots.push(slot.clone());
                slot
            }
        };
        let before = holds(&slot);
        let rects = if before == 0 { vec![Rect::whole(size.0, size.1)] } else { changed(before) };
        if !slot.write(pixels, &rects, swap) {
            // (Half written, perhaps: not used again.)
            self.slots.retain(|s| !Arc::ptr_eq(s, &slot));
            return None;
        }
        *slot.number.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = number;
        Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> Id;
    }

    fn read(slot: &Slot, x: usize, y: usize) -> [u8; 4] {
        // SAFETY: a live surface, locked for reading.
        unsafe {
            assert_eq!(IOSurfaceLock(slot.surface, 1, std::ptr::null_mut()), 0);
            let at = IOSurfaceGetBaseAddress(slot.surface).cast::<u8>().add(y * slot.stride() + x * 4);
            let pixel = std::ptr::read(at.cast::<[u8; 4]>());
            IOSurfaceUnlock(slot.surface, 1, std::ptr::null_mut());
            pixel
        }
    }

    #[test]
    fn a_held_surface_is_not_written() {
        let whole = |_| vec![Rect::whole(3, 2)];
        let mut pool = Pool::default();
        let first = pool.take(&[7; 24], (3, 2), 1, false, whole).expect("a surface");
        assert_eq!(read(&first, 2, 1), [7; 4]);
        // The same picture: the same surface.
        assert!(Arc::ptr_eq(&first, &pool.take(&[7; 24], (3, 2), 1, false, whole).expect("a surface")));
        let second = pool.take(&[9; 24], (3, 2), 2, false, whole).expect("a second surface");
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!((read(&first, 0, 0), read(&second, 0, 0)), ([7; 4], [9; 4]));
        // Given back: written again, only where the picture changed.
        drop(first);
        let third = pool.take(&[5; 24], (3, 2), 3, false, |_| vec![Rect { x: 1, y: 0, width: 1, height: 1 }]).expect("a surface");
        assert_eq!((read(&third, 1, 0), read(&third, 0, 0)), ([5; 4], [7; 4]));
        assert_eq!(pool.slots.len(), 2);
    }

    #[test]
    fn metal_reads_it() {
        // SAFETY: the system's device, or null without one.
        let device = unsafe { MTLCreateSystemDefaultDevice() };
        if device.is_null() {
            eprintln!("no Metal device here: not tested");
            return;
        }
        let mut pool = Pool::default();
        let slot = pool.take(&[1, 2, 3, 4], (1, 1), 1, true, |_| Vec::new()).expect("a surface");
        assert_eq!(read(&slot, 0, 0), [3, 2, 1, 4]);
        let texture = slot.metal_texture(device).expect("a texture");
        assert_eq!(slot.metal_texture(device), Some(texture));
    }
}
