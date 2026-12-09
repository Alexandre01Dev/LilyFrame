//! The host speaks the core's document ABI 50 and no other: `core::DOCUMENT_ABI` is 50, the linked core says 50, a
//! document asked for 50 is made, and every earlier number (1 to 49: 45 was the core's elliptical lot before it became
//! 47, 46 scroll-geometry's, 48 the lot of fields, 49 compressible form controls) is refused, as are the numbers after it.

use lilyframe_host::core::{self, DOCUMENT_ABI, lf_ui_document_abi_version, lf_ui_document_create, lf_ui_document_destroy};

#[test]
fn the_host_speaks_document_abi_50_and_refuses_1_to_49() {
    core::link();
    assert_eq!(DOCUMENT_ABI, 50);
    // SAFETY: a plain query of the linked core.
    assert_eq!(unsafe { lf_ui_document_abi_version() }, 50);
    let create = |abi: u32| {
        let mut doc = std::ptr::null_mut();
        // SAFETY: the out pointer is valid; a document made is destroyed at once.
        let status = unsafe { lf_ui_document_create(abi, 4, &mut doc) };
        let made = !doc.is_null();
        if made {
            // SAFETY: made by the call above, destroyed once.
            unsafe { lf_ui_document_destroy(doc) };
        }
        (status, made)
    };
    assert_eq!(create(50), (core::OK, true));
    for abi in (0..50).chain([51, 52, u32::MAX]) {
        let (status, made) = create(abi);
        assert!(status != core::OK && !made, "document ABI {abi}: status {status}, made {made}");
    }
}
