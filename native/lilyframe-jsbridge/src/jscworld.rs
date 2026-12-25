//! JavaScriptCore under the bridge (feature `jsc`): neutral.rs's engine interface over JSC's C API (JavaScript.h), from
//! WebKit's Windows port (WinCairo's JavaScriptCore.dll, delay-loaded: `load` finds it and ICU's DLLs beside the
//! bridge, in its `jsc` folder, or in LFJS_JSC_BIN).
//!
//! One world is one context group (JSC's VM) and its global context, made and used on one thread. Native functions are
//! objects of one class whose call is neutral.rs's dispatch, each holding its world and its index. JSC runs a context's
//! microtasks when the outermost API call returns (the VM's lock let go): that is the DOM's checkpoint here, its
//! `__lily_microtasks` doing nothing (VM::drainMicrotasks from a native stops the process). A time budget is JSC's
//! execution time limit.

#![allow(non_upper_case_globals, non_camel_case_types)]

use std::ffi::{c_char, c_void};

use crate::neutral::{self, Args, NATIVES, Outcome, Place, Ret, ViewKind, World};

type JSContextGroupRef = *mut c_void;
type JSContextRef = *mut c_void;
type JSGlobalContextRef = *mut c_void;
type JSStringRef = *mut c_void;
type JSClassRef = *mut c_void;
type JSObjectRef = *mut c_void;
type JSValueRef = *mut c_void;

type CallAsFunction = unsafe extern "C" fn(JSContextRef, JSObjectRef, JSObjectRef, usize, *const JSValueRef, *mut JSValueRef) -> JSValueRef;
type Finalize = unsafe extern "C" fn(JSObjectRef);
type Deallocator = unsafe extern "C" fn(*mut c_void, *mut c_void);
type ShouldTerminate = unsafe extern "C" fn(JSContextRef, *mut c_void) -> bool;

#[repr(C)]
struct JSClassDefinition {
    version: i32,
    attributes: u32,
    class_name: *const c_char,
    parent_class: JSClassRef,
    static_values: *const c_void,
    static_functions: *const c_void,
    initialize: *const c_void,
    finalize: Option<Finalize>,
    has_property: *const c_void,
    get_property: *const c_void,
    set_property: *const c_void,
    delete_property: *const c_void,
    get_property_names: *const c_void,
    call_as_function: Option<CallAsFunction>,
    call_as_constructor: *const c_void,
    has_instance: *const c_void,
    convert_to_type: *const c_void,
}

const kJSPropertyAttributeDontEnum: u32 = 1 << 2;
const kJSTypedArrayTypeInt8Array: u32 = 0;
const kJSTypedArrayTypeUint8Array: u32 = 3;
const kJSTypedArrayTypeUint8ClampedArray: u32 = 4;
const kJSTypedArrayTypeUint32Array: u32 = 6;
const kJSTypedArrayTypeArrayBuffer: u32 = 9;
const kJSTypedArrayTypeNone: u32 = 10;
const kJSTypedArrayTypeBigInt64Array: u32 = 11;
const kJSTypedArrayTypeBigUint64Array: u32 = 12;

unsafe extern "C" {
    fn JSContextGroupCreate() -> JSContextGroupRef;
    fn JSContextGroupRelease(group: JSContextGroupRef);
    fn JSContextGroupSetExecutionTimeLimit(group: JSContextGroupRef, limit: f64, callback: Option<ShouldTerminate>, context: *mut c_void);
    fn JSContextGroupClearExecutionTimeLimit(group: JSContextGroupRef);
    fn JSGlobalContextCreateInGroup(group: JSContextGroupRef, class: JSClassRef) -> JSGlobalContextRef;
    fn JSGlobalContextRelease(ctx: JSGlobalContextRef);
    fn JSContextGetGlobalObject(ctx: JSContextRef) -> JSObjectRef;
    fn JSGarbageCollect(ctx: JSContextRef);
    fn JSGetMemoryUsageStatistics(ctx: JSContextRef) -> JSObjectRef;
    fn JSEvaluateScript(ctx: JSContextRef, script: JSStringRef, this: JSObjectRef, url: JSStringRef, line: i32, exception: *mut JSValueRef) -> JSValueRef;
    fn JSStringCreateWithCharacters(chars: *const u16, n: usize) -> JSStringRef;
    fn JSStringCreateWithUTF8CString(s: *const c_char) -> JSStringRef;
    fn JSStringRelease(s: JSStringRef);
    fn JSStringGetLength(s: JSStringRef) -> usize;
    fn JSStringGetCharactersPtr(s: JSStringRef) -> *const u16;
    fn JSClassCreate(definition: *const JSClassDefinition) -> JSClassRef;
    fn JSObjectMake(ctx: JSContextRef, class: JSClassRef, data: *mut c_void) -> JSObjectRef;
    fn JSObjectGetPrivate(object: JSObjectRef) -> *mut c_void;
    fn JSObjectSetProperty(ctx: JSContextRef, object: JSObjectRef, name: JSStringRef, value: JSValueRef, attributes: u32, exception: *mut JSValueRef);
    fn JSObjectGetProperty(ctx: JSContextRef, object: JSObjectRef, name: JSStringRef, exception: *mut JSValueRef) -> JSValueRef;
    fn JSObjectSetPrototype(ctx: JSContextRef, object: JSObjectRef, value: JSValueRef);
    fn JSObjectDeleteProperty(ctx: JSContextRef, object: JSObjectRef, name: JSStringRef, exception: *mut JSValueRef) -> bool;
    fn JSObjectIsFunction(ctx: JSContextRef, object: JSObjectRef) -> bool;
    fn JSObjectCallAsFunction(ctx: JSContextRef, f: JSObjectRef, this: JSObjectRef, n: usize, args: *const JSValueRef, exception: *mut JSValueRef) -> JSValueRef;
    fn JSObjectMakeArray(ctx: JSContextRef, n: usize, values: *const JSValueRef, exception: *mut JSValueRef) -> JSObjectRef;
    fn JSObjectMakeError(ctx: JSContextRef, n: usize, args: *const JSValueRef, exception: *mut JSValueRef) -> JSObjectRef;
    fn JSObjectMakeArrayBufferWithBytesNoCopy(ctx: JSContextRef, bytes: *mut c_void, n: usize, free: Option<Deallocator>, context: *mut c_void, exception: *mut JSValueRef) -> JSObjectRef;
    fn JSObjectGetArrayBufferBytesPtr(ctx: JSContextRef, object: JSObjectRef, exception: *mut JSValueRef) -> *mut c_void;
    fn JSObjectGetArrayBufferByteLength(ctx: JSContextRef, object: JSObjectRef, exception: *mut JSValueRef) -> usize;
    fn JSObjectGetTypedArrayBytesPtr(ctx: JSContextRef, object: JSObjectRef, exception: *mut JSValueRef) -> *mut c_void;
    fn JSObjectGetTypedArrayByteLength(ctx: JSContextRef, object: JSObjectRef, exception: *mut JSValueRef) -> usize;
    fn JSValueGetTypedArrayType(ctx: JSContextRef, value: JSValueRef, exception: *mut JSValueRef) -> u32;
    fn JSValueMakeUndefined(ctx: JSContextRef) -> JSValueRef;
    fn JSValueMakeNull(ctx: JSContextRef) -> JSValueRef;
    fn JSValueMakeBoolean(ctx: JSContextRef, b: bool) -> JSValueRef;
    fn JSValueMakeNumber(ctx: JSContextRef, n: f64) -> JSValueRef;
    fn JSValueMakeString(ctx: JSContextRef, s: JSStringRef) -> JSValueRef;
    fn JSValueIsUndefined(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsNull(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsString(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsObject(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsArray(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsDate(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueIsInstanceOfConstructor(ctx: JSContextRef, v: JSValueRef, constructor: JSObjectRef, exception: *mut JSValueRef) -> bool;
    fn JSValueToNumber(ctx: JSContextRef, v: JSValueRef, exception: *mut JSValueRef) -> f64;
    fn JSValueToBoolean(ctx: JSContextRef, v: JSValueRef) -> bool;
    fn JSValueToStringCopy(ctx: JSContextRef, v: JSValueRef, exception: *mut JSValueRef) -> JSStringRef;
    fn JSValueToObject(ctx: JSContextRef, v: JSValueRef, exception: *mut JSValueRef) -> JSObjectRef;
    fn JSValueProtect(ctx: JSContextRef, v: JSValueRef);
    fn JSValueUnprotect(ctx: JSContextRef, v: JSValueRef);
}

/// Loads JavaScriptCore.dll once, before its first (delay-loaded) call, from the first folder that has it: LFJS_JSC_BIN,
/// the bridge's own folder, its `jsc` folder. Its ICU DLLs are found beside it (LOAD_WITH_ALTERED_SEARCH_PATH). False
/// when none has it: the world is then not made, rather than the process stopped by the delay-load's failure.
fn load() -> bool {
    static LOADED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOADED.get_or_init(|| {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            unsafe extern "system" {
                fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
                fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
                fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
            }
            unsafe extern "C" {
                fn _putenv_s(name: *const c_char, value: *const c_char) -> i32;
            }
            // JSC's soft stack limit is the entry's stack pointer less maxPerThreadStackUsage (4 MB), clamped to the
            // thread's stack; on Windows it commits the pages down to a new limit each time the limit moves. Every
            // native call lets go of the VM's lock and takes it again from another depth, so on a thread whose stack
            // is larger than that (FrogLight's 64 MB) each call committed megabytes: 0.27 ms a call, 10 s for
            // Scalpel's start. A limit past any stack keeps it at the stack's end, the same at every entry. (Set in the
            // CRT's environment, which JSC reads as it starts; the user's own value stays.)
            if std::env::var_os("JSC_maxPerThreadStackUsage").is_none() {
                unsafe { _putenv_s(c"JSC_maxPerThreadStackUsage".as_ptr(), c"1073741824".as_ptr()) };
            }
            const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
            const FROM_ADDRESS: u32 = 0x4;
            const UNCHANGED_REFCOUNT: u32 = 0x2;
            let mut folders: Vec<std::path::PathBuf> = Vec::new();
            if let Some(d) = std::env::var_os("LFJS_JSC_BIN") {
                folders.push(d.into());
            }
            let mut module: *mut c_void = std::ptr::null_mut();
            if unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, load as *const u16, &mut module) } != 0 {
                let mut buffer = vec![0u16; 32768];
                let n = unsafe { GetModuleFileNameW(module, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
                if let Some(dir) = std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..n])).parent() {
                    folders.push(dir.to_path_buf());
                    folders.push(dir.join("jsc"));
                }
            }
            for folder in folders {
                let path = folder.join("JavaScriptCore.dll");
                if !path.is_file() {
                    continue;
                }
                let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
                if !unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) }.is_null() {
                    return true;
                }
            }
            false
        }
        #[cfg(not(windows))]
        true
    })
}

/// A string as JSC's (UTF-16), released when dropped.
struct JsStr(JSStringRef);

impl JsStr {
    fn utf8(bytes: &[u8]) -> JsStr {
        let units: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
        JsStr(unsafe { JSStringCreateWithCharacters(units.as_ptr(), units.len()) })
    }
    fn latin1(bytes: &[u8]) -> JsStr {
        let units: Vec<u16> = bytes.iter().map(|&b| b as u16).collect();
        JsStr(unsafe { JSStringCreateWithCharacters(units.as_ptr(), units.len()) })
    }
    fn name(text: &str) -> JsStr {
        let c = std::ffi::CString::new(text).unwrap();
        JsStr(unsafe { JSStringCreateWithUTF8CString(c.as_ptr()) })
    }
    fn units(&self) -> &[u16] {
        let n = unsafe { JSStringGetLength(self.0) };
        if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(JSStringGetCharactersPtr(self.0), n) } }
    }
    fn text(&self) -> String {
        String::from_utf16_lossy(self.units())
    }
}

impl Drop for JsStr {
    fn drop(&mut self) {
        unsafe { JSStringRelease(self.0) };
    }
}

/// What a native function object holds: its world and its index in NATIVES (usize::MAX - k: the engine's own k).
struct Callee {
    world: *mut World,
    index: usize,
    engine: *mut Engine,
}

/// The engine's own natives (they handle JSC's values).
const OWN: &[&str] = &[
    "__lily_eval",
    "__lily_eval_script",
    "__lily_entries",
    "__lily_microtasks",
    "__lily_value_kind",
    "__lily_error_where",
    "__lily_new_realm",
];

/// JSC's global object is an immutable prototype exotic object (as a browser's window is): Object.setPrototypeOf on it
/// fails, where the DOM sets it to Window.prototype (src/dom/js), and the C API cannot change it either. So the global is
/// made of a class (`new`) whose prototype object, P, sits between it and Object.prototype: P's prototype is what the
/// DOM sets, and what it reads back, for the global (Object's and Reflect's set and get, for the global alone).
const GLOBAL_PROTO: &str = r#"(() => {
    const g = globalThis, O = Object, R = Reflect, P = O.getPrototypeOf(g);
    const set = O.setPrototypeOf, get = O.getPrototypeOf, rset = R.setPrototypeOf, rget = R.getPrototypeOf;
    const define = (o, f) => O.defineProperty(o, f.name, { value: f, writable: true, configurable: true });
    define(O, { setPrototypeOf(o, p) { if (o === g) { set(P, p); return o; } return set(o, p); } }.setPrototypeOf);
    define(O, { getPrototypeOf(o) { return o === g ? get(P) : get(o); } }.getPrototypeOf);
    define(R, { setPrototypeOf(o, p) { return o === g ? rset(P, p) : rset(o, p); } }.setPrototypeOf);
    define(R, { getPrototypeOf(o) { return o === g ? rget(P) : rget(o); } }.getPrototypeOf);
})();"#;

pub struct Engine {
    world: *mut World,
    group: JSContextGroupRef,
    ctx: JSGlobalContextRef,
    class: JSClassRef,
    /// The host entries the DOM registered (`__lily_entries`), protected.
    entries: JSObjectRef,
    budget: u32,
    /// Function.prototype, the prototype of its natives (the global's own, which stays alive with it).
    function_prototype: JSValueRef,
    /// The heap's size last read, and when.
    memory: Option<(std::time::Instant, usize)>,
}

unsafe extern "C" fn finalize(object: JSObjectRef) {
    let p = unsafe { JSObjectGetPrivate(object) } as *mut Callee;
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

unsafe extern "C" fn free_bytes(bytes: *mut c_void, length: *mut c_void) {
    // SAFETY: a Box<[u8]> of this length, given to JSC by `make`.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(bytes as *mut u8, length as usize)) });
}

unsafe extern "C" fn should_terminate(_ctx: JSContextRef, _data: *mut c_void) -> bool {
    true
}

struct JscArgs {
    ctx: JSContextRef,
    args: Vec<JSValueRef>,
    exception: *mut JSValueRef,
}

impl JscArgs {
    fn get(&self, i: usize) -> Option<JSValueRef> {
        self.args.get(i).copied()
    }
    fn absent(&self, i: usize) -> bool {
        self.get(i).is_none_or(|v| unsafe { JSValueIsUndefined(self.ctx, v) || JSValueIsNull(self.ctx, v) })
    }
    /// A typed array's or an ArrayBuffer's memory and its type.
    fn memory(&mut self, i: usize) -> Option<(*mut u8, usize, u32)> {
        let v = self.get(i)?;
        if !unsafe { JSValueIsObject(self.ctx, v) } {
            return None;
        }
        let mut e: JSValueRef = std::ptr::null_mut();
        let kind = unsafe { JSValueGetTypedArrayType(self.ctx, v, &mut e) };
        let o = v as JSObjectRef;
        match kind {
            kJSTypedArrayTypeNone => None,
            kJSTypedArrayTypeArrayBuffer => {
                let p = unsafe { JSObjectGetArrayBufferBytesPtr(self.ctx, o, &mut e) } as *mut u8;
                let n = unsafe { JSObjectGetArrayBufferByteLength(self.ctx, o, &mut e) };
                Some((p, n, kind))
            }
            _ => {
                let p = unsafe { JSObjectGetTypedArrayBytesPtr(self.ctx, o, &mut e) } as *mut u8;
                let n = unsafe { JSObjectGetTypedArrayByteLength(self.ctx, o, &mut e) };
                Some((p, n, kind))
            }
        }
    }
}

impl Args for JscArgs {
    fn len(&self) -> usize {
        self.args.len()
    }
    fn u32(&mut self, i: usize) -> u32 {
        let Some(v) = self.get(i) else { return 0 };
        let n = unsafe { JSValueToNumber(self.ctx, v, std::ptr::null_mut()) };
        if n.is_finite() { (n as i64) as u32 } else { 0 }
    }
    fn f64(&mut self, i: usize) -> f64 {
        self.get(i).map_or(0.0, |v| unsafe { JSValueToNumber(self.ctx, v, std::ptr::null_mut()) })
    }
    fn bool(&mut self, i: usize) -> bool {
        self.get(i).is_some_and(|v| unsafe { JSValueToBoolean(self.ctx, v) })
    }
    fn is_string(&mut self, i: usize) -> bool {
        self.get(i).is_some_and(|v| unsafe { JSValueIsString(self.ctx, v) })
    }
    fn string(&mut self, i: usize) -> Result<Option<String>, ()> {
        if self.absent(i) {
            return Ok(None);
        }
        let s = unsafe { JSValueToStringCopy(self.ctx, self.args[i], self.exception) };
        if s.is_null() {
            return Err(());
        }
        Ok(Some(JsStr(s).text()))
    }
    fn latin1(&mut self, i: usize) -> Result<Vec<u8>, ()> {
        let Some(v) = self.get(i) else { return Ok(Vec::new()) };
        let s = unsafe { JSValueToStringCopy(self.ctx, v, self.exception) };
        if s.is_null() {
            return Err(());
        }
        let s = JsStr(s);
        s.units().iter().map(|&u| if u < 256 { Ok(u as u8) } else { Err(()) }).collect()
    }
    fn bytes(&mut self, i: usize) -> Option<Vec<u8>> {
        let (p, n, _) = self.memory(i)?;
        Some(if n == 0 || p.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n) }.to_vec() })
    }
    fn view_mut(&mut self, i: usize) -> Option<(*mut u8, usize, ViewKind)> {
        let (p, n, kind) = self.memory(i)?;
        if kind == kJSTypedArrayTypeArrayBuffer || (n > 0 && p.is_null()) {
            return None;
        }
        let k = match kind {
            kJSTypedArrayTypeUint8Array => ViewKind::Uint8,
            kJSTypedArrayTypeUint8ClampedArray => ViewKind::Uint8Clamped,
            kJSTypedArrayTypeInt8Array..=kJSTypedArrayTypeUint32Array | kJSTypedArrayTypeBigInt64Array | kJSTypedArrayTypeBigUint64Array => ViewKind::Integer,
            _ => ViewKind::Other,
        };
        Some((p, n, k))
    }
}

unsafe extern "C" fn call_native(ctx: JSContextRef, function: JSObjectRef, _this: JSObjectRef, n: usize, argv: *const JSValueRef, exception: *mut JSValueRef) -> JSValueRef {
    let callee = unsafe { &*(JSObjectGetPrivate(function) as *const Callee) };
    let args: Vec<JSValueRef> = if n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(argv, n) }.to_vec() };
    let engine = unsafe { &mut *callee.engine };
    if callee.index >= NATIVES.len() {
        let k = callee.index - NATIVES.len();
        return crate::panics::caught(OWN[k], || engine.own(ctx, k, &args, exception)).unwrap_or_else(|| {
            // SAFETY: the engine's out-parameter, for the time of the call.
            unsafe { *exception = error(ctx, crate::panics::MESSAGE) };
            unsafe { JSValueMakeUndefined(ctx) }
        });
    }
    let mut a = JscArgs { ctx, args, exception };
    let r = neutral::call(callee.world, callee.index, &mut a);
    if unsafe { !(*exception).is_null() } {
        return unsafe { JSValueMakeUndefined(ctx) };
    }
    make(ctx, r, exception)
}

/// A native's answer as a JSC value (an exception set for Throw).
fn make(ctx: JSContextRef, r: Ret, exception: *mut JSValueRef) -> JSValueRef {
    unsafe {
        match r {
            Ret::Undefined => JSValueMakeUndefined(ctx),
            Ret::Null => JSValueMakeNull(ctx),
            Ret::Bool(b) => JSValueMakeBoolean(ctx, b),
            Ret::Num(n) => JSValueMakeNumber(ctx, n),
            Ret::Str(s) => JSValueMakeString(ctx, JsStr::utf8(&s).0),
            Ret::Latin1(s) => JSValueMakeString(ctx, JsStr::latin1(&s).0),
            Ret::Ids(ids) => {
                let values: Vec<JSValueRef> = ids.iter().map(|&i| JSValueMakeNumber(ctx, i as f64)).collect();
                JSObjectMakeArray(ctx, values.len(), values.as_ptr(), exception)
            }
            Ret::Buffer(bytes) => {
                let n = bytes.len();
                let p = Box::into_raw(bytes.into_boxed_slice()) as *mut u8;
                JSObjectMakeArrayBufferWithBytesNoCopy(ctx, p.cast(), n, Some(free_bytes), n as *mut c_void, exception)
            }
            Ret::List(items) => {
                let values: Vec<JSValueRef> = items.into_iter().map(|r| make(ctx, r, exception)).collect();
                JSObjectMakeArray(ctx, values.len(), values.as_ptr(), exception)
            }
            Ret::Throw(message) | Ret::TypeError(message) => {
                *exception = error(ctx, &message);
                JSValueMakeUndefined(ctx)
            }
        }
    }
}

fn error(ctx: JSContextRef, message: &str) -> JSValueRef {
    unsafe {
        let m = JSValueMakeString(ctx, JsStr::utf8(message.as_bytes()).0);
        JSObjectMakeError(ctx, 1, &m, std::ptr::null_mut())
    }
}

/// A value's text (String(v)), lossy.
fn text_of(ctx: JSContextRef, v: JSValueRef) -> String {
    let s = unsafe { JSValueToStringCopy(ctx, v, std::ptr::null_mut()) };
    if s.is_null() { String::new() } else { JsStr(s).text() }
}

fn property(ctx: JSContextRef, object: JSObjectRef, name: &str) -> JSValueRef {
    let k = JsStr::name(name);
    unsafe { JSObjectGetProperty(ctx, object, k.0, std::ptr::null_mut()) }
}

/// An exception as the bridge's error text: its message, then its stack.
fn exception_text(ctx: JSContextRef, e: JSValueRef) -> String {
    let mut text = text_of(ctx, e);
    if unsafe { JSValueIsObject(ctx, e) } {
        let stack = property(ctx, e as JSObjectRef, "stack");
        if unsafe { JSValueIsString(ctx, stack) } {
            text.push('\n');
            text.push_str(&text_of(ctx, stack));
        }
    }
    text
}

impl Engine {
    pub fn version() -> String {
        "javascriptcore (WebKit WinCairo)".into()
    }

    pub fn new(world: *mut World, _stack_size: usize) -> Option<Engine> {
        if !load() {
            return None;
        }
        unsafe {
            let group = JSContextGroupCreate();
            // (The global of a class: its automatic prototype object is GLOBAL_PROTO's P.)
            let window = JSClassDefinition {
                version: 0,
                attributes: 0,
                class_name: c"Window".as_ptr(),
                parent_class: std::ptr::null_mut(),
                static_values: std::ptr::null(),
                static_functions: std::ptr::null(),
                initialize: std::ptr::null(),
                finalize: None,
                has_property: std::ptr::null(),
                get_property: std::ptr::null(),
                set_property: std::ptr::null(),
                delete_property: std::ptr::null(),
                get_property_names: std::ptr::null(),
                call_as_function: None,
                call_as_constructor: std::ptr::null(),
                has_instance: std::ptr::null(),
                convert_to_type: std::ptr::null(),
            };
            let window = JSClassCreate(&window);
            let ctx = JSGlobalContextCreateInGroup(group, window);
            if ctx.is_null() {
                JSContextGroupRelease(group);
                return None;
            }
            let definition = JSClassDefinition {
                version: 0,
                attributes: 0,
                class_name: c"LilyNative".as_ptr(),
                parent_class: std::ptr::null_mut(),
                static_values: std::ptr::null(),
                static_functions: std::ptr::null(),
                initialize: std::ptr::null(),
                finalize: Some(finalize),
                has_property: std::ptr::null(),
                get_property: std::ptr::null(),
                set_property: std::ptr::null(),
                delete_property: std::ptr::null(),
                get_property_names: std::ptr::null(),
                call_as_function: Some(call_native),
                call_as_constructor: std::ptr::null(),
                has_instance: std::ptr::null(),
                convert_to_type: std::ptr::null(),
            };
            let class = JSClassCreate(&definition);
            Some(Engine { world, group, ctx, class, entries: std::ptr::null_mut(), budget: 0, function_prototype: std::ptr::null_mut(), memory: None })
        }
    }

    fn function(&mut self, index: usize) -> JSObjectRef {
        let callee = Box::into_raw(Box::new(Callee { world: self.world, index, engine: self as *mut Engine }));
        let f = unsafe { JSObjectMake(self.ctx, self.class, callee.cast()) };
        // (Function.prototype's methods on it, as on any function: call, apply, bind.)
        if self.function_prototype.is_null() {
            let global = unsafe { JSContextGetGlobalObject(self.ctx) };
            let function = property(self.ctx, global, "Function") as JSObjectRef;
            self.function_prototype = property(self.ctx, function, "prototype");
        }
        unsafe { JSObjectSetPrototype(self.ctx, f, self.function_prototype) };
        f
    }

    fn put(&mut self, object: JSObjectRef, name: &str, value: JSValueRef) {
        let k = JsStr::name(name);
        unsafe { JSObjectSetProperty(self.ctx, object, k.0, value, kJSPropertyAttributeDontEnum, std::ptr::null_mut()) };
    }

    /// The natives of a place: the globals (with the engine's own), or `__dom`.
    pub fn install(&mut self, place: Place) {
        // (Called once the engine is in its world, where it stays: its natives keep its address.)
        let global = unsafe { JSContextGetGlobalObject(self.ctx) };
        let target = match place {
            Place::Global => global,
            Place::Dom => unsafe { JSObjectMake(self.ctx, std::ptr::null_mut(), std::ptr::null_mut()) },
        };
        for (i, (name, p, _)) in NATIVES.iter().enumerate() {
            if *p == place {
                let f = self.function(i);
                self.put(target, name, f);
            }
        }
        if place == Place::Global {
            for (k, name) in OWN.iter().enumerate() {
                let f = self.function(NATIVES.len() + k);
                self.put(global, name, f);
            }
            let _ = self.eval(GLOBAL_PROTO.as_bytes(), "lily-jsc-global.js");
        } else {
            self.put(global, "__dom", target);
        }
    }

    /// The engine's own natives, by their index in OWN.
    fn own(&mut self, ctx: JSContextRef, k: usize, args: &[JSValueRef], exception: *mut JSValueRef) -> JSValueRef {
        let arg = |i: usize| args.get(i).copied().unwrap_or_else(|| unsafe { JSValueMakeUndefined(ctx) });
        unsafe {
            match OWN[k] {
                "__lily_eval" | "__lily_eval_script" => {
                    let code = text_of(ctx, arg(0));
                    let name = if args.len() > 1 && !JSValueIsUndefined(ctx, arg(1)) { text_of(ctx, arg(1)) } else { "<script>".into() };
                    let module = OWN[k] == "__lily_eval" && args.len() > 2 && JSValueToBoolean(ctx, arg(2));
                    if module {
                        let esm = property(ctx, JSContextGetGlobalObject(ctx), "__lily_esm") as JSObjectRef;
                        let run = property(ctx, esm, "run") as JSObjectRef;
                        let a = [JSValueMakeString(ctx, JsStr::utf8(code.as_bytes()).0), JSValueMakeString(ctx, JsStr::utf8(name.as_bytes()).0)];
                        return JSObjectCallAsFunction(ctx, run, esm, 2, a.as_ptr(), exception);
                    }
                    let source = JsStr::utf8(code.as_bytes());
                    let url = JsStr::utf8(name.as_bytes());
                    JSEvaluateScript(ctx, source.0, std::ptr::null_mut(), url.0, 1, exception)
                }
                "__lily_entries" => {
                    if self.entries.is_null() && JSValueIsObject(ctx, arg(0)) {
                        self.entries = arg(0) as JSObjectRef;
                        JSValueProtect(ctx, self.entries);
                    }
                    JSValueMakeUndefined(ctx)
                }
                // (Nothing: JSC runs the jobs when the host's call returns. VM::drainMicrotasks called from a native stops
                // the process: the checkpoint after each task is the host call's end instead.)
                "__lily_microtasks" => JSValueMakeUndefined(ctx),
                "__lily_value_kind" => {
                    let v = arg(0);
                    let kind = if !JSValueIsObject(ctx, v) {
                        "primitive"
                    } else if JSValueIsArray(ctx, v) {
                        "array"
                    } else if JSObjectIsFunction(ctx, v as JSObjectRef) {
                        "function"
                    } else if JSValueIsDate(ctx, v) {
                        "date"
                    } else {
                        let global = JSContextGetGlobalObject(ctx);
                        let is = |c: &str| {
                            let ctor = property(ctx, global, c);
                            JSValueIsObject(ctx, ctor) && JSValueIsInstanceOfConstructor(ctx, v, ctor as JSObjectRef, std::ptr::null_mut())
                        };
                        if is("Error") {
                            "error"
                        } else if is("RegExp") {
                            "regexp"
                        } else {
                            "object"
                        }
                    };
                    JSValueMakeString(ctx, JsStr::name(kind).0)
                }
                "__lily_error_where" => {
                    let e = arg(0);
                    if !JSValueIsObject(ctx, e) {
                        return JSValueMakeUndefined(ctx);
                    }
                    let o = e as JSObjectRef;
                    let (url, line, column) = (property(ctx, o, "sourceURL"), property(ctx, o, "line"), property(ctx, o, "column"));
                    if JSValueIsUndefined(ctx, line) {
                        return JSValueMakeUndefined(ctx);
                    }
                    let file = if JSValueIsString(ctx, url) { url } else { JSValueMakeString(ctx, JsStr::name("").0) };
                    let place = [file, line, column];
                    JSObjectMakeArray(ctx, 3, place.as_ptr(), exception)
                }
                _ => {
                    *exception = error(ctx, "this engine has no realm for an iframe");
                    JSValueMakeUndefined(ctx)
                }
            }
        }
    }

    fn outcome(&self, value: JSValueRef, exception: JSValueRef) -> Outcome {
        let ctx = self.ctx;
        if !exception.is_null() {
            return Outcome::Threw(exception_text(ctx, exception));
        }
        if value.is_null() {
            return Outcome::Threw("interrupted: the script ran past its time budget".into());
        }
        if unsafe { JSValueIsUndefined(ctx, value) } { Outcome::Value(None) } else { Outcome::Value(Some(text_of(ctx, value))) }
    }

    pub fn eval(&mut self, code: &[u8], name: &str) -> Outcome {
        let source = JsStr::utf8(code);
        let url = JsStr::utf8(name.as_bytes());
        let mut e: JSValueRef = std::ptr::null_mut();
        let v = unsafe { JSEvaluateScript(self.ctx, source.0, std::ptr::null_mut(), url.0, 1, &mut e) };
        self.outcome(v, e)
    }

    pub fn eval_module(&mut self, code: &[u8], name: &str) -> Outcome {
        let ctx = self.ctx;
        unsafe {
            let esm = property(ctx, JSContextGetGlobalObject(ctx), "__lily_esm") as JSObjectRef;
            let run = property(ctx, esm, "run") as JSObjectRef;
            let a = [JSValueMakeString(ctx, JsStr::utf8(code).0), JSValueMakeString(ctx, JsStr::utf8(name.as_bytes()).0)];
            let mut e: JSValueRef = std::ptr::null_mut();
            JSObjectCallAsFunction(ctx, run, esm, 2, a.as_ptr(), &mut e);
            if !e.is_null() {
                return Outcome::Threw(exception_text(ctx, e));
            }
            // (Its jobs ran as the call returned, JSC draining them when the outermost API call lets go of the VM's lock.)
            let check = property(ctx, esm, "check") as JSObjectRef;
            JSObjectCallAsFunction(ctx, check, esm, 0, std::ptr::null(), &mut e);
            if !e.is_null() {
                return Outcome::Threw(exception_text(ctx, e));
            }
        }
        Outcome::Value(None)
    }

    pub fn call_entry(&mut self, name: &str, arg: &[u8]) -> Outcome {
        let ctx = self.ctx;
        unsafe {
            let from = if name.starts_with("__lily_") && !self.entries.is_null() { self.entries } else { JSContextGetGlobalObject(ctx) };
            let f = property(ctx, from, name);
            if !JSValueIsObject(ctx, f) || !JSObjectIsFunction(ctx, f as JSObjectRef) {
                return Outcome::NoFunction;
            }
            let a = JSValueMakeString(ctx, JsStr::utf8(arg).0);
            let mut e: JSValueRef = std::ptr::null_mut();
            let v = JSObjectCallAsFunction(ctx, f as JSObjectRef, JSContextGetGlobalObject(ctx), 1, &a, &mut e);
            self.outcome(v, e)
        }
    }

    /// The pending jobs, run: JSC runs them when the outermost API call lets go of the VM's lock, so an empty script
    /// is enough.
    pub fn run_jobs(&mut self) -> Outcome {
        let mut e: JSValueRef = std::ptr::null_mut();
        let empty = JsStr::name("");
        unsafe { JSEvaluateScript(self.ctx, empty.0, std::ptr::null_mut(), std::ptr::null_mut(), 1, &mut e) };
        Outcome::Value(None)
    }

    pub fn collect(&mut self, _full: bool) {
        unsafe { JSGarbageCollect(self.ctx) };
    }

    /// The heap JSC counts (its objects and what they hold outside it: JSGetMemoryUsageStatistics), read again at most
    /// once a second: the statistics walk the heap (asked at every frame, they took FrogLight's frames seconds).
    pub fn memory_used(&mut self) -> usize {
        if let Some((at, n)) = self.memory
            && at.elapsed() < std::time::Duration::from_secs(1)
        {
            return n;
        }
        let n = self.read_memory();
        self.memory = Some((std::time::Instant::now(), n));
        n
    }

    fn read_memory(&mut self) -> usize {
        let ctx = self.ctx;
        let stats = unsafe { JSGetMemoryUsageStatistics(ctx) };
        if stats.is_null() {
            return 0;
        }
        let n = |k: &str| unsafe { JSValueToNumber(ctx, property(ctx, stats, k), std::ptr::null_mut()) };
        let total = n("heapSize") + n("extraMemorySize");
        if total.is_finite() && total > 0.0 { total as usize } else { 0 }
    }

    pub fn set_budget(&mut self, milliseconds: u32) {
        self.budget = milliseconds;
        unsafe {
            if milliseconds == 0 {
                JSContextGroupClearExecutionTimeLimit(self.group);
            } else {
                JSContextGroupSetExecutionTimeLimit(self.group, milliseconds as f64 / 1000.0, Some(should_terminate), std::ptr::null_mut());
            }
        }
    }

    pub fn interrupt(&self) {
        // (From another thread: JSC's limit is the VM's watchdog; a world terminated stops at its next check.)
        unsafe { JSContextGroupSetExecutionTimeLimit(self.group, 0.0, Some(should_terminate), std::ptr::null_mut()) };
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            if !self.entries.is_null() {
                JSValueUnprotect(self.ctx, self.entries);
            }
            JSGlobalContextRelease(self.ctx);
            JSContextGroupRelease(self.group);
        }
    }
}

// (Unused for now: kept for a host that deletes a global it reads once.)
#[allow(dead_code)]
fn delete(ctx: JSContextRef, object: JSObjectRef, name: &str) {
    let k = JsStr::name(name);
    unsafe { JSObjectDeleteProperty(ctx, object, k.0, std::ptr::null_mut()) };
}
