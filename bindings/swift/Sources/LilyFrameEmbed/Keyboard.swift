import AppKit
import Carbon.HIToolbox

/// What the input method answered to a key.
struct Keystroke {
    /// What the key types.
    var text = ""
    /// The key is a command, an arrow or Enter for instance: the page knows what to do with it.
    var isCommand = false
    /// The key went into a composition.
    var isComposed = false
}

// Keys go to the page by their place, with the text they type; AppKit's input methods are asked first what that text is.
extension LilyFrameView {
    public override func keyDown(with event: NSEvent) {
        let shortcut = !event.modifierFlags.isDisjoint(with: [.command, .control])
        if shortcut, marked.isEmpty {
            // (Command gives a letter even on a keyboard that has none, a Cyrillic one for instance; Control does not.)
            let letter = event.modifierFlags.contains(.command) ? event.characters : event.charactersIgnoringModifiers
            if event.modifierFlags.contains(.command), letter?.lowercased() == "v" { offerClipboard() }
            press(event, text: letter)
            return
        }
        keystroke = Keystroke()
        let isTaken = inputContext?.handleEvent(event) ?? false
        let answer = keystroke ?? Keystroke()
        keystroke = nil
        if answer.isComposed { return }
        if answer.isCommand || !answer.text.isEmpty {
            press(event, text: answer.text)
        } else if !isTaken {
            press(event, text: event.characters)
        }
    }

    private func press(_ event: NSEvent, text: String?) {
        let (code, modifiers) = (keyCode(event.keyCode), LilyFrame.Modifiers(event.modifierFlags))
        try? page.key(event.isARepeat ? .repeat : .down, code, modifiers: modifiers, text: text)
        // (macOS does not tell when a key is let go while Command is held.)
        if modifiers.contains(.command) { try? page.key(.up, code, modifiers: modifiers) }
    }

    public override func keyUp(with event: NSEvent) {
        try? page.key(.up, keyCode(event.keyCode), modifiers: .init(event.modifierFlags))
    }

    public override func flagsChanged(with event: NSEvent) {
        guard let bit = modifierBits[Int(event.keyCode)] else { return }
        let isDown = event.modifierFlags.rawValue & bit != 0
        try? page.key(isDown ? .down : .up, keyCode(event.keyCode), modifiers: .init(event.modifierFlags))
    }

    // MARK: The Edit menu's commands

    @objc public func cut(_ sender: Any?) { shortcut("x") }
    @objc public func copy(_ sender: Any?) { shortcut("c") }
    @objc public func paste(_ sender: Any?) {
        offerClipboard()
        shortcut("v")
    }
    @objc public func undo(_ sender: Any?) { shortcut("z") }
    @objc public func redo(_ sender: Any?) { shortcut("z", [.command, .shift]) }
    public override func selectAll(_ sender: Any?) { shortcut("a") }

    private func shortcut(_ letter: String, _ modifiers: LilyFrame.Modifiers = .command) {
        let code = "Key\(letter.uppercased())"
        try? page.key(.down, code, modifiers: modifiers, text: letter)
        try? page.key(.up, code, modifiers: modifiers)
    }

    private func offerClipboard() {
        try? page.offerClipboard(pasteboard.string(forType: .string) ?? "")
    }
}

// MARK: - Input methods

extension LilyFrameView: NSTextInputClient {
    /// Nil where nothing is typed: letters are then the page's shortcuts, not an input method's.
    public override var inputContext: NSTextInputContext? { caret == nil ? nil : super.inputContext }

    func moveCaret(to place: CGRect?) {
        let changes = (caret == nil) != (place == nil)
        if place == nil { endComposition() }
        caret = place
        // (AppKit asks for the input context again only when its windows are updated.)
        if changes { NSApplication.shared.updateWindows() }
        inputContext?.invalidateCharacterCoordinates()
    }

    /// The text composed so far stays, as typed.
    func endComposition() {
        guard !marked.isEmpty else { return }
        inputContext?.discardMarkedText()
        unmarkText()
    }

    public func insertText(_ string: Any, replacementRange: NSRange) {
        let text = plain(string)
        let isComposed = !marked.isEmpty
        marked = ""
        if !isComposed { erase(replacementRange) }
        if keystroke != nil, !isComposed, replacementRange.length == 0 {
            keystroke?.text += text
        } else {
            keystroke?.isComposed = true
            try? page.insert(text)
        }
    }

    public func setMarkedText(_ string: Any, selectedRange: NSRange, replacementRange: NSRange) {
        if marked.isEmpty { erase(replacementRange) }
        marked = plain(string)
        keystroke?.isComposed = true
        try? page.compose(marked, selected: selectedRange)
    }

    public func unmarkText() {
        guard !marked.isEmpty else { return }
        try? page.insert(marked)
        marked = ""
    }

    public override func doCommand(by selector: Selector) { keystroke?.isCommand = true }

    public func hasMarkedText() -> Bool { !marked.isEmpty }

    // The library does not tell a field's text: the caret is said to be behind one character, which is as far as the menu of
    // accents shown for a key held down asks to replace.

    public func selectedRange() -> NSRange { NSRange(location: 1 + marked.utf16.count, length: 0) }

    public func markedRange() -> NSRange {
        marked.isEmpty ? NSRange(location: NSNotFound, length: 0) : NSRange(location: 1, length: marked.utf16.count)
    }

    private func erase(_ range: NSRange) {
        guard range.location != NSNotFound else { return }
        for _ in 0..<min(range.length, 1) {
            try? page.key(.down, "Backspace")
            try? page.key(.up, "Backspace")
        }
    }

    private func plain(_ string: Any) -> String {
        (string as? NSAttributedString)?.string ?? string as? String ?? ""
    }

    public func firstRect(forCharacterRange range: NSRange, actualRange: NSRangePointer?) -> NSRect {
        guard let window, let caret else { return .zero }
        return window.convertToScreen(convert(caret, to: nil))
    }

    public func attributedSubstring(forProposedRange range: NSRange, actualRange: NSRangePointer?) -> NSAttributedString? { nil }
    public func validAttributesForMarkedText() -> [NSAttributedString.Key] { [] }
    public func characterIndex(for point: NSPoint) -> Int { NSNotFound }
}

// MARK: - The keys' places

/// A key's `KeyboardEvent.code` name, "" for one that has none.
private func keyCode(_ code: UInt16) -> String {
    var code = Int(code)
    // On a European Mac keyboard the key left of 1 and the one right of the left Shift have each other's numbers.
    let isEuropean = KBGetLayoutType(Int16(LMGetKbdType())) == PhysicalKeyboardLayoutType(kKeyboardISO)
    if isEuropean, code == kVK_ISO_Section || code == kVK_ANSI_Grave {
        code = code == kVK_ANSI_Grave ? kVK_ISO_Section : kVK_ANSI_Grave
    }
    return codes[code] ?? ""
}

private let codes: [Int: String] = [
    kVK_ANSI_A: "KeyA", kVK_ANSI_B: "KeyB", kVK_ANSI_C: "KeyC", kVK_ANSI_D: "KeyD", kVK_ANSI_E: "KeyE", kVK_ANSI_F: "KeyF",
    kVK_ANSI_G: "KeyG", kVK_ANSI_H: "KeyH", kVK_ANSI_I: "KeyI", kVK_ANSI_J: "KeyJ", kVK_ANSI_K: "KeyK", kVK_ANSI_L: "KeyL",
    kVK_ANSI_M: "KeyM", kVK_ANSI_N: "KeyN", kVK_ANSI_O: "KeyO", kVK_ANSI_P: "KeyP", kVK_ANSI_Q: "KeyQ", kVK_ANSI_R: "KeyR",
    kVK_ANSI_S: "KeyS", kVK_ANSI_T: "KeyT", kVK_ANSI_U: "KeyU", kVK_ANSI_V: "KeyV", kVK_ANSI_W: "KeyW", kVK_ANSI_X: "KeyX",
    kVK_ANSI_Y: "KeyY", kVK_ANSI_Z: "KeyZ",
    kVK_ANSI_0: "Digit0", kVK_ANSI_1: "Digit1", kVK_ANSI_2: "Digit2", kVK_ANSI_3: "Digit3", kVK_ANSI_4: "Digit4",
    kVK_ANSI_5: "Digit5", kVK_ANSI_6: "Digit6", kVK_ANSI_7: "Digit7", kVK_ANSI_8: "Digit8", kVK_ANSI_9: "Digit9",
    kVK_ANSI_Grave: "Backquote", kVK_ANSI_Minus: "Minus", kVK_ANSI_Equal: "Equal", kVK_ANSI_LeftBracket: "BracketLeft",
    kVK_ANSI_RightBracket: "BracketRight", kVK_ANSI_Backslash: "Backslash", kVK_ANSI_Semicolon: "Semicolon",
    kVK_ANSI_Quote: "Quote", kVK_ANSI_Comma: "Comma", kVK_ANSI_Period: "Period", kVK_ANSI_Slash: "Slash",
    kVK_ISO_Section: "IntlBackslash", kVK_JIS_Yen: "IntlYen", kVK_JIS_Underscore: "IntlRo", kVK_JIS_KeypadComma: "NumpadComma",
    kVK_JIS_Eisu: "Lang2", kVK_JIS_Kana: "Lang1",
    kVK_Return: "Enter", kVK_Tab: "Tab", kVK_Space: "Space", kVK_Delete: "Backspace", kVK_Escape: "Escape",
    kVK_ForwardDelete: "Delete", kVK_Help: "Insert", kVK_Home: "Home", kVK_End: "End", kVK_PageUp: "PageUp",
    kVK_PageDown: "PageDown", kVK_LeftArrow: "ArrowLeft", kVK_RightArrow: "ArrowRight", kVK_DownArrow: "ArrowDown",
    kVK_UpArrow: "ArrowUp", 0x6E: "ContextMenu",
    kVK_Shift: "ShiftLeft", kVK_RightShift: "ShiftRight", kVK_Control: "ControlLeft", kVK_RightControl: "ControlRight",
    kVK_Option: "AltLeft", kVK_RightOption: "AltRight", kVK_Command: "MetaLeft", kVK_RightCommand: "MetaRight",
    kVK_CapsLock: "CapsLock",
    kVK_ANSI_Keypad0: "Numpad0", kVK_ANSI_Keypad1: "Numpad1", kVK_ANSI_Keypad2: "Numpad2", kVK_ANSI_Keypad3: "Numpad3",
    kVK_ANSI_Keypad4: "Numpad4", kVK_ANSI_Keypad5: "Numpad5", kVK_ANSI_Keypad6: "Numpad6", kVK_ANSI_Keypad7: "Numpad7",
    kVK_ANSI_Keypad8: "Numpad8", kVK_ANSI_Keypad9: "Numpad9", kVK_ANSI_KeypadDecimal: "NumpadDecimal",
    kVK_ANSI_KeypadMultiply: "NumpadMultiply", kVK_ANSI_KeypadPlus: "NumpadAdd", kVK_ANSI_KeypadClear: "NumLock",
    kVK_ANSI_KeypadDivide: "NumpadDivide", kVK_ANSI_KeypadEnter: "NumpadEnter", kVK_ANSI_KeypadMinus: "NumpadSubtract",
    kVK_ANSI_KeypadEquals: "NumpadEqual",
    kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6", kVK_F7: "F7", kVK_F8: "F8",
    kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12", kVK_F13: "F13", kVK_F14: "F14", kVK_F15: "F15",
    kVK_F16: "F16", kVK_F17: "F17", kVK_F18: "F18", kVK_F19: "F19", kVK_F20: "F20",
]

/// Which bit of an event's flags says that a modifier key is down: one each for the left and the right (IOLLEvent.h).
private let modifierBits: [Int: UInt] = [
    kVK_Control: 0x1, kVK_Shift: 0x2, kVK_RightShift: 0x4, kVK_Command: 0x8, kVK_RightCommand: 0x10, kVK_Option: 0x20,
    kVK_RightOption: 0x40, kVK_RightControl: 0x2000, kVK_CapsLock: NSEvent.ModifierFlags.capsLock.rawValue,
]
