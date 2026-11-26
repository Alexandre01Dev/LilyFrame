//! The host speaks the core's document ABI 48 and no other: `core::DOCUMENT_ABI` is 48, the linked core says 48, a
//! document asked for 48 is made, and every earlier number (1 to 47: 45 was the core's elliptical lot before it became
//! 47, 46 scroll-geometry's) is refused, as are the numbers after it.

use lilyframe_host::core::{self, DOCUMENT_ABI, lf_ui_document_abi_version, lf_ui_document_create, lf_ui_document_destroy};

#[test]
fn the_host_speaks_document_abi_48_and_refuses_1_to_47() {
    core::link();
    assert_eq!(DOCUMENT_ABI, 48);
    // SAFETY: a plain query of the linked core.
    assert_eq!(unsafe { lf_ui_document_abi_version() }, 48);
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
    assert_eq!(create(48), (core::OK, true));
    for abi in (0..48).chain([49, 50, u32::MAX]) {
        let (status, made) = create(abi);
        assert!(status != core::OK && !made, "document ABI {abi}: status {status}, made {made}");
    }
}
