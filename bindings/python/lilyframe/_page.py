"""A page or a script of the program's own, bound to it: values, functions and styles, by their names."""

from __future__ import annotations

import collections
import concurrent.futures
import ctypes
import dataclasses
import enum
import json
import sys
import traceback
from ctypes import byref, c_char_p, c_uint32, c_uint64, c_void_p
from typing import Any, Callable, Deque, Dict, List, Mapping, Optional, Type, TypeVar

from . import Error, Event, EventKind, Status, View, _check, _name, _path, _PathLike, _Source, _views

__all__ = ["Page", "Script"]

_Self = TypeVar("_Self", bound="Page")
_FUNCTION = ctypes.CFUNCTYPE(None, c_void_p, c_char_p, c_char_p, c_uint32, c_void_p)


def _plain(value: Any) -> Any:
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        return {field.name: getattr(value, field.name) for field in dataclasses.fields(value)}
    if isinstance(value, enum.Enum):
        return value.name
    raise TypeError(f"{type(value).__name__} has no JSON: a page takes numbers, texts, lists, dicts and dataclasses")


def _json(value: Any) -> bytes:
    return json.dumps(value, default=_plain, ensure_ascii=False, allow_nan=False, separators=(",", ":")).encode("utf-8")


@_FUNCTION
def _answer(context: int, name: bytes, arguments: bytes, _length: int, reply: int) -> None:
    # One function for all views, as `_ring`: the page calls it on its own thread, and waits.
    page = _views.get(context)
    if not isinstance(page, Page):
        return
    lib = page._lib
    try:
        value = page._functions[name.decode()](*json.loads(arguments))
        if isinstance(value, concurrent.futures.Future):
            ask = c_uint32()
            _check(lib, lib.lfe_reply_later(reply, byref(ask)))
            value.add_done_callback(lambda done: page._answer_later(ask.value, done))
            return
        data = _json(value)
        _check(lib, lib.lfe_reply_json(reply, data, len(data)))
    except Exception as error:
        traceback.print_exc()
        lib.lfe_reply_error(reply, f"{type(error).__name__}: {error}".replace("\0", " ").encode("utf-8"))


class Page(View):
    """A page of the program's own: a .fletx file with its .moss styles, or an .html one.

        hud = lilyframe.Page.open("ui/hud.fletx", 480, 300)
        hud.set("health", 73)                               # a value of its `store`
        hud.on_change("health", print)                      # told when the page changes it
        hud.define("use", lambda item: bag.use(item))       # its `extern "app" fun use`
        hud.call("heal", 10)                                # its `export fun heal`
        hud.set_style("color.accent", "#0f0")               # a MOSS token
        while running:
            hud.update()                                    # its turn: functions and `on_change` are called from here
            for rect in hud.refresh(): ...                  # what changed in hud.picture

    Records are dicts or dataclasses, enums their names. A wrong name or type is an Error at the call. With `watch`, saving a
    file of the page's reloads it with its values; what a build says goes to stderr, with the file, the line and the column.
    """

    def __init__(self, width: int, height: int, scale: float = 1.0, *, watch: bool = False, **options: Any) -> None:
        self._functions: Dict[str, Callable[..., Any]] = {}
        self._listeners: Dict[str, List[Callable[[Any], object]]] = {}
        self._said: Deque[Event] = collections.deque(maxlen=4096)
        self._watch = watch
        super().__init__(width, height, scale, _flags=8 if watch else 0, **options)

    @classmethod
    def open(
        cls: Type[_Self], path: _PathLike, width: int = 800, height: int = 600, scale: float = 1.0, *, timeout: float = 60.0, **options: Any
    ) -> _Self:
        """The page of a file, or of a folder, loaded: built first when it is Froglet's and it changed. An Error says why not."""
        return cls._started(width, height, scale, options, timeout, lambda page: page.show(path))

    @classmethod
    def from_sources(
        cls: Type[_Self], sources: Mapping[str, str], width: int = 800, height: int = 600, scale: float = 1.0, *, timeout: float = 60.0, **options: Any
    ) -> _Self:
        """The same from texts: {"hud.fletx": "…", "hud.moss": "…"}, the page first."""
        return cls._started(width, height, scale, options, timeout, lambda page: page.show_sources(sources))

    @classmethod
    def _started(
        cls: Type[_Self], width: int, height: int, scale: float, options: Dict[str, Any], timeout: float, show: Callable[[_Self], None]
    ) -> _Self:
        page = cls(width, height, scale, **options)
        try:
            show(page)
            page.wait(timeout, idle=False)
        except BaseException:
            page.close()
            raise
        return page

    def show(self, path: _PathLike) -> None:
        """Shows another page in this one's place, at its next turns. Functions stay defined."""
        self._call("open", _path(path))

    def show_sources(self, sources: Mapping[str, str]) -> None:
        texts = [(_name(name), text.encode("utf-8")) for name, text in sources.items()]
        array = (_Source * len(texts))(*(_Source(name=name, text=text, length=len(text)) for name, text in texts))
        self._call("open_sources", array, len(texts))

    # Values.

    def set(self, name: str, value: Any) -> None:
        data = _json(value)
        self._call("set", _name(name), data, len(data))

    def get(self, name: str) -> Any:
        """The last value, the program's or the page's."""
        text = self._text("get", _name(name))
        if text is None:
            raise Error(Status.NOTHING, f"{name} has no value yet: the page has not started")
        return json.loads(text)

    def on_change(self, name: str, listener: Callable[[Any], object]) -> None:
        """Calls `listener(value)` when the page changes the value: from `update`, `wait` or `events`."""
        self._listeners.setdefault(name, []).append(listener)

    # Functions.

    def call(self, name: str, *arguments: Any, timeout: float = 10.0) -> Any:
        """Calls a function of the page's and gives its answer. (Not from a function the page is calling: `send`.)"""
        data, number = _json(arguments), c_uint32()
        self._call("call", _name(name), data, len(data), byref(number))
        self._ours()
        answer = self._text("result", number.value, min(max(int(timeout * 1000), 0), 0xFFFFFFFF))
        self._hear()
        return json.loads(answer or "null")

    def send(self, name: str, *arguments: Any) -> None:
        """Calls a function of the page's without waiting; a failure is told on its console."""
        data = _json(arguments)
        self._call("call", _name(name), data, len(data), None)

    def define(self, name: str, function: Optional[Callable[..., Any]]) -> None:
        """Gives the page a function by its name; None takes it back. It runs inside the page's turn. A concurrent.futures.Future
        it returns answers the page later."""
        if function is None:
            self._call("define", _name(name), _FUNCTION(), None)
            self._functions.pop(name, None)
        else:
            self._functions[name] = function
            self._call("define", _name(name), _answer, self._number)

    def _answer_later(self, ask: int, done: "concurrent.futures.Future[Any]") -> None:
        try:
            data, why = _json(done.result()), None
        except BaseException as error:
            data, why = b"", f"{type(error).__name__}: {error}".replace("\0", " ").encode("utf-8")
        self._lib.lfe_view_answer(self._handle, ask, data, len(data), why)

    # Styles, and what the page is.

    def set_style(self, name: str, value: str) -> None:
        """Changes a MOSS token ("color.accent") or a CSS custom property ("--accent"); "" gives it back its own value."""
        self._call("style", _name(name), _name(value))

    def describe(self) -> Any:
        """What a Froglet page shares: its values, functions and styles, with their types. None for another page."""
        text = self._text("describe")
        return None if text is None else json.loads(text)

    # Events, listened to in passing.

    def update(self) -> Optional[float]:
        seconds = super().update()
        self._hear()
        return seconds

    def wait(self, timeout: float = 10.0, *, idle: bool = True) -> None:
        try:
            super().wait(timeout, idle=idle)
        finally:
            self._hear()

    def events(self) -> List[Event]:
        self._hear()
        events = list(self._said)
        self._said.clear()
        return events

    def _hear(self) -> None:
        for event in super().events():
            self._said.append(event)
            if event.kind == EventKind.VALUE:
                name, _, text = event.text.partition("=")
                for listener in list(self._listeners.get(name, ())):
                    listener(json.loads(text))
            elif self._watch and event.kind == EventKind.LOAD_FAILED:
                print(event.text, file=sys.stderr)
            elif self._watch and event.kind == EventKind.DIAGNOSTIC:
                said = event.json()
                print("{file}:{line}:{column}: {code} {message}".format(**{**dict.fromkeys(("file", "line", "column", "code", "message"), ""), **said}), file=sys.stderr)

    def _text(self, function: str, *arguments: Any) -> Optional[str]:
        """A text the library writes in a buffer. None: there is none."""
        size, length = 1024, c_uint32()
        while True:
            buffer = ctypes.create_string_buffer(size)
            status = getattr(self._lib, "lfe_view_" + function)(self._handle, *arguments, buffer, size, byref(length))
            if status == Status.BUFFER_TOO_SMALL and length.value >= size:
                size = length.value + 1
                continue
            return ctypes.string_at(buffer, length.value).decode("utf-8") if _check(self._lib, status) else None


class Script(Page):
    """A Froglet script without a page (.flet): rules, tools, mods. What a Page has, but no picture.

        rules = lilyframe.Script.open("mods/rules.flet")
        rules.define("random", lambda most: random.randrange(most))
        hit = rules.call("strike", 10, 3)
    """

    def __init__(self, width: int = 1, height: int = 1, scale: float = 1.0, **options: Any) -> None:
        super().__init__(1, 1, 1.0, **options)
