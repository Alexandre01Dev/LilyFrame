//! The console's text as V8 writes it (v8/src/inspector/v8-console.cc, v8-console-message.cc's V8ValueStringBuilder,
//! joined with a space; the text Blink gives the console's client, Electron's 'console-message'), with nothing the page
//! passes asked anything: no getter, toString, valueOf, proxy trap, `stack` or Error.prepareStackTrace runs, as none
//! does in Chromium without DevTools attached. LFJS_CONSOLE_DETAIL gives the developer's detailed text back.

use super::*;

/// The page's calls, each as V8 writes it; the probes the page set (getters, toString, traps, prepareStackTrace) never
/// run. Where V8 itself would call one the page put there (a getter on @@toStringTag, an array element's getter), the
/// intrinsic's text or nothing, never the page's code.
#[test]
fn console_text_is_v8s_and_runs_nothing_of_the_page() {
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    let date = w.eval("Date.prototype.toString.call(new Date(0))");
    w.host.console.clear();
    let ran = w.eval(
        r#"
        var ran = [];
        var err = new Error('boom');
        Object.defineProperty(err, 'stack', { get() { ran.push('stack'); return 'S'; } });
        var withToString = { toString() { ran.push('toString'); return 'T'; }, valueOf() { ran.push('valueOf'); return 1; },
          [Symbol.toPrimitive]() { ran.push('toPrimitive'); return 'P'; } };
        var getterTag = { get [Symbol.toStringTag]() { ran.push('tag'); return 'G'; } };
        var proxy = new Proxy({}, { get() { ran.push('get'); }, getPrototypeOf() { ran.push('proto'); return null; },
          getOwnPropertyDescriptor() { ran.push('gopd'); }, has() { ran.push('has'); return false; }, ownKeys() { ran.push('keys'); return []; } });
        var accessorElement = [];
        Object.defineProperty(accessorElement, 0, { get() { ran.push('element'); return 1; }, enumerable: true });
        var cycle = []; cycle[0] = cycle;
        var gone = new DOMException('gone', 'NotFoundError');
        var thrown = new TypeError('t');
        Object.defineProperty(thrown, 'message', { get() { ran.push('message'); return 'from a getter'; } });
        // Hooked once every object is made: QuickJS calls it as an error is made, V8 as its `stack` is first read.
        var prepare = Error.prepareStackTrace;
        Error.prepareStackTrace = function () { ran.push('prepare'); return 'P'; };
        console.log('%s and %d', 'a', 5);
        console.log(err);
        console.log(withToString, getterTag, proxy);
        console.log([1, [2, null, undefined], , 'x'], new String('boxed'), Symbol('s'), 10n, NaN, -0, undefined, null, true);
        console.log(new Date(0));
        console.log(/a+/gi, function f() { return 1; });
        console.log(cycle, accessorElement);
        console.error(gone);
        console.trace();
        console.trace('here');
        console.assert(false);
        console.assert(true, 'not said');
        console.assert(0, 'failed', 1);
        console.group();
        console.groupEnd();
        console.log();
        console.count();
        console.count();
        console.count('x');
        console.countReset('nope');
        var told = '';
        addEventListener('error', function (e) { told = e.message; });
        reportError(thrown);
        Error.prepareStackTrace = prepare;
        ran.join(',') + '|' + told
        "#,
    );
    assert_eq!(ran, "|Uncaught TypeError", "nothing of the page's ran; the ErrorEvent's message is V8's: {:?}", w.host.console);
    let expected = [
        r#"["log","%s and %d a 5"]"#.to_string(),
        r#"["log","Error: boom"]"#.to_string(),
        r#"["log","[object Object] [object Object] [object Proxy]"]"#.to_string(),
        r#"["log","1,2,,,,x boxed Symbol(s) 10n NaN 0 undefined null true"]"#.to_string(),
        format!(r#"["log","{date}"]"#),
        r#"["log","/a+/gi function f() { return 1; }"]"#.to_string(),
        r#"["log"," "]"#.to_string(),
        r#"["error","[object DOMException]"]"#.to_string(),
        r#"["info","console.trace"]"#.to_string(),
        r#"["info","here"]"#.to_string(),
        r#"["error","console.assert"]"#.to_string(),
        r#"["error","failed 1"]"#.to_string(),
        r#"["info","console.group"]"#.to_string(),
        r#"["info","console.groupEnd"]"#.to_string(),
        r#"["debug","default: 1"]"#.to_string(),
        r#"["debug","default: 2"]"#.to_string(),
        r#"["debug","x: 1"]"#.to_string(),
        r#"["warn","Count for 'nope' does not exist"]"#.to_string(),
        r#"["error","Uncaught TypeError"]"#.to_string(),
    ];
    assert_eq!(w.host.console, expected);
}

/// LFJS_CONSOLE_DETAIL=1 gives the developer's text back (%-formats, objects as JSON, an error's stack), which reads what
/// the page passes; without it, V8's. The environment is the process's (read as each realm is made), so this test
/// binary is run again with it.
#[test]
fn console_detail_is_the_developers_opt_in() {
    const CHILD: &str = "LFJS_TEST_CONSOLE_DETAIL_CHILD";
    const CALLS: &str = "console.log('%s!', 'a'); console.log({ a: 1 }); console.log(new Error('boom')); 'done'";
    if std::env::var_os(CHILD).is_some() {
        let mut w = World::new();
        w.call("__lily_load", PAGE);
        w.host.console.clear();
        assert_eq!(w.eval(CALLS), "done");
        for line in &w.host.console {
            println!("console={line}|");
        }
        return;
    }
    let mut c = std::process::Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "tests::console::console_detail_is_the_developers_opt_in", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .env("LFJS_CONSOLE_DETAIL", "1");
    let out = c.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(said.contains(r#"console=["log","a!"]|"#), "a %-format, with the detail: {said}");
    assert!(said.contains(r#"console=["log","{\"a\":1}"]|"#), "an object as JSON: {said}");
    // (Its stack as the engine writes it: V8's starts with the error's own line, QuickJS's with the frames.)
    let error = said.lines().find(|l| l.starts_with(r#"console=["log","Error: boom\n"#)).unwrap_or_default();
    assert!(error.contains("test.js:1:"), "an error with its stack: {said}");
    // Without it (this process: LFJS_CONSOLE_DETAIL is not set for the test suite), V8's text.
    assert!(std::env::var_os("LFJS_CONSOLE_DETAIL").is_none(), "the suite runs without LFJS_CONSOLE_DETAIL");
    let mut w = World::new();
    w.call("__lily_load", PAGE);
    w.host.console.clear();
    assert_eq!(w.eval(CALLS), "done");
    assert_eq!(w.host.console, [r#"["log","%s! a"]"#, r#"["log","[object Object]"]"#, r#"["log","Error: boom"]"#]);
}
