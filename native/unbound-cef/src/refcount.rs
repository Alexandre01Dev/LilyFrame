//! CEF's reference counted structures (include/capi/cef_base_capi.h): each starts with a `cef_base_ref_counted_t`, its
//! size then four functions. The rules of the C API: a structure the library returns carries one reference for the
//! caller; a structure the app passes to the library is the library's to release once done; a structure the library
//! passes to one of the app's functions gets a reference first, which the app releases.

use std::sync::atomic::{AtomicUsize, Ordering};

#[repr(C)]
pub struct CefBase {
    pub size: usize,
    pub add_ref: Option<unsafe extern "system" fn(*mut CefBase)>,
    pub release: Option<unsafe extern "system" fn(*mut CefBase) -> i32>,
    pub has_one_ref: Option<unsafe extern "system" fn(*mut CefBase) -> i32>,
    pub has_at_least_one_ref: Option<unsafe extern "system" fn(*mut CefBase) -> i32>,
}

/// Adds a reference to a structure of the app's (nothing for null).
pub unsafe fn add_ref<T>(at: *mut T) {
    let base = at as *mut CefBase;
    unsafe {
        if let Some(f) = base.as_ref().and_then(|b| b.add_ref) {
            f(base)
        }
    }
}

/// Releases a reference to a structure of the app's (nothing for null).
pub unsafe fn release<T>(at: *mut T) {
    let base = at as *mut CefBase;
    unsafe {
        if let Some(f) = base.as_ref().and_then(|b| b.release) {
            f(base);
        }
    }
}

/// Whether the app's structure at `at` reaches the field at `offset` of `len` bytes, by the `size` its base holds
/// (CEF_MEMBER_EXISTS): a structure made with older headers is shorter.
pub unsafe fn has_member<T>(at: *const T, offset: usize, len: usize) -> bool {
    unsafe { (at as *const usize).as_ref().is_some_and(|size| offset + len <= *size) }
}

/// A structure this library makes: its C layout `T` first (base included), then the count. Freed by the last release.
#[repr(C)]
pub struct Owned<T> {
    pub c: T,
    pub count: AtomicUsize,
}

impl<T> Owned<T> {
    pub fn new(c: T) -> *mut Owned<T> {
        Box::into_raw(Box::new(Owned { c, count: AtomicUsize::new(1) }))
    }
}

pub unsafe extern "system" fn owned_add_ref<T>(base: *mut CefBase) {
    unsafe { (*(base as *mut Owned<T>)).count.fetch_add(1, Ordering::AcqRel) };
}

pub unsafe extern "system" fn owned_release<T>(base: *mut CefBase) -> i32 {
    unsafe {
        let me = base as *mut Owned<T>;
        if (*me).count.fetch_sub(1, Ordering::AcqRel) == 1 {
            drop(Box::from_raw(me));
            return 1;
        }
        0
    }
}

pub unsafe extern "system" fn owned_has_one_ref<T>(base: *mut CefBase) -> i32 {
    unsafe { ((*(base as *mut Owned<T>)).count.load(Ordering::Acquire) == 1) as i32 }
}

pub unsafe extern "system" fn owned_has_at_least_one_ref<T>(base: *mut CefBase) -> i32 {
    unsafe { ((*(base as *mut Owned<T>)).count.load(Ordering::Acquire) >= 1) as i32 }
}

/// The base of a structure of `size` bytes whose memory is an `Owned<T>`.
pub fn owned_base<T>(size: usize) -> CefBase {
    CefBase {
        size,
        add_ref: Some(owned_add_ref::<T>),
        release: Some(owned_release::<T>),
        has_one_ref: Some(owned_has_one_ref::<T>),
        has_at_least_one_ref: Some(owned_has_at_least_one_ref::<T>),
    }
}
