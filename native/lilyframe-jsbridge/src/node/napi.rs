//! Native addons (`process.dlopen`, `require` of a `.node` file) over the runtime's isolate: the part of Node's C API
//! (`js_native_api.h`, `node_api.h`, N-API) that addons built on node-addon-api reach for. An addon is a library linked
//! with `-undefined dynamic_lookup`: its `napi_*` calls are bound, when it is loaded, to the first image of the process
//! that exports them globally. These are the bridge's; the bridge was loaded `RTLD_LOCAL` (FrogLight's, LillyFrame
//! host's), so it is made global first (`promote`), once.
//!
//! What a `napi_value` is: a V8 `Local` of the scope of the native running (the addon's call, the module's `register`),
//! valid until that native returns, as in Node. Handle scopes the addon opens are the native's own (no handle is freed
//! before it returns: an addon that makes millions of values in one call holds them all). What the addon throws
//! (`napi_throw*`) is pending in its environment until its native returns, then thrown into the script.
//!
//! What is not there yet (docs/node-isolate.md): calls back into JavaScript (`napi_call_function`, `napi_new_instance`),
//! promises, buffers and typed arrays, async work and thread-safe functions, finalizers (a wrapped object keeps its
//! native until the runtime ends; a reference of count 0 is as strong as any), BigInt, dates. An addon that calls one
//! fails to load (its symbol is missing) rather than misbehaving. A fatal error (`napi_fatal_error`) ends the addon's
//! thread, not the host: it is parked, and the program never answers again.

#![allow(non_camel_case_types, clippy::missing_safety_doc, clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{CStr, CString, c_char, c_void};

pub type napi_status = i32;
pub type napi_env = *mut Env;
/// A `v8::Local<v8::Value>` of the running native's scope (null: none).
pub type napi_value = *mut c_void;
pub type napi_callback_info = *const CallbackInfo;
pub type napi_ref = *mut Reference;
pub type napi_handle_scope = *mut c_void;
pub type napi_escapable_handle_scope = *mut c_void;
pub type napi_callback = Option<unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value>;
pub type napi_finalize = Option<unsafe extern "C" fn(napi_env, *mut c_void, *mut c_void)>;

const OK: napi_status = 0;
const INVALID_ARG: napi_status = 1;
const OBJECT_EXPECTED: napi_status = 2;
const STRING_EXPECTED: napi_status = 3;
const NAME_EXPECTED: napi_status = 4;
const FUNCTION_EXPECTED: napi_status = 5;
const NUMBER_EXPECTED: napi_status = 6;
const BOOLEAN_EXPECTED: napi_status = 7;
const ARRAY_EXPECTED: napi_status = 8;
const GENERIC_FAILURE: napi_status = 9;
const PENDING_EXCEPTION: napi_status = 10;

/// Node's messages for the statuses, as `napi_get_last_error_info` gives them.
const MESSAGES: [&CStr; 11] = [
    c"",
    c"Invalid argument",
    c"An object was expected",
    c"A string was expected",
    c"A string or symbol was expected",
    c"A function was expected",
    c"A number was expected",
    c"A boolean was expected",
    c"An array was expected",
    c"Unknown failure",
    c"An exception is pending",
];

/// `napi_property_attributes`.
const WRITABLE: i32 = 1;
const ENUMERABLE: i32 = 1 << 1;
const CONFIGURABLE: i32 = 1 << 2;
const STATIC: i32 = 1 << 10;

/// `NAPI_AUTO_LENGTH`: the string is NUL-terminated.
const AUTO_LENGTH: usize = usize::MAX;

#[repr(C)]
pub struct napi_property_descriptor {
    utf8name: *const c_char,
    name: napi_value,
    method: napi_callback,
    getter: napi_callback,
    setter: napi_callback,
    value: napi_value,
    attributes: i32,
    data: *mut c_void,
}

#[repr(C)]
pub struct napi_extended_error_info {
    error_message: *const c_char,
    engine_reserved: *mut c_void,
    engine_error_code: u32,
    error_code: napi_status,
}

/// `napi_module`, for the addons that register from a static constructor (`napi_module_register`) rather than by
/// exporting `napi_register_module_v1`.
#[repr(C)]
pub struct napi_module {
    nm_version: i32,
    nm_flags: u32,
    nm_filename: *const c_char,
    nm_register_func: Option<RegisterFn>,
    nm_modname: *const c_char,
    nm_priv: *mut c_void,
    reserved: [*mut c_void; 4],
}

type RegisterFn = unsafe extern "C" fn(napi_env, napi_value) -> napi_value;

/// An addon's environment (Node makes one per module loaded): kept for the runtime's life.
pub struct Env {
    /// The scopes of the natives running (innermost last): where its values are made.
    scopes: Vec<*mut c_void>,
    /// What the addon threw, thrown into the script when its native returns.
    pending: Option<v8::Global<v8::Value>>,
    last: napi_extended_error_info,
    /// Where `napi_wrap` keeps an object's native (a private symbol of the environment's).
    wrap_key: v8::Global<v8::Private>,
    instance_data: *mut c_void,
}

/// A native the addon gave (a function, a method, an accessor, a class's constructor), with its data.
struct Callback {
    env: napi_env,
    cb: unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value,
    data: *mut c_void,
}

/// What a native is called with (`napi_get_cb_info`).
pub struct CallbackInfo {
    args: *const c_void,
    data: *mut c_void,
}

/// `napi_ref`: strong whatever its count (finalizers are not run, the module comment says why).
pub struct Reference {
    value: v8::Global<v8::Value>,
    count: u32,
}

type Scope = v8::PinScope<'static, 'static>;

/// The scope of the native running in `env`.
///
/// # Safety
/// `env` is null or an environment of `load`'s, on its isolate's thread.
unsafe fn scope<'a>(env: napi_env) -> Option<&'a mut Scope> {
    // SAFETY: as documented; the scope is alive while its native runs (it pushed it).
    unsafe {
        let env = env.as_mut()?;
        let p = *env.scopes.last()?;
        Some(&mut *(p as *mut Scope))
    }
}

fn raw(v: v8::Local<'_, v8::Value>) -> napi_value {
    // SAFETY: a Local is one pointer (to its handle).
    unsafe { std::mem::transmute::<v8::Local<'_, v8::Value>, napi_value>(v) }
}

/// The value `v` is, valid while the native that made it runs.
///
/// # Safety
/// `v` is null or a `napi_value` of a native still running.
unsafe fn local(v: napi_value) -> Option<v8::Local<'static, v8::Value>> {
    // SAFETY: as documented.
    (!v.is_null()).then(|| unsafe { std::mem::transmute::<napi_value, v8::Local<'static, v8::Value>>(v) })
}

/// Records `status` as the environment's last (`napi_get_last_error_info`) and answers it.
fn done(env: napi_env, status: napi_status) -> napi_status {
    // SAFETY: null or an environment of `load`'s.
    if let Some(e) = unsafe { env.as_mut() } {
        e.last.error_code = status;
        e.last.error_message = if status == OK { std::ptr::null() } else { MESSAGES.get(status as usize).unwrap_or(&c"Unknown failure").as_ptr() };
    }
    status
}

macro_rules! scope_or {
    ($env:expr) => {{
        // SAFETY: an environment of `load`'s, as every N-API call takes.
        match unsafe { scope($env) } {
            Some(s) => s,
            None => return done($env, INVALID_ARG),
        }
    }};
}

macro_rules! out {
    ($env:expr, $ptr:expr, $value:expr) => {{
        if $ptr.is_null() {
            return done($env, INVALID_ARG);
        }
        // SAFETY: the caller's out-parameter, checked non-null.
        unsafe { *$ptr = $value };
        done($env, OK)
    }};
}

macro_rules! value_or {
    ($env:expr, $v:expr) => {{
        // SAFETY: a value of the running native's.
        match unsafe { local($v) } {
            Some(v) => v,
            None => return done($env, INVALID_ARG),
        }
    }};
}

macro_rules! object_or {
    ($env:expr, $v:expr) => {{
        match v8::Local::<v8::Object>::try_from(value_or!($env, $v)) {
            Ok(o) => o,
            Err(_) => return done($env, OBJECT_EXPECTED),
        }
    }};
}

/// A UTF-8 string of the addon's (`length` bytes, or NUL-terminated for `NAPI_AUTO_LENGTH`).
///
/// # Safety
/// `text` is null or points to `length` bytes (or to a NUL-terminated string).
unsafe fn text<'a>(text: *const c_char, length: usize) -> Option<&'a [u8]> {
    if text.is_null() {
        return None;
    }
    // SAFETY: as documented.
    Some(unsafe { if length == AUTO_LENGTH { CStr::from_ptr(text).to_bytes() } else { std::slice::from_raw_parts(text.cast::<u8>(), length) } })
}

fn string<'s>(scope: &Scope, bytes: &[u8]) -> Option<v8::Local<'s, v8::String>> {
    // SAFETY: lifetimes only (the handle is the running native's).
    unsafe { std::mem::transmute::<Option<v8::Local<'_, v8::String>>, Option<v8::Local<'s, v8::String>>>(v8::String::new_from_utf8(scope, bytes, v8::NewStringType::Normal)) }
}

fn function_data<'s>(scope: &Scope, env: napi_env, cb: unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value, data: *mut c_void) -> v8::Local<'s, v8::Value> {
    // Kept for the runtime's life (functions are not finalized either).
    let callback = Box::into_raw(Box::new(Callback { env, cb, data }));
    let e: v8::Local<'_, v8::Value> = v8::External::new(scope, callback.cast()).into();
    // SAFETY: lifetimes only.
    unsafe { std::mem::transmute::<v8::Local<'_, v8::Value>, v8::Local<'s, v8::Value>>(e) }
}

/// Every native of an addon's, as V8 calls it: its scope made the environment's, its result returned, what it threw
/// thrown.
fn trampoline(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(data) = v8::Local::<v8::External>::try_from(args.data()) else { return };
    // SAFETY: the data of a function `function_data` made.
    let callback = unsafe { &*(data.value() as *const Callback) };
    // SAFETY: an environment of `load`'s, alive for the runtime.
    let env = unsafe { &mut *callback.env };
    let info = CallbackInfo { args: (&args as *const v8::FunctionCallbackArguments).cast(), data: callback.data };
    env.scopes.push((scope as *mut v8::PinScope).cast());
    // SAFETY: the addon's native, with its environment and the call's information.
    let result = unsafe { (callback.cb)(callback.env, &info) };
    env.scopes.pop();
    if let Some(e) = env.pending.take() {
        let e = v8::Local::new(scope, e);
        scope.throw_exception(e);
        return;
    }
    // SAFETY: a value of the native that just returned, its scope still this one.
    if let Some(v) = unsafe { local(result) } {
        rv.set(v);
    }
}

fn attributes(attr: i32, accessor: bool) -> v8::PropertyAttribute {
    let mut a = v8::PropertyAttribute::NONE;
    if !accessor && attr & WRITABLE == 0 {
        a = a | v8::PropertyAttribute::READ_ONLY;
    }
    if attr & ENUMERABLE == 0 {
        a = a | v8::PropertyAttribute::DONT_ENUM;
    }
    if attr & CONFIGURABLE == 0 {
        a = a | v8::PropertyAttribute::DONT_DELETE;
    }
    a
}

/// A descriptor's name: its `utf8name`, else its `name` (a string or a symbol).
fn descriptor_name<'s>(scope: &Scope, d: &napi_property_descriptor) -> Option<v8::Local<'s, v8::Name>> {
    // SAFETY: a NUL-terminated name or a value of the running native's.
    unsafe {
        if let Some(bytes) = text(d.utf8name, AUTO_LENGTH) {
            return string(scope, bytes).map(Into::into);
        }
        local(d.name).and_then(|v| v8::Local::<v8::Name>::try_from(v).ok())
    }
}

fn new_function<'s>(scope: &Scope, env: napi_env, name: Option<v8::Local<'s, v8::String>>, cb: unsafe extern "C" fn(napi_env, napi_callback_info) -> napi_value, data: *mut c_void) -> Option<v8::Local<'s, v8::Function>> {
    let data = function_data(scope, env, cb, data);
    let f = v8::Function::builder(trampoline).data(data).build(scope)?;
    if let Some(name) = name {
        f.set_name(name);
    }
    // SAFETY: lifetimes only.
    Some(unsafe { std::mem::transmute::<v8::Local<'_, v8::Function>, v8::Local<'s, v8::Function>>(f) })
}

fn define(scope: &Scope, env: napi_env, object: v8::Local<v8::Object>, descriptors: &[napi_property_descriptor]) -> napi_status {
    for d in descriptors {
        let Some(name) = descriptor_name(scope, d) else { return NAME_EXPECTED };
        if d.getter.is_some() || d.setter.is_some() {
            let undefined: v8::Local<v8::Value> = v8::undefined(scope).into();
            let get = d.getter.and_then(|g| new_function(scope, env, None, g, d.data)).map_or(undefined, Into::into);
            let set = d.setter.and_then(|s| new_function(scope, env, None, s, d.data)).map_or(undefined, Into::into);
            let mut desc = v8::PropertyDescriptor::new_from_get_set(get, set);
            desc.set_enumerable(d.attributes & ENUMERABLE != 0);
            desc.set_configurable(d.attributes & CONFIGURABLE != 0);
            if object.define_property(scope, name, &desc).is_none() {
                return PENDING_EXCEPTION;
            }
        } else if let Some(method) = d.method {
            let label = v8::Local::<v8::String>::try_from(v8::Local::<v8::Value>::from(name)).ok();
            let Some(f) = new_function(scope, env, label, method, d.data) else { return GENERIC_FAILURE };
            if object.define_own_property(scope, name, f.into(), attributes(d.attributes, false)).is_none() {
                return PENDING_EXCEPTION;
            }
        } else {
            // SAFETY: a value of the running native's.
            let value = unsafe { local(d.value) }.unwrap_or_else(|| v8::undefined(scope).into());
            if object.define_own_property(scope, name, value, attributes(d.attributes, false)).is_none() {
                return PENDING_EXCEPTION;
            }
        }
    }
    OK
}

fn throw_new(env: napi_env, kind: fn(&Scope, v8::Local<v8::String>) -> v8::Local<'static, v8::Value>, code: *const c_char, msg: *const c_char) -> napi_status {
    let scope = scope_or!(env);
    // SAFETY: NUL-terminated strings of the addon's.
    let message = unsafe { text(msg, AUTO_LENGTH) }.unwrap_or_default();
    let Some(m) = string(scope, message) else { return done(env, GENERIC_FAILURE) };
    let error = kind(scope, m);
    // SAFETY: as above.
    if let Some(code) = unsafe { text(code, AUTO_LENGTH) }
        && let Ok(o) = v8::Local::<v8::Object>::try_from(error)
        && let (Some(k), Some(c)) = (string(scope, b"code"), string(scope, code))
    {
        o.set(scope, k.into(), c.into());
    }
    // SAFETY: an environment of `load`'s.
    unsafe { (*env).pending = Some(v8::Global::new(scope, error)) };
    done(env, OK)
}

fn error_kind(scope: &Scope, m: v8::Local<v8::String>) -> v8::Local<'static, v8::Value> {
    // SAFETY: lifetimes only.
    unsafe { std::mem::transmute::<v8::Local<'_, v8::Value>, v8::Local<'static, v8::Value>>(v8::Exception::error(scope, m)) }
}
fn type_error_kind(scope: &Scope, m: v8::Local<v8::String>) -> v8::Local<'static, v8::Value> {
    // SAFETY: lifetimes only.
    unsafe { std::mem::transmute::<v8::Local<'_, v8::Value>, v8::Local<'static, v8::Value>>(v8::Exception::type_error(scope, m)) }
}
fn range_error_kind(scope: &Scope, m: v8::Local<v8::String>) -> v8::Local<'static, v8::Value> {
    // SAFETY: lifetimes only.
    unsafe { std::mem::transmute::<v8::Local<'_, v8::Value>, v8::Local<'static, v8::Value>>(v8::Exception::range_error(scope, m)) }
}

fn create_error(env: napi_env, kind: fn(&Scope, v8::Local<v8::String>) -> v8::Local<'static, v8::Value>, code: napi_value, msg: napi_value, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let Ok(m) = v8::Local::<v8::String>::try_from(value_or!(env, msg)) else { return done(env, STRING_EXPECTED) };
    let error = kind(scope, m);
    // SAFETY: a value of the running native's, or null.
    if let Some(code) = unsafe { local(code) } {
        if !code.is_string() {
            return done(env, STRING_EXPECTED);
        }
        if let (Ok(o), Some(k)) = (v8::Local::<v8::Object>::try_from(error), string(scope, b"code")) {
            o.set(scope, k.into(), code);
        }
    }
    out!(env, result, raw(error))
}

// ---- Loading an addon ----

#[cfg(target_os = "macos")]
mod dl {
    pub const RTLD_NOW: i32 = 0x2;
    pub const RTLD_LOCAL: i32 = 0x4;
    pub const RTLD_GLOBAL: i32 = 0x8;
    pub const RTLD_NOLOAD: i32 = 0x10;
}
#[cfg(not(target_os = "macos"))]
mod dl {
    pub const RTLD_NOW: i32 = 0x2;
    pub const RTLD_LOCAL: i32 = 0;
    pub const RTLD_GLOBAL: i32 = 0x100;
    pub const RTLD_NOLOAD: i32 = 0x4;
}

#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> i32;
}

/// The bridge's image made global, so that an addon's `napi_*` are bound to its exports (once for the process).
fn promote() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut info = DlInfo { dli_fname: std::ptr::null(), dli_fbase: std::ptr::null_mut(), dli_sname: std::ptr::null(), dli_saddr: std::ptr::null_mut() };
        // SAFETY: an address of this image's; `info` is ours to fill.
        if unsafe { dladdr(napi_get_undefined as *const c_void, &mut info) } != 0 && !info.dli_fname.is_null() {
            // SAFETY: the image's own path, already loaded (RTLD_NOLOAD): the handle is not kept, the image stays.
            let _ = unsafe { dlopen(info.dli_fname, dl::RTLD_NOW | dl::RTLD_NOLOAD | dl::RTLD_GLOBAL) };
        }
    });
}

thread_local! {
    /// The module an addon registered while it was being loaded (`napi_module_register`).
    static REGISTERED: std::cell::Cell<Option<RegisterFn>> = const { std::cell::Cell::new(None) };
}

/// Loads the addon at `path` and registers it on `exports`: what its module's exports are (its `register`'s answer,
/// else `exports`), or why it could not load.
pub fn load<'s>(scope: &mut v8::PinScope<'s, '_>, path: &str, exports: v8::Local<'_, v8::Object>) -> Result<v8::Local<'s, v8::Value>, String> {
    // SAFETY: lifetimes only (the caller's handle, alive while this native runs).
    let exports = unsafe { std::mem::transmute::<v8::Local<'_, v8::Object>, v8::Local<'s, v8::Object>>(exports) };
    promote();
    let c = CString::new(path).map_err(|_| format!("{path}: a path with a NUL"))?;
    REGISTERED.with(|r| r.set(None));
    // SAFETY: a NUL-terminated path; the library stays loaded for the process, as in Node.
    let handle = unsafe { dlopen(c.as_ptr(), dl::RTLD_NOW | dl::RTLD_LOCAL) };
    if handle.is_null() {
        // SAFETY: dlerror's message, read at once.
        let why = unsafe { dlerror() };
        let why = if why.is_null() { String::from("dlopen failed") } else { unsafe { CStr::from_ptr(why) }.to_string_lossy().into_owned() };
        return Err(why);
    }
    // SAFETY: a symbol of the library's, of N-API's signature.
    let register = unsafe { dlsym(handle, c"napi_register_module_v1".as_ptr()) };
    let register: Option<RegisterFn> = if register.is_null() { REGISTERED.with(|r| r.get()) } else { Some(unsafe { std::mem::transmute::<*mut c_void, RegisterFn>(register) }) };
    let Some(register) = register else { return Err(format!("{path}: not an N-API addon (no napi_register_module_v1)")) };
    let key = v8::Private::new(scope, None);
    let env = Box::into_raw(Box::new(Env {
        scopes: Vec::new(),
        pending: None,
        last: napi_extended_error_info { error_message: std::ptr::null(), engine_reserved: std::ptr::null_mut(), engine_error_code: 0, error_code: OK },
        wrap_key: v8::Global::new(scope, key),
        instance_data: std::ptr::null_mut(),
    }));
    // SAFETY: the environment just made, kept for the runtime's life (its natives point to it).
    let e = unsafe { &mut *env };
    e.scopes.push((scope as *mut v8::PinScope).cast());
    // SAFETY: the addon's register function, with its environment and its exports.
    let result = unsafe { register(env, raw(exports.into())) };
    e.scopes.pop();
    if let Some(error) = e.pending.take() {
        let error = v8::Local::new(scope, error);
        scope.throw_exception(error);
        return Err(String::new());
    }
    // SAFETY: a value of the register that just returned, in this scope.
    Ok(unsafe { local(result) }.map(|v| unsafe { std::mem::transmute::<v8::Local<'static, v8::Value>, v8::Local<'s, v8::Value>>(v) }).unwrap_or(exports.into()))
}

// ---- The API (js_native_api.h, node_api.h): exported by the bridge, bound by the addons ----

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_module_register(module: *mut napi_module) {
    // SAFETY: the addon's static module.
    if let Some(m) = unsafe { module.as_ref() } {
        REGISTERED.with(|r| r.set(m.nm_register_func));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_last_error_info(env: napi_env, result: *mut *const napi_extended_error_info) -> napi_status {
    // SAFETY: null or an environment of `load`'s.
    let Some(e) = (unsafe { env.as_ref() }) else { return INVALID_ARG };
    if result.is_null() {
        return INVALID_ARG;
    }
    // SAFETY: the caller's out-parameter.
    unsafe { *result = &e.last };
    OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_version(env: napi_env, result: *mut u32) -> napi_status {
    out!(env, result, 8)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_undefined(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::undefined(scope).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_null(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::null(scope).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_global(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let global = scope.get_current_context().global(scope);
    out!(env, result, raw(global.into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_boolean(env: napi_env, value: bool, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Boolean::new(scope, value).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_object(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Object::new(scope).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_array(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Array::new(scope, 0).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_array_with_length(env: napi_env, length: usize, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Array::new(scope, length.min(i32::MAX as usize) as i32).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_double(env: napi_env, value: f64, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Number::new(scope, value).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_int32(env: napi_env, value: i32, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Integer::new(scope, value).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_uint32(env: napi_env, value: u32, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Integer::new_from_unsigned(scope, value).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_int64(env: napi_env, value: i64, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::Number::new(scope, value as f64).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_string_utf8(env: napi_env, s: *const c_char, length: usize, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    // SAFETY: the addon's bytes.
    let bytes = if s.is_null() && length == 0 { Some(&[][..]) } else { unsafe { text(s, length) } };
    let Some(bytes) = bytes else { return done(env, INVALID_ARG) };
    let Some(v) = string(scope, bytes) else { return done(env, GENERIC_FAILURE) };
    out!(env, result, raw(v.into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_external(env: napi_env, data: *mut c_void, _finalize: napi_finalize, _hint: *mut c_void, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    out!(env, result, raw(v8::External::new(scope, data).into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_external(env: napi_env, value: napi_value, result: *mut *mut c_void) -> napi_status {
    let Ok(e) = v8::Local::<v8::External>::try_from(value_or!(env, value)) else { return done(env, INVALID_ARG) };
    out!(env, result, e.value())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_function(env: napi_env, utf8name: *const c_char, length: usize, cb: napi_callback, data: *mut c_void, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let Some(cb) = cb else { return done(env, INVALID_ARG) };
    // SAFETY: the addon's name.
    let name = unsafe { text(utf8name, length) }.and_then(|n| string(scope, n));
    let Some(f) = new_function(scope, env, name, cb, data) else { return done(env, GENERIC_FAILURE) };
    out!(env, result, raw(f.into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_define_class(
    env: napi_env,
    utf8name: *const c_char,
    length: usize,
    constructor: napi_callback,
    data: *mut c_void,
    property_count: usize,
    properties: *const napi_property_descriptor,
    result: *mut napi_value,
) -> napi_status {
    let scope = scope_or!(env);
    let Some(constructor) = constructor else { return done(env, INVALID_ARG) };
    if property_count > 0 && properties.is_null() {
        return done(env, INVALID_ARG);
    }
    // SAFETY: the addon's descriptors.
    let descriptors = if property_count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(properties, property_count) } };
    let template = v8::FunctionTemplate::builder(trampoline).data(function_data(scope, env, constructor, data)).build(scope);
    // SAFETY: the addon's name.
    if let Some(name) = unsafe { text(utf8name, length) }.and_then(|n| string(scope, n)) {
        template.set_class_name(name);
    }
    let prototype = template.prototype_template(scope);
    // The prototype's methods take only the class's instances as `this` (else "Illegal invocation"), as Node's.
    let signature = v8::Signature::new(scope, template);
    let mut statics = Vec::new();
    for d in descriptors {
        if d.attributes & STATIC != 0 {
            statics.push(d);
            continue;
        }
        let Some(name) = descriptor_name(scope, d) else { return done(env, NAME_EXPECTED) };
        if d.getter.is_some() || d.setter.is_some() {
            // Accessors take any `this`, as Node's (their native's unwrap fails for another object).
            let getter = d.getter.map(|g| v8::FunctionTemplate::builder(trampoline).data(function_data(scope, env, g, d.data)).build(scope));
            let setter = d.setter.map(|s| v8::FunctionTemplate::builder(trampoline).data(function_data(scope, env, s, d.data)).build(scope));
            prototype.set_accessor_property(name, getter, setter, attributes(d.attributes, true));
        } else if let Some(method) = d.method {
            let method = v8::FunctionTemplate::builder(trampoline).data(function_data(scope, env, method, d.data)).signature(signature).build(scope);
            prototype.set_with_attr(name, method.into(), attributes(d.attributes, false));
        } else {
            // SAFETY: a value of the running native's.
            let value = unsafe { local(d.value) }.unwrap_or_else(|| v8::undefined(scope).into());
            prototype.set_with_attr(name, value.into(), attributes(d.attributes, false));
        }
    }
    let Some(function) = template.get_function(scope) else { return done(env, GENERIC_FAILURE) };
    if !statics.is_empty() {
        let statics: Vec<napi_property_descriptor> = statics
            .into_iter()
            .map(|d| napi_property_descriptor { attributes: d.attributes & !STATIC, ..*d })
            .collect();
        let status = define(scope, env, function.into(), &statics);
        if status != OK {
            return done(env, status);
        }
    }
    out!(env, result, raw(function.into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_define_properties(env: napi_env, object: napi_value, property_count: usize, properties: *const napi_property_descriptor) -> napi_status {
    let scope = scope_or!(env);
    let object = object_or!(env, object);
    if property_count > 0 && properties.is_null() {
        return done(env, INVALID_ARG);
    }
    // SAFETY: the addon's descriptors.
    let descriptors = if property_count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(properties, property_count) } };
    let status = define(scope, env, object, descriptors);
    done(env, status)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_cb_info(env: napi_env, info: napi_callback_info, argc: *mut usize, argv: *mut napi_value, this_arg: *mut napi_value, data: *mut *mut c_void) -> napi_status {
    let scope = scope_or!(env);
    // SAFETY: the information `trampoline` gave the running native.
    let Some(info) = (unsafe { info.as_ref() }) else { return done(env, INVALID_ARG) };
    // SAFETY: the arguments of the call running.
    let args = unsafe { &*(info.args as *const v8::FunctionCallbackArguments) };
    // SAFETY: the caller's out-parameters, each checked non-null.
    unsafe {
        if !argc.is_null() {
            if !argv.is_null() {
                for i in 0..*argc {
                    *argv.add(i) = if (i as i32) < args.length() { raw(args.get(i as i32)) } else { raw(v8::undefined(scope).into()) };
                }
            }
            *argc = args.length().max(0) as usize;
        }
        if !this_arg.is_null() {
            *this_arg = raw(args.this().into());
        }
        if !data.is_null() {
            *data = info.data;
        }
    }
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_new_target(env: napi_env, info: napi_callback_info, result: *mut napi_value) -> napi_status {
    // SAFETY: the information `trampoline` gave the running native.
    let Some(info) = (unsafe { info.as_ref() }) else { return done(env, INVALID_ARG) };
    // SAFETY: the arguments of the call running.
    let args = unsafe { &*(info.args as *const v8::FunctionCallbackArguments) };
    out!(env, result, if args.is_construct_call() { raw(args.new_target()) } else { std::ptr::null_mut() })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_typeof(env: napi_env, value: napi_value, result: *mut i32) -> napi_status {
    let v = value_or!(env, value);
    let t = if v.is_undefined() {
        0
    } else if v.is_null() {
        1
    } else if v.is_boolean() {
        2
    } else if v.is_number() {
        3
    } else if v.is_string() {
        4
    } else if v.is_symbol() {
        5
    } else if v.is_function() {
        7
    } else if v.is_external() {
        8
    } else if v.is_big_int() {
        9
    } else {
        6
    };
    out!(env, result, t)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_double(env: napi_env, value: napi_value, result: *mut f64) -> napi_status {
    let Ok(n) = v8::Local::<v8::Number>::try_from(value_or!(env, value)) else { return done(env, NUMBER_EXPECTED) };
    out!(env, result, n.value())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_int32(env: napi_env, value: napi_value, result: *mut i32) -> napi_status {
    let Ok(n) = v8::Local::<v8::Number>::try_from(value_or!(env, value)) else { return done(env, NUMBER_EXPECTED) };
    let d = n.value();
    // As V8's Int32Value: ToInt32 (modulo 2^32), 0 for NaN and the infinities.
    let i = if d.is_finite() { (d.trunc() as i64 as u64 as u32) as i32 } else { 0 };
    out!(env, result, i)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_uint32(env: napi_env, value: napi_value, result: *mut u32) -> napi_status {
    let Ok(n) = v8::Local::<v8::Number>::try_from(value_or!(env, value)) else { return done(env, NUMBER_EXPECTED) };
    let d = n.value();
    let u = if d.is_finite() { d.trunc() as i64 as u64 as u32 } else { 0 };
    out!(env, result, u)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_int64(env: napi_env, value: napi_value, result: *mut i64) -> napi_status {
    let Ok(n) = v8::Local::<v8::Number>::try_from(value_or!(env, value)) else { return done(env, NUMBER_EXPECTED) };
    let d = n.value();
    // As Node: NaN and the infinities are 0, the rest saturate.
    out!(env, result, if d.is_finite() { d as i64 } else { 0 })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_bool(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    let v = value_or!(env, value);
    if !v.is_boolean() {
        return done(env, BOOLEAN_EXPECTED);
    }
    out!(env, result, v.is_true())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_value_string_utf8(env: napi_env, value: napi_value, buf: *mut c_char, bufsize: usize, result: *mut usize) -> napi_status {
    let scope = scope_or!(env);
    let v = value_or!(env, value);
    if !v.is_string() {
        return done(env, STRING_EXPECTED);
    }
    let s = v.to_rust_string_lossy(scope);
    if buf.is_null() {
        return out!(env, result, s.len());
    }
    if bufsize == 0 {
        if !result.is_null() {
            // SAFETY: the caller's out-parameter.
            unsafe { *result = 0 };
        }
        return done(env, OK);
    }
    // At most bufsize - 1 bytes, never half a character, then a NUL.
    let mut n = s.len().min(bufsize - 1);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: the caller's buffer of `bufsize` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), buf.cast::<u8>(), n);
        *buf.add(n) = 0;
        if !result.is_null() {
            *result = n;
        }
    }
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_coerce_to_string(env: napi_env, value: napi_value, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let v = value_or!(env, value);
    let Some(s) = v.to_string(scope) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, raw(s.into()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_is_array(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    let v = value_or!(env, value);
    out!(env, result, v.is_array())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_is_error(env: napi_env, value: napi_value, result: *mut bool) -> napi_status {
    let v = value_or!(env, value);
    out!(env, result, v.is_native_error())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_array_length(env: napi_env, value: napi_value, result: *mut u32) -> napi_status {
    let Ok(a) = v8::Local::<v8::Array>::try_from(value_or!(env, value)) else { return done(env, ARRAY_EXPECTED) };
    out!(env, result, a.length())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_strict_equals(env: napi_env, lhs: napi_value, rhs: napi_value, result: *mut bool) -> napi_status {
    let (a, b) = (value_or!(env, lhs), value_or!(env, rhs));
    out!(env, result, a.strict_equals(b))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_property(env: napi_env, object: napi_value, key: napi_value, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let (o, k) = (object_or!(env, object), value_or!(env, key));
    let Some(v) = o.get(scope, k) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, raw(v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_set_property(env: napi_env, object: napi_value, key: napi_value, value: napi_value) -> napi_status {
    let scope = scope_or!(env);
    let (o, k, v) = (object_or!(env, object), value_or!(env, key), value_or!(env, value));
    done(env, if o.set(scope, k, v).is_some() { OK } else { PENDING_EXCEPTION })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_has_property(env: napi_env, object: napi_value, key: napi_value, result: *mut bool) -> napi_status {
    let scope = scope_or!(env);
    let (o, k) = (object_or!(env, object), value_or!(env, key));
    let Some(has) = o.has(scope, k) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, has)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_named_property(env: napi_env, object: napi_value, utf8name: *const c_char, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, object);
    // SAFETY: the addon's NUL-terminated name.
    let Some(k) = unsafe { text(utf8name, AUTO_LENGTH) }.and_then(|n| string(scope, n)) else { return done(env, INVALID_ARG) };
    let Some(v) = o.get(scope, k.into()) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, raw(v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_set_named_property(env: napi_env, object: napi_value, utf8name: *const c_char, value: napi_value) -> napi_status {
    let scope = scope_or!(env);
    let (o, v) = (object_or!(env, object), value_or!(env, value));
    // SAFETY: the addon's NUL-terminated name.
    let Some(k) = unsafe { text(utf8name, AUTO_LENGTH) }.and_then(|n| string(scope, n)) else { return done(env, INVALID_ARG) };
    done(env, if o.set(scope, k.into(), v).is_some() { OK } else { PENDING_EXCEPTION })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_element(env: napi_env, object: napi_value, index: u32, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, object);
    let Some(v) = o.get_index(scope, index) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, raw(v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_set_element(env: napi_env, object: napi_value, index: u32, value: napi_value) -> napi_status {
    let scope = scope_or!(env);
    let (o, v) = (object_or!(env, object), value_or!(env, value));
    done(env, if o.set_index(scope, index, v).is_some() { OK } else { PENDING_EXCEPTION })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_prototype(env: napi_env, object: napi_value, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, object);
    let Some(p) = o.get_prototype(scope) else { return done(env, GENERIC_FAILURE) };
    out!(env, result, raw(p))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_instanceof(env: napi_env, object: napi_value, constructor: napi_value, result: *mut bool) -> napi_status {
    let scope = scope_or!(env);
    let v = value_or!(env, object);
    let Ok(c) = v8::Local::<v8::Object>::try_from(value_or!(env, constructor)) else { return done(env, FUNCTION_EXPECTED) };
    if !c.is_function() {
        return done(env, FUNCTION_EXPECTED);
    }
    let Some(is) = v.instance_of(scope, c) else { return done(env, PENDING_EXCEPTION) };
    out!(env, result, is)
}

// Handle scopes: the native's own (the module comment says why).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_open_handle_scope(env: napi_env, result: *mut napi_handle_scope) -> napi_status {
    out!(env, result, std::ptr::NonNull::<c_void>::dangling().as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_close_handle_scope(env: napi_env, _scope: napi_handle_scope) -> napi_status {
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_open_escapable_handle_scope(env: napi_env, result: *mut napi_escapable_handle_scope) -> napi_status {
    out!(env, result, std::ptr::NonNull::<c_void>::dangling().as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_close_escapable_handle_scope(env: napi_env, _scope: napi_escapable_handle_scope) -> napi_status {
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_escape_handle(env: napi_env, _scope: napi_escapable_handle_scope, escapee: napi_value, result: *mut napi_value) -> napi_status {
    let v = value_or!(env, escapee);
    out!(env, result, raw(v))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_reference(env: napi_env, value: napi_value, initial_refcount: u32, result: *mut napi_ref) -> napi_status {
    let scope = scope_or!(env);
    let v = value_or!(env, value);
    out!(env, result, Box::into_raw(Box::new(Reference { value: v8::Global::new(scope, v), count: initial_refcount })))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_delete_reference(env: napi_env, reference: napi_ref) -> napi_status {
    if reference.is_null() {
        return done(env, INVALID_ARG);
    }
    // SAFETY: a reference `napi_create_reference` made, deleted once.
    drop(unsafe { Box::from_raw(reference) });
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_reference_ref(env: napi_env, reference: napi_ref, result: *mut u32) -> napi_status {
    // SAFETY: a reference of `napi_create_reference`'s.
    let Some(r) = (unsafe { reference.as_mut() }) else { return done(env, INVALID_ARG) };
    r.count += 1;
    if result.is_null() { done(env, OK) } else { out!(env, result, r.count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_reference_unref(env: napi_env, reference: napi_ref, result: *mut u32) -> napi_status {
    // SAFETY: a reference of `napi_create_reference`'s.
    let Some(r) = (unsafe { reference.as_mut() }) else { return done(env, INVALID_ARG) };
    if r.count == 0 {
        return done(env, GENERIC_FAILURE);
    }
    r.count -= 1;
    if result.is_null() { done(env, OK) } else { out!(env, result, r.count) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_reference_value(env: napi_env, reference: napi_ref, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    // SAFETY: a reference of `napi_create_reference`'s.
    let Some(r) = (unsafe { reference.as_ref() }) else { return done(env, INVALID_ARG) };
    out!(env, result, raw(v8::Local::new(scope, &r.value)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_wrap(env: napi_env, js_object: napi_value, native_object: *mut c_void, _finalize: napi_finalize, _hint: *mut c_void, result: *mut napi_ref) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, js_object);
    // SAFETY: an environment of `load`'s.
    let key = v8::Local::new(scope, unsafe { &(*env).wrap_key });
    if o.has_private(scope, key) == Some(true) {
        return done(env, INVALID_ARG);
    }
    let native: v8::Local<v8::Value> = v8::External::new(scope, native_object).into();
    if o.set_private(scope, key, native).is_none() {
        return done(env, GENERIC_FAILURE);
    }
    if !result.is_null() {
        // SAFETY: the caller's out-parameter.
        unsafe { *result = Box::into_raw(Box::new(Reference { value: v8::Global::new(scope, v8::Local::<v8::Value>::from(o)), count: 0 })) };
    }
    done(env, OK)
}

fn wrapped(env: napi_env, js_object: napi_value, remove: bool, result: *mut *mut c_void) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, js_object);
    // SAFETY: an environment of `load`'s.
    let key = v8::Local::new(scope, unsafe { &(*env).wrap_key });
    let Some(Ok(native)) = o.get_private(scope, key).map(v8::Local::<v8::External>::try_from) else { return done(env, INVALID_ARG) };
    if remove {
        o.delete_private(scope, key);
    }
    if result.is_null() { done(env, OK) } else { out!(env, result, native.value()) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_unwrap(env: napi_env, js_object: napi_value, result: *mut *mut c_void) -> napi_status {
    wrapped(env, js_object, false, result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_remove_wrap(env: napi_env, js_object: napi_value, result: *mut *mut c_void) -> napi_status {
    wrapped(env, js_object, true, result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_add_finalizer(env: napi_env, js_object: napi_value, _data: *mut c_void, _finalize: napi_finalize, _hint: *mut c_void, result: *mut napi_ref) -> napi_status {
    let scope = scope_or!(env);
    let o = object_or!(env, js_object);
    if !result.is_null() {
        // SAFETY: the caller's out-parameter.
        unsafe { *result = Box::into_raw(Box::new(Reference { value: v8::Global::new(scope, v8::Local::<v8::Value>::from(o)), count: 0 })) };
    }
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_set_instance_data(env: napi_env, data: *mut c_void, _finalize: napi_finalize, _hint: *mut c_void) -> napi_status {
    // SAFETY: null or an environment of `load`'s.
    let Some(e) = (unsafe { env.as_mut() }) else { return INVALID_ARG };
    e.instance_data = data;
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_instance_data(env: napi_env, data: *mut *mut c_void) -> napi_status {
    // SAFETY: null or an environment of `load`'s.
    let Some(e) = (unsafe { env.as_ref() }) else { return INVALID_ARG };
    out!(env, data, e.instance_data)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_throw(env: napi_env, error: napi_value) -> napi_status {
    let scope = scope_or!(env);
    let v = value_or!(env, error);
    // SAFETY: an environment of `load`'s.
    unsafe { (*env).pending = Some(v8::Global::new(scope, v)) };
    done(env, OK)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_throw_error(env: napi_env, code: *const c_char, msg: *const c_char) -> napi_status {
    throw_new(env, error_kind, code, msg)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_throw_type_error(env: napi_env, code: *const c_char, msg: *const c_char) -> napi_status {
    throw_new(env, type_error_kind, code, msg)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_throw_range_error(env: napi_env, code: *const c_char, msg: *const c_char) -> napi_status {
    throw_new(env, range_error_kind, code, msg)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_error(env: napi_env, code: napi_value, msg: napi_value, result: *mut napi_value) -> napi_status {
    create_error(env, error_kind, code, msg, result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_type_error(env: napi_env, code: napi_value, msg: napi_value, result: *mut napi_value) -> napi_status {
    create_error(env, type_error_kind, code, msg, result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_create_range_error(env: napi_env, code: napi_value, msg: napi_value, result: *mut napi_value) -> napi_status {
    create_error(env, range_error_kind, code, msg, result)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_is_exception_pending(env: napi_env, result: *mut bool) -> napi_status {
    // SAFETY: null or an environment of `load`'s.
    let Some(e) = (unsafe { env.as_ref() }) else { return INVALID_ARG };
    out!(env, result, e.pending.is_some())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_get_and_clear_last_exception(env: napi_env, result: *mut napi_value) -> napi_status {
    let scope = scope_or!(env);
    // SAFETY: an environment of `load`'s.
    let pending = unsafe { (*env).pending.take() };
    let v = pending.map_or_else(|| v8::undefined(scope).into(), |e| v8::Local::new(scope, e));
    out!(env, result, raw(v))
}

/// Ends the addon's thread, not the host's process: it says why, then waits forever (its program never answers again).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_fatal_error(location: *const c_char, location_len: usize, message: *const c_char, message_len: usize) -> ! {
    // SAFETY: the addon's strings.
    let (at, why) = unsafe { (text(location, location_len).unwrap_or_default(), text(message, message_len).unwrap_or_default()) };
    eprintln!("lilyframe node: FATAL ERROR: {} {}", String::from_utf8_lossy(at), String::from_utf8_lossy(why));
    loop {
        std::thread::park();
    }
}
