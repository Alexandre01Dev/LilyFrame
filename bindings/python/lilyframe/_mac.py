"""A page's picture in a Tk window of a Mac, at the screen's own fineness.

Tk draws one pixel a point, so a page drawn by Tk is blurred on a Retina screen. Here the page's own surface is a layer of the
window, over what Tk draws: nothing is copied. Only for lilyframe.tk, on Tk's thread.
"""

from __future__ import annotations

import ctypes
import tkinter
from ctypes import CFUNCTYPE, POINTER, Structure, byref, c_bool, c_char_p, c_double, c_uint32, c_uint64, c_void_p
from typing import Any, List, Optional, Tuple

from . import Status, View, _check, _Frame

_IOSURFACE = 1


class _Rect(Structure):
    _fields_ = [("x", c_double), ("y", c_double), ("width", c_double), ("height", c_double)]


_objc = ctypes.CDLL("/usr/lib/libobjc.dylib")
_objc.objc_getClass.restype = _objc.sel_registerName.restype = c_void_p
_objc.objc_getClass.argtypes = _objc.sel_registerName.argtypes = [c_char_p]


def _send(to: Any, message: str, *given: Tuple[Any, Any], answers: Any = c_void_p) -> Any:
    # objc_msgSend takes the types of the method it calls: each kind of call has its own prototype.
    call = CFUNCTYPE(answers, c_void_p, c_void_p, *(kind for kind, _ in given))(("objc_msgSend", _objc))
    return call(to, _objc.sel_registerName(message.encode()), *(value for _, value in given))


def _class(name: str) -> Any:
    return _objc.objc_getClass(name.encode())


def _window(widget: tkinter.Misc) -> Any:
    """The NSWindow of a widget, from the Tk that this interpreter has loaded; None when that Tk does not tell it."""
    process = ctypes.CDLL(None)
    process._dyld_get_image_name.restype = c_char_p
    for number in range(process._dyld_image_count()):
        path = process._dyld_get_image_name(number) or b""
        name = path.rsplit(b"/", 1)[-1].lower()
        if name == b"tk" or name.startswith((b"libtk", b"libtcl9tk")):
            tk = ctypes.PyDLL(path.decode())
            for asked in ("Tk_MacOSXGetNSWindowForDrawable", "TkMacOSXDrawable"):
                function = getattr(tk, asked, None)
                if function is not None:
                    function.restype, function.argtypes = c_void_p, [c_void_p]
                    return function(widget.winfo_id())
    return None


class Layer:
    """The page of `view` over `widget`. OSError, AttributeError or RuntimeError when this Tk has no window to give."""

    def __init__(self, widget: tkinter.Misc, view: View) -> None:
        self._widget = widget
        self._library = view._lib
        self._library.lfe_view_acquire.argtypes = [c_uint64, POINTER(_Frame)]
        self._library.lfe_view_release.argtypes = [c_uint64]
        self._library.lfe_view_acquire.restype = self._library.lfe_view_release.restype = c_uint32
        self._view = view
        self._held: List[_Frame] = []
        self._placed: Any = None
        self._window = _window(widget)
        content = _send(self._window, "contentView") if self._window else None
        under = _send(content, "layer") if content else None
        if not under:
            raise RuntimeError("this Tk has no layer to show a page in")
        self._layer: Any = _send(_send(_class("CALayer"), "alloc"), "init")
        # (The window outlives its widgets, but a `Toplevel` may end in any order.)
        _send(self._window, "retain")
        # While the window is resized, the picture before stays as it is, at the top left, until the next one is there.
        corner = _send(_class("NSString"), "stringWithUTF8String:", (c_char_p, b"topLeft"))
        _send(self._layer, "setContentsGravity:", (c_void_p, corner), answers=None)
        _send(self._layer, "setMasksToBounds:", (c_bool, True), answers=None)
        self._hidden(True)
        _send(under, "addSublayer:", (c_void_p, self._layer), answers=None)

    @property
    def density(self) -> float:
        """The screen's pixels for a point of the window."""
        return _send(self._window, "backingScaleFactor", answers=c_double) or 1.0

    @property
    def frame(self) -> Optional[_Frame]:
        """The picture on the screen."""
        return self._held[-1] if self._held else None

    def _hidden(self, hidden: bool) -> None:
        _send(self._layer, "setHidden:", (c_bool, hidden), answers=None)

    def place(self) -> None:
        """Follows the widget: where it is in its window, and which part of it the widgets around it let one see."""
        widget = self._widget
        top = widget.winfo_toplevel()
        left, above = top.winfo_rootx(), top.winfo_rooty()
        x, y, height = widget.winfo_rootx() - left, widget.winfo_rooty() - above, top.winfo_height()
        seen = [x, y, x + widget.winfo_width(), y + widget.winfo_height()]
        around: Any = widget
        while around is not top and around.master is not None:
            around = around.master
            x0, y0 = around.winfo_rootx() - left, around.winfo_rooty() - above
            seen[:2] = max(seen[0], x0), max(seen[1], y0)
            seen[2:] = min(seen[2], x0 + around.winfo_width()), min(seen[3], y0 + around.winfo_height())
        shown = bool(widget.winfo_viewable()) and seen[0] < seen[2] and seen[1] < seen[3] and self.frame is not None
        placed = (shown, x, y, height, *seen, self.frame and (self.frame.width, self.frame.height, self.frame.scale))
        if placed != self._placed:
            self._placed = placed
            self._change(None, shown, (x, y, height), seen)

    def _change(self, surface: Any, shown: bool = True, at: Any = None, seen: Any = None) -> None:
        # One transaction, without the fade that a layer gives to every change.
        transaction = _class("CATransaction")
        _send(transaction, "begin", answers=None)
        _send(transaction, "setDisableActions:", (c_bool, True), answers=None)
        if surface:
            _send(self._layer, "setContents:", (c_void_p, surface), answers=None)
        if at is not None:
            self._hidden(not shown)
        frame = self.frame
        if at is not None and shown and frame is not None:
            x, y, height = at
            # The window's own places go up from its bottom; a part of the picture is told in parts of one.
            place = _Rect(seen[0], height - seen[3], seen[2] - seen[0], seen[3] - seen[1])
            density = self.density
            wide, high = frame.width / density, frame.height / density
            part = _Rect((seen[0] - x) / wide, (seen[1] - y) / high, 1, 1)
            part.width, part.height = min(1 - part.x, place.width / wide), min(1 - part.y, place.height / high)
            _send(self._layer, "setFrame:", (_Rect, place), answers=None)
            _send(self._layer, "setContentsScale:", (c_double, density), answers=None)
            _send(self._layer, "setContentsRect:", (_Rect, part), answers=None)
        _send(transaction, "commit", answers=None)

    def draw(self) -> bool:
        """Shows the page's newest picture. False: it is on the screen already."""
        frame = _Frame()
        frame.size, frame.kind = ctypes.sizeof(_Frame), _IOSURFACE
        frame.since = self.frame.number if self.frame else 0
        if not _check(self._library, self._library.lfe_view_acquire(self._view._handle, byref(frame))):
            return False
        self._held.append(frame)
        self._change(frame.surface)
        self.place()
        # The screen may still be reading the picture before this one: only the one before that is given back.
        while len(self._held) > 2:
            self._give_back(self._held.pop(0))
        return True

    def _give_back(self, frame: _Frame) -> None:
        status = self._library.lfe_view_release(frame.token)
        assert status == Status.OK, status

    def close(self) -> None:
        if self._layer is None:
            return
        _send(self._layer, "removeFromSuperlayer", answers=None)
        _send(self._layer, "setContents:", (c_void_p, None), answers=None)
        _send(self._layer, "release", answers=None)
        _send(self._window, "release", answers=None)
        self._layer = None
        while self._held:
            self._give_back(self._held.pop())
