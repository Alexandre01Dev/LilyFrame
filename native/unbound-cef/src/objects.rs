//! The structures this library makes from a header's member list (src/vtables.rs): the base, one slot per member, then
//! what the structure is of. Members this library does not answer return nothing (0, null, or 0.0 for those of
//! `floats`), as CEF answers on an object that cannot do it.

use crate::refcount::{owned_base, CefBase, Owned};
use std::ffi::c_void;

pub const BASE: usize = std::mem::size_of::<CefBase>();

#[repr(C)]
pub struct Object<const N: usize, D> {
    pub base: CefBase,
    pub slots: [usize; N],
    data: D,
}

unsafe extern "system" fn answers_nothing() -> usize {
    0
}
unsafe extern "system" fn answers_no_number() -> f64 {
    0.0
}

/// Where `name` sits among a structure's members.
pub fn slot(names: &[&str], name: &str) -> usize {
    names.iter().position(|n| *n == name).unwrap_or_else(|| panic!("{name} is no member"))
}

/// A new structure carrying one reference, its `members` answered by the functions given.
pub fn object<const N: usize, D>(names: &[&str], floats: &[&str], data: D, members: &[(&str, usize)]) -> usize {
    assert_eq!(names.len(), N);
    let mut slots = [answers_nothing as *const () as usize; N];
    for name in floats {
        slots[slot(names, name)] = answers_no_number as *const () as usize;
    }
    for (name, f) in members {
        slots[slot(names, name)] = *f;
    }
    let me = Object::<N, D> { base: owned_base::<Object<N, D>>(BASE + 8 * N), slots, data };
    Owned::new(me) as usize
}

/// What the structure at `at`, made by `object::<N, D>`, is of.
pub unsafe fn data_of<'a, const N: usize, D>(at: *mut c_void) -> &'a D {
    unsafe { &(*(at as *mut Owned<Object<N, D>>)).c.data }
}
