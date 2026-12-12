//! CEF's command line (include/capi/cef_command_line_capi.h), parsed as Chromium's base::CommandLine does on Windows:
//! a switch starts with `--`, `-` or `/`, its name is lowercased and may carry `=value`; everything after a bare `--`
//! is an argument. The app gets one in cef_app_t::on_before_command_line_processing and may make its own.

use crate::refcount::{owned_base, CefBase, Owned};
use crate::strings::{self, CefStringUtf16, List, Pairs};
use std::ffi::{c_char, CStr};
use std::sync::Mutex;

#[repr(C)]
pub struct CefCommandLine {
    pub base: CefBase,
    pub is_valid: unsafe extern "system" fn(*mut CefCommandLine) -> i32,
    pub is_read_only: unsafe extern "system" fn(*mut CefCommandLine) -> i32,
    pub copy: unsafe extern "system" fn(*mut CefCommandLine) -> *mut CefCommandLine,
    pub init_from_argv: unsafe extern "system" fn(*mut CefCommandLine, i32, *const *const c_char),
    pub init_from_string: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16),
    pub reset: unsafe extern "system" fn(*mut CefCommandLine),
    pub get_argv: unsafe extern "system" fn(*mut CefCommandLine, *mut List),
    pub get_command_line_string: unsafe extern "system" fn(*mut CefCommandLine) -> *mut CefStringUtf16,
    pub get_program: unsafe extern "system" fn(*mut CefCommandLine) -> *mut CefStringUtf16,
    pub set_program: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16),
    pub has_switches: unsafe extern "system" fn(*mut CefCommandLine) -> i32,
    pub has_switch: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16) -> i32,
    pub get_switch_value: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16) -> *mut CefStringUtf16,
    pub get_switches: unsafe extern "system" fn(*mut CefCommandLine, *mut Pairs),
    pub append_switch: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16),
    pub append_switch_with_value: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16, *const CefStringUtf16),
    pub has_arguments: unsafe extern "system" fn(*mut CefCommandLine) -> i32,
    pub get_arguments: unsafe extern "system" fn(*mut CefCommandLine, *mut List),
    pub append_argument: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16),
    pub prepend_wrapper: unsafe extern "system" fn(*mut CefCommandLine, *const CefStringUtf16),
}

/// What a command line holds.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Args {
    pub program: String,
    /// In the order given; a switch given again replaces its value in place.
    pub switches: Vec<(String, String)>,
    pub arguments: Vec<String>,
}

const PREFIXES: [&str; 3] = ["--", "-", "/"];

impl Args {
    /// From argv, the program first.
    pub fn from_argv(argv: &[String]) -> Args {
        let mut me = Args { program: argv.first().cloned().unwrap_or_default(), ..Args::default() };
        let mut only_arguments = false;
        for arg in argv.iter().skip(1) {
            if only_arguments {
                me.arguments.push(arg.clone());
                continue;
            }
            if arg == "--" {
                only_arguments = true;
                continue;
            }
            match split_switch(arg) {
                Some((name, value)) => me.set(&name, &value),
                None => me.arguments.push(arg.clone()),
            }
        }
        me
    }

    /// From a whole command line, split as Windows splits one (CommandLineToArgvW's rules).
    pub fn from_string(line: &str) -> Args {
        Args::from_argv(&split_command_line(line))
    }

    pub fn set(&mut self, name: &str, value: &str) {
        let name = name.to_lowercase();
        match self.switches.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value.to_owned(),
            None => self.switches.push((name, value.to_owned())),
        }
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        self.switches.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str())
    }

    pub fn argv(&self) -> Vec<String> {
        let mut out = vec![self.program.clone()];
        out.extend(self.switches.iter().map(|(n, v)| if v.is_empty() { format!("--{n}") } else { format!("--{n}={v}") }));
        if self.arguments.iter().any(|a| split_switch(a).is_some() || a == "--") {
            out.push("--".into());
        }
        out.extend(self.arguments.iter().cloned());
        out
    }

    pub fn line(&self) -> String {
        self.argv().iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
    }
}

/// `--name=value`, `-name`, `/name`: the name (lowercased by `set`) and the value, if `arg` is a switch.
fn split_switch(arg: &str) -> Option<(String, String)> {
    let rest = PREFIXES.iter().find_map(|p| arg.strip_prefix(p))?;
    if rest.is_empty() {
        return None;
    }
    let (name, value) = rest.split_once('=').unwrap_or((rest, ""));
    if name.is_empty() {
        return None;
    }
    Some((name.to_owned(), value.to_owned()))
}

/// Quotes an argument the way CommandLineToArgvW reads it back.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    // Backslashes before the closing quote are doubled, so it stays a delimiter.
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

/// CommandLineToArgvW's rules: whitespace separates, quotes group, 2n backslashes before a quote give n and a quote
/// delimiter, 2n+1 give n and a literal quote; the program (first token) takes quotes but no escapes.
pub fn split_command_line(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    // The program.
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i < chars.len() {
        let mut program = String::new();
        let mut quoted = false;
        while i < chars.len() && (quoted || !chars[i].is_whitespace()) {
            if chars[i] == '"' {
                quoted = !quoted;
            } else {
                program.push(chars[i]);
            }
            i += 1;
        }
        out.push(program);
    }
    loop {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let mut arg = String::new();
        let mut quoted = false;
        while i < chars.len() && (quoted || !chars[i].is_whitespace()) {
            match chars[i] {
                '\\' => {
                    let start = i;
                    while i < chars.len() && chars[i] == '\\' {
                        i += 1;
                    }
                    let n = i - start;
                    if i < chars.len() && chars[i] == '"' {
                        arg.push_str(&"\\".repeat(n / 2));
                        if n % 2 == 1 {
                            arg.push('"');
                            i += 1;
                        }
                    } else {
                        arg.push_str(&"\\".repeat(n));
                    }
                    continue;
                }
                '"' => {
                    if quoted && chars.get(i + 1) == Some(&'"') {
                        arg.push('"');
                        i += 2;
                        continue;
                    }
                    quoted = !quoted;
                }
                c => arg.push(c),
            }
            i += 1;
        }
        out.push(arg);
    }
    out
}

// ---- the structure ----

#[repr(C)]
struct Line {
    c: CefCommandLine,
    args: Mutex<Args>,
    read_only: bool,
}

unsafe fn me<'a>(this: *mut CefCommandLine) -> &'a Line {
    unsafe { &(*(this as *mut Owned<Line>)).c }
}

/// A new command line holding `args`, with one reference for the caller.
pub fn create(args: Args, read_only: bool) -> *mut CefCommandLine {
    let line = Line {
        c: CefCommandLine {
            base: owned_base::<Line>(std::mem::size_of::<CefCommandLine>()),
            is_valid,
            is_read_only,
            copy,
            init_from_argv,
            init_from_string,
            reset,
            get_argv,
            get_command_line_string,
            get_program,
            set_program,
            has_switches,
            has_switch,
            get_switch_value,
            get_switches,
            append_switch,
            append_switch_with_value,
            has_arguments,
            get_arguments,
            append_argument,
            prepend_wrapper,
        },
        args: Mutex::new(args),
        read_only,
    };
    Owned::new(line) as *mut CefCommandLine
}

/// A copy of what a command line holds (this library's own only).
pub unsafe fn args_of(this: *mut CefCommandLine) -> Args {
    unsafe { me(this).args.lock().unwrap().clone() }
}

unsafe fn edit(this: *mut CefCommandLine, f: impl FnOnce(&mut Args)) {
    unsafe {
        let line = me(this);
        if !line.read_only {
            f(&mut line.args.lock().unwrap());
        }
    }
}

unsafe fn read<R>(this: *mut CefCommandLine, f: impl FnOnce(&Args) -> R) -> R {
    unsafe { f(&me(this).args.lock().unwrap()) }
}

unsafe fn text(s: *const CefStringUtf16) -> String {
    unsafe { strings::to_string(s) }
}

unsafe fn list_put(list: *mut List, items: &[String]) {
    unsafe {
        if let Some(list) = list.as_mut() {
            list.extend(items.iter().map(|s| s.encode_utf16().collect::<Vec<u16>>()));
        }
    }
}

unsafe extern "system" fn is_valid(_: *mut CefCommandLine) -> i32 {
    1
}
unsafe extern "system" fn is_read_only(this: *mut CefCommandLine) -> i32 {
    unsafe { me(this).read_only as i32 }
}
unsafe extern "system" fn copy(this: *mut CefCommandLine) -> *mut CefCommandLine {
    unsafe { create(args_of(this), false) }
}
unsafe extern "system" fn init_from_argv(this: *mut CefCommandLine, argc: i32, argv: *const *const c_char) {
    unsafe {
        let mut all = Vec::new();
        for i in 0..argc.max(0) as usize {
            let at = *argv.add(i);
            if !at.is_null() {
                all.push(CStr::from_ptr(at).to_string_lossy().into_owned());
            }
        }
        edit(this, |a| *a = Args::from_argv(&all));
    }
}
unsafe extern "system" fn init_from_string(this: *mut CefCommandLine, line: *const CefStringUtf16) {
    unsafe {
        let line = text(line);
        edit(this, |a| *a = Args::from_string(&line));
    }
}
unsafe extern "system" fn reset(this: *mut CefCommandLine) {
    unsafe { edit(this, |a| *a = Args { program: std::mem::take(&mut a.program), ..Args::default() }) }
}
unsafe extern "system" fn get_argv(this: *mut CefCommandLine, list: *mut List) {
    unsafe { list_put(list, &read(this, Args::argv)) }
}
unsafe extern "system" fn get_command_line_string(this: *mut CefCommandLine) -> *mut CefStringUtf16 {
    unsafe { strings::userfree(&read(this, Args::line)) }
}
unsafe extern "system" fn get_program(this: *mut CefCommandLine) -> *mut CefStringUtf16 {
    unsafe { strings::userfree(&read(this, |a| a.program.clone())) }
}
unsafe extern "system" fn set_program(this: *mut CefCommandLine, program: *const CefStringUtf16) {
    unsafe {
        let program = text(program);
        edit(this, |a| a.program = program);
    }
}
unsafe extern "system" fn has_switches(this: *mut CefCommandLine) -> i32 {
    unsafe { read(this, |a| !a.switches.is_empty()) as i32 }
}
unsafe extern "system" fn has_switch(this: *mut CefCommandLine, name: *const CefStringUtf16) -> i32 {
    unsafe {
        let name = text(name);
        read(this, |a| a.value(&name).is_some()) as i32
    }
}
unsafe extern "system" fn get_switch_value(this: *mut CefCommandLine, name: *const CefStringUtf16) -> *mut CefStringUtf16 {
    unsafe {
        let name = text(name);
        match read(this, |a| a.value(&name).map(str::to_owned)) {
            Some(v) => strings::userfree(&v),
            None => std::ptr::null_mut(),
        }
    }
}
unsafe extern "system" fn get_switches(this: *mut CefCommandLine, map: *mut Pairs) {
    unsafe {
        for (name, value) in read(this, |a| a.switches.clone()) {
            let mut k = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
            let mut v = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
            strings::put16(&mut k, &name.encode_utf16().collect::<Vec<u16>>());
            strings::put16(&mut v, &value.encode_utf16().collect::<Vec<u16>>());
            strings::cef_string_map_append(map, &k, &v);
            strings::cef_string_utf16_clear(&mut k);
            strings::cef_string_utf16_clear(&mut v);
        }
    }
}
unsafe extern "system" fn append_switch(this: *mut CefCommandLine, name: *const CefStringUtf16) {
    unsafe {
        let name = text(name);
        edit(this, |a| a.set(&name, ""));
    }
}
unsafe extern "system" fn append_switch_with_value(this: *mut CefCommandLine, name: *const CefStringUtf16, value: *const CefStringUtf16) {
    unsafe {
        let (name, value) = (text(name), text(value));
        edit(this, |a| a.set(&name, &value));
    }
}
unsafe extern "system" fn has_arguments(this: *mut CefCommandLine) -> i32 {
    unsafe { read(this, |a| !a.arguments.is_empty()) as i32 }
}
unsafe extern "system" fn get_arguments(this: *mut CefCommandLine, list: *mut List) {
    unsafe { list_put(list, &read(this, |a| a.arguments.clone())) }
}
unsafe extern "system" fn append_argument(this: *mut CefCommandLine, argument: *const CefStringUtf16) {
    unsafe {
        let argument = text(argument);
        edit(this, |a| a.arguments.push(argument));
    }
}
/// The wrapper's words go before the program (as Chromium's PrependWrapper): the first becomes the program.
unsafe extern "system" fn prepend_wrapper(this: *mut CefCommandLine, wrapper: *const CefStringUtf16) {
    unsafe {
        let words: Vec<String> = text(wrapper).split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            return;
        }
        edit(this, |a| {
            let old = std::mem::replace(&mut a.program, words[0].clone());
            let mut front: Vec<String> = words[1..].to_vec();
            front.push(old);
            // The wrapper's own words and the old program are arguments of the wrapper, before the rest.
            front.extend(std::mem::take(&mut a.arguments));
            a.arguments = front;
        });
    }
}

/// This process's own command line, as Windows gives it.
pub fn of_process() -> Args {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCommandLineW() -> *const u16;
        }
        unsafe {
            let at = GetCommandLineW();
            if !at.is_null() {
                let mut n = 0;
                while *at.add(n) != 0 {
                    n += 1;
                }
                return Args::from_string(&String::from_utf16_lossy(std::slice::from_raw_parts(at, n)));
            }
        }
    }
    Args::from_argv(&std::env::args().collect::<Vec<_>>())
}

/// cef_command_line_create: an empty command line, the caller's.
#[no_mangle]
pub extern "C" fn cef_command_line_create() -> *mut CefCommandLine {
    create(Args::default(), false)
}

/// cef_command_line_get_global: the process's command line, read-only (CEF's own after cef_initialize).
#[no_mangle]
pub extern "C" fn cef_command_line_get_global() -> *mut CefCommandLine {
    create(crate::process::global_args().unwrap_or_else(of_process), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(units: &str) -> CefStringUtf16 {
        let mut out = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
        unsafe { strings::put16(&mut out, &units.encode_utf16().collect::<Vec<u16>>()) };
        out
    }

    #[test]
    fn parses_as_chromium_on_windows() {
        let a = Args::from_string(r#""C:\Program Files\obs\obs-browser-page.exe" --type=renderer -Lang=fr /log file.html -- --not-a-switch"#);
        assert_eq!(a.program, r"C:\Program Files\obs\obs-browser-page.exe");
        assert_eq!(a.value("type"), Some("renderer"));
        assert_eq!(a.value("LANG"), Some("fr"));
        assert_eq!(a.value("log"), Some(""));
        assert_eq!(a.arguments, vec!["file.html".to_string(), "--not-a-switch".to_string()]);
    }

    #[test]
    fn windows_splitting_rules() {
        assert_eq!(split_command_line(r#"p a\\\"b "c d" e\\"#), vec!["p", r#"a\"b"#, "c d", r"e\\"]);
        assert_eq!(split_command_line(r#"p "a""b""#), vec!["p", r#"a"b"#]);
        assert_eq!(split_command_line(r#"p x\\"y z""#), vec!["p", r"x\y z"]);
    }

    #[test]
    fn line_round_trips() {
        let a = Args::from_argv(&["C:\\a b\\x.exe".into(), "--k=v w".into(), "-q".into(), "arg 1".into(), "--z".into()]);
        let b = Args::from_string(&a.line());
        assert_eq!(a, b);
    }

    #[test]
    fn the_structure_through_its_functions() {
        unsafe {
            let cl = cef_command_line_create();
            let c = &*cl;
            (c.init_from_string)(cl, &s("app.exe --a=1 x"));
            (c.append_switch)(cl, &s("Disable-GPU"));
            (c.append_switch_with_value)(cl, &s("a"), &s("2"));
            (c.append_argument)(cl, &s("y"));
            assert_eq!((c.has_switch)(cl, &s("disable-gpu")), 1);
            let v = (c.get_switch_value)(cl, &s("A"));
            assert_eq!(strings::to_string(v), "2");
            strings::cef_string_userfree_utf16_free(v);
            assert!((c.get_switch_value)(cl, &s("nope")).is_null());
            let line = (c.get_command_line_string)(cl);
            assert_eq!(strings::to_string(line), "app.exe --a=2 --disable-gpu x y");
            strings::cef_string_userfree_utf16_free(line);
            let mut list: List = Vec::new();
            (c.get_arguments)(cl, &mut list);
            assert_eq!(list.len(), 2);
            let map = strings::cef_string_map_alloc();
            (c.get_switches)(cl, map);
            assert_eq!(strings::cef_string_map_size(map), 2);
            strings::cef_string_map_free(map);
            let copy = (c.copy)(cl);
            assert_eq!(args_of(copy), args_of(cl));
            (c.reset)(cl);
            assert_eq!((c.has_switches)(cl), 0);
            assert_eq!(args_of(cl).program, "app.exe");
            (c.base.release.unwrap())(copy as *mut CefBase);
            assert_eq!((c.base.has_one_ref.unwrap())(cl as *mut CefBase), 1);
            (c.base.release.unwrap())(cl as *mut CefBase);
        }
    }

    #[test]
    fn global_is_read_only() {
        unsafe {
            let g = cef_command_line_get_global();
            let before = args_of(g);
            ((*g).append_switch)(g, &s("x"));
            assert_eq!(args_of(g), before);
            assert_eq!(((*g).is_read_only)(g), 1);
            ((*g).base.release.unwrap())(g as *mut CefBase);
        }
    }
}
