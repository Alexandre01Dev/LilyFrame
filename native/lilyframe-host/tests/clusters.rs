//! Emoji sequences (the C# host's EmojiSequenceTests): default ignorables take no room in the TrueType reader, and a
//! text goes to the core as it is when no engine shapes it.

use lilyframe_host::clusters;
use lilyframe_host::truetype::default_ignorable;

#[test]
fn default_ignorables_are_the_csharp_list() {
    for c in [0xFE0F, 0xFE0E, 0x200D, 0x200C, 0x2060, 0xFEFF, 0xE0067, 0xE007F, 0xE0100] {
        assert!(default_ignorable(c), "{c:X}");
    }
    for c in [0x20E3, 0xAD, 0x1F3FE, 0x41, 0x115F, 0x3164] {
        assert!(!default_ignorable(c), "{c:X}");
    }
}

#[test]
fn only_texts_with_a_joiner_a_keycap_a_selector_a_tone_or_a_tag_are_shaped() {
    assert!(!clusters::may_shape("plain text, 🏠"));
    assert!(clusters::may_shape("👨\u{200D}👩"));
    assert!(clusters::may_shape("👏🏾"));
    assert!(clusters::may_shape("5\u{FE0F}\u{20E3}"));
    assert!(clusters::may_shape("🏴\u{E0067}"));
    // A joiner between two letters or two ideographs joins nothing.
    assert!(!clusters::may_shape("a\u{200D}a 国\u{200D}国"));
    // Without an engine (no FrogLight here), as it is.
    assert_eq!(clusters::shaped("C:/Windows/Fonts/seguiemj.ttf", "👏🏾"), "👏🏾");
    assert_eq!(clusters::advance("C:/Windows/Fonts/seguiemj.ttf", 0x100000, 16.0), None);
}
