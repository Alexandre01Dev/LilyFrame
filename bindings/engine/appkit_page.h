/*
 * appkit_page.h: the mouse, the keys, the text and the cursor of a LilyFrame page that covers a part of an NSView. To copy as
 * it is, with lilyframe_load.h, which is included before it. Objective-C++, macOS 10.15; included by one file.
 *
 * The engine's view inherits from PageView. It gives `_page`, and `_pageLeft` and `_pageTop`, where the page is in the view.
 * It has the rest of the pointer by scenePointer:at:, and hands to pageSaid:text: what lfe_view_poll gives.
 *
 * The pointer is the page's where it shows something, and the engine's elsewhere. A button that went down on one side keeps
 * the pointer there until it is let go. The keyboard goes where the last press went.
 */
#import <AppKit/AppKit.h>

#include <algorithm>
#include <cmath>

/* Points from the top left corner: CSS pixels. */
@interface PageView : NSView <NSTextInputClient> {
  @protected
    lfe_view _page; /* 0: none, everything is the engine's */
    CGFloat _pageLeft, _pageTop;

    uint32_t _held, _elsewhere; /* the buttons that went down on the page, and on the rest */
    BOOL _hovered, _keyboard;
    NSCursor *_cursor;
    NSRect _caret; /* in the page; empty: nothing is being typed in */

  @private
    NSString *_marked, *_typed; /* what an input method composes; what the key being pressed types */
    BOOL _keying;
    id _monitor;
}

/* For the engine to override: LFE_POINTER_DOWN, _MOVE or _UP, not the page's. */
- (void)scenePointer:(uint32_t)kind at:(NSPoint)p;

/* YES: what the page said was for its view. */
- (BOOL)pageSaid:(const lfe_event &)e text:(const char *)text;

/* The page has the keyboard, or the engine has it back. */
- (void)giveKeyboard:(BOOL)toPage;

/* The page has ended: the engine goes on without it. */
- (void)forgetPage;

- (BOOL)dark;
@end

static uint32_t mods_of(NSEventModifierFlags flags) {
    return (flags & NSEventModifierFlagShift ? LFE_MOD_SHIFT : 0) | (flags & NSEventModifierFlagControl ? LFE_MOD_CONTROL : 0) |
           (flags & NSEventModifierFlagOption ? LFE_MOD_ALT : 0) | (flags & NSEventModifierFlagCommand ? LFE_MOD_SUPER : 0);
}

/* KeyboardEvent.code's names in the order of the Mac's key codes: the keys by their places. */
static const char *const KEYS[128] = {
    "KeyA", "KeyS", "KeyD", "KeyF", "KeyH", "KeyG", "KeyZ", "KeyX", "KeyC", "KeyV", "IntlBackslash", "KeyB", "KeyQ", "KeyW",
    "KeyE", "KeyR", "KeyY", "KeyT", "Digit1", "Digit2", "Digit3", "Digit4", "Digit6", "Digit5", "Equal", "Digit9", "Digit7",
    "Minus", "Digit8", "Digit0", "BracketRight", "KeyO", "KeyU", "BracketLeft", "KeyI", "KeyP", "Enter", "KeyL", "KeyJ",
    "Quote", "KeyK", "Semicolon", "Backslash", "Comma", "Slash", "KeyN", "KeyM", "Period", "Tab", "Space", "Backquote",
    "Backspace", "", "Escape", "MetaRight", "MetaLeft", "ShiftLeft", "CapsLock", "AltLeft", "ControlLeft", "ShiftRight",
    "AltRight", "ControlRight", "", "F17", "NumpadDecimal", "", "NumpadMultiply", "", "NumpadAdd", "", "NumLock", "", "", "",
    "NumpadDivide", "NumpadEnter", "", "NumpadSubtract", "F18", "F19", "NumpadEqual", "Numpad0", "Numpad1", "Numpad2",
    "Numpad3", "Numpad4", "Numpad5", "Numpad6", "Numpad7", "F20", "Numpad8", "Numpad9", "IntlYen", "IntlRo", "NumpadComma",
    "F5", "F6", "F7", "F3", "F8", "F9", "", "F11", "", "F13", "F16", "F14", "", "F10", "ContextMenu", "F12", "", "F15",
    "Insert", "Home", "PageUp", "Delete", "F4", "End", "F2", "PageDown", "F1", "ArrowLeft", "ArrowRight", "ArrowDown",
    "ArrowUp", "",
};

static uint32_t key_at(unsigned short code) { return code < 128 ? lfe.key_from_name(KEYS[code]) : 0; }

/* The cursors AppKit has for CSS's names; the arrow for the others. */
static NSCursor *cursor_named(NSString *css) {
    static NSDictionary<NSString *, NSCursor *> *const looks = @{
        @"pointer" : NSCursor.pointingHandCursor, @"text" : NSCursor.IBeamCursor,
        @"vertical-text" : NSCursor.IBeamCursorForVerticalLayout, @"crosshair" : NSCursor.crosshairCursor,
        @"grab" : NSCursor.openHandCursor, @"grabbing" : NSCursor.closedHandCursor, @"move" : NSCursor.openHandCursor,
        @"not-allowed" : NSCursor.operationNotAllowedCursor, @"no-drop" : NSCursor.operationNotAllowedCursor,
        @"ew-resize" : NSCursor.resizeLeftRightCursor, @"col-resize" : NSCursor.resizeLeftRightCursor,
        @"e-resize" : NSCursor.resizeLeftRightCursor, @"w-resize" : NSCursor.resizeLeftRightCursor,
        @"ns-resize" : NSCursor.resizeUpDownCursor, @"row-resize" : NSCursor.resizeUpDownCursor,
        @"n-resize" : NSCursor.resizeUpDownCursor, @"s-resize" : NSCursor.resizeUpDownCursor,
    };
    return looks[css] ?: NSCursor.arrowCursor;
}

static uint32_t bytes(NSString *text) { return (uint32_t)[text lengthOfBytesUsingEncoding:NSUTF8StringEncoding]; }

@implementation PageView

- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (void)scenePointer:(uint32_t)kind at:(NSPoint)p {}

- (void)forgetPage {
    if (_hovered) [NSCursor.arrowCursor set];
    _page = 0;
    _held = 0;
    _keyboard = _hovered = NO;
    _marked = nil;
    _cursor = nil;
    _caret = NSZeroRect;
}

- (BOOL)pageSaid:(const lfe_event &)e text:(const char *)text {
    switch (e.kind) {
    case LFE_EVENT_CURSOR:
        _cursor = cursor_named(@(text) ?: @"");
        if (_hovered) [_cursor set];
        return YES;
    case LFE_EVENT_CARET:
        _caret = e.value == 1 ? NSMakeRect(e.x, e.y, e.width, e.height) : NSZeroRect;
        [self.inputContext invalidateCharacterCoordinates];
        return YES;
    case LFE_EVENT_CLIPBOARD:
        [NSPasteboard.generalPasteboard clearContents];
        [NSPasteboard.generalPasteboard setString:@(text) ?: @"" forType:NSPasteboardTypeString];
        return YES;
    }
    return NO;
}

/* ---- The pointer. ---- */

- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    if (self.trackingAreas.count) return;
    const NSTrackingAreaOptions options =
        NSTrackingMouseMoved | NSTrackingMouseEnteredAndExited | NSTrackingActiveInKeyWindow | NSTrackingInVisibleRect;
    [self addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect options:options owner:self userInfo:nil]];
}

- (BOOL)pageShowsAt:(NSPoint)p {
    uint32_t alpha = 0;
    if (_page) LFE(view_alpha_at(_page, (float)(p.x - _pageLeft), (float)(p.y - _pageTop), &alpha));
    return alpha != 0;
}

- (void)giveKeyboard:(BOOL)toPage {
    if (_keyboard == toPage || !_page) return;
    if (_marked.length) {
        [self.inputContext discardMarkedText];
        [self unmarkText];
    }
    _keyboard = toPage;
    LFE(view_focus(_page, toPage));
}

- (void)pointer:(uint32_t)kind event:(NSEvent *)e {
    const NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    const uint32_t button = kind == LFE_POINTER_MOVE ? 0 : (uint32_t)e.buttonNumber; /* numbered as LFE_BUTTON_* */
    if (button > LFE_BUTTON_MIDDLE) return;
    const BOOL mine = _held || (!_elsewhere && [self pageShowsAt:p]);
    if (mine) {
        LFE(view_pointer(_page, kind, (float)(p.x - _pageLeft), (float)(p.y - _pageTop), button, mods_of(e.modifierFlags)));
    } else if (_hovered) {
        LFE(view_pointer(_page, LFE_POINTER_LEAVE, 0, 0, 0, 0));
    }
    /* Elsewhere the cursor is the engine's: it is only given back. */
    if (mine || _hovered) [mine && _cursor ? _cursor : NSCursor.arrowCursor set];
    _hovered = mine;
    if (kind == LFE_POINTER_DOWN) {
        (mine ? _held : _elsewhere) |= 1u << button;
        [self giveKeyboard:mine];
    } else if (kind == LFE_POINTER_UP) {
        _held &= ~(1u << button);
        _elsewhere &= ~(1u << button);
    }
    if (!mine) [self scenePointer:kind at:p];
}

- (void)mouseDown:(NSEvent *)e { [self pointer:LFE_POINTER_DOWN event:e]; }
- (void)mouseUp:(NSEvent *)e { [self pointer:LFE_POINTER_UP event:e]; }
- (void)mouseMoved:(NSEvent *)e { [self pointer:LFE_POINTER_MOVE event:e]; }
- (void)mouseDragged:(NSEvent *)e { [self pointer:LFE_POINTER_MOVE event:e]; }
- (void)rightMouseDown:(NSEvent *)e { [self pointer:LFE_POINTER_DOWN event:e]; }
- (void)rightMouseUp:(NSEvent *)e { [self pointer:LFE_POINTER_UP event:e]; }
- (void)rightMouseDragged:(NSEvent *)e { [self pointer:LFE_POINTER_MOVE event:e]; }
- (void)otherMouseDown:(NSEvent *)e { [self pointer:LFE_POINTER_DOWN event:e]; }
- (void)otherMouseUp:(NSEvent *)e { [self pointer:LFE_POINTER_UP event:e]; }
- (void)otherMouseDragged:(NSEvent *)e { [self pointer:LFE_POINTER_MOVE event:e]; }

- (void)mouseExited:(NSEvent *)e {
    if (_held) return;
    if (_hovered) LFE(view_pointer(_page, LFE_POINTER_LEAVE, 0, 0, 0, 0));
    _hovered = NO;
}

- (void)scrollWheel:(NSEvent *)e {
    const NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
    if (![self pageShowsAt:p]) return;
    /* AppKit's sign is the content's own move. A wheel's slow notch is told as less than one. */
    CGFloat dx = -e.scrollingDeltaX, dy = -e.scrollingDeltaY;
    const BOOL pixels = e.hasPreciseScrollingDeltas;
    if (!pixels) {
        dx = copysign(ceil(fabs(dx)), dx);
        dy = copysign(ceil(fabs(dy)), dy);
    }
    LFE(view_wheel(_page, (float)(p.x - _pageLeft), (float)(p.y - _pageTop), (float)dx, (float)dy,
                   pixels ? LFE_WHEEL_PIXELS : LFE_WHEEL_NOTCHES, mods_of(e.modifierFlags)));
}

/* ---- The keyboard. ---- */

- (void)sendText:(NSString *)text {
    if (_page && _keyboard) LFE(view_text(_page, text.UTF8String, bytes(text)));
}

/* The input method sees a key first: what it makes of it is the key's text, or a composition, which is no key's. */
- (void)keyDown:(NSEvent *)e {
    if (!_page || !_keyboard) return;
    const uint32_t mods = mods_of(e.modifierFlags);
    _typed = nil;
    if (mods & (LFE_MOD_CONTROL | LFE_MOD_SUPER)) {
        _typed = e.charactersIgnoringModifiers.lowercaseString;
        if (mods & LFE_MOD_SUPER && [_typed isEqualToString:@"v"]) {
            NSString *held = [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString] ?: @"";
            LFE(view_clipboard(_page, held.UTF8String, bytes(held)));
        }
    } else {
        const BOOL composing = self.hasMarkedText;
        _keying = YES;
        [self interpretKeyEvents:@[ e ]];
        _keying = NO;
        if (composing || self.hasMarkedText) return;
    }
    LFE(view_key(_page, e.isARepeat ? LFE_KEY_REPEAT : LFE_KEY_DOWN, key_at(e.keyCode), mods, _typed.UTF8String));
}

- (void)keyUp:(NSEvent *)e {
    if (_page && _keyboard) LFE(view_key(_page, LFE_KEY_UP, key_at(e.keyCode), mods_of(e.modifierFlags), nullptr));
}

/* Shift, Control, Option and Command, each side its own bit; Caps Lock, down while it is lit. */
- (void)flagsChanged:(NSEvent *)e {
    static const struct {
        unsigned short code;
        NSUInteger bit;
    } sides[] = {{56, 0x2},  {60, 0x4}, {59, 0x1},  {62, 0x2000}, {58, 0x20},
                 {61, 0x40}, {55, 0x8}, {54, 0x10}, {57, NSEventModifierFlagCapsLock}};
    if (!_page || !_keyboard) return;
    for (const auto &side : sides) {
        if (side.code != e.keyCode) continue;
        const uint32_t action = e.modifierFlags & side.bit ? LFE_KEY_DOWN : LFE_KEY_UP;
        LFE(view_key(_page, action, key_at(e.keyCode), mods_of(e.modifierFlags), nullptr));
    }
}

/* NSTextInputClient: what is typed, and what an input method composes. */

- (void)insertText:(id)string replacementRange:(NSRange)range {
    NSString *text = [string isKindOfClass:NSAttributedString.class] ? [string string] : string;
    if (_keying && !self.hasMarkedText) _typed = [_typed ?: @"" stringByAppendingString:text];
    else [self sendText:text];
    _marked = nil;
}

- (void)setMarkedText:(id)string selectedRange:(NSRange)selected replacementRange:(NSRange)range {
    _marked = [string isKindOfClass:NSAttributedString.class] ? [string string] : [string copy];
    /* AppKit counts in UTF-16, the library in bytes, both between whole characters. */
    const NSUInteger from = std::min(selected.location, _marked.length), to = std::min(from + selected.length, _marked.length);
    const uint32_t start = bytes([_marked substringToIndex:from]), end = bytes([_marked substringToIndex:to]);
    if (_page && _keyboard) LFE(view_compose(_page, _marked.UTF8String, bytes(_marked), start, std::max(start, end)));
}

- (void)unmarkText {
    if (self.hasMarkedText) [self sendText:_marked];
    _marked = nil;
}

- (BOOL)hasMarkedText { return _marked.length > 0; }
- (NSRange)markedRange { return self.hasMarkedText ? NSMakeRange(0, _marked.length) : NSMakeRange(NSNotFound, 0); }
- (NSRange)selectedRange { return NSMakeRange(0, 0); }
- (NSArray<NSAttributedStringKey> *)validAttributesForMarkedText { return @[]; }
- (NSAttributedString *)attributedSubstringForProposedRange:(NSRange)range actualRange:(NSRangePointer)actual { return nil; }
- (NSUInteger)characterIndexForPoint:(NSPoint)point { return NSNotFound; }
- (void)doCommandBySelector:(SEL)selector { /* The page has the key itself. */ }

- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actual {
    const NSRect caret = NSOffsetRect(_caret, _pageLeft, _pageTop);
    return [self.window convertRectToScreen:[self convertRect:caret toView:nil]];
}

/* ---- The window. ---- */

- (BOOL)dark {
    NSArray *const looks = @[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ];
    return [[self.effectiveAppearance bestMatchFromAppearancesWithNames:looks] isEqualToString:NSAppearanceNameDarkAqua];
}

- (void)viewDidChangeEffectiveAppearance {
    if (_page) LFE(view_color_scheme(_page, self.dark ? LFE_SCHEME_DARK : LFE_SCHEME_LIGHT));
}

- (void)windowKey:(NSNotification *)n {
    if (_page) LFE(view_focus(_page, _keyboard && self.window.isKeyWindow));
}

/* Nothing of the window is seen: the page rests. */
- (void)windowSeen:(NSNotification *)n {
    if (_page) LFE(view_visible(_page, (self.window.occlusionState & NSWindowOcclusionStateVisible) != 0));
}

- (void)viewDidMoveToWindow {
    if (!self.window || _monitor) return;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(windowKey:) name:NSWindowDidBecomeKeyNotification object:self.window];
    [center addObserver:self selector:@selector(windowKey:) name:NSWindowDidResignKeyNotification object:self.window];
    [center addObserver:self selector:@selector(windowSeen:) name:NSWindowDidChangeOcclusionStateNotification object:self.window];
    /* AppKit keeps for itself the end of a key pressed with Command. */
    __weak PageView *view = self;
    _monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyUp handler:^(NSEvent *e) {
        if (e.modifierFlags & NSEventModifierFlagCommand) [view keyUp:e];
        return e;
    }];
}

- (void)dealloc {
    if (_monitor) [NSEvent removeMonitor:_monitor];
}

@end
