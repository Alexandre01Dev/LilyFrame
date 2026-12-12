//! A process message and its argument list (include/capi/cef_process_message_capi.h, cef_values_capi.h).
//!
//! OBS builds messages for its page (`cef_process_message_create`, then the argument list's `set_*`) and sends them
//! through a frame. The list keeps nulls, booleans, numbers and strings; binaries, dictionaries and lists given to it
//! are released and kept as null until a slice needs them. Sending a message reaches no page before slice 5.

use crate::objects::{data_of, object};
use crate::refcount::{add_ref, release};
use crate::strings::{self, CefStringUtf16};
use crate::vtables;
use std::ffi::c_void;
use std::sync::Mutex;

const N_LIST: usize = vtables::LIST_VALUE.len();
const N_MESSAGE: usize = vtables::PROCESS_MESSAGE.len();

/// cef_value_type_t.
pub const VTYPE_INVALID: i32 = 0;
pub const VTYPE_NULL: i32 = 1;
pub const VTYPE_BOOL: i32 = 2;
pub const VTYPE_INT: i32 = 3;
pub const VTYPE_DOUBLE: i32 = 4;
pub const VTYPE_STRING: i32 = 5;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i32),
    Double(f64),
    String(String),
}

type Values = Mutex<Vec<Value>>;

unsafe fn values<'a>(at: *mut c_void) -> &'a Values {
    unsafe { data_of::<N_LIST, Values>(at) }
}

fn with<R>(at: *mut c_void, f: impl FnOnce(&mut Vec<Value>) -> R) -> R {
    f(&mut unsafe { values(at) }.lock().unwrap())
}

fn get(at: *mut c_void, index: usize) -> Option<Value> {
    with(at, |v| v.get(index).cloned())
}

/// Stores `value` at `index`, growing the list with nulls as CEF does.
fn put(at: *mut c_void, index: usize, value: Value) -> i32 {
    with(at, |v| {
        if v.len() <= index {
            v.resize(index + 1, Value::Null);
        }
        v[index] = value;
    });
    1
}

// ---- the list's members ----

unsafe extern "system" fn yes(_: *mut c_void) -> i32 {
    1
}
unsafe extern "system" fn no(_: *mut c_void) -> i32 {
    0
}
unsafe extern "system" fn list_is_same(at: *mut c_void, that: *mut c_void) -> i32 {
    unsafe { release(that) };
    (at == that) as i32
}
unsafe extern "system" fn list_is_equal(at: *mut c_void, that: *mut c_void) -> i32 {
    let equal = at == that || (!that.is_null() && with(at, |a| a.clone()) == with(that, |b| b.clone()));
    unsafe { release(that) };
    equal as i32
}
unsafe extern "system" fn list_copy(at: *mut c_void) -> usize {
    list(with(at, |v| v.clone()))
}
unsafe extern "system" fn list_set_size(at: *mut c_void, size: usize) -> i32 {
    with(at, |v| v.resize(size, Value::Null));
    1
}
unsafe extern "system" fn list_get_size(at: *mut c_void) -> usize {
    with(at, |v| v.len())
}
unsafe extern "system" fn list_clear(at: *mut c_void) -> i32 {
    with(at, |v| v.clear());
    1
}
unsafe extern "system" fn list_remove(at: *mut c_void, index: usize) -> i32 {
    with(at, |v| (index < v.len()).then(|| v.remove(index)).is_some() as i32)
}
unsafe extern "system" fn list_get_type(at: *mut c_void, index: usize) -> i32 {
    match get(at, index) {
        None => VTYPE_INVALID,
        Some(Value::Null) => VTYPE_NULL,
        Some(Value::Bool(_)) => VTYPE_BOOL,
        Some(Value::Int(_)) => VTYPE_INT,
        Some(Value::Double(_)) => VTYPE_DOUBLE,
        Some(Value::String(_)) => VTYPE_STRING,
    }
}
unsafe extern "system" fn list_get_bool(at: *mut c_void, index: usize) -> i32 {
    matches!(get(at, index), Some(Value::Bool(true))) as i32
}
unsafe extern "system" fn list_get_int(at: *mut c_void, index: usize) -> i32 {
    match get(at, index) {
        Some(Value::Int(i)) => i,
        _ => 0,
    }
}
unsafe extern "system" fn list_get_double(at: *mut c_void, index: usize) -> f64 {
    match get(at, index) {
        Some(Value::Double(d)) => d,
        Some(Value::Int(i)) => i as f64,
        _ => 0.0,
    }
}
unsafe extern "system" fn list_get_string(at: *mut c_void, index: usize) -> *mut CefStringUtf16 {
    match get(at, index) {
        Some(Value::String(s)) => strings::userfree(&s),
        _ => std::ptr::null_mut(),
    }
}
unsafe extern "system" fn list_set_null(at: *mut c_void, index: usize) -> i32 {
    put(at, index, Value::Null)
}
unsafe extern "system" fn list_set_bool(at: *mut c_void, index: usize, value: i32) -> i32 {
    put(at, index, Value::Bool(value != 0))
}
unsafe extern "system" fn list_set_int(at: *mut c_void, index: usize, value: i32) -> i32 {
    put(at, index, Value::Int(value))
}
unsafe extern "system" fn list_set_double(at: *mut c_void, index: usize, value: f64) -> i32 {
    put(at, index, Value::Double(value))
}
unsafe extern "system" fn list_set_string(at: *mut c_void, index: usize, value: *const CefStringUtf16) -> i32 {
    put(at, index, Value::String(unsafe { strings::to_string(value) }))
}
/// set_value, set_binary, set_dictionary, set_list: the structure given is released, a null kept in its place.
unsafe extern "system" fn list_set_other(at: *mut c_void, index: usize, value: *mut c_void) -> i32 {
    unsafe { release(value) };
    put(at, index, Value::Null)
}

/// A new list value holding `items`, with one reference.
pub fn list(items: Vec<Value>) -> usize {
    object::<N_LIST, Values>(vtables::LIST_VALUE, vtables::LIST_VALUE_FLOAT, Mutex::new(items), &[
        ("is_valid", yes as *const () as usize),
        ("is_owned", no as *const () as usize),
        ("is_read_only", no as *const () as usize),
        ("is_same", list_is_same as *const () as usize),
        ("is_equal", list_is_equal as *const () as usize),
        ("copy", list_copy as *const () as usize),
        ("set_size", list_set_size as *const () as usize),
        ("get_size", list_get_size as *const () as usize),
        ("clear", list_clear as *const () as usize),
        ("remove", list_remove as *const () as usize),
        ("get_type", list_get_type as *const () as usize),
        ("get_bool", list_get_bool as *const () as usize),
        ("get_int", list_get_int as *const () as usize),
        ("get_double", list_get_double as *const () as usize),
        ("get_string", list_get_string as *const () as usize),
        ("set_null", list_set_null as *const () as usize),
        ("set_bool", list_set_bool as *const () as usize),
        ("set_int", list_set_int as *const () as usize),
        ("set_double", list_set_double as *const () as usize),
        ("set_string", list_set_string as *const () as usize),
        ("set_value", list_set_other as *const () as usize),
        ("set_binary", list_set_other as *const () as usize),
        ("set_dictionary", list_set_other as *const () as usize),
        ("set_list", list_set_other as *const () as usize),
    ])
}

/// What a list value holds (for this library's own reading, slice 5's sending).
pub fn items_of(at: *mut c_void) -> Vec<Value> {
    with(at, |v| v.clone())
}

// ---- the message ----

pub struct Message {
    pub name: String,
    /// The message's argument list (the message's reference).
    pub args: usize,
}

impl Drop for Message {
    fn drop(&mut self) {
        unsafe { release(self.args as *mut c_void) };
    }
}

unsafe fn message_of<'a>(at: *mut c_void) -> &'a Message {
    unsafe { data_of::<N_MESSAGE, Message>(at) }
}

unsafe extern "system" fn message_copy(at: *mut c_void) -> usize {
    let me = unsafe { message_of(at) };
    message(&me.name, items_of(me.args as *mut c_void))
}
unsafe extern "system" fn message_get_name(at: *mut c_void) -> *mut CefStringUtf16 {
    strings::userfree(&unsafe { message_of(at) }.name)
}
unsafe extern "system" fn message_get_argument_list(at: *mut c_void) -> usize {
    let args = unsafe { message_of(at) }.args;
    unsafe { add_ref(args as *mut c_void) };
    args
}

/// A new process message named `name` whose arguments are `items`, with one reference.
pub fn message(name: &str, items: Vec<Value>) -> usize {
    let data = Message { name: name.to_owned(), args: list(items) };
    object::<N_MESSAGE, Message>(vtables::PROCESS_MESSAGE, vtables::PROCESS_MESSAGE_FLOAT, data, &[
        ("is_valid", yes as *const () as usize),
        ("is_read_only", no as *const () as usize),
        ("copy", message_copy as *const () as usize),
        ("get_name", message_get_name as *const () as usize),
        ("get_argument_list", message_get_argument_list as *const () as usize),
    ])
}

/// The name and arguments of a message this library made (for slice 5's sending).
pub unsafe fn read_message(at: *mut c_void) -> (String, Vec<Value>) {
    let me = unsafe { message_of(at) };
    (me.name.clone(), items_of(me.args as *mut c_void))
}

#[no_mangle]
pub unsafe extern "C" fn cef_process_message_create(name: *const CefStringUtf16) -> usize {
    message(&unsafe { strings::to_string(name) }, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::{slot, BASE};

    unsafe fn member<F: Copy>(at: usize, names: &[&str], name: &str) -> F {
        unsafe { std::mem::transmute_copy(&((at + BASE) as *const usize).add(slot(names, name)).read()) }
    }

    fn cef(s: &str) -> (Vec<u16>, CefStringUtf16) {
        let units: Vec<u16> = s.encode_utf16().collect();
        let c = CefStringUtf16 { str: units.as_ptr() as *mut u16, length: units.len(), dtor: None };
        (units, c)
    }

    #[test]
    fn a_message_carries_its_arguments() {
        unsafe {
            let (_keep, name) = cef("Visibility");
            let msg = cef_process_message_create(&name);
            let get_list: unsafe extern "system" fn(usize) -> usize = member(msg, vtables::PROCESS_MESSAGE, "get_argument_list");
            let args = get_list(msg);
            let set_bool: unsafe extern "system" fn(usize, usize, i32) -> i32 = member(args, vtables::LIST_VALUE, "set_bool");
            let set_string: unsafe extern "system" fn(usize, usize, *const CefStringUtf16) -> i32 = member(args, vtables::LIST_VALUE, "set_string");
            let get_double: unsafe extern "system" fn(usize, usize) -> f64 = member(args, vtables::LIST_VALUE, "get_double");
            let set_double: unsafe extern "system" fn(usize, usize, f64) -> i32 = member(args, vtables::LIST_VALUE, "set_double");
            let get_size: unsafe extern "system" fn(usize) -> usize = member(args, vtables::LIST_VALUE, "get_size");
            let get_type: unsafe extern "system" fn(usize, usize) -> i32 = member(args, vtables::LIST_VALUE, "get_type");
            assert_eq!(set_bool(args, 0, 1), 1);
            let (_k, text) = cef("scene");
            assert_eq!(set_string(args, 2, &text), 1);
            assert_eq!(set_double(args, 3, 2.5), 1);
            assert_eq!(get_size(args), 4);
            assert_eq!(get_type(args, 1), VTYPE_NULL);
            assert_eq!(get_type(args, 9), VTYPE_INVALID);
            assert_eq!(get_double(args, 3), 2.5);
            release(args as *mut c_void);
            let (n, items) = read_message(msg as *mut c_void);
            assert_eq!(n, "Visibility");
            assert_eq!(items, vec![Value::Bool(true), Value::Null, Value::String("scene".into()), Value::Double(2.5)]);
            let get_name: unsafe extern "system" fn(usize) -> *mut CefStringUtf16 = member(msg, vtables::PROCESS_MESSAGE, "get_name");
            let got = get_name(msg);
            assert_eq!(strings::to_string(got), "Visibility");
            strings::cef_string_userfree_utf16_free(got);
            release(msg as *mut c_void);
        }
    }
}
