"""A LilyFrame page as a tkinter widget. Tk 8.6.11 or later; pure Python, no other package.

    page = lilyframe.tk.Page(root, "ui/hud.fletx", width=480, height=400)
    page.pack(fill="both", expand=True)
    page.view.set("health", 73)
"""

from __future__ import annotations

import sys
import threading
import time
import tkinter
from typing import Any, Callable, Optional

from . import Action, Button, Event, EventKind, Mod, Pointer
from . import Page as BoundPage
from . import _PathLike

_MAC, _WINDOWS = sys.platform == "darwin", sys.platform == "win32"

# Tk tells a key by what it types. On a Mac and on X11 its place is in the number the system has for it; Windows' number is that
# of a letter, which is the key's place on a US keyboard only.
_LETTERS = {
    True: "KeyA KeyS KeyD KeyF KeyH KeyG KeyZ KeyX KeyC KeyV IntlBackslash KeyB KeyQ KeyW KeyE KeyR KeyY KeyT "
    "Digit1 Digit2 Digit3 Digit4 Digit6 Digit5 Equal Digit9 Digit7 Minus Digit8 Digit0 BracketRight KeyO KeyU BracketLeft "
    "KeyI KeyP Enter KeyL KeyJ Quote KeyK Semicolon Backslash Comma Slash KeyN KeyM Period Tab Space Backquote",
    False: "Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace "
    "Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Enter "
    "ControlLeft KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Backquote "
    "ShiftLeft Backslash KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash",
}[_MAC]
_PLACES = {} if _WINDOWS else dict(enumerate(_LETTERS.split(), 0 if _MAC else 10))
if _MAC:
    _PLACES.update({65: "NumpadDecimal", 67: "NumpadMultiply", 69: "NumpadAdd", 75: "NumpadDivide", 78: "NumpadSubtract"})
    _PLACES.update({number: f"Numpad{digit}" for digit, number in enumerate((82, 83, 84, 85, 86, 87, 88, 89, 91, 92))})

_NAMES = {
    "Return": "Enter", "KP_Enter": "NumpadEnter", "BackSpace": "Backspace", "space": "Space", "Left": "ArrowLeft",
    "Right": "ArrowRight", "Up": "ArrowUp", "Down": "ArrowDown", "Prior": "PageUp", "Next": "PageDown",
    "Shift_L": "ShiftLeft", "Shift_R": "ShiftRight",
    "Control_L": "ControlLeft", "Control_R": "ControlRight", "Alt_L": "AltLeft", "Alt_R": "AltRight", "Meta_L": "MetaLeft",
    "Meta_R": "MetaRight", "Win_L": "MetaLeft", "Win_R": "MetaRight", "Caps_Lock": "CapsLock", "Num_Lock": "NumLock",
    "App": "ContextMenu", "Menu": "ContextMenu", "KP_Add": "NumpadAdd", "KP_Subtract": "NumpadSubtract",
    "KP_Multiply": "NumpadMultiply", "KP_Divide": "NumpadDivide", "KP_Decimal": "NumpadDecimal",
    **{f"KP_{n}": f"Numpad{n}" for n in range(10)},
}  # fmt: skip
if not _MAC and not _WINDOWS:
    _NAMES.update({"Super_L": "MetaLeft", "Super_R": "MetaRight"})

_ALT, _SUPER = (0x10, 0x8) if _MAC else (0x20000, 0) if _WINDOWS else (0x8, 0x40)
_COMMAND = Mod.SUPER if _MAC else Mod.CONTROL
# (A Mac's second button is the right one, until Tk 9.)
_BUTTONS = {1: Button.LEFT, 2: Button.MIDDLE, 3: Button.RIGHT}
if _MAC and tkinter.TkVersion < 9:
    _BUTTONS = {1: Button.LEFT, 2: Button.RIGHT, 3: Button.MIDDLE}

_CURSORS = {
    "none": "none", "pointer": "hand2", "text": "xterm", "vertical-text": "xterm", "wait": "watch", "progress": "watch",
    "help": "question_arrow", "crosshair": "crosshair", "cell": "plus", "move": "fleur", "all-scroll": "fleur", "grab": "hand1",
    "grabbing": "fleur",
    **dict.fromkeys(("col-resize", "ew-resize", "e-resize", "w-resize"), "sb_h_double_arrow"),
    **dict.fromkeys(("row-resize", "ns-resize", "n-resize", "s-resize"), "sb_v_double_arrow"),
}  # fmt: skip
if _MAC:
    # The names above are X11's drawings on a Mac too; these are the system's own. What it has none for is its arrow. (Never
    # Tk's names for the system's private ones: "movearrow" ends the program on macOS 27.)
    _CURSORS = {
        "none": "none", "pointer": "pointinghand", "text": "ibeam", "vertical-text": "ibeam", "crosshair": "crosshair",
        "cell": "crosshair", "grab": "openhand", "grabbing": "closedhand", "move": "openhand", "all-scroll": "openhand",
        "copy": "copyarrow", "context-menu": "contextualmenuarrow", "not-allowed": "notallowed", "no-drop": "notallowed",
        **dict.fromkeys(("col-resize", "ew-resize", "e-resize", "w-resize"), "resizeleftright"),
        **dict.fromkeys(("row-resize", "ns-resize", "n-resize", "s-resize"), "resizeupdown"),
    }  # fmt: skip

_REST = 0.1


def _mods(state: int) -> Mod:
    held = ((0x1, Mod.SHIFT), (0x4, Mod.CONTROL), (_ALT, Mod.ALT), (_SUPER, Mod.SUPER))
    return Mod(sum(mod for bit, mod in held if state & bit))


def _place(event: "tkinter.Event[Any]") -> str:
    """The key's name on the web; "" for text that comes without a key."""
    if _WINDOWS and 0x30 <= event.keycode <= 0x5A:
        return chr(event.keycode)
    number = event.keycode >> 24 if _MAC else event.keycode
    return _PLACES.get(number) or _NAMES.get(event.keysym) or ("" if event.keysym == "??" else event.keysym)


def _typed(event: "tkinter.Event[Any]", mods: Mod) -> str:
    """What the key types; a shortcut's letter, which Tk may give as a control character."""
    if mods & (Mod.CONTROL | Mod.SUPER) and not (event.char and event.char.isprintable()):
        return event.keysym if len(event.keysym) == 1 else ""
    return event.char


class Page(tkinter.Canvas):
    """A page that lives with its widget: `view` is its lilyframe.Page, for all that is not input, size or picture.

    `on_event` is given each lilyframe.Event, after the widget has done its part (cursor, clipboard, caret). `scale` is how many
    of the widget's pixels make a CSS pixel; the other options are lilyframe.Page's.

    On a Mac the page is drawn at the screen's own fineness, over all that Tk draws at its place: with `sharp` False, Tk draws
    it as one of its images, one pixel a point, and other widgets or the canvas' own items can be over it.
    """

    def __init__(
        self,
        master: Optional[tkinter.Misc] = None,
        path: Optional[_PathLike] = None,
        *,
        width: int = 800,
        height: int = 600,
        scale: float = 1.0,
        sharp: bool = True,
        on_event: Optional[Callable[[Event], object]] = None,
        **options: Any,
    ) -> None:
        super().__init__(master, width=width, height=height, highlightthickness=0, borderwidth=0, takefocus=True)
        self._on_event = on_event
        self._scale = scale
        self._density = 1.0
        self._sharp = sharp and _MAC
        self._layer: Any = None
        self._thread = threading.get_ident()
        self._timer: Optional[str] = None
        self._last = 0.0
        self._down: "set[str]" = set()
        self._marked: Optional[str] = None
        self._image: Any = tkinter.PhotoImage(master=self)
        self.create_image(0, 0, image=self._image, anchor="nw")
        self.view = BoundPage(self._css(width), self._css(height), scale, wake=self._wake, **options)
        self.view.focus(False)
        if path is not None:
            self.view.show(path)
        self._listen()
        self._plan(0)

    def _over(self) -> Any:
        """The page's own layer in the window, once there is a window; None where Tk draws the page."""
        if self._sharp and self._layer is None and self.winfo_ismapped():
            from . import _mac

            try:
                self._layer = _mac.Layer(self, self.view)
            except (AttributeError, OSError, RuntimeError):
                self._sharp = False
            else:
                self.delete("all")
                self._fit()
        return self._layer

    def _fit(self) -> None:
        if self._layer is not None:
            self._density = self._layer.density
        self.view.resize(self._css(self.winfo_width()), self._css(self.winfo_height()), self._scale * self._density)

    def _follow(self, _event: object = None) -> None:
        """The window moved, perhaps to another screen, or something in it did."""
        if self._layer is not None and not self.view.closed:
            if self._layer.density != self._density:
                self._fit()
            self._layer.place()

    def _css(self, side: int) -> int:
        return max(1, round(side / self._scale))

    # The page's turns.

    def _wake(self) -> None:
        # Tk is only called from its own thread: what a worker of the page's announces, from another, waits for the next look.
        if threading.get_ident() == self._thread:
            self._plan(0)

    def _plan(self, seconds: Optional[float]) -> None:
        self._unplan()
        if self.view.closed:
            return
        wait = max(_REST if seconds is None else min(seconds, _REST), self._last + 1 / 60 - time.monotonic())
        self._timer = self.after(max(1, round(wait * 1000)), self._step)

    def _unplan(self) -> None:
        if self._timer is not None:
            self.after_cancel(self._timer)
            self._timer = None

    def _step(self) -> None:
        self._timer = None
        self._last = time.monotonic()
        self._follow()
        try:
            seconds = self.view.update()
        finally:
            # (Also when the page has just died: it says why.)
            self._draw()
            for event in self.view.events():
                if self.view.closed:
                    break
                self._hear(event)
        self._plan(seconds)

    def _draw(self) -> None:
        layer = self._over()
        if layer is not None:
            layer.draw()
            return
        changed = self.view.refresh()
        picture = self.view.picture
        if not changed or picture is None:
            return
        if (self._image.width(), self._image.height()) != (picture.width, picture.height):
            self._image.configure(width=picture.width, height=picture.height)
        for rect in changed:
            # Binary PPM is the only form without compression that every Tk reads, and `put` writes only the part it is given.
            pixels = picture.part(rect)
            colours = bytearray(rect.width * rect.height * 3)
            for channel in range(3):
                colours[channel::3] = pixels[channel::4]
            self._image.put(b"P6 %d %d 255\n" % (rect.width, rect.height) + colours, to=(rect.x, rect.y))

    def _hear(self, event: Event) -> None:
        if event.kind == EventKind.CURSOR:
            self.configure(cursor=_CURSORS.get(event.text, ""))
        elif event.kind == EventKind.CLIPBOARD:
            self.clipboard_clear()
            self.clipboard_append(event.text)
        elif event.kind == EventKind.CARET and event.value:
            place = (round(value * self._scale) for value in (event.x, event.y, event.height))
            self.tk.call("tk", "caret", self, *(part for pair in zip(("-x", "-y", "-height"), place) for part in pair))
        if self._on_event is not None:
            self._on_event(event)

    # What the user does.

    def _listen(self) -> None:
        self.bind("<Configure>", lambda _: self._fit())
        around: Any = self
        while self._sharp and around is not self.winfo_toplevel():
            # (A tab that is hidden, a pane that is moved, tell nothing to what is in them.)
            around = around.master
            for change in ("<Configure>", "<Map>", "<Unmap>"):
                around.bind(change, self._follow, add="+")
        self.bind("<Map>", lambda _: self.view.visible(True))
        self.bind("<Unmap>", lambda _: self.view.visible(False))
        self.bind("<Destroy>", self._end)
        self.bind("<FocusIn>", lambda _: self.view.focus(True))
        self.bind("<FocusOut>", self._focus_out)
        self.bind("<Motion>", lambda e: self._pointer(Pointer.MOVE, e))
        self.bind("<Leave>", self._leave)
        self.bind("<ButtonPress>", self._press)
        self.bind("<ButtonRelease>", self._release)
        self.bind("<MouseWheel>", self._wheel)
        self.bind("<KeyPress>", self._key_down)
        self.bind("<KeyRelease>", self._key_up)
        # The shortcuts of this system for these three, which its menus send too.
        self.bind("<<Copy>>", lambda _: self._shortcut("c"))
        self.bind("<<Cut>>", lambda _: self._shortcut("x"))
        self.bind("<<Paste>>", self._paste)
        if _MAC:
            # An input method's text comes as keys between the first two, and is replaced by what comes after the third.
            self.bind("<<TkStartIMEMarkedText>>", lambda _: self._mark(""))
            self.bind("<<TkEndIMEMarkedText>>", self._marked_whole)
            self.bind("<<TkClearIMEMarkedText>>", lambda _: self.view.compose(""))
            if tkinter.TkVersion >= 9:
                self.bind("<TouchpadScroll>", self._trackpad)

    def _end(self, _event: "tkinter.Event[Any]") -> None:
        self._unplan()
        if self._layer is not None:
            self._layer.close()
            self._layer = None
        self.view.close()
        # (Tk's own thread frees its things: the garbage collector may find them on another, and Tk would end the program.)
        self._image = self._on_event = None

    def _pointer(self, kind: Pointer, event: "tkinter.Event[Any]", button: Button = Button.LEFT) -> None:
        self.view.pointer(kind, event.x / self._scale, event.y / self._scale, button, _mods(event.state))

    def _leave(self, event: "tkinter.Event[Any]") -> None:
        # (With a button held, the pointer is still the page's: a selection, a scroll bar.)
        if not event.state & 0x1F00:
            self._pointer(Pointer.LEAVE, event)

    def _press(self, event: "tkinter.Event[Any]") -> None:
        if event.num in _BUTTONS:
            self.focus_set()
            self._pointer(Pointer.DOWN, event, _BUTTONS[event.num])
        elif 4 <= event.num <= 7:
            # X11 has four buttons for a wheel.
            dx, dy = ((0, -1), (0, 1), (-1, 0), (1, 0))[event.num - 4]
            self.view.wheel(event.x / self._scale, event.y / self._scale, dx, dy, mods=_mods(event.state))

    def _release(self, event: "tkinter.Event[Any]") -> None:
        if event.num in _BUTTONS:
            self._pointer(Pointer.UP, event, _BUTTONS[event.num])

    def _wheel(self, event: "tkinter.Event[Any]") -> None:
        # Tk's turn is positive away from the user, in 120ths of a notch. On a Mac before Tk 9 it is in lines of 10 points, and
        # Shift only says that it goes to the side.
        x, y, mods = event.x / self._scale, event.y / self._scale, _mods(event.state)
        if _MAC and tkinter.TkVersion < 9:
            aside, turn = mods & Mod.SHIFT, -event.delta * 10
            self.view.wheel(x, y, turn if aside else 0, 0 if aside else turn, pixels=True, mods=mods & ~Mod.SHIFT)
        else:
            self.view.wheel(x, y, 0, -event.delta / 120, mods=mods)

    def _trackpad(self, event: "tkinter.Event[Any]") -> None:
        # Two signed numbers of 16 bits in one, in points.
        dx, dy = (((part & 0xFFFF) ^ 0x8000) - 0x8000 for part in (event.delta >> 16, event.delta))
        self.view.wheel(event.x / self._scale, event.y / self._scale, -dx, -dy, pixels=True, mods=_mods(event.state))

    def _focus_out(self, _event: "tkinter.Event[Any]") -> None:
        self._down.clear()
        self.view.focus(False)

    def _key_down(self, event: "tkinter.Event[Any]") -> Optional[str]:
        place, mods = _place(event), _mods(event.state)
        if self._marked is not None:
            self._marked += event.char
        elif not place:
            self.view.text(event.char)
        else:
            self.view.key(Action.REPEAT if place in self._down else Action.DOWN, place, _typed(event, mods), mods)
            # (A Mac tells no end of a key while Command is held.)
            if not mods & Mod.SUPER:
                self._down.add(place)
        # (Tk itself would go to the next widget with Tab.)
        return "break" if place == "Tab" else None

    def _key_up(self, event: "tkinter.Event[Any]") -> None:
        place = _place(event)
        self._down.discard(place)
        if place:
            self.view.key(Action.UP, place, mods=_mods(event.state))

    def _mark(self, text: Optional[str]) -> None:
        self._marked = text

    def _marked_whole(self, _event: "tkinter.Event[Any]") -> None:
        self.view.compose(self._marked or "")
        self._mark(None)

    def _shortcut(self, letter: str) -> None:
        for action in (Action.DOWN, Action.UP):
            self.view.key(action, letter, letter, _COMMAND)

    def _paste(self, _event: "tkinter.Event[Any]") -> None:
        try:
            self.view.clipboard(self.clipboard_get())
        except tkinter.TclError:
            self.view.clipboard("")
        self._shortcut("v")
