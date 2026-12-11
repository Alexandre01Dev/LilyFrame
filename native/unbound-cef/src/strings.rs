//! CEF's strings (include/internal/cef_string_types.h): a pointer, a length in code units and the destructor of the
//! memory it points at, in UTF-16 (cef_string_t), UTF-8 and wide (UTF-16 too on Windows). Strings this library makes
//! carry its own destructor; a string the app made without copying carries none and is never freed here. Then lists,
//! maps (sorted by key, the first value of a key kept) and multimaps (sorted by key, a key's values in the order
//! appended), as include/internal/cef_string_{list,map,multimap}.h describe them.

use std::alloc::{alloc, dealloc, Layout};
use std::ffi::c_char;

#[repr(C)]
pub struct CefStringUtf16 {
    pub str: *mut u16,
    pub length: usize,
    pub dtor: Option<unsafe extern "C" fn(*mut u16)>,
}

#[repr(C)]
pub struct CefStringUtf8 {
    pub str: *mut c_char,
    pub length: usize,
    pub dtor: Option<unsafe extern "C" fn(*mut c_char)>,
}

/// wchar_t is 16 bits on Windows: wide strings are UTF-16 strings.
pub type CefStringWide = CefStringUtf16;

// ---- memory: a buffer of `n` units and a terminating zero, its unit count kept just before it ----

const HEADER: usize = 16;

unsafe fn layout<T>(n: usize) -> Layout {
    Layout::from_size_align(HEADER + (n + 1) * std::mem::size_of::<T>(), HEADER).expect("a string's size")
}

unsafe fn make<T: Copy + Default>(src: &[T]) -> *mut T {
    unsafe {
        let base = alloc(layout::<T>(src.len()));
        if base.is_null() {
            std::alloc::handle_alloc_error(layout::<T>(src.len()));
        }
        (base as *mut usize).write(src.len());
        let at = base.add(HEADER) as *mut T;
        std::ptr::copy_nonoverlapping(src.as_ptr(), at, src.len());
        at.add(src.len()).write(T::default());
        at
    }
}

unsafe fn unmake<T>(at: *mut T) {
    if at.is_null() {
        return;
    }
    unsafe {
        let base = (at as *mut u8).sub(HEADER);
        let n = (base as *const usize).read();
        dealloc(base, layout::<T>(n));
    }
}

unsafe extern "C" fn free16(at: *mut u16) {
    unsafe { unmake(at) }
}

unsafe extern "C" fn free8(at: *mut c_char) {
    unsafe { unmake(at) }
}

// ---- reading and writing them ----

/// A string's units (empty for none).
pub unsafe fn units16<'a>(s: *const CefStringUtf16) -> &'a [u16] {
    unsafe {
        match s.as_ref() {
            Some(s) if !s.str.is_null() && s.length > 0 => std::slice::from_raw_parts(s.str, s.length),
            _ => &[],
        }
    }
}

unsafe fn units8<'a>(s: *const CefStringUtf8) -> &'a [u8] {
    unsafe {
        match s.as_ref() {
            Some(s) if !s.str.is_null() && s.length > 0 => std::slice::from_raw_parts(s.str as *const u8, s.length),
            _ => &[],
        }
    }
}

unsafe fn raw<'a, T>(src: *const T, len: usize) -> &'a [T] {
    if src.is_null() || len == 0 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(src, len) }
    }
}

/// `out` set to a copy of `src`, what it held freed.
pub unsafe fn put16(out: *mut CefStringUtf16, src: &[u16]) {
    unsafe {
        cef_string_utf16_clear(out);
        if let Some(out) = out.as_mut() {
            out.str = make(src);
            out.length = src.len();
            out.dtor = Some(free16);
        }
    }
}

unsafe fn put8(out: *mut CefStringUtf8, src: &[u8]) {
    unsafe {
        cef_string_utf8_clear(out);
        if let Some(out) = out.as_mut() {
            out.str = make(src) as *mut c_char;
            out.length = src.len();
            out.dtor = Some(free8);
        }
    }
}

/// A Rust string of a CEF string (unpaired surrogates replaced).
pub unsafe fn to_string(s: *const CefStringUtf16) -> String {
    unsafe { String::from_utf16_lossy(units16(s)) }
}

// ---- cef_string_types.h ----

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_set(src: *const u16, src_len: usize, output: *mut CefStringUtf16, copy: i32) -> i32 {
    unsafe {
        if output.is_null() {
            return 0;
        }
        if copy != 0 {
            put16(output, raw(src, src_len));
        } else {
            cef_string_utf16_clear(output);
            let out = &mut *output;
            out.str = src as *mut u16;
            out.length = src_len;
            out.dtor = None;
        }
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_wide_set(src: *const u16, src_len: usize, output: *mut CefStringWide, copy: i32) -> i32 {
    unsafe { cef_string_utf16_set(src, src_len, output, copy) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf8_set(src: *const c_char, src_len: usize, output: *mut CefStringUtf8, copy: i32) -> i32 {
    unsafe {
        if output.is_null() {
            return 0;
        }
        if copy != 0 {
            put8(output, raw(src as *const u8, src_len));
        } else {
            cef_string_utf8_clear(output);
            let out = &mut *output;
            out.str = src as *mut c_char;
            out.length = src_len;
            out.dtor = None;
        }
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_clear(s: *mut CefStringUtf16) {
    unsafe {
        let Some(s) = s.as_mut() else { return };
        if let (Some(dtor), false) = (s.dtor, s.str.is_null()) {
            dtor(s.str);
        }
        s.str = std::ptr::null_mut();
        s.length = 0;
        s.dtor = None;
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_wide_clear(s: *mut CefStringWide) {
    unsafe { cef_string_utf16_clear(s) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf8_clear(s: *mut CefStringUtf8) {
    unsafe {
        let Some(s) = s.as_mut() else { return };
        if let (Some(dtor), false) = (s.dtor, s.str.is_null()) {
            dtor(s.str);
        }
        s.str = std::ptr::null_mut();
        s.length = 0;
        s.dtor = None;
    }
}

fn order(o: std::cmp::Ordering) -> i32 {
    o as i32
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_cmp(a: *const CefStringUtf16, b: *const CefStringUtf16) -> i32 {
    unsafe { order(units16(a).cmp(units16(b))) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_wide_cmp(a: *const CefStringWide, b: *const CefStringWide) -> i32 {
    unsafe { cef_string_utf16_cmp(a, b) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf8_cmp(a: *const CefStringUtf8, b: *const CefStringUtf8) -> i32 {
    unsafe { order(units8(a).cmp(units8(b))) }
}

/// UTF-8 to UTF-16; 0 when the source was not valid UTF-8 (converted all the same, invalid bytes replaced).
#[no_mangle]
pub unsafe extern "C" fn cef_string_utf8_to_utf16(src: *const c_char, src_len: usize, output: *mut CefStringUtf16) -> i32 {
    unsafe {
        let bytes = raw(src as *const u8, src_len);
        let text = String::from_utf8_lossy(bytes);
        let units: Vec<u16> = text.encode_utf16().collect();
        put16(output, &units);
        std::str::from_utf8(bytes).is_ok() as i32
    }
}

/// UTF-16 to UTF-8; 0 when the source held an unpaired surrogate (replaced).
#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_to_utf8(src: *const u16, src_len: usize, output: *mut CefStringUtf8) -> i32 {
    unsafe {
        let units = raw(src, src_len);
        let valid = String::from_utf16(units).is_ok();
        let text = String::from_utf16_lossy(units);
        put8(output, text.as_bytes());
        valid as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_wide_to_utf8(src: *const u16, src_len: usize, output: *mut CefStringUtf8) -> i32 {
    unsafe { cef_string_utf16_to_utf8(src, src_len, output) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf8_to_wide(src: *const c_char, src_len: usize, output: *mut CefStringWide) -> i32 {
    unsafe { cef_string_utf8_to_utf16(src, src_len, output) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_wide_to_utf16(src: *const u16, src_len: usize, output: *mut CefStringUtf16) -> i32 {
    unsafe {
        put16(output, raw(src, src_len));
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_to_wide(src: *const u16, src_len: usize, output: *mut CefStringWide) -> i32 {
    unsafe { cef_string_wide_to_utf16(src, src_len, output) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_ascii_to_utf16(src: *const c_char, src_len: usize, output: *mut CefStringUtf16) -> i32 {
    unsafe {
        let units: Vec<u16> = raw(src as *const u8, src_len).iter().map(|&b| b as u16).collect();
        put16(output, &units);
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_ascii_to_wide(src: *const c_char, src_len: usize, output: *mut CefStringWide) -> i32 {
    unsafe { cef_string_ascii_to_utf16(src, src_len, output) }
}

// (The "userfree" strings: a string structure the library allocates and the app frees.)

#[no_mangle]
pub extern "C" fn cef_string_userfree_utf16_alloc() -> *mut CefStringUtf16 {
    Box::into_raw(Box::new(CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None }))
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_userfree_utf16_free(s: *mut CefStringUtf16) {
    if s.is_null() {
        return;
    }
    unsafe {
        cef_string_utf16_clear(s);
        drop(Box::from_raw(s));
    }
}

#[no_mangle]
pub extern "C" fn cef_string_userfree_wide_alloc() -> *mut CefStringWide {
    cef_string_userfree_utf16_alloc()
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_userfree_wide_free(s: *mut CefStringWide) {
    unsafe { cef_string_userfree_utf16_free(s) }
}

#[no_mangle]
pub extern "C" fn cef_string_userfree_utf8_alloc() -> *mut CefStringUtf8 {
    Box::into_raw(Box::new(CefStringUtf8 { str: std::ptr::null_mut(), length: 0, dtor: None }))
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_userfree_utf8_free(s: *mut CefStringUtf8) {
    if s.is_null() {
        return;
    }
    unsafe {
        cef_string_utf8_clear(s);
        drop(Box::from_raw(s));
    }
}

/// A userfree string holding `text`, for the app to free.
pub fn userfree(text: &str) -> *mut CefStringUtf16 {
    let s = cef_string_userfree_utf16_alloc();
    let units: Vec<u16> = text.encode_utf16().collect();
    unsafe { put16(s, &units) };
    s
}

unsafe fn recase(src: *const u16, src_len: usize, output: *mut CefStringUtf16, upper: bool) -> i32 {
    unsafe {
        let text = String::from_utf16_lossy(raw(src, src_len));
        let text = if upper { text.to_uppercase() } else { text.to_lowercase() };
        let units: Vec<u16> = text.encode_utf16().collect();
        put16(output, &units);
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_to_lower(src: *const u16, src_len: usize, output: *mut CefStringUtf16) -> i32 {
    unsafe { recase(src, src_len, output, false) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_utf16_to_upper(src: *const u16, src_len: usize, output: *mut CefStringUtf16) -> i32 {
    unsafe { recase(src, src_len, output, true) }
}

// ---- cef_string_list.h ----

pub type List = Vec<Vec<u16>>;

#[no_mangle]
pub extern "C" fn cef_string_list_alloc() -> *mut List {
    Box::into_raw(Box::default())
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_size(list: *mut List) -> usize {
    unsafe { list.as_ref().map_or(0, |l| l.len()) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_value(list: *mut List, index: usize, value: *mut CefStringUtf16) -> i32 {
    unsafe {
        match list.as_ref().and_then(|l| l.get(index)) {
            Some(v) => {
                put16(value, v);
                1
            }
            None => 0,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_append(list: *mut List, value: *const CefStringUtf16) {
    unsafe {
        if let Some(l) = list.as_mut() {
            l.push(units16(value).to_vec());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_clear(list: *mut List) {
    unsafe {
        if let Some(l) = list.as_mut() {
            l.clear();
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_free(list: *mut List) {
    if !list.is_null() {
        unsafe { drop(Box::from_raw(list)) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_list_copy(list: *mut List) -> *mut List {
    unsafe {
        match list.as_ref() {
            Some(l) => Box::into_raw(Box::new(l.clone())),
            None => std::ptr::null_mut(),
        }
    }
}

// ---- cef_string_map.h and cef_string_multimap.h: pairs sorted by key ----

pub type Pairs = Vec<(Vec<u16>, Vec<u16>)>;

/// Where a pair of `key` goes: after every pair of a key not greater (the order of a key's values is kept).
fn after(pairs: &Pairs, key: &[u16]) -> usize {
    pairs.partition_point(|(k, _)| k.as_slice() <= key)
}

fn first(pairs: &Pairs, key: &[u16]) -> usize {
    pairs.partition_point(|(k, _)| k.as_slice() < key)
}

#[no_mangle]
pub extern "C" fn cef_string_map_alloc() -> *mut Pairs {
    Box::into_raw(Box::default())
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_size(map: *mut Pairs) -> usize {
    unsafe { map.as_ref().map_or(0, |m| m.len()) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_find(map: *mut Pairs, key: *const CefStringUtf16, value: *mut CefStringUtf16) -> i32 {
    unsafe {
        let Some(m) = map.as_ref() else { return 0 };
        let key = units16(key);
        match m.get(first(m, key)) {
            Some((k, v)) if k.as_slice() == key => {
                put16(value, v);
                1
            }
            _ => 0,
        }
    }
}

unsafe fn pair_part(map: *mut Pairs, index: usize, out: *mut CefStringUtf16, key: bool) -> i32 {
    unsafe {
        match map.as_ref().and_then(|m| m.get(index)) {
            Some((k, v)) => {
                put16(out, if key { k } else { v });
                1
            }
            None => 0,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_key(map: *mut Pairs, index: usize, key: *mut CefStringUtf16) -> i32 {
    unsafe { pair_part(map, index, key, true) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_value(map: *mut Pairs, index: usize, value: *mut CefStringUtf16) -> i32 {
    unsafe { pair_part(map, index, value, false) }
}

/// (A key the map has already keeps its value, as std::map::insert does.)
#[no_mangle]
pub unsafe extern "C" fn cef_string_map_append(map: *mut Pairs, key: *const CefStringUtf16, value: *const CefStringUtf16) -> i32 {
    unsafe {
        let Some(m) = map.as_mut() else { return 0 };
        let key = units16(key);
        let at = first(m, key);
        if m.get(at).is_some_and(|(k, _)| k.as_slice() == key) {
            return 1;
        }
        m.insert(at, (key.to_vec(), units16(value).to_vec()));
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_clear(map: *mut Pairs) {
    unsafe {
        if let Some(m) = map.as_mut() {
            m.clear();
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_map_free(map: *mut Pairs) {
    if !map.is_null() {
        unsafe { drop(Box::from_raw(map)) }
    }
}

#[no_mangle]
pub extern "C" fn cef_string_multimap_alloc() -> *mut Pairs {
    cef_string_map_alloc()
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_size(map: *mut Pairs) -> usize {
    unsafe { cef_string_map_size(map) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_find_count(map: *mut Pairs, key: *const CefStringUtf16) -> usize {
    unsafe {
        let Some(m) = map.as_ref() else { return 0 };
        let key = units16(key);
        after(m, key) - first(m, key)
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_enumerate(map: *mut Pairs, key: *const CefStringUtf16, value_index: usize, value: *mut CefStringUtf16) -> i32 {
    unsafe {
        let Some(m) = map.as_ref() else { return 0 };
        let key = units16(key);
        let (from, to) = (first(m, key), after(m, key));
        if from + value_index >= to {
            return 0;
        }
        put16(value, &m[from + value_index].1);
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_key(map: *mut Pairs, index: usize, key: *mut CefStringUtf16) -> i32 {
    unsafe { pair_part(map, index, key, true) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_value(map: *mut Pairs, index: usize, value: *mut CefStringUtf16) -> i32 {
    unsafe { pair_part(map, index, value, false) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_append(map: *mut Pairs, key: *const CefStringUtf16, value: *const CefStringUtf16) -> i32 {
    unsafe {
        let Some(m) = map.as_mut() else { return 0 };
        let key = units16(key);
        let at = after(m, key);
        m.insert(at, (key.to_vec(), units16(value).to_vec()));
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_clear(map: *mut Pairs) {
    unsafe { cef_string_map_clear(map) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_string_multimap_free(map: *mut Pairs) {
    unsafe { cef_string_map_free(map) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> CefStringUtf16 {
        CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None }
    }

    fn of(text: &str) -> CefStringUtf16 {
        let mut s = empty();
        let units: Vec<u16> = text.encode_utf16().collect();
        unsafe { cef_string_utf16_set(units.as_ptr(), units.len(), &mut s, 1) };
        s
    }

    #[test]
    fn copies_are_owned_and_borrowed_strings_are_not_freed() {
        unsafe {
            let mut a = of("héllo");
            assert!(a.dtor.is_some());
            assert_eq!(to_string(&a), "héllo");
            assert_eq!(*a.str.add(a.length), 0, "a copy ends with a zero");
            let units: Vec<u16> = "borrowed".encode_utf16().collect();
            cef_string_utf16_set(units.as_ptr(), units.len(), &mut a, 0);
            assert!(a.dtor.is_none());
            assert_eq!(a.str as *const u16, units.as_ptr());
            cef_string_utf16_clear(&mut a);
            assert_eq!(units.len(), 8, "the app's string is still there");
            assert!(a.str.is_null());
        }
    }

    #[test]
    fn conversions_round_trip() {
        unsafe {
            let text = "a€𝄞";
            let mut s = empty();
            assert_eq!(cef_string_utf8_to_utf16(text.as_ptr() as _, text.len(), &mut s), 1);
            assert_eq!(s.length, 4, "a, €, and a surrogate pair");
            let mut back = CefStringUtf8 { str: std::ptr::null_mut(), length: 0, dtor: None };
            assert_eq!(cef_string_utf16_to_utf8(s.str, s.length, &mut back), 1);
            assert_eq!(std::slice::from_raw_parts(back.str as *const u8, back.length), text.as_bytes());
            let bad = [0xD800u16];
            assert_eq!(cef_string_utf16_to_utf8(bad.as_ptr(), 1, &mut back), 0);
            let mut up = empty();
            cef_string_utf16_to_upper(s.str, s.length, &mut up);
            assert_eq!(to_string(&up), "A€𝄞");
            assert!(cef_string_utf16_cmp(&of("a"), &of("b")) < 0);
            assert_eq!(cef_string_utf16_cmp(&of("same"), &of("same")), 0);
            cef_string_utf16_clear(&mut s);
            cef_string_utf8_clear(&mut back);
            cef_string_utf16_clear(&mut up);
            cef_string_userfree_utf16_free(userfree("freed by the app"));
        }
    }

    #[test]
    fn lists_maps_and_multimaps() {
        unsafe {
            let list = cef_string_list_alloc();
            cef_string_list_append(list, &of("one"));
            cef_string_list_append(list, &of("two"));
            let copy = cef_string_list_copy(list);
            cef_string_list_free(list);
            let mut v = empty();
            assert_eq!(cef_string_list_size(copy), 2);
            assert_eq!(cef_string_list_value(copy, 1, &mut v), 1);
            assert_eq!(to_string(&v), "two");
            assert_eq!(cef_string_list_value(copy, 2, &mut v), 0);
            cef_string_list_free(copy);

            let map = cef_string_map_alloc();
            cef_string_map_append(map, &of("b"), &of("2"));
            cef_string_map_append(map, &of("a"), &of("1"));
            cef_string_map_append(map, &of("a"), &of("again"));
            assert_eq!(cef_string_map_size(map), 2);
            cef_string_map_key(map, 0, &mut v);
            assert_eq!(to_string(&v), "a");
            assert_eq!(cef_string_map_find(map, &of("a"), &mut v), 1);
            assert_eq!(to_string(&v), "1");
            assert_eq!(cef_string_map_find(map, &of("c"), &mut v), 0);
            cef_string_map_free(map);

            let multi = cef_string_multimap_alloc();
            for (k, val) in [("set-cookie", "x"), ("accept", "*/*"), ("set-cookie", "y")] {
                cef_string_multimap_append(multi, &of(k), &of(val));
            }
            assert_eq!(cef_string_multimap_find_count(multi, &of("set-cookie")), 2);
            cef_string_multimap_enumerate(multi, &of("set-cookie"), 1, &mut v);
            assert_eq!(to_string(&v), "y");
            cef_string_multimap_key(multi, 0, &mut v);
            assert_eq!(to_string(&v), "accept");
            cef_string_multimap_free(multi);
            cef_string_utf16_clear(&mut v);
        }
    }
}
