"""A page or a script of the program's own, bound to it: values, functions and styles, by their names."""

from __future__ import annotations

import collections
import concurrent.futures
import contextlib
import ctypes
import dataclasses
import enum
import ipaddress
import json
import socket
import sys
import threading
import traceback
import urllib.parse
from ctypes import byref, c_char_p, c_uint32, c_uint64, c_void_p
from typing import Any, Callable, Deque, Dict, Iterable, List, Mapping, Optional, Set, Tuple, Type, TypeVar

from . import Error, Event, EventKind, Go, Status, View, _check, _last_error, _name, _path, _PathLike, _Source, _views

__all__ = ["Page", "Script"]

_Self = TypeVar("_Self", bound="Page")
_FUNCTION = ctypes.CFUNCTYPE(None, c_void_p, c_char_p, c_char_p, c_uint32, c_void_p)
# What a page says that a program may answer.
_SAID = (EventKind.MESSAGE, EventKind.VALUE, EventKind.CALL, EventKind.RETURN)
# What a program that does not read is kept, about as the library keeps it: so many events, and characters of their texts.
_MOST_KEPT, _MOST_TEXT = 4096, 32 << 20
# What a site is given: functions, and the names of values.
_Given = Tuple[Dict[str, Callable[..., Any]], Set[str]]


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
    lib, called = page._lib, name.decode()
    try:
        value = page._functions[called](*json.loads(arguments))
        if isinstance(value, concurrent.futures.Future):
            ask = c_uint32()
            _check(lib, lib.lfe_reply_later(reply, byref(ask)))
            value.add_done_callback(lambda done: page._answer_later(ask.value, done))
            return
        data = _json(value)
        _check(lib, lib.lfe_reply_json(reply, data, len(data)))
    except Exception as error:
        traceback.print_exc()
        lib.lfe_reply_error(reply, _why(error))


def _why(error: BaseException) -> bytes:
    """What a page of the program's own is told; the library tells a site no more than that the function failed."""
    return f"{type(error).__name__}: {error}".replace("\0", " ").encode("utf-8")


def _site(address: str) -> str:
    """The site an address is of, written in one way: that of "HTTPS://Docs.example.com:443/a" is https://docs.example.com."""
    try:
        parts = urllib.parse.urlsplit(address)
        scheme, host, port = parts.scheme, (parts.hostname or "").rstrip("."), parts.port
        host = f"[{ipaddress.IPv6Address(host)}]" if ":" in host else host
    except ValueError:
        return address
    with contextlib.suppress(OSError):
        # (127.1 is 127.0.0.1.)
        host = socket.inet_ntoa(socket.inet_aton(host))
    return f"{scheme}://{host}" + ("" if port in (None, {"http": 80, "https": 443}.get(scheme)) else f":{port}")


def _is_given(event: Event, there: str, allowed: Mapping[str, _Given]) -> bool:
    """Whether what a page of the site `there` said is still for the program."""
    if not there or event.kind not in (EventKind.MESSAGE, EventKind.VALUE, EventKind.CALL):
        return True
    site = there
    if there not in allowed:
        # (Its own name counts, else the longest it is under.)
        under = (one for one in allowed if one.startswith("https://*.") and there.startswith("https://") and there.endswith(one[9:]))
        site = max(under, key=len, default="")
    if site not in allowed or event.kind == EventKind.MESSAGE:
        return site in allowed
    functions, values = allowed[site]
    return event.text.partition("=")[0] in (values if event.kind == EventKind.VALUE else functions)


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

    Or an address, "https://example.com": a page of the web, in a process of its own, which has nothing of the program's but
    what `allow` gives its site. Its address comes by EventKind.ADDRESS: show it. An Error of Status.UNSUPPORTED says what is
    missing where none is shown.

        page = lilyframe.Page(1280, 800)
        page.allow("https://docs.example.com", values=["theme"], open_sample=lambda name: editor.open(SAMPLES[name]))
        page.show("https://docs.example.com/start")         # there: lilyframe.app.open_sample("Ball"), lilyframe.values.theme

    Records are dicts or dataclasses, enums their names. A wrong name or type is an Error at the call. With `watch`, saving a
    file of the page's reloads it with its values; what a build says goes to stderr, with the file, the line and the column.
    """

    def __init__(self, width: int, height: int, scale: float = 1.0, *, watch: bool = False, **options: Any) -> None:
        self._functions: Dict[str, Callable[..., Any]] = {}
        self._listeners: Dict[str, List[Callable[[Any], object]]] = {}
        # What the page said and the program did not read yet, each with the site that said it: "" for a page of the program's.
        # Under a lock, with `_allowed`: one thread may read while another takes back what a site is given.
        self._said: Deque[Tuple[Event, str]] = collections.deque()
        self._text_said = 0
        self._lock = threading.RLock()
        self._there = ""
        self._allowed: Dict[str, _Given] = {}
        self._own: Set[str] = set()
        self._reads = False
        self._watch = watch
        super().__init__(width, height, scale, _flags=8 if watch else 0, **options)

    def close(self) -> None:
        super().close()
        # (What a function or a listener holds goes now, on this thread, and not when the garbage collector finds it on another.)
        self._functions, self._listeners, self._allowed = {}, {}, {}

    def _call(self, name: str, *arguments: Any, view: bool = True) -> bool:
        done = super()._call(name, *arguments, view=view)
        if name.startswith(("open", "load")):
            self._leave()
        return done

    def _leave(self) -> None:
        """Drops what a site said and nobody read yet: it would pass for the word of the page that comes."""
        self._keep(lambda event, there: not there or event.kind not in _SAID)

    def _keep(self, stays: Callable[[Event, str], bool]) -> None:
        with self._lock:
            kept = [said for said in self._said if stays(*said)]
            self._said.clear()
            self._said.extend(kept)
            self._text_said = sum(len(event.text) for event, _ in kept)
            self._unread = self._reads and any(event.kind in _SAID for event, _ in kept)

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
        return self._result(number.value, timeout)

    def _result(self, number: int, timeout: float) -> Any:
        self._ours()
        try:
            answer = self._text("result", number, min(max(int(timeout * 1000), 0), 0xFFFFFFFF))
        except Error as error:
            if error.status in (Status.TIMEOUT, Status.BUSY) and hasattr(self._lib, "lfe_view_abandon"):
                self._call("abandon", number)
            raise
        self._hear()
        return json.loads(answer or "null")

    def send(self, name: str, *arguments: Any) -> None:
        """Calls a function of the page's without waiting; a failure is told on its console."""
        data = _json(arguments)
        self._call("call", _name(name), data, len(data), None)

    def define(self, name: str, function: Optional[Callable[..., Any]]) -> None:
        """Gives the page a function by its name; None takes it back: once this returns, it neither runs nor is called again. It
        runs inside the page's turn. A concurrent.futures.Future it returns answers the page later."""
        if function is not None:
            self._one(name, function, [functions for functions, _ in list(self._allowed.values())])
        self._define(name, function)
        (self._own.discard if function is None else self._own.add)(name)

    def _one(self, name: str, function: Callable[..., Any], given: Iterable[Mapping[str, Callable[..., Any]]]) -> None:
        # (Else a site would get what is meant for another, or for the program's own page.)
        if any(others.get(name, function) != function for others in given):
            raise ValueError(f"{name} is another function already: a view has one of each name, for its own pages and for all sites")

    def _define(self, name: str, function: Optional[Callable[..., Any]]) -> None:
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
            data, why = b"", _why(error)
        self._lib.lfe_view_answer(self._handle, ask, data, len(data), why)

    # A page of the web.

    def allow(self, origin: str, /, values: Iterable[str] = (), **functions: Callable[..., Any]) -> None:
        """Gives a site these values and these functions, defined in passing, and messages: its pages have the `lilyframe` object
        of an own page for them, and for nothing else. Any other site has nothing.

        `origin` is "https://docs.example.com", or "https://*.example.com" for all that is under it. The last call for one counts.
        Any script the site loads speaks for it: give it small functions, and check what they are given. What it writes in a value
        is read by `get` while it is there: keep what counts in the program."""
        self._give(origin, values.split() if isinstance(values, str) else values, functions)

    def disallow(self, origin: str) -> None:
        """Takes back all that `allow` gave: once this returns, no function of the site's runs or is called. (From inside a function
        that another page calls, one that runs cannot be waited for: an Error of Status.BUSY, and another try once it is over.)"""
        self._give(origin, None, {})

    def _give(self, origin: str, values: Optional[Iterable[str]], functions: Dict[str, Callable[..., Any]]) -> None:
        nothing, values, site = values is None, set(values or ()), _site(origin)
        for name in (*functions, *values):
            # (The library's lists have a space between two names: one with a space in it would be two.)
            if not name or any(letter.isspace() for letter in name):
                raise ValueError(f"{name!r} is no name")
        others = [given for one, (given, _) in list(self._allowed.items()) if one != site]
        others.append({name: self._functions[name] for name in self._own})
        for name, function in functions.items():
            self._one(name, function, others)
        before = {name: self._functions.get(name) for name in functions if self._functions.get(name) != functions[name]}
        busy: Optional[Error] = None
        try:
            for name in before:
                self._define(name, functions[name])
            self._call("allow", _name(origin), None if nothing else _name(" ".join(functions)), _name(" ".join(values)))
        except Error as error:
            if error.status != Status.BUSY:
                # (Refused, it changes nothing.)
                for name, function in before.items():
                    with contextlib.suppress(Error):
                        self._define(name, function)
                raise
            busy = error
        with self._lock:
            allowed = {one: given for one, given in self._allowed.items() if one != site}
            if not nothing:
                allowed[site] = (functions, values)
            self._keep(lambda event, there: _is_given(event, there, allowed))
            if busy is not None:
                # (What it had is kept for another try, which takes it back.)
                raise busy
            had, self._allowed = self._allowed.get(site, ({}, set()))[0], allowed
        for name in had:
            if not any(name in given for given in (functions, *others)):
                self._define(name, None)

    def run(self, script: str, origin: Optional[str] = None, *, timeout: float = 10.0) -> Any:
        """Runs JavaScript in the page of the web there and gives its last value, awaited: page.run("document.title").

        In the page of the last EventKind.ADDRESS, or in what the address just shown brings. With `origin`, only in a page of that
        site: an Error of Status.NOTHING says that another one is there. Name it when the script holds what no other may read.
        No `allow` is needed. The answer is as untrue as the site wants."""
        data, number = script.encode("utf-8"), c_uint32()
        if not self._call("run", None if origin is None else _name(origin), data, len(data), byref(number)):
            raise Error(Status.NOTHING, _last_error(self._lib))
        return self._result(number.value, timeout)

    def go(self, where: Go) -> bool:
        """Back, forward, again, or stop, for pages of the web. False: nowhere to go. EventKind.ADDRESS says in its `value` which
        buttons have a use: 1 back, 2 forward."""
        return self._call("go", where)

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
        return 0.0 if self._left else seconds

    def wait(self, timeout: float = 10.0, *, idle: bool = True) -> None:
        try:
            super().wait(timeout, idle=idle)
        finally:
            self._hear()

    def events(self) -> List[Event]:
        """What the page said since the last call, oldest first. A page's address never comes in one list after what the page
        before it said: what is said while the list is read goes to the page of the list, or nowhere. (So a program that reads
        them once reads them at each turn: the address, and all after it, waits for that.)"""
        self._reads = True
        self._hear(reads=True)
        with self._lock:
            events = [event for event, _ in self._said]
            self._keep(lambda *_: False)
        if self._left and self._wake is not None:
            # (The library woke the program for it already.)
            self._wake()
        return events

    def _hear(self, reads: bool = False) -> None:
        self._left = False
        events = self._poll()
        while True:
            # (Taken and kept at once: what is taken back meanwhile finds it here, or in the library.)
            with self._lock:
                if reads and self._is_full():
                    # (The rest comes in the next list.)
                    self._left = True
                    return
                event = next(events, None)
                if event is None:
                    return
                while self._is_full():
                    self._text_said -= len(self._said.popleft()[0].text)
                if event.kind == EventKind.ADDRESS:
                    # (A page that moves inside itself tells its address too: what it said stays.)
                    there = _site(event.text) if event.text else ""
                    if there != self._there:
                        self._leave()
                    self._there = there
                self._said.append((event, self._there))
                self._text_said += len(event.text)
                self._unread = self._unread or (self._reads and event.kind in _SAID)
            if event.kind == EventKind.VALUE:
                name, _, text = event.text.partition("=")
                self._changed(name, text)
            elif event.kind == EventKind.CALL and event.value:
                # (Else it would wait for ever: nothing here answers it later.)
                why = f"the program has no function {event.text.partition('=')[0]}"
                self._lib.lfe_view_answer(self._handle, event.value, b"", 0, why.encode("utf-8"))
            elif self._watch and event.kind == EventKind.LOAD_FAILED:
                print(event.text, file=sys.stderr)
            elif self._watch and event.kind == EventKind.DIAGNOSTIC:
                said = event.json()
                print("{file}:{line}:{column}: {code} {message}".format(**{**dict.fromkeys(("file", "line", "column", "code", "message"), ""), **said}), file=sys.stderr)

    def _is_full(self) -> bool:
        return len(self._said) >= _MOST_KEPT or self._text_said > _MOST_TEXT

    def _changed(self, name: str, text: str) -> None:
        for listener in list(self._listeners.get(name, ())):
            try:
                value = json.loads(text)
            except ValueError as error:
                # (A number of 5000 digits. Raised, it would come out of `update`: a site could end the program's loop.)
                if self._watch:
                    print(f"{name}: {error}", file=sys.stderr)
                return
            listener(value)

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
