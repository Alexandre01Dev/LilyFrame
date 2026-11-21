// Test libraries only. By default the batch export is absent, including on the wrong ABI.
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_abi_version() -> u32 {
    if cfg!(fixture_wrong_abi) { 99 } else { 1 }
}

// Makes the lifetime fixture loadable by the binding. It must not be used for layout tests.
#[cfg(fixture_lifetime)]
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_layout_batch(
    _nodes: *const core::ffi::c_void,
    _node_count: u32,
    _rects: *mut core::ffi::c_void,
    _rect_capacity: u32,
    _out_count: *mut u32,
) -> u32 {
    1 // INVALID_ARGUMENT, with no writes
}

// A base-ABI-1 library whose retained-document ABI is from another version. It must be rejected at open.
#[cfg(fixture_document_wrong_abi)]
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_document_abi_version() -> u32 {
    98
}
