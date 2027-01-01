"""LilyFrame pages in a Python program: a .fletx page with its .moss styles, or HTML, CSS and JavaScript, laid out, run and
drawn by the lilyframe_embed library.

    with lilyframe.Page.open("ui/hud.fletx", 480, 300) as hud:
        hud.set("health", 73)                       # a value the page and the program share
        while running:
            hud.update()                            # the page's turn, on this thread
            for rect in hud.refresh(): ...          # what changed in hud.picture

`Page` is a page of the program's own, bound to it; `Script`, Froglet without a page; `View`, any page, not trusted.

The C interface behind it, and all it promises, is native/lilyframe-embed/include/lilyframe_embed.h.
"""

from __future__ import annotations

import atexit
import contextlib
import ctypes
import enum
import itertools
import json
import os
import sys
import threading
import warnings
import weakref
from ctypes import POINTER, Structure, byref, c_char_p, c_double, c_float, c_int32, c_uint8, c_uint32, c_uint64, c_void_p
from typing import Any, Callable, Iterator, List, NamedTuple, Optional, Union

__all__ = [
    "Action", "Button", "Error", "Event", "EventKind", "Format", "Go", "Grant", "Mod", "Page", "Picture", "Pointer", "Rect",
    "Script", "Status", "View", "init",
]  # fmt: skip

_ABI = 1
_MOST_EVENTS = 4096
_PathLike = Union[str, "os.PathLike[str]"]


class Status(enum.IntEnum):
    """What a call answers, in `Error.status`."""

    OK = 0
    INVALID_ARGUMENT = 1
    BUFFER_TOO_SMALL = 2
    NOTHING = 3
    TIMEOUT = 4
    INVALID_VIEW = 5
    UNSUPPORTED = 6
    LOAD_FAILED = 7
    PANIC = 8
    TOO_MANY = 9
    ABI_MISMATCH = 10
    ALREADY_SET = 11
    WRONG_THREAD = 12
    BUSY = 13
    CALL_FAILED = 14


class EventKind(enum.IntEnum):
    """What the page says; lilyframe_embed.h tells what each event carries."""

    FRAME = 1
    LOADED = 2
    LOAD_FAILED = 3
    TITLE = 4
    CURSOR = 5
    MESSAGE = 6
    NAVIGATE = 7
    OPEN = 8
    CLIPBOARD = 9
    CARET = 10
    CONSOLE = 11
    DEAD = 12
    VALUE = 13
    CALL = 14
    RETURN = 15
    DIAGNOSTIC = 16
    ADDRESS = 17


class Format(enum.IntEnum):
    """The order of a pixel's four bytes. Both are premultiplied by alpha."""

    BGRA = 0
    RGBA = 1


class Grant(enum.IntFlag):
    """What a page may reach beyond its own folder."""

    NETWORK = 1
    CLIPBOARD_WRITE = 2
    STORAGE = 4
    NATIVE_LOGIC = 8


class Mod(enum.IntFlag):
    """The modifier keys held. SUPER is Command on a Mac, the Windows key elsewhere."""

    SHIFT = 1
    CONTROL = 2
    ALT = 4
    SUPER = 8


class Pointer(enum.IntEnum):
    MOVE = 1
    DOWN = 2
    UP = 3
    LEAVE = 4


class Button(enum.IntEnum):
    LEFT = 0
    RIGHT = 1
    MIDDLE = 2


class Action(enum.IntEnum):
    """What happens to a key."""

    UP = 0
    DOWN = 1
    REPEAT = 2


class Go(enum.IntEnum):
    """The user's buttons over a page of the web, for `Page.go`."""

    BACK = 1
    FORWARD = 2
    RELOAD = 3
    STOP = 4

class Error(Exception):
    """A call the library refused, or that failed: `status` is one of Status."""

    def __init__(self, status: int, message: str) -> None:
        super().__init__(message)
        self.status = status


class Rect(NamedTuple):
    """A part of a picture, in its pixels."""

    x: int
    y: int
    width: int
    height: int


class Picture(NamedTuple):
    """The page as it was at the last `View.refresh`. numpy.frombuffer(pixels, "u1").reshape(height, width, 4) shares it."""

    pixels: memoryview
    width: int
    height: int
    stride: int
    scale: float

    def part(self, rect: Rect) -> bytes:
        """The pixels of a rectangle, its rows one after the other."""
        x, y, width, height = rect
        if width == self.width:
            return bytes(self.pixels[y * self.stride : (y + height) * self.stride])
        starts = range(y * self.stride + x * 4, (y + height) * self.stride, self.stride)
        return b"".join(self.pixels[start : start + width * 4] for start in starts)

    def save(self, path: _PathLike) -> None:
        """Keeps it in a PNG file. For the RGBA pixels of a view, not for BGRA ones (`Format.BGRA`)."""
        from ._png import png

        with open(path, "wb") as file:
            file.write(png(self))


class Event(NamedTuple):
    kind: int
    value: int
    x: float
    y: float
    width: float
    height: float
    text: str

    def json(self) -> Any:
        """What a MESSAGE carries. The page is not trusted: it is of any shape, or a ValueError (a number of 5000 digits)."""
        return json.loads(self.text)


# ---- The library. ----

_WAKE = ctypes.CFUNCTYPE(None, c_void_p, c_uint64)


class _LibraryOptions(Structure):
    _fields_ = [
        ("size", c_uint32), ("flags", c_uint32), ("scripts_library", c_char_p), ("data_folder", c_char_p),
        ("frog", c_char_p), ("page_host", c_char_p), ("reserved", c_void_p * 3),
    ]  # fmt: skip


class _ViewOptions(Structure):
    _fields_ = [
        ("size", c_uint32), ("flags", c_uint32), ("width", c_uint32), ("height", c_uint32), ("scale", c_float),
        ("format", c_uint32), ("grants", c_uint32), ("color_scheme", c_uint32), ("max_fps", c_uint32), ("draw_threads", c_uint32),
        ("wake", _WAKE), ("context", c_void_p), ("reserved", c_void_p * 4),
    ]  # fmt: skip


class _Rect(Structure):
    _fields_ = [("x", c_uint32), ("y", c_uint32), ("width", c_uint32), ("height", c_uint32)]


class _Frame(Structure):
    _fields_ = [
        ("size", c_uint32), ("kind", c_uint32), ("since", c_uint64), ("device", c_void_p), ("number", c_uint64),
        ("width", c_uint32), ("height", c_uint32), ("stride", c_uint32), ("format", c_uint32), ("scale", c_float),
        ("dirty_count", c_uint32), ("dirty", _Rect * 8), ("pixels", c_void_p), ("surface", c_void_p), ("token", c_uint64),
    ]  # fmt: skip


class _Event(Structure):
    _fields_ = [
        ("size", c_uint32), ("kind", c_uint32), ("value", c_int32), ("x", c_float), ("y", c_float), ("width", c_float),
        ("height", c_float), ("text_length", c_uint32),
    ]  # fmt: skip


class _Source(Structure):
    _fields_ = [("name", c_char_p), ("text", c_char_p), ("length", c_uint32), ("reserved", c_uint32)]


_FUNCTIONS = {
    "lfe_last_error": [c_char_p, c_uint32, POINTER(c_uint32)],
    "lfe_init": [c_uint32, POINTER(_LibraryOptions)],
    "lfe_key_from_name": [c_char_p],
    "lfe_view_create": [c_uint32, POINTER(_ViewOptions), POINTER(c_uint64)],
    "lfe_view_destroy": [c_uint64],
    "lfe_view_load_folder": [c_uint64, c_char_p, c_char_p],
    "lfe_view_load_file": [c_uint64, c_char_p],
    "lfe_view_load_html": [c_uint64, c_char_p, c_uint32],
    "lfe_view_update": [c_uint64, POINTER(c_double)],
    "lfe_view_resize": [c_uint64, c_uint32, c_uint32, c_float],
    "lfe_view_focus": [c_uint64, c_uint32],
    "lfe_view_visible": [c_uint64, c_uint32],
    "lfe_view_color_scheme": [c_uint64, c_uint32],
    "lfe_view_copy_pixels": [c_uint64, POINTER(_Frame), c_void_p, c_uint64],
    "lfe_view_alpha_at": [c_uint64, c_float, c_float, POINTER(c_uint32)],
    "lfe_view_poll": [c_uint64, POINTER(_Event), c_char_p, c_uint32],
    "lfe_view_wait": [c_uint64, c_uint32, c_uint32],
    "lfe_view_pointer": [c_uint64, c_uint32, c_float, c_float, c_uint32, c_uint32],
    "lfe_view_wheel": [c_uint64, c_float, c_float, c_float, c_float, c_uint32, c_uint32],
    "lfe_view_key": [c_uint64, c_uint32, c_uint32, c_uint32, c_char_p],
    "lfe_view_text": [c_uint64, c_char_p, c_uint32],
    "lfe_view_compose": [c_uint64, c_char_p, c_uint32, c_uint32, c_uint32],
    "lfe_view_clipboard": [c_uint64, c_char_p, c_uint32],
    "lfe_view_post": [c_uint64, c_char_p, c_uint32],
    "lfe_view_open": [c_uint64, c_char_p],
    "lfe_view_open_sources": [c_uint64, POINTER(_Source), c_uint32],
    "lfe_view_set": [c_uint64, c_char_p, c_char_p, c_uint32],
    "lfe_view_get": [c_uint64, c_char_p, c_char_p, c_uint32, POINTER(c_uint32)],
    "lfe_view_call": [c_uint64, c_char_p, c_char_p, c_uint32, POINTER(c_uint32)],
    "lfe_view_result": [c_uint64, c_uint32, c_uint32, c_char_p, c_uint32, POINTER(c_uint32)],
    "lfe_view_abandon": [c_uint64, c_uint32],
    "lfe_view_define": [c_uint64, c_char_p, c_void_p, c_void_p],
    "lfe_reply_json": [c_void_p, c_char_p, c_uint32],
    "lfe_reply_error": [c_void_p, c_char_p],
    "lfe_reply_later": [c_void_p, POINTER(c_uint32)],
    "lfe_view_answer": [c_uint64, c_uint32, c_char_p, c_uint32, c_char_p],
    "lfe_view_style": [c_uint64, c_char_p, c_char_p],
    "lfe_view_allow": [c_uint64, c_char_p, c_char_p, c_char_p],
    "lfe_view_run": [c_uint64, c_char_p, c_char_p, c_uint32, POINTER(c_uint32)],
    "lfe_view_go": [c_uint64, c_uint32],
    "lfe_view_describe": [c_uint64, c_char_p, c_uint32, POINTER(c_uint32)],
}

_lib: Optional[ctypes.CDLL] = None
_loading = threading.Lock()


def _library_file(given: Optional[_PathLike]) -> str:
    """The library's file. One that is named, by the program or by $LILYFRAME_EMBED, is that one or none."""
    name = {"darwin": "liblilyframe_embed.dylib", "win32": "lilyframe_embed.dll"}.get(sys.platform, "liblilyframe_embed.so")
    here = os.path.dirname(os.path.abspath(__file__))
    named = given or os.environ.get("LILYFRAME_EMBED")
    places = [named] if named else [os.path.join(here, name), os.path.join(here, "..", "..", "lib", name)]
    places = [os.path.abspath(place) for place in places]
    for place in places:
        if os.path.isfile(place):
            return place
    looked = "".join(f"\n  {place}" for place in places)
    raise FileNotFoundError(f"no LilyFrame library: give its path to lilyframe.init, or in $LILYFRAME_EMBED. Looked for:{looked}")


def _library(given: Optional[_PathLike] = None) -> ctypes.CDLL:
    global _lib
    with _loading:
        if _lib is None:
            # (CDLL, not PyDLL: a wake may need the interpreter while a call waits for that wake's end.)
            lib = ctypes.CDLL(_library_file(given))
            lib.lfe_abi_version.restype = c_uint32
            abi = lib.lfe_abi_version()
            if abi != _ABI:
                raise Error(Status.ABI_MISMATCH, f"this package is made for ABI {_ABI}, the library is ABI {abi}: {lib._name}")
            for name, arguments in _FUNCTIONS.items():
                # Older libraries of this ABI predate explicit result abandonment.
                if name == "lfe_view_abandon" and not hasattr(lib, name):
                    continue
                function = getattr(lib, name)
                function.argtypes, function.restype = arguments, c_uint32
            _lib = lib
        return _lib


def init(
    library: Optional[_PathLike] = None,
    scripts_library: Optional[_PathLike] = None,
    data_folder: Optional[_PathLike] = None,
    frog: Optional[_PathLike] = None,
    page_host: Optional[_PathLike] = None,
) -> None:
    """Optional, once, before the first view: where the two libraries are, where pages granted STORAGE keep it, Froglet's
    compiler, which builds the pages that changed ("" for none; else $LILYFRAME_FROG, or the PATH's), and the folder of the
    program that shows pages of the web (else `web`, beside the library)."""
    lib = _library(library)
    options = _LibraryOptions(size=ctypes.sizeof(_LibraryOptions))
    options.scripts_library = _path(scripts_library) if scripts_library is not None else None
    options.data_folder = _path(data_folder) if data_folder is not None else None
    options.frog = None if frog is None else _path(frog) if frog else b""
    options.page_host = _path(page_host) if page_host is not None else None
    _check(lib, lib.lfe_init(_ABI, byref(options)))


def _check(lib: ctypes.CDLL, status: int) -> bool:
    """Raises what failed. False when there was nothing to do or to take, which is no failure."""
    if status in (Status.OK, Status.NOTHING):
        return status == Status.OK
    raise Error(status, _last_error(lib))

def _last_error(lib: ctypes.CDLL) -> str:
    length = c_uint32()
    lib.lfe_last_error(None, 0, byref(length))
    sentence = ctypes.create_string_buffer(length.value + 1)
    lib.lfe_last_error(sentence, len(sentence), None)
    return sentence.value.decode("utf-8", "replace")


def _name(text: str) -> bytes:
    """A text the library reads up to its NUL."""
    if "\0" in text:
        raise ValueError(f"a NUL character in {text!r}")
    return text.encode("utf-8")


def _path(path: _PathLike) -> bytes:
    text = os.fsdecode(path)
    # (An address of the web goes as it is.)
    return _name(text if text.lower().startswith(("http://", "https://")) else os.path.abspath(text))


# ---- A view. ----

_views: "weakref.WeakValueDictionary[int, View]" = weakref.WeakValueDictionary()
_numbers = itertools.count(1)


@_WAKE
def _ring(context: int, _view: int) -> None:
    # One function for all views, which lives as long as this module: no view that is gone leaves the library a function
    # that is gone too. What `wake` raises stops here, told by sys.unraisablehook.
    view = _views.get(context)
    wake = None if view is None else view._wake
    if wake is not None:
        wake()


@atexit.register
def _end_all() -> None:
    # A page's thread that wakes an interpreter already ended would crash it.
    for view in list(_views.values()):
        with contextlib.suppress(Error):
            view.close()


class View:
    """A page and its picture. Use it in a `with`, or `close` it.

    The page runs inside `update` and `wait`, always from the same thread, which is also the one that closes it; with
    `threaded`, a thread of the library's runs it instead. Everything else may be called from any thread, and returns at once
    (`refresh` by one at a time: it writes in `picture`).

    `wake` is called, from any thread, when there is a reason to come back to the view: it may only tell the program's own loop
    (loop.call_soon_threadsafe, a queue, an Event), and is called once until the next `update` or `events`.
    """

    picture: Optional[Picture] = None
    _open = False
    # Whether the address of another page has to wait, and whether one does.
    _unread = _left = False

    def __init__(
        self,
        width: int,
        height: int,
        scale: float = 1.0,
        *,
        transparent: bool = False,
        scripts: bool = True,
        threaded: bool = False,
        grants: Grant = Grant(0),
        dark: bool = False,
        format: Format = Format.RGBA,
        max_fps: int = 0,
        draw_threads: int = 0,
        wake: Optional[Callable[[], object]] = None,
        _flags: int = 0,
    ) -> None:
        self._lib = _library()
        self._wake = wake
        self._threaded = threaded
        self._thread: Optional[int] = None
        self._since = 0
        self._hold(bytearray())
        self._number = number = next(_numbers)
        _views[number] = self
        options = _ViewOptions(
            size=ctypes.sizeof(_ViewOptions), flags=_flags | (1 if transparent else 0) | (0 if scripts else 2) | (4 if threaded else 0),
            width=width, height=height, scale=scale, format=format, grants=grants, color_scheme=int(dark), max_fps=max_fps,
            draw_threads=draw_threads, wake=_ring if wake else _WAKE(), context=number,
        )  # fmt: skip
        handle = c_uint64()
        self._call("create", _ABI, byref(options), byref(handle), view=False)
        self._handle = handle.value
        self._open = True

    def _call(self, name: str, *arguments: Any, view: bool = True) -> bool:
        function = getattr(self._lib, "lfe_view_" + name)
        return _check(self._lib, function(self._handle, *arguments) if view else function(*arguments))

    def close(self) -> None:
        """Ends the page. Closing twice is nothing; any other call on a closed view is an Error."""
        if self._open:
            self._call("destroy")
            self._open, self._wake = False, None

    @property
    def closed(self) -> bool:
        return not self._open

    def __enter__(self) -> View:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    def __del__(self) -> None:
        if not self._open:
            return
        warnings.warn(f"{self!r} was not closed", ResourceWarning, source=self)
        # The garbage collector runs on any thread, and a page ends on its own: from another it is left as it is.
        if self._threaded or self._thread in (None, threading.get_ident()):
            with contextlib.suppress(Error):
                self.close()

    # The page.

    def load_folder(self, folder: _PathLike, page: str = "index.html") -> None:
        """Shows a page of a site. It reads that folder and nothing above it. LOADED or LOAD_FAILED tells how it went,
        of the page asked for last."""
        self._call("load_folder", _path(folder), _name(page))

    def load_file(self, path: _PathLike) -> None:
        """Shows an HTML file, its folder being the site."""
        self._call("load_file", _path(path))

    def load_html(self, html: str) -> None:
        """Shows a page given as text, which has no folder."""
        data = html.encode("utf-8")
        self._call("load_html", data, len(data))

    def _ours(self) -> None:
        """The page runs on this thread from now on."""
        self._thread = self._thread or threading.get_ident()

    def update(self) -> Optional[float]:
        """The page's turn. Seconds until it wants the next one: 0.0 at once, None when only input or `wake` calls for it."""
        self._ours()
        seconds = c_double(-1)
        self._call("update", byref(seconds))
        return seconds.value if seconds.value >= 0 else None

    def wait(self, timeout: float = 10.0, *, idle: bool = True) -> None:
        """Waits until the page is loaded and drawn, with `idle` until nothing is about to change. For scripts and tests."""
        self._ours()
        self._call("wait", 2 if idle else 1, min(max(int(timeout * 1000), 0), 0xFFFFFFFF))

    def resize(self, width: int, height: int, scale: float = 1.0) -> None:
        self._call("resize", width, height, scale)

    def focus(self, focused: bool) -> None:
        self._call("focus", int(focused))

    def visible(self, visible: bool) -> None:
        self._call("visible", int(visible))

    def color_scheme(self, dark: bool) -> None:
        self._call("color_scheme", int(dark))

    def post(self, value: Any) -> None:
        """Gives a value to the page's `lilyframe.onmessage`."""
        data = json.dumps(value).encode("utf-8")
        self._call("post", data, len(data))

    def events(self) -> List[Event]:
        """What the page said since the last call, oldest first; at most 4096, so that no page keeps the program here."""
        return list(self._poll())

    def _poll(self) -> Iterator[Event]:
        """The events, each taken when it is asked for: what is said meanwhile is for the page of the last one taken."""
        event = _Event(size=ctypes.sizeof(_Event))
        buffer = ctypes.create_string_buffer(4096)
        left = _MOST_EVENTS
        while left:
            # (Without room, an event is seen and stays.)
            room = 0 if self._unread else len(buffer)
            status = self._lib.lfe_view_poll(self._handle, byref(event), buffer, room)
            if status == Status.BUFFER_TOO_SMALL and room == 0:
                if event.kind == EventKind.ADDRESS:
                    self._left = True
                    return
                room = len(buffer)
                status = self._lib.lfe_view_poll(self._handle, byref(event), buffer, room)
            if status == Status.BUFFER_TOO_SMALL and event.text_length >= room:
                buffer = ctypes.create_string_buffer(event.text_length + 1)
            elif _check(self._lib, status):
                text = ctypes.string_at(buffer, min(event.text_length, len(buffer) - 1)).decode("utf-8", "replace")
                # (A later library may know kinds this package does not.)
                kind = EventKind(event.kind) if event.kind in EventKind._value2member_map_ else event.kind
                left -= 1
                yield Event(kind, event.value, event.x, event.y, event.width, event.height, text)
                if not self._open:
                    # (Whoever heard it closed the view.)
                    return
            else:
                return

    # The picture.

    def _hold(self, buffer: bytearray) -> None:
        self._buffer = buffer
        self._address = (c_uint8 * len(buffer)).from_buffer(buffer) if buffer else None

    def refresh(self) -> List[Rect]:
        """Brings `picture` up to date. What changed in it: nothing, some rectangles, or all of it when its size did.

        The pixels stay at the same place in memory until the size changes: take `picture` again after a refresh that says so.
        """
        frame = _Frame()
        while True:
            frame.size, frame.since, frame.stride = ctypes.sizeof(_Frame), self._since, 0
            status = self._lib.lfe_view_copy_pixels(self._handle, byref(frame), self._address, len(self._buffer))
            size = frame.stride * frame.height
            if status != Status.BUFFER_TOO_SMALL or size <= len(self._buffer):
                break
            self._hold(bytearray(size))
            self._since = 0
        if not _check(self._lib, status):
            return []
        if size != len(self._buffer):
            self._hold(self._buffer[:size])
        self._since = frame.number
        self.picture = Picture(memoryview(self._buffer), frame.width, frame.height, frame.stride, frame.scale)
        return [Rect(r.x, r.y, r.width, r.height) for r in frame.dirty[: min(frame.dirty_count, len(frame.dirty))]]

    def alpha_at(self, x: float, y: float) -> int:
        """The opacity of the last picture at a point, 0 to 255: over a scene, the pointer is the page's where it is not 0."""
        alpha = c_uint32()
        self._call("alpha_at", x, y, byref(alpha))
        return alpha.value

    # Input. Places are CSS pixels from the view's top left corner.

    def pointer(self, kind: Pointer, x: float = 0, y: float = 0, button: Button = Button.LEFT, mods: Mod = Mod(0)) -> None:
        self._call("pointer", kind, x, y, button, mods)

    def wheel(self, x: float, y: float, dx: float, dy: float, *, pixels: bool = False, mods: Mod = Mod(0)) -> None:
        """Turns the wheel, by notches or by a trackpad's CSS pixels: positive towards the page's right and end."""
        self._call("wheel", x, y, dx, dy, int(pixels), mods)

    def key(self, action: Action, key: str, text: str = "", mods: Mod = Mod(0)) -> None:
        """A key by its place, as KeyboardEvent.code names it ("KeyA", "Enter"), or by the character on it. `text` is what it
        types; with Control or Command held, the key's letter. An unknown key is still told to the page, without a name."""
        number = self._lib.lfe_key_from_name(_name(key))
        self._call("key", action, number, mods, text.replace("\0", "").encode("utf-8"))

    def text(self, text: str) -> None:
        """Text typed, pasted or dictated without a key."""
        data = text.encode("utf-8")
        self._call("text", data, len(data))

    def compose(self, text: str, start: Optional[int] = None, end: Optional[int] = None) -> None:
        """An input method's text being composed, with its selection, in characters of it (its end by default). Then `text`."""
        data = text.encode("utf-8")
        first = len(text) if start is None else start
        last = first if end is None else end
        self._call("compose", data, len(data), *(len(text[:at].encode("utf-8")) for at in (first, last)))

    def clipboard(self, text: str) -> None:
        """What the next paste takes. Call it when the user asks to paste, before the key."""
        data = text.encode("utf-8")
        self._call("clipboard", data, len(data))


from ._page import Page, Script  # noqa: E402  (a View and more: after it)
