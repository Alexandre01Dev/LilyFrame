// Shared by the library and the compact build script. The platform is the target's, even on a different build host.
// include_str! resolves relative paths at the call site (build.rs or src/lib.rs).
macro_rules! dom_file {
    ($name:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/", $name))
    };
}

#[cfg(any(feature = "v8", feature = "jsc"))]
macro_rules! dom_intl {
    () => { "" };
}
#[cfg(not(any(feature = "v8", feature = "jsc")))]
macro_rules! dom_intl {
    () => { dom_file!("dom/js/015-intl.js") };
}

macro_rules! dom_source {
    ($macintosh:expr, $hooks:expr) => {
        concat!(
            dom_file!("dom/js/01-core.js"),
            dom_intl!(),
            dom_file!("dom/js/02-element.js"),
            "const OLD_NAMES = `",
            dom_file!("../../lilyframe-compiler/src/old_names.txt"),
            "`;\n",
            dom_file!("dom/js/03-html.js"),
            dom_file!("dom/js/04-document.js"),
            dom_file!("dom/js/05-events.js"),
            dom_file!("dom/js/06-observers.js"),
            // The machine the bridge was built for, as navigator says it (a page's scripts pick their keys and fonts by it).
            "  const lilyMacintosh = ",
            $macintosh,
            ";\n",
            dom_file!("dom/js/07-window.js"),
            dom_file!("dom/js/075-streams.js"),
            dom_file!("dom/js/076-crypto.js"),
            dom_file!("dom/js/076-net.js"),
            dom_file!("dom/js/08-range.js"),
            dom_file!("dom/js/085-insertion.js"),
            dom_file!("dom/js/086-frames.js"),
            dom_file!("dom/js/0861-geometry.js"),
            dom_file!("dom/js/0862-svg-geometry.js"),
            dom_file!("dom/js/0863-goes.js"),
            dom_file!("dom/js/0864-canvas.js"),
            dom_file!("dom/js/0865-workers.js"),
            dom_file!("dom/js/0866-indexeddb.js"),
            dom_file!("dom/js/0867-animations.js"),
            dom_file!("dom/js/0868-cache-storage.js"),
            dom_file!("dom/js/0869-pages.js"),
            dom_file!("dom/js/08695-written.js"),
            dom_file!("dom/js/087-observable.js"),
            dom_file!("dom/js/088-xpath.js"),
            dom_file!("dom/js/089-opaque-range.js"),
            dom_file!("dom/js/0893-file-input.js"),
            dom_file!("dom/js/0894-validity.js"),
            dom_file!("dom/js/0895-select.js"),
            dom_file!("dom/js/0896-top-layer.js"),
            dom_file!("dom/js/0897-editing.js"),
            dom_file!("dom/js/0898-composition.js"),
            dom_file!("dom/js/0898-fullscreen.js"),
            dom_file!("dom/js/0899-fonts.js"),
            dom_file!("dom/js/0899-formatting.js"),
            dom_file!("dom/js/09-host.js"),
            $hooks,
            dom_file!("dom/js/99-end.js"),
            "\0"
        )
    };
}
