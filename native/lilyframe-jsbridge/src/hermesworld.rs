//! Static Hermes under the bridge (feature `hermes`): neutral.rs's engine interface over Hermes's C ABI
//! (API/hermes_abi/hermes_abi.h of Meta's static_h branch), linked statically by build.rs from a CMake build.
//!
//! One world is one Hermes runtime, made and used on one thread. Every value the ABI hands out that points into the
//! heap (string, object, function, property name) is a managed pointer, invalidated here once done with (`Val`, `Ptr`).
//! Native functions are host functions, each holding its world and its index. Jobs (promises) run when the DOM asks
//! (`__lily_microtasks`, a checkpoint) and when the host does (`lilyjs_run_jobs`): Hermes runs none by itself.
//!
//! What the ABI does not give, and so this world does not have: a time budget or an interrupt (a script that loops is
//! not stopped), a memory figure (`memory_used` is 0) and a collection on demand, an error's place in its source
//! (`__lily_error_where` is undefined). Its typed arrays are read through script (`buffer`, `byteOffset`, the
//! %TypedArray% tag): the ABI has ArrayBuffers alone. Its JIT is not on Windows: Hermes interprets its bytecode there.

#![allow(non_upper_case_globals, dead_code)]

use std::ffi::{c_char, c_void};

use crate::neutral::{self, Args, NATIVES, Outcome, Place, Ret, ViewKind, World};

// ---- The ABI (hermes_abi.h). ----

#[repr(C)]
struct ManagedPointerVTable {
    invalidate: unsafe extern "C" fn(*mut ManagedPointer),
}

#[repr(C)]
struct ManagedPointer {
    vtable: *const ManagedPointerVTable,
}

/// Any of the ABI's pointer types (Object, Array, String, Function, ArrayBuffer, PropNameID…): one managed pointer.
#[repr(C)]
#[derive(Clone, Copy)]
struct P {
    pointer: *mut ManagedPointer,
}

/// A pointer or an error (the low bit set): the ABI's `…OrError` of a pointer type, and VoidOrError, BoolOrError.
#[repr(C)]
#[derive(Clone, Copy)]
struct OrError {
    bits: usize,
}

impl OrError {
    fn is_error(self) -> bool {
        self.bits & 1 != 0
    }
    fn ptr(self) -> P {
        P { pointer: self.bits as *mut ManagedPointer }
    }
    fn bool(self) -> bool {
        self.bits >> 2 != 0
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PtrOrError {
    is_error: bool,
    data: usize,
}

const POINTER_MASK: u32 = 1 << 31;
const KindUndefined: u32 = 0;
const KindNull: u32 = 1;
const KindBoolean: u32 = 2;
const KindError: u32 = 3;
const KindNumber: u32 = 4;
const KindSymbol: u32 = 5 | POINTER_MASK;
const KindBigInt: u32 = 6 | POINTER_MASK;
const KindString: u32 = 7 | POINTER_MASK;
const KindObject: u32 = 9 | POINTER_MASK;
const ErrorNative: u64 = 0;
const ErrorJS: u64 = 1;

/// HermesABIValue (and HermesABIValueOrError, the same layout: an Error kind for the error).
#[repr(C)]
#[derive(Clone, Copy)]
struct Value {
    kind: u32,
    data: u64,
}

impl Value {
    fn undefined() -> Value {
        Value { kind: KindUndefined, data: 0 }
    }
    fn null() -> Value {
        Value { kind: KindNull, data: 0 }
    }
    fn boolean(b: bool) -> Value {
        Value { kind: KindBoolean, data: b as u64 }
    }
    fn number(n: f64) -> Value {
        Value { kind: KindNumber, data: n.to_bits() }
    }
    fn object(p: P) -> Value {
        Value { kind: KindObject, data: p.pointer as u64 }
    }
    fn string(p: P) -> Value {
        Value { kind: KindString, data: p.pointer as u64 }
    }
    fn error(code: u64) -> Value {
        Value { kind: KindError, data: code }
    }
    fn is_error(&self) -> bool {
        self.kind == KindError
    }
    fn is_object(&self) -> bool {
        self.kind == KindObject
    }
    fn is_string(&self) -> bool {
        self.kind == KindString
    }
    fn num(&self) -> f64 {
        f64::from_bits(self.data)
    }
    fn ptr(&self) -> P {
        P { pointer: self.data as *mut ManagedPointer }
    }
}

#[repr(C)]
struct GrowableBufferVTable {
    try_grow_to: unsafe extern "C" fn(*mut GrowableBuffer, usize),
}

#[repr(C)]
struct GrowableBuffer {
    vtable: *const GrowableBufferVTable,
    data: *mut u8,
    size: usize,
    used: usize,
}

#[repr(C)]
struct BufferVTable {
    release: unsafe extern "C" fn(*mut Buffer),
}

#[repr(C)]
struct Buffer {
    vtable: *const BufferVTable,
    data: *const u8,
    size: usize,
}

#[repr(C)]
struct MutableBufferVTable {
    release: unsafe extern "C" fn(*mut MutableBuffer),
}

#[repr(C)]
struct MutableBuffer {
    vtable: *const MutableBufferVTable,
    data: *mut u8,
    size: usize,
}

#[repr(C)]
struct HostFunctionVTable {
    release: unsafe extern "C" fn(*mut HostFunction),
    call: unsafe extern "C" fn(*mut HostFunction, *mut Runtime, *const Value, *const Value, usize) -> Value,
}

#[repr(C)]
struct HostFunction {
    vtable: *const HostFunctionVTable,
}

type Rt = *mut Runtime;
type Unused = usize;

#[repr(C)]
struct RuntimeVTable {
    release: unsafe extern "C" fn(Rt),
    get_and_clear_js_error_value: unsafe extern "C" fn(Rt) -> Value,
    get_and_clear_native_exception_message: unsafe extern "C" fn(Rt, *mut GrowableBuffer),
    set_js_error_value: unsafe extern "C" fn(Rt, *const Value),
    set_native_exception_message: unsafe extern "C" fn(Rt, *const u8, usize),
    clone_propnameid: Unused,
    clone_string: Unused,
    clone_symbol: Unused,
    clone_object: unsafe extern "C" fn(Rt, P) -> P,
    clone_bigint: Unused,
    evaluate_javascript_source: unsafe extern "C" fn(Rt, *mut Buffer, *const c_char, usize) -> Value,
    evaluate_hermes_bytecode: Unused,
    get_global_object: unsafe extern "C" fn(Rt) -> P,
    create_string_from_utf8: unsafe extern "C" fn(Rt, *const u8, usize) -> OrError,
    create_object: unsafe extern "C" fn(Rt) -> OrError,
    has_object_property_from_value: Unused,
    has_object_property_from_propnameid: Unused,
    get_object_property_from_value: unsafe extern "C" fn(Rt, P, *const Value) -> Value,
    get_object_property_from_propnameid: Unused,
    set_object_property_from_value: unsafe extern "C" fn(Rt, P, *const Value, *const Value) -> OrError,
    set_object_property_from_propnameid: Unused,
    get_object_property_names: Unused,
    set_object_external_memory_pressure: Unused,
    create_array: unsafe extern "C" fn(Rt, usize) -> OrError,
    get_array_length: Unused,
    create_arraybuffer_from_external_data: unsafe extern "C" fn(Rt, *mut MutableBuffer) -> OrError,
    get_arraybuffer_data: unsafe extern "C" fn(Rt, P) -> PtrOrError,
    get_arraybuffer_size: unsafe extern "C" fn(Rt, P) -> PtrOrError,
    create_propnameid_from_string: unsafe extern "C" fn(Rt, P) -> OrError,
    create_propnameid_from_symbol: Unused,
    prop_name_id_equals: Unused,
    call: unsafe extern "C" fn(Rt, P, *const Value, *const Value, usize) -> Value,
    call_as_constructor: unsafe extern "C" fn(Rt, P, *const Value, usize) -> Value,
    create_function_from_host_function: unsafe extern "C" fn(Rt, P, u32, *mut HostFunction) -> OrError,
    get_host_function: Unused,
    create_object_from_host_object: Unused,
    get_host_object: Unused,
    get_native_state: Unused,
    set_native_state: Unused,
    object_is_array: unsafe extern "C" fn(Rt, P) -> OrError,
    object_is_arraybuffer: unsafe extern "C" fn(Rt, P) -> bool,
    object_is_function: unsafe extern "C" fn(Rt, P) -> bool,
    create_weak_object: Unused,
    lock_weak_object: Unused,
    get_utf8_from_string: unsafe extern "C" fn(Rt, P, *mut GrowableBuffer),
    get_utf8_from_propnameid: Unused,
    get_utf8_from_symbol: Unused,
    instance_of: unsafe extern "C" fn(Rt, P, P) -> OrError,
    strict_equals_symbol: Unused,
    strict_equals_bigint: Unused,
    strict_equals_string: Unused,
    strict_equals_object: unsafe extern "C" fn(Rt, P, P) -> bool,
    drain_microtasks: unsafe extern "C" fn(Rt, i32) -> OrError,
}

#[repr(C)]
struct Runtime {
    vt: *const RuntimeVTable,
}

#[repr(C)]
struct AbiVTable {
    make_hermes_runtime: unsafe extern "C" fn(*const c_void) -> Rt,
    is_hermes_bytecode: Unused,
}

unsafe extern "C" {
    fn get_hermes_abi_vtable() -> *const AbiVTable;
}

// ---- Owning the ABI's pointers and buffers. ----

/// A managed pointer, invalidated when dropped.
struct Ptr(P);

impl Drop for Ptr {
    fn drop(&mut self) {
        if !self.0.pointer.is_null() {
            unsafe { ((*(*self.0.pointer).vtable).invalidate)(self.0.pointer) };
        }
    }
}

/// A value, its managed pointer (string, object, symbol, bigint) invalidated when dropped.
struct Val(Value);

impl Drop for Val {
    fn drop(&mut self) {
        if self.0.kind & POINTER_MASK != 0 && self.0.data != 0 {
            let p = self.0.data as *mut ManagedPointer;
            unsafe { ((*(*p).vtable).invalidate)(p) };
        }
    }
}

impl Val {
    fn take(mut self) -> Value {
        let v = self.0;
        self.0 = Value::undefined();
        v
    }
}

#[repr(C)]
struct Growable {
    base: GrowableBuffer,
    bytes: Vec<u8>,
}

static GROWABLE_VTABLE: GrowableBufferVTable = GrowableBufferVTable { try_grow_to: grow };

unsafe extern "C" fn grow(buffer: *mut GrowableBuffer, size: usize) {
    // SAFETY: the GrowableBuffer is the first field of a Growable (repr(C)), reached only through `Growable::new`'s box.
    let g = unsafe { &mut *(buffer as *mut Growable) };
    g.bytes.resize(size, 0);
    g.base.data = g.bytes.as_mut_ptr();
    g.base.size = size;
}

impl Growable {
    fn new() -> Box<Growable> {
        let mut g = Box::new(Growable { base: GrowableBuffer { vtable: &GROWABLE_VTABLE, data: std::ptr::null_mut(), size: 0, used: 0 }, bytes: vec![0; 256] });
        g.base.data = g.bytes.as_mut_ptr();
        g.base.size = g.bytes.len();
        g
    }
    fn text(&self) -> &[u8] {
        &self.bytes[..self.base.used]
    }
}

/// A script's source for evaluate_javascript_source: the ABI owns it until its release, and reads a NUL past its end.
#[repr(C)]
struct Source {
    base: Buffer,
    bytes: Vec<u8>,
}

static SOURCE_VTABLE: BufferVTable = BufferVTable { release: release_source };

unsafe extern "C" fn release_source(buffer: *mut Buffer) {
    drop(unsafe { Box::from_raw(buffer as *mut Source) });
}

/// An ArrayBuffer's bytes, owned by the ABI until its release.
#[repr(C)]
struct Bytes {
    base: MutableBuffer,
    bytes: Vec<u8>,
}

static BYTES_VTABLE: MutableBufferVTable = MutableBufferVTable { release: release_bytes };

unsafe extern "C" fn release_bytes(buffer: *mut MutableBuffer) {
    drop(unsafe { Box::from_raw(buffer as *mut Bytes) });
}

/// A native function: its world and its index in NATIVES (past them: the engine's own, OWN).
#[repr(C)]
struct Native {
    base: HostFunction,
    world: *mut World,
    index: usize,
}

static NATIVE_VTABLE: HostFunctionVTable = HostFunctionVTable { release: release_native, call: call_native };

unsafe extern "C" fn release_native(f: *mut HostFunction) {
    drop(unsafe { Box::from_raw(f as *mut Native) });
}

/// The engine's own natives (they handle Hermes's values).
const OWN: &[&str] = &[
    "__lily_eval",
    "__lily_eval_script",
    "__lily_entries",
    "__lily_microtasks",
    "__lily_value_kind",
    "__lily_error_where",
    "__lily_new_realm",
];

/// What this world asks of script, made once per runtime: what the ABI cannot say.
const HELPERS: &str = r#"(() => {
    const tag = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag).get;
    const call = Function.prototype.call.bind(Function.prototype.call);
    const isView = ArrayBuffer.isView;
    const view = (v) => {
        if (!isView(v)) return undefined;
        let kind;
        try { kind = call(tag, v); } catch { kind = undefined; }
        return [v.buffer, v.byteOffset, v.byteLength, kind === undefined ? "" : kind];
    };
    const isArray = Array.isArray, E = Error, R = RegExp, D = Date;
    const getTime = Date.prototype.getTime, regexpSource = Object.getOwnPropertyDescriptor(RegExp.prototype, "source").get;
    const brand = (f, v) => { try { call(f, v); return true; } catch { return false; } };
    const kind = (v) => {
        if ((typeof v !== "object" || v === null) && typeof v !== "function") return "primitive";
        if (isArray(v)) return "array";
        if (typeof v === "function") return "function";
        if (brand(getTime, v)) return "date";
        if (v instanceof E) return "error";
        if (v !== R.prototype && brand(regexpSource, v)) return "regexp";
        return "object";
    };
    const text = (e) => {
        try {
            const s = String(e);
            const stack = e !== null && typeof e === "object" ? e.stack : undefined;
            return typeof stack === "string" && stack !== "" ? s + "\n" + stack : s;
        } catch { return "an exception (its text threw)"; }
    };
    const result = (e) => ({ error: e });
    return [view, kind, text, String, result];
})()"#;

pub struct Engine {
    world: *mut World,
    rt: Rt,
    /// The host entries the DOM registered (`__lily_entries`).
    entries: Option<Ptr>,
    /// HELPERS's functions: view, kind, text, String, result.
    view: Option<Ptr>,
    kind: Option<Ptr>,
    text: Option<Ptr>,
    to_string: Option<Ptr>,
    job_error: Option<Ptr>,
    budget: u32,
}

impl Engine {
    fn vt(&self) -> &RuntimeVTable {
        unsafe { &*(*self.rt).vt }
    }
}

fn vt(rt: Rt) -> &'static RuntimeVTable {
    unsafe { &*(*rt).vt }
}

/// A string made from UTF-8.
fn make_string(rt: Rt, text: &[u8]) -> Option<Ptr> {
    let r = unsafe { (vt(rt).create_string_from_utf8)(rt, text.as_ptr(), text.len()) };
    (!r.is_error()).then(|| Ptr(r.ptr()))
}

/// A binary string (one character per byte) made: its bytes as UTF-8 first.
fn make_latin1(rt: Rt, bytes: &[u8]) -> Option<Ptr> {
    if bytes.is_ascii() {
        return make_string(rt, bytes);
    }
    let text: String = bytes.iter().map(|&b| b as char).collect();
    make_string(rt, text.as_bytes())
}

/// A string's UTF-8 (its lone surrogates replaced).
fn utf8_of(rt: Rt, s: P) -> Vec<u8> {
    let mut g = Growable::new();
    unsafe { (vt(rt).get_utf8_from_string)(rt, s, &mut g.base) };
    g.text().to_vec()
}

/// A property of an object, by its name.
fn get(rt: Rt, object: P, name: &str) -> Val {
    let Some(k) = make_string(rt, name.as_bytes()) else { return Val(Value::undefined()) };
    let key = Value::string(k.0);
    let v = unsafe { (vt(rt).get_object_property_from_value)(rt, object, &key) };
    if v.is_error() {
        clear_error(rt);
        return Val(Value::undefined());
    }
    Val(v)
}

fn set(rt: Rt, object: P, name: &str, value: &Value) {
    if let Some(k) = make_string(rt, name.as_bytes()) {
        let key = Value::string(k.0);
        let r = unsafe { (vt(rt).set_object_property_from_value)(rt, object, &key, value) };
        if r.is_error() {
            clear_error(rt);
        }
    }
}

/// The exception pending, taken (a JS error's value), or the native exception's message.
fn take_error(rt: Rt, code: u64) -> Result<Val, String> {
    if code == ErrorJS {
        Ok(Val(unsafe { (vt(rt).get_and_clear_js_error_value)(rt) }))
    } else {
        let mut g = Growable::new();
        unsafe { (vt(rt).get_and_clear_native_exception_message)(rt, &mut g.base) };
        Err(String::from_utf8_lossy(g.text()).into_owned())
    }
}

fn clear_error(rt: Rt) {
    // (Both kinds: whichever is pending.)
    let _ = take_error(rt, ErrorJS);
}

/// A value's array of `n` elements (an Array is an Object to the ABI).
fn make_array(rt: Rt, values: &[Value]) -> Option<Ptr> {
    let r = unsafe { (vt(rt).create_array)(rt, values.len()) };
    if r.is_error() {
        clear_error(rt);
        return None;
    }
    let a = Ptr(r.ptr());
    for (i, v) in values.iter().enumerate() {
        let key = Value::number(i as f64);
        let s = unsafe { (vt(rt).set_object_property_from_value)(rt, a.0, &key, v) };
        if s.is_error() {
            clear_error(rt);
        }
    }
    Some(a)
}

/// An error of the global constructor `ctor` ("Error", "TypeError") with this message.
fn make_error(rt: Rt, ctor: &str, message: &str) -> Val {
    let global = Ptr(unsafe { (vt(rt).get_global_object)(rt) });
    let c = get(rt, global.0, ctor);
    if !c.0.is_object() {
        return Val(Value::undefined());
    }
    let Some(m) = make_string(rt, message.as_bytes()) else { return Val(Value::undefined()) };
    let arg = Value::string(m.0);
    let e = unsafe { (vt(rt).call_as_constructor)(rt, c.0.ptr(), &arg, 1) };
    if e.is_error() {
        clear_error(rt);
        return Val(Value::undefined());
    }
    Val(e)
}

/// A native's answer as a Hermes value (owned by the caller).
fn make(rt: Rt, r: Ret) -> Result<Val, Val> {
    let made = |p: Option<Ptr>, wrap: fn(P) -> Value| match p {
        Some(p) => {
            let v = wrap(p.0);
            std::mem::forget(p);
            Ok(Val(v))
        }
        None => Ok(Val(Value::undefined())),
    };
    match r {
        Ret::Undefined => Ok(Val(Value::undefined())),
        Ret::Null => Ok(Val(Value::null())),
        Ret::Bool(b) => Ok(Val(Value::boolean(b))),
        Ret::Num(n) => Ok(Val(Value::number(n))),
        Ret::Str(s) => made(make_string(rt, &s), Value::string),
        Ret::Latin1(s) => made(make_latin1(rt, &s), Value::string),
        Ret::Ids(ids) => {
            let values: Vec<Value> = ids.iter().map(|&i| Value::number(i as f64)).collect();
            made(make_array(rt, &values), Value::object)
        }
        Ret::Buffer(bytes) => {
            let mut b = Box::new(Bytes { base: MutableBuffer { vtable: &BYTES_VTABLE, data: std::ptr::null_mut(), size: 0 }, bytes });
            b.base.data = b.bytes.as_mut_ptr();
            b.base.size = b.bytes.len();
            let raw = Box::into_raw(b);
            let r = unsafe { (vt(rt).create_arraybuffer_from_external_data)(rt, raw as *mut MutableBuffer) };
            if r.is_error() {
                clear_error(rt);
                return Ok(Val(Value::undefined()));
            }
            Ok(Val(Value::object(r.ptr())))
        }
        Ret::List(items) => {
            let mut held = Vec::with_capacity(items.len());
            for item in items {
                held.push(make(rt, item)?);
            }
            let values: Vec<Value> = held.iter().map(|v| v.0).collect();
            made(make_array(rt, &values), Value::object)
        }
        Ret::Throw(message) => Err(make_error(rt, "Error", &message)),
        Ret::TypeError(message) => Err(make_error(rt, "TypeError", &message)),
    }
}

/// Throws `e` from a host function: the value the ABI's call returns.
fn throw(rt: Rt, e: Val) -> Value {
    unsafe { (vt(rt).set_js_error_value)(rt, &e.0) };
    Value::error(ErrorJS)
}

struct HermesArgs<'a> {
    rt: Rt,
    engine: &'a Engine,
    args: &'a [Value],
    /// An exception a conversion threw, given back to the script once the native is done.
    threw: Option<Val>,
}

impl HermesArgs<'_> {
    fn get(&self, i: usize) -> Value {
        self.args.get(i).copied().unwrap_or(Value::undefined())
    }
    /// A string argument as a string pointer: ToString for what is not one (None when it threw).
    fn string_of(&mut self, i: usize) -> Option<Val> {
        let v = self.get(i);
        if v.is_string() {
            // (Borrowed: the caller owns the argument; a clone would cost a handle. Not dropped: see `forget`.)
            return Some(Val(v));
        }
        let f = self.engine.to_string.as_ref()?;
        let r = unsafe { (vt(self.rt).call)(self.rt, f.0, &Value::undefined(), &v, 1) };
        if r.is_error() {
            if let Ok(e) = take_error(self.rt, r.data) {
                self.threw = Some(e);
            }
            return None;
        }
        Some(Val(r))
    }
    fn text(&mut self, i: usize) -> Option<Vec<u8>> {
        let borrowed = self.get(i).is_string();
        let s = self.string_of(i)?;
        let text = utf8_of(self.rt, s.0.ptr());
        if borrowed {
            std::mem::forget(s);
        }
        Some(text)
    }
    /// A typed array's (or a DataView's) buffer, offset, length and %TypedArray% tag; an ArrayBuffer's own.
    fn memory(&mut self, i: usize) -> Option<(*mut u8, usize, String)> {
        let v = self.get(i);
        if !v.is_object() {
            return None;
        }
        let rt = self.rt;
        if unsafe { (vt(rt).object_is_arraybuffer)(rt, v.ptr()) } {
            let (p, n) = buffer_memory(rt, v.ptr())?;
            return Some((p, n, "ArrayBuffer".into()));
        }
        let f = self.engine.view.as_ref()?;
        let r = Val(unsafe { (vt(rt).call)(rt, f.0, &Value::undefined(), &v, 1) });
        if r.0.is_error() {
            clear_error(rt);
            std::mem::forget(r);
            return None;
        }
        if !r.0.is_object() {
            return None;
        }
        let a = r.0.ptr();
        let buffer = get(rt, a, "0");
        let offset = get(rt, a, "1").0.num() as usize;
        let length = get(rt, a, "2").0.num() as usize;
        let tag = get(rt, a, "3");
        let tag = if tag.0.is_string() { String::from_utf8_lossy(&utf8_of(rt, tag.0.ptr())).into_owned() } else { String::new() };
        if !buffer.0.is_object() {
            return None;
        }
        let (p, n) = buffer_memory(rt, buffer.0.ptr())?;
        if offset + length > n {
            return None;
        }
        Some((if p.is_null() { p } else { unsafe { p.add(offset) } }, length, tag))
    }
}

fn buffer_memory(rt: Rt, b: P) -> Option<(*mut u8, usize)> {
    let d = unsafe { (vt(rt).get_arraybuffer_data)(rt, b) };
    let n = unsafe { (vt(rt).get_arraybuffer_size)(rt, b) };
    if d.is_error || n.is_error {
        clear_error(rt);
        return None;
    }
    Some((d.data as *mut u8, n.data))
}

impl Args for HermesArgs<'_> {
    fn len(&self) -> usize {
        self.args.len()
    }
    fn u32(&mut self, i: usize) -> u32 {
        let n = self.f64(i);
        if n.is_finite() { (n as i64) as u32 } else { 0 }
    }
    fn f64(&mut self, i: usize) -> f64 {
        let v = self.get(i);
        match v.kind {
            KindNumber => v.num(),
            KindBoolean => (v.data & 0xff != 0) as u8 as f64,
            KindNull => 0.0,
            KindString => {
                let s = String::from_utf8_lossy(&utf8_of(self.rt, v.ptr())).into_owned();
                let t = s.trim();
                if t.is_empty() { 0.0 } else { t.parse().unwrap_or(f64::NAN) }
            }
            _ => f64::NAN,
        }
    }
    fn bool(&mut self, i: usize) -> bool {
        let v = self.get(i);
        match v.kind {
            KindBoolean => v.data & 0xff != 0,
            KindNumber => {
                let n = v.num();
                n != 0.0 && !n.is_nan()
            }
            KindString => !utf8_of(self.rt, v.ptr()).is_empty(),
            KindUndefined | KindNull => false,
            _ => true,
        }
    }
    fn is_string(&mut self, i: usize) -> bool {
        self.get(i).is_string()
    }
    fn string(&mut self, i: usize) -> Result<Option<String>, ()> {
        let v = self.get(i);
        if v.kind == KindUndefined || v.kind == KindNull {
            return Ok(None);
        }
        match self.text(i) {
            Some(t) => Ok(Some(String::from_utf8(t).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))),
            None => Err(()),
        }
    }
    fn latin1(&mut self, i: usize) -> Result<Vec<u8>, ()> {
        if i >= self.args.len() {
            return Ok(Vec::new());
        }
        let Some(t) = self.text(i) else { return Err(()) };
        if t.is_ascii() {
            return Ok(t);
        }
        let s = String::from_utf8_lossy(&t);
        s.chars().map(|c| if (c as u32) < 256 { Ok(c as u32 as u8) } else { Err(()) }).collect()
    }
    fn bytes(&mut self, i: usize) -> Option<Vec<u8>> {
        let (p, n, _) = self.memory(i)?;
        Some(if n == 0 || p.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n) }.to_vec() })
    }
    fn view_mut(&mut self, i: usize) -> Option<(*mut u8, usize, ViewKind)> {
        let (p, n, tag) = self.memory(i)?;
        if tag == "ArrayBuffer" || tag.is_empty() || (n > 0 && p.is_null()) {
            return None;
        }
        let k = match tag.as_str() {
            "Uint8Array" => ViewKind::Uint8,
            "Uint8ClampedArray" => ViewKind::Uint8Clamped,
            "Int8Array" | "Int16Array" | "Uint16Array" | "Int32Array" | "Uint32Array" | "BigInt64Array" | "BigUint64Array" => ViewKind::Integer,
            _ => ViewKind::Other,
        };
        Some((p, n, k))
    }
}

unsafe extern "C" fn call_native(f: *mut HostFunction, rt: Rt, _this: *const Value, argv: *const Value, n: usize) -> Value {
    let native = unsafe { &*(f as *const Native) };
    let args: &[Value] = if n == 0 || argv.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(argv, n) } };
    // SAFETY: the world outlives its engine and its functions; the engine is in it from before any function runs.
    let engine = unsafe { (*native.world).engine.as_mut() }.expect("a world's engine") as *mut Engine;
    if native.index >= NATIVES.len() {
        let k = native.index - NATIVES.len();
        return crate::panics::caught(OWN[k], || unsafe { &mut *engine }.own(k, args)).unwrap_or_else(|| throw(rt, make_error(rt, "Error", crate::panics::MESSAGE)));
    }
    let mut a = HermesArgs { rt, engine: unsafe { &*engine }, args, threw: None };
    let r = neutral::call(native.world, native.index, &mut a);
    if let Some(e) = a.threw.take() {
        return throw(rt, e);
    }
    match make(rt, r) {
        Ok(v) => v.take(),
        Err(e) => throw(rt, e),
    }
}

impl Engine {
    pub fn version() -> String {
        "hermes (static_h)".into()
    }

    pub fn new(world: *mut World, _stack_size: usize) -> Option<Engine> {
        let abi = unsafe { get_hermes_abi_vtable() };
        if abi.is_null() {
            return None;
        }
        let rt = unsafe { ((*abi).make_hermes_runtime)(std::ptr::null()) };
        if rt.is_null() {
            return None;
        }
        Some(Engine { world, rt, entries: None, view: None, kind: None, text: None, to_string: None, job_error: None, budget: 0 })
    }

    fn function(&self, index: usize, name: &str) -> Option<Ptr> {
        let rt = self.rt;
        let s = make_string(rt, name.as_bytes())?;
        let id = unsafe { (self.vt().create_propnameid_from_string)(rt, s.0) };
        if id.is_error() {
            clear_error(rt);
            return None;
        }
        let id = Ptr(id.ptr());
        let native = Box::into_raw(Box::new(Native { base: HostFunction { vtable: &NATIVE_VTABLE }, world: self.world, index }));
        let f = unsafe { (self.vt().create_function_from_host_function)(rt, id.0, 0, native as *mut HostFunction) };
        if f.is_error() {
            clear_error(rt);
            return None;
        }
        Some(Ptr(f.ptr()))
    }

    /// The natives of a place: the globals (with the engine's own), or `__dom`.
    pub fn install(&mut self, place: Place) {
        let rt = self.rt;
        let global = Ptr(unsafe { (self.vt().get_global_object)(rt) });
        let target = match place {
            Place::Global => None,
            Place::Dom => {
                let o = unsafe { (self.vt().create_object)(rt) };
                if o.is_error() {
                    clear_error(rt);
                    return;
                }
                Some(Ptr(o.ptr()))
            }
        };
        let into = target.as_ref().map_or(global.0, |t| t.0);
        for (i, (name, p, _)) in NATIVES.iter().enumerate() {
            if *p == place
                && let Some(f) = self.function(i, name)
            {
                set(rt, into, name, &Value::object(f.0));
            }
        }
        if place == Place::Global {
            for (k, name) in OWN.iter().enumerate() {
                if let Some(f) = self.function(NATIVES.len() + k, name) {
                    set(rt, global.0, name, &Value::object(f.0));
                }
            }
            self.helpers();
        } else if let Some(t) = &target {
            set(rt, global.0, "__dom", &Value::object(t.0));
        }
    }

    /// HELPERS's functions, kept.
    fn helpers(&mut self) {
        let rt = self.rt;
        let Ok(v) = self.evaluate(HELPERS.as_bytes(), "lily-hermes-helpers.js") else { return };
        if !v.0.is_object() {
            return;
        }
        let a = v.0.ptr();
        let keep = |i: &str| {
            let f = get(rt, a, i);
            if !f.0.is_object() {
                return None;
            }
            let p = Ptr(f.0.ptr());
            std::mem::forget(f);
            Some(p)
        };
        self.view = keep("0");
        self.kind = keep("1");
        self.text = keep("2");
        self.to_string = keep("3");
        self.job_error = keep("4");
    }

    /// Evaluates a script: its value, or its exception's text.
    fn evaluate(&self, code: &[u8], name: &str) -> Result<Val, String> {
        let mut bytes = Vec::with_capacity(code.len() + 1);
        bytes.extend_from_slice(code);
        bytes.push(0);
        let mut s = Box::new(Source { base: Buffer { vtable: &SOURCE_VTABLE, data: std::ptr::null(), size: 0 }, bytes });
        s.base.data = s.bytes.as_ptr();
        s.base.size = s.bytes.len() - 1;
        let raw = Box::into_raw(s);
        let r = unsafe { (self.vt().evaluate_javascript_source)(self.rt, raw as *mut Buffer, name.as_ptr().cast(), name.len()) };
        if r.is_error() {
            return Err(self.error_text(r.data));
        }
        Ok(Val(r))
    }

    /// The pending exception's text: String(e), then its stack.
    fn error_text(&self, code: u64) -> String {
        let rt = self.rt;
        match take_error(rt, code) {
            Err(message) => message,
            Ok(e) => self.text_of(&e.0),
        }
    }

    fn text_of(&self, v: &Value) -> String {
        let rt = self.rt;
        if v.is_string() {
            return String::from_utf8_lossy(&utf8_of(rt, v.ptr())).into_owned();
        }
        let Some(f) = self.text.as_ref() else { return "an exception".into() };
        let t = Val(unsafe { (self.vt().call)(rt, f.0, &Value::undefined(), v, 1) });
        if t.0.is_error() {
            clear_error(rt);
            std::mem::forget(t);
            return "an exception".into();
        }
        if t.0.is_string() { String::from_utf8_lossy(&utf8_of(rt, t.0.ptr())).into_owned() } else { String::new() }
    }

    /// A value's text for the host (String(v)), None for undefined.
    fn value_text(&self, v: &Value) -> Option<String> {
        match v.kind {
            KindUndefined => None,
            KindString => Some(String::from_utf8_lossy(&utf8_of(self.rt, v.ptr())).into_owned()),
            KindNumber => Some(number_text(v.num())),
            KindBoolean => Some(if v.data & 0xff != 0 { "true" } else { "false" }.into()),
            KindNull => Some("null".into()),
            _ => {
                let f = self.to_string.as_ref()?;
                let t = Val(unsafe { (self.vt().call)(self.rt, f.0, &Value::undefined(), v, 1) });
                if t.0.is_error() {
                    clear_error(self.rt);
                    std::mem::forget(t);
                    return Some(String::new());
                }
                Some(if t.0.is_string() { String::from_utf8_lossy(&utf8_of(self.rt, t.0.ptr())).into_owned() } else { String::new() })
            }
        }
    }

    fn outcome(&self, r: Result<Val, String>) -> Outcome {
        match r {
            Ok(v) => Outcome::Value(self.value_text(&v.0)),
            Err(e) => Outcome::Threw(e),
        }
    }

    /// The engine's own natives, by their index in OWN.
    fn own(&mut self, k: usize, args: &[Value]) -> Value {
        let rt = self.rt;
        let arg = |i: usize| args.get(i).copied().unwrap_or(Value::undefined());
        match OWN[k] {
            "__lily_eval" | "__lily_eval_script" => {
                let text = |v: Value| if v.is_string() { utf8_of(rt, v.ptr()) } else { self.value_text(&v).unwrap_or_default().into_bytes() };
                let code = text(arg(0));
                let name = if arg(1).kind != KindUndefined { String::from_utf8_lossy(&text(arg(1))).into_owned() } else { "<script>".into() };
                let module = OWN[k] == "__lily_eval" && args.len() > 2 && arg(2).kind == KindBoolean && arg(2).data & 0xff != 0;
                if module {
                    let global = Ptr(unsafe { (self.vt().get_global_object)(rt) });
                    let esm = get(rt, global.0, "__lily_esm");
                    if !esm.0.is_object() {
                        return throw(rt, make_error(rt, "Error", "no module runtime"));
                    }
                    let run = get(rt, esm.0.ptr(), "run");
                    let (Some(c), Some(n)) = (make_string(rt, &code), make_string(rt, name.as_bytes())) else { return Value::undefined() };
                    let a = [Value::string(c.0), Value::string(n.0)];
                    let r = unsafe { (self.vt().call)(rt, run.0.ptr(), &esm.0, a.as_ptr(), 2) };
                    // (An error is pending as it is: given back to the script that called.)
                    return r;
                }
                let mut bytes = code;
                bytes.push(0);
                let mut s = Box::new(Source { base: Buffer { vtable: &SOURCE_VTABLE, data: std::ptr::null(), size: 0 }, bytes });
                s.base.data = s.bytes.as_ptr();
                s.base.size = s.bytes.len() - 1;
                let raw = Box::into_raw(s);
                let r = unsafe { (self.vt().evaluate_javascript_source)(rt, raw as *mut Buffer, name.as_ptr().cast(), name.len()) };
                if r.is_error() && r.data == ErrorNative {
                    // (A syntax error: the ABI gives its message alone; thrown as a SyntaxError.)
                    let message = self.error_text(ErrorNative);
                    return throw(rt, make_error(rt, "SyntaxError", &message));
                }
                r
            }
            "__lily_entries" => {
                let v = arg(0);
                if self.entries.is_none() && v.is_object() {
                    self.entries = Some(Ptr(unsafe { (self.vt().clone_object)(rt, v.ptr()) }));
                }
                Value::undefined()
            }
            "__lily_microtasks" => {
                // A checkpoint: the jobs run; the first that throws stops it, given back as {error} (the DOM reports
                // it and asks again).
                let r = unsafe { (self.vt().drain_microtasks)(rt, -1) };
                if !r.is_error() {
                    return Value::undefined();
                }
                let code = (r.bits >> 2) as u64;
                let e = match take_error(rt, code) {
                    Ok(e) => e,
                    Err(message) => make_error(rt, "Error", &message),
                };
                let Some(f) = self.job_error.as_ref() else { return Value::undefined() };
                unsafe { (self.vt().call)(rt, f.0, &Value::undefined(), &e.0, 1) }
            }
            "__lily_value_kind" => {
                let Some(f) = self.kind.as_ref() else { return Value::undefined() };
                let v = arg(0);
                unsafe { (self.vt().call)(rt, f.0, &Value::undefined(), &v, 1) }
            }
            "__lily_error_where" => Value::undefined(),
            _ => throw(rt, make_error(rt, "Error", "this engine has no realm for an iframe")),
        }
    }

    pub fn eval(&mut self, code: &[u8], name: &str) -> Outcome {
        let r = self.evaluate(code, name);
        self.outcome(r)
    }

    pub fn eval_module(&mut self, code: &[u8], name: &str) -> Outcome {
        let rt = self.rt;
        let global = Ptr(unsafe { (self.vt().get_global_object)(rt) });
        let esm = get(rt, global.0, "__lily_esm");
        if !esm.0.is_object() {
            return Outcome::Threw("no module runtime".into());
        }
        let run = get(rt, esm.0.ptr(), "run");
        let (Some(c), Some(n)) = (make_string(rt, code), make_string(rt, name.as_bytes())) else { return Outcome::Threw("the module's source".into()) };
        let a = [Value::string(c.0), Value::string(n.0)];
        let r = Val(unsafe { (self.vt().call)(rt, run.0.ptr(), &esm.0, a.as_ptr(), 2) });
        if r.0.is_error() {
            let code = r.0.data;
            std::mem::forget(r);
            return Outcome::Threw(self.error_text(code));
        }
        // Its jobs now (top-level await), then its failure, if any.
        let d = unsafe { (self.vt().drain_microtasks)(rt, -1) };
        if d.is_error() {
            return Outcome::Threw(self.error_text((d.bits >> 2) as u64));
        }
        let check = get(rt, esm.0.ptr(), "check");
        let r = Val(unsafe { (self.vt().call)(rt, check.0.ptr(), &esm.0, std::ptr::null(), 0) });
        if r.0.is_error() {
            let code = r.0.data;
            std::mem::forget(r);
            return Outcome::Threw(self.error_text(code));
        }
        Outcome::Value(None)
    }

    pub fn call_entry(&mut self, name: &str, arg: &[u8]) -> Outcome {
        let rt = self.rt;
        let global = Ptr(unsafe { (self.vt().get_global_object)(rt) });
        let from = match &self.entries {
            Some(e) if name.starts_with("__lily_") => e.0,
            _ => global.0,
        };
        let f = get(rt, from, name);
        if !f.0.is_object() || !unsafe { (self.vt().object_is_function)(rt, f.0.ptr()) } {
            return Outcome::NoFunction;
        }
        let Some(a) = make_string(rt, arg) else { return Outcome::Threw("the argument".into()) };
        let a = Value::string(a.0);
        let this = Value::object(global.0);
        let r = Val(unsafe { (self.vt().call)(rt, f.0.ptr(), &this, &a, 1) });
        if r.0.is_error() {
            let code = r.0.data;
            std::mem::forget(r);
            return Outcome::Threw(self.error_text(code));
        }
        self.outcome(Ok(r))
    }

    pub fn run_jobs(&mut self) -> Outcome {
        let r = unsafe { (self.vt().drain_microtasks)(self.rt, -1) };
        if r.is_error() {
            return Outcome::Threw(self.error_text((r.bits >> 2) as u64));
        }
        Outcome::Value(None)
    }

    pub fn collect(&mut self, _full: bool) {}

    pub fn memory_used(&mut self) -> usize {
        0
    }

    pub fn set_budget(&mut self, milliseconds: u32) {
        self.budget = milliseconds;
    }

    pub fn interrupt(&self) {}
}

impl Drop for Engine {
    fn drop(&mut self) {
        // (Every handle let go before the runtime: it checks that none is left.)
        self.entries = None;
        self.view = None;
        self.kind = None;
        self.text = None;
        self.to_string = None;
        self.job_error = None;
        unsafe { (self.vt().release)(self.rt) };
    }
}

/// A number's text as JavaScript writes it (Number.prototype.toString for the common cases).
fn number_text(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if n == 0.0 {
        "0".into()
    } else if n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{}", n as i128)
    } else {
        // (Rust's shortest round-trip digits, as JavaScript's; the exponent form past 1e21 differs, rarely asked.)
        format!("{n}")
    }
}

#[allow(unused)]
fn _unused(_: *const c_char) {}
