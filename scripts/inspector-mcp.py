#!/usr/bin/env python3
"""The LilyFrame inspector as an MCP server (docs/inspector.md, "Plugins and agents").

An MCP client (Claude Code, or any other) starts this script and talks to it on standard input and output. The script
connects to the inspector's agent endpoint, a WebSocket that FrogLight serves on the loopback interface when it runs
with `--inspect-port <port>` (or LILY_INSPECT_PORT), and turns each MCP tool call into the inspector's protocol: the
same requests as the inspector's own UI, the same undo stack, the same change list. The model sees what the user
selected and can try a fix on the live page.

Where the endpoint is, first found wins:

- `--url ws://127.0.0.1:<port>/inspector?token=…`, or LILY_INSPECT_URL;
- `--info <agent.json>`, or the `agent.json` FrogLight writes in the inspector's folder: LILYFRAME_CACHE/inspector,
  else LilyFrame/inspector in the local application data (Windows), else ~/.cache/lilyframe/inspector.

It connects at the first tool call, not at start, so it can be started before FrogLight, and connects again (reading
`agent.json` again: each run has its own token) when FrogLight was restarted.

Standard library only. Add it to Claude Code with:

    claude mcp add lily-inspector -- python3 <repository>/scripts/inspector-mcp.py
"""

import base64
import collections
import hashlib
import json
import os
import socket
import struct
import sys
import threading
import time
import urllib.parse

VERSION = "0.1.0"
PROTOCOL_VERSIONS = ("2025-06-18", "2025-03-26", "2024-11-05")
GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
# How long a request waits for its answer. The host answers at its next frame; a window that is not drawing (minimised,
# hidden) still polls its endpoint a few times a second.
TIMEOUT = 15.0
# The most a message may be (the endpoint's MAX_MESSAGE).
MAX_MESSAGE = 4 << 20
# What a tool's answer is cut to, so that one call cannot flood the model's context.
MAX_ANSWER = 60_000


def log(*parts):
    print("inspector-mcp:", *parts, file=sys.stderr, flush=True)


# The endpoint.


def info_paths():
    """Where FrogLight writes `agent.json` (snapshot.rs `inspector_folder`), in the order it looks."""
    cache = os.environ.get("LILYFRAME_CACHE")
    if cache:
        return [os.path.join(cache, "inspector", "agent.json")]
    paths = []
    local = os.environ.get("LOCALAPPDATA")
    if local:
        paths.append(os.path.join(local, "LilyFrame", "inspector", "agent.json"))
    home = os.environ.get("HOME") or os.path.expanduser("~")
    if home:
        paths.append(os.path.join(home, ".cache", "lilyframe", "inspector", "agent.json"))
    return paths


def find_endpoint(url=None, info=None):
    """The endpoint's address with its token, or an error that says how to get one."""
    url = url or os.environ.get("LILY_INSPECT_URL")
    if url:
        return url
    paths = [info] if info else info_paths()
    for path in paths:
        try:
            with open(path, encoding="utf-8") as f:
                data = json.load(f)
        except (OSError, ValueError):
            continue
        if isinstance(data, dict) and isinstance(data.get("url"), str):
            return data["url"]
    raise InspectorError(
        "no inspector to connect to: start FrogLight with `--inspect-port 0` (or LILY_INSPECT_PORT=0), "
        "or give this bridge `--url` (FrogLight prints it: \"inspector: agents at ws://…\"). Looked for "
        + ", ".join(paths)
    )


class InspectorError(Exception):
    pass


# WebSocket (RFC 6455), the client's side: what the endpoint speaks.


def accept_key(key):
    return base64.b64encode(hashlib.sha1((key + GUID).encode("ascii")).digest()).decode("ascii")


def encode_frame(opcode, payload, mask=None):
    """One final frame. A client's frames are masked (`mask`: four bytes)."""
    head = bytearray([0x80 | opcode])
    bit = 0x80 if mask is not None else 0
    n = len(payload)
    if n < 126:
        head.append(bit | n)
    elif n < 1 << 16:
        head.append(bit | 126)
        head += struct.pack(">H", n)
    else:
        head.append(bit | 127)
        head += struct.pack(">Q", n)
    if mask is None:
        return bytes(head) + payload
    masked = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
    return bytes(head) + bytes(mask) + masked


def decode_frame(data):
    """`(fin, opcode, payload, used)` for the first whole frame of `data`, or None when more is needed."""
    if len(data) < 2:
        return None
    fin = data[0] & 0x80 != 0
    opcode = data[0] & 0x0F
    masked = data[1] & 0x80 != 0
    n = data[1] & 0x7F
    at = 2
    if n == 126:
        if len(data) < 4:
            return None
        n = struct.unpack(">H", data[2:4])[0]
        at = 4
    elif n == 127:
        if len(data) < 10:
            return None
        n = struct.unpack(">Q", data[2:10])[0]
        at = 10
    if n > MAX_MESSAGE:
        raise InspectorError("the inspector sent a message too large")
    mask = None
    if masked:
        if len(data) < at + 4:
            return None
        mask = data[at : at + 4]
        at += 4
    if len(data) < at + n:
        return None
    payload = bytes(data[at : at + n])
    if mask:
        payload = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
    return fin, opcode, payload, at + n


class Connection:
    """A connection to the endpoint: requests sent, answers matched to them by id, events kept for `inspect_events`."""

    def __init__(self, url, name="mcp"):
        parts = urllib.parse.urlsplit(url)
        if parts.scheme != "ws":
            raise InspectorError(f"not an inspector endpoint: {url}")
        host = parts.hostname or "127.0.0.1"
        if host not in ("127.0.0.1", "localhost", "::1"):
            raise InspectorError(f"the inspector is served on the loopback interface only, not {host}")
        query = urllib.parse.parse_qs(parts.query)
        query["name"] = [name]
        target = (parts.path or "/inspector") + "?" + urllib.parse.urlencode(query, doseq=True)
        self.sock = socket.create_connection((host, parts.port or 80), timeout=5)
        try:
            rest = self._handshake(host, parts.port, target)
        except BaseException:
            self.sock.close()
            raise
        self.sock.settimeout(None)
        self.lock = threading.Lock()
        self.waiting = {}
        self.next_id = 1
        self.events = collections.deque(maxlen=500)
        self.event_seq = 0
        self.event_read = 0
        self.changed = threading.Condition()
        self.closed = False
        self.buffer = bytearray(rest)
        threading.Thread(target=self._read, daemon=True).start()

    def _handshake(self, host, port, target):
        """Sends the upgrade, checks the answer; what came after it."""
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        request = (
            f"GET {target} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(request.encode("ascii"))
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise InspectorError("the inspector closed the connection during the handshake")
            head += chunk
            if len(head) > 16384:
                raise InspectorError("the inspector's handshake is too long")
        head, rest = head.split(b"\r\n\r\n", 1)
        lines = head.decode("latin-1").split("\r\n")
        status = lines[0].split(" ", 2)
        if len(status) < 2 or status[1] != "101":
            raise InspectorError(f"the inspector refused the connection: {lines[0]} (a stale token? FrogLight restarted?)")
        headers = {k.strip().lower(): v.strip() for k, _, v in (l.partition(":") for l in lines[1:])}
        if headers.get("sec-websocket-accept") != accept_key(key):
            raise InspectorError("the inspector's handshake does not match")
        return rest

    def _send_frame(self, opcode, payload):
        frame = encode_frame(opcode, payload, os.urandom(4))
        with self.lock:
            self.sock.sendall(frame)

    def _read(self):
        message = bytearray()
        try:
            while True:
                frame = decode_frame(self.buffer)
                if frame is None:
                    chunk = self.sock.recv(65536)
                    if not chunk:
                        break
                    self.buffer += chunk
                    continue
                fin, opcode, payload, used = frame
                del self.buffer[:used]
                if opcode == 0x8:
                    break
                if opcode == 0x9:
                    self._send_frame(0xA, payload)
                    continue
                if opcode in (0x1, 0x2, 0x0):
                    message += payload
                    if len(message) > MAX_MESSAGE:
                        break
                    if fin:
                        self._receive(bytes(message).decode("utf-8", "replace"))
                        message.clear()
        except (OSError, InspectorError):
            pass
        finally:
            try:
                self.sock.close()
            except OSError:
                pass
            with self.changed:
                self.closed = True
                for slot in self.waiting.values():
                    slot.set()
                self.changed.notify_all()

    def _receive(self, text):
        try:
            items = json.loads(text)
        except ValueError:
            return
        for item in items if isinstance(items, list) else [items]:
            if not isinstance(item, dict):
                continue
            if "event" in item:
                with self.changed:
                    self.event_seq += 1
                    self.events.append((self.event_seq, time.time(), item))
                    self.changed.notify_all()
                continue
            slot = self.waiting.get(item.get("id"))
            if slot is not None:
                slot.answer = item
                slot.set()

    def request(self, op, timeout=TIMEOUT, **args):
        """The answer's `result`; InspectorError with the host's message when it answered an error."""
        if self.closed:
            raise ConnectionError("the inspector's connection is closed")
        with self.lock:
            rid = self.next_id
            self.next_id += 1
        slot = threading.Event()
        slot.answer = None
        self.waiting[rid] = slot
        message = {"id": rid, "op": op}
        message.update({k: v for k, v in args.items() if v is not None})
        try:
            self._send_frame(0x1, json.dumps([message]).encode("utf-8"))
            if not slot.wait(timeout) or slot.answer is None:
                if self.closed:
                    raise ConnectionError("the inspector's connection closed")
                raise InspectorError(f"no answer to {op} after {timeout:.0f} s (is FrogLight's window responding?)")
        finally:
            self.waiting.pop(rid, None)
        if "error" in slot.answer:
            raise InspectorError(f"{op}: {slot.answer['error']}")
        return slot.answer.get("result")

    def take_events(self, wait=0.0, until=None):
        """The events since the last call. With `wait`, waits that long at most for one matching `until`."""
        deadline = time.time() + max(0.0, wait)
        with self.changed:
            while True:
                fresh = [e for e in self.events if e[0] > self.event_read]
                if not wait or any(until is None or until(e[2]) for e in fresh) or self.closed:
                    break
                left = deadline - time.time()
                if left <= 0:
                    break
                self.changed.wait(left)
            if fresh:
                self.event_read = fresh[-1][0]
            return [e[2] for e in fresh]

    def close(self):
        try:
            self._send_frame(0x8, struct.pack(">H", 1000))
        except OSError:
            pass
        try:
            self.sock.close()
        except OSError:
            pass


class Inspector:
    """The endpoint, connected when first needed and again when it went away."""

    def __init__(self, url=None, info=None):
        self.url = url
        self.info = info
        self.conn = None

    def connection(self):
        if self.conn is None or self.conn.closed:
            if self.conn is not None:
                self.conn.close()
                self.conn = None
            self.conn = Connection(find_endpoint(self.url, self.info))
            log("connected to", self.conn.sock.getpeername())
        return self.conn

    def request(self, op, **args):
        try:
            return self.connection().request(op, **args)
        except (ConnectionError, OSError):
            # FrogLight restarted (another port, another token): once more, from agent.json again.
            if self.conn is not None:
                self.conn.close()
            self.conn = None
            return self.connection().request(op, **args)


# The tools.


def compact(value):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False, separators=(",", ":"))
    if len(text) > MAX_ANSWER:
        text = text[:MAX_ANSWER] + f"\n… cut at {MAX_ANSWER} characters of {len(text)}"
    return text


NODE = {"type": "string", "description": "A node as the inspector names it: `e12` (an element or text of the DOM), `n3` (a core node)."}


def schema(properties=None, required=()):
    return {"type": "object", "properties": properties or {}, "required": list(required), "additionalProperties": False}


def node_of(inspector, args):
    """The node a call names: `node`, else the first match of `selector`, else the selection."""
    if args.get("node"):
        return args["node"]
    if args.get("selector"):
        found = inspector.request("node.query", text=args["selector"], limit=1)
        nodes = (found or {}).get("nodes") or []
        if not nodes:
            raise InspectorError(f"nothing matches {args['selector']!r}")
        return nodes[0]["node"]
    context = inspector.request("agent.context")
    if context.get("selection"):
        return context["selection"]
    raise InspectorError("no node given and nothing is selected (pass `node` or `selector`)")


def winning_declaration(description, prop):
    """`(rule, decl)` of the declaration of `prop` that applies (the first not overridden), from `node.describe`."""
    for rule in description.get("rules") or []:
        for i, d in enumerate(rule.get("declarations") or []):
            if d.get("property") == prop and not d.get("overridden"):
                return rule.get("rule"), i
    return None


def tool_context(i, a):
    return i.request("agent.context", node=a.get("node"))


def tool_events(i, a):
    i.connection()
    wait = float(a.get("wait_seconds") or 0)
    hover = bool(a.get("include_hover"))
    picked = lambda e: e.get("event") in ("picked", "select")
    events = i.conn.take_events(wait=min(wait, 120.0), until=picked if wait else None)
    if not hover:
        events = [e for e in events if e.get("event") != "hovered"]
    return {"events": events} if events else {"events": [], "note": "nothing happened since the last call"}


def tool_hot_reload(i, a):
    """The next change FrogLight's --watch brought up (or the ones since the last call), as its `hotreload` events."""
    i.connection()
    wait = float(a.get("wait_seconds") if a.get("wait_seconds") is not None else 30)
    reloads = lambda e: e.get("event") == "hotreload"
    events = i.conn.take_events(wait=min(max(wait, 0.0), 120.0), until=reloads if wait else None)
    reloads_seen = [e for e in events if reloads(e)]
    if reloads_seen:
        return {"reloads": reloads_seen, "last": reloads_seen[-1]}
    return {"reloads": [], "note": "no change brought up in that time (is FrogLight started with --watch?)"}


def tool_select(i, a):
    node = node_of(i, a)
    i.request("node.select", node=node)
    return i.request("agent.context", node=node)


def tool_query(i, a):
    return i.request("node.query", text=a["text"], limit=a.get("limit", 20))


def tool_describe(i, a):
    return i.request("node.describe", node=node_of(i, a))


def tool_tree(i, a):
    if a.get("node"):
        return i.request("tree.children", node=a["node"])
    return i.request("tree.root")


def tool_set_style(i, a):
    node = node_of(i, a)
    prop, value = a["property"], a["value"]
    if a.get("rule") is not None:
        decl = a.get("decl", -1)
        return i.request("style.set", node=node, rule=a["rule"], decl=decl, property=prop, value=value)
    if a.get("where") == "rule":
        description = i.request("node.describe", node=node)
        found = winning_declaration(description, prop)
        if found is None:
            raise InspectorError(f"no rule of {node} declares {prop}: set it inline, or name a rule")
        return i.request("style.set", node=node, rule=found[0], decl=found[1], property=prop, value=value)
    # Inline (the default): the element's style attribute, the property replaced or added.
    description = i.request("node.describe", node=node)
    inline = []
    for rule in description.get("rules") or []:
        if rule.get("rule") == "inline":
            inline = [(d.get("property"), d.get("value"), d.get("important")) for d in rule.get("declarations") or []]
    kept = [f"{p}: {v}{' !important' if imp else ''}" for p, v, imp in inline if p != prop]
    if value != "":
        kept.append(f"{prop}: {value}")
    return i.request("inline.set", node=node, text="; ".join(kept))


def tool_toggle_style(i, a):
    node = node_of(i, a)
    on = bool(a.get("on", False))
    if a.get("rule") is not None and a.get("decl") is not None:
        return i.request("style.toggle", node=node, rule=a["rule"], decl=a["decl"], on=on)
    if not a.get("property"):
        raise InspectorError("name the declaration: `property`, or `rule` and `decl` from inspect_describe")
    description = i.request("node.describe", node=node)
    found = winning_declaration(description, a["property"])
    if found is None and on:
        # Switched off, it is no longer the winning one: the first declaration of it, switched off or not.
        for rule in description.get("rules") or []:
            for k, d in enumerate(rule.get("declarations") or []):
                if d.get("property") == a["property"] and d.get("disabled"):
                    found = (rule.get("rule"), k)
                    break
            if found:
                break
    if found is None:
        raise InspectorError(f"no declaration of {a['property']} applies to {node}")
    return i.request("style.toggle", node=node, rule=found[0], decl=found[1], on=on)


def tool_class(i, a):
    return i.request("class.toggle", node=node_of(i, a), name=a["name"], on=bool(a.get("on", True)))


def tool_attribute(i, a):
    return i.request("attr.set", node=node_of(i, a), name=a["name"], value=a.get("value"))


def tool_hide(i, a):
    return i.request("node.hide", node=node_of(i, a), how=a.get("how", "display"))


def tool_remove(i, a):
    return i.request("node.remove", node=node_of(i, a))


def tool_undo(i, a):
    for _ in range(max(1, int(a.get("steps", 1)))):
        i.request("undo")
    return {"changes": i.request("changes")}


def tool_changes(i, a):
    return {"changes": i.request("changes")}


def tool_paint_at(i, a):
    return i.request("paint.at", x=a["x"], y=a["y"])


def tool_highlight(i, a):
    if a.get("clear"):
        return i.request("overlay.highlight")
    return i.request("overlay.highlight", node=node_of(i, a), reveal=True)


def tool_eval(i, a):
    return i.request("console.eval", code=a["code"])


def tool_console(i, a):
    return i.request("console.read", **{"from": a.get("from", 0)})


def tool_device(i, a):
    asked = {k: a[k] for k in ("on", "device", "width", "height", "rotate", "zoom") if k in a}
    if not asked:
        return i.request("device.get")
    return i.request("device.set", **asked)


def tool_network(i, a):
    if a.get("request") is not None:
        return i.request("network.body", request=a["request"])
    if a.get("clear"):
        return i.request("network.clear")
    return i.request("network.list", since=a.get("since", 0))


def tool_storage(i, a):
    action = a.get("action", "list")
    kind = a.get("kind", "local")
    if action == "usage":
        return i.request("storage.usage")
    if action == "list":
        return i.request("storage.list", kind=kind)
    if action == "set":
        return i.request("storage.set", kind=kind, key=a["key"], value=a.get("value", ""))
    if action == "remove":
        return i.request("storage.remove", kind=kind, key=a["key"])
    if action == "clear":
        return i.request("storage.clear", kind=kind)
    raise InspectorError(f"no storage action {action!r}: list, usage, set, remove or clear")


def tool_sources(i, a):
    if a.get("path"):
        return i.request("sources.read", path=a["path"])
    if a.get("node"):
        return i.request("sources.read", node=a["node"])
    return i.request("sources.list")


def tool_stats(i, a):
    return i.request("stats")


def tool_open(i, a):
    i.request("open")
    if a.get("dock"):
        i.request("dock", side=a["dock"])
    return "the inspector is open"


def tool_request(i, a):
    args = a.get("args") or {}
    if not isinstance(args, dict):
        raise InspectorError("`args` is an object")
    return i.request(a["op"], **args)


TARGET = {
    "node": NODE,
    "selector": {"type": "string", "description": "A CSS selector or a text to find: its first match is used."},
}

TOOLS = [
    ("inspect_context", tool_context,
     "What the user is looking at in the inspected page, in one call: its title and address, the selected element "
     "(its path, outer HTML, box, rules with the overridden declarations struck and the switched off commented, main "
     "computed values, parent and children), the console's last errors and warnings, the changes made so far. Call it "
     "first, and again after the user picks something.",
     schema({"node": NODE})),
    ("inspect_events", tool_events,
     "What happened in the inspector since the last call: `picked` (the user picked an element), `select`, `changed`, "
     "`device`, `agent`. With wait_seconds, waits for the user to pick an element (Cmd+Shift+C, then a click on the "
     "page) before answering.",
     schema({"wait_seconds": {"type": "number", "description": "Wait up to this long (120 at most) for a pick."},
             "include_hover": {"type": "boolean", "description": "Also the `hovered` events of pick mode."}})),
    ("inspect_hot_reload", tool_hot_reload,
     "After saving a file of the site (FrogLight started with --watch): waits for the change to be on screen and "
     "answers it: status (reloaded or failed, with error), kind (restyle keeps all state; reopen; reload restarts the "
     "scripts), ms from the save seen to the frame drawn, files, fieldsKept, logicStatePreserved, needsRestart (a "
     "Froglet page's markup or logic), and the capture's path when started with --watch-capture. Events another call "
     "already read are not answered again.",
     schema({"wait_seconds": {"type": "number", "description": "Wait up to this long (120 at most, default 30); 0: only what already came."}})),
    ("inspect_select", tool_select,
     "Selects an element in the inspector (the inspector opens and shows it, as if the user had picked it) and "
     "answers its context, as inspect_context.",
     schema(TARGET)),
    ("inspect_query", tool_query,
     "Finds elements: a CSS selector's matches, or else every element and text containing the text (ignoring case). "
     "Answers their node names and a label each.",
     schema({"text": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 500}}, ["text"])),
    ("inspect_describe", tool_describe,
     "An element's box (margin, border, padding, content), layout, computed style, matching rules (each declaration "
     "with `overridden` and `disabled`; `rule` and its declarations' indices are what inspect_toggle_style and "
     "inspect_set_style take), inline style and classes. Default: the selection.",
     schema(TARGET)),
    ("inspect_tree", tool_tree,
     "The element tree: its root and first levels, or a node's children ([{node, kind, tag, id, classes, attrs, "
     "text, children (a count), hidden, box}]).",
     schema({"node": NODE})),
    ("inspect_set_style", tool_set_style,
     "Sets a CSS property on an element, live. By default in its style attribute; where=\"rule\" edits the "
     "declaration of the rule that applies now; or name the `rule` (and `decl`, -1 adds one) from inspect_describe. "
     "An empty value removes an inline property. Undo with inspect_undo.",
     schema(dict(TARGET, property={"type": "string"}, value={"type": "string"},
                 where={"type": "string", "enum": ["inline", "rule"]},
                 rule={"type": "string"}, decl={"type": "integer"}), ["property", "value"])),
    ("inspect_toggle_style", tool_toggle_style,
     "Switches a declaration off (on=false) or back on, as unticking it in DevTools. Names it by `property` (the "
     "declaration that applies) or by `rule` and `decl`.",
     schema(dict(TARGET, property={"type": "string"}, rule={"type": "string"}, decl={"type": "integer"},
                 on={"type": "boolean"}), ["on"])),
    ("inspect_set_class", tool_class,
     "Adds (on=true) or removes (on=false) a class on an element.",
     schema(dict(TARGET, name={"type": "string"}, on={"type": "boolean"}), ["name"])),
    ("inspect_set_attribute", tool_attribute,
     "Sets an attribute on an element; without a value, removes it.",
     schema(dict(TARGET, name={"type": "string"}, value={"type": "string"}), ["name"])),
    ("inspect_hide", tool_hide,
     "Hides an element (how: display, visibility or opacity); again to show it.",
     schema(dict(TARGET, how={"type": "string", "enum": ["display", "visibility", "opacity"]}))),
    ("inspect_remove", tool_remove, "Takes an element out of the document (inspect_undo puts it back).", schema(TARGET)),
    ("inspect_undo", tool_undo,
     "Undoes the last change (or the last `steps`), whoever made it (the user or a model): one undo stack. Answers "
     "the changes left.",
     schema({"steps": {"type": "integer", "minimum": 1, "maximum": 100}})),
    ("inspect_changes", tool_changes, "The changes made so far, oldest first, as the inspector's Changes view lists them.", schema()),
    ("inspect_paint_at", tool_paint_at,
     "What was drawn at a point of the page (CSS pixels from its top left), topmost first: each draw item's kind, "
     "colour, rectangle, clip, layer and the element that drew it.",
     schema({"x": {"type": "number"}, "y": {"type": "number"}}, ["x", "y"])),
    ("inspect_highlight", tool_highlight,
     "Shows the user an element: its boxes drawn over the page (the inspector opens). clear=true takes it away.",
     schema(dict(TARGET, clear={"type": "boolean"}))),
    ("inspect_eval", tool_eval,
     "Runs JavaScript in the inspected page, as its console does (`$0` is the selected element); answers its value.",
     schema({"code": {"type": "string"}}, ["code"])),
    ("inspect_console", tool_console,
     "The page's console messages from `from` on (0: all kept), with `next` to read from next time.",
     schema({"from": {"type": "integer", "minimum": 0}})),
    ("inspect_device", tool_device,
     "Device mode: the page laid out at a phone's or a tablet's size. Without arguments, the state and the devices "
     "offered; else any of on, device (a preset's name, or \"Responsive\"), width, height, rotate, zoom.",
     schema({"on": {"type": "boolean"}, "device": {"type": "string"}, "width": {"type": "number"},
             "height": {"type": "number"}, "rotate": {"type": "boolean"}, "zoom": {"type": "number"}})),
    ("inspect_network", tool_network,
     "The Network panel: the requests (the document's files, marked compiled, and what its scripts fetched) since "
     "`since`; with `request`, one request's headers and body; clear=true empties the log.",
     schema({"since": {"type": "integer", "minimum": 0}, "request": {"type": "string", "description": "A record's `id`."},
             "clear": {"type": "boolean"}})),
    ("inspect_storage", tool_storage,
     "The page's storage: action list (default), usage, set, remove or clear, on kind local (default), session or "
     "cookies.",
     schema({"action": {"type": "string", "enum": ["list", "usage", "set", "remove", "clear"]},
             "kind": {"type": "string", "enum": ["local", "session", "cookies"]},
             "key": {"type": "string"}, "value": {"type": "string"}})),
    ("inspect_sources", tool_sources,
     "The site's files and the page's inline scripts and styles; with `path` (or an inline element's `node`), one "
     "file's text.",
     schema({"path": {"type": "string"}, "node": NODE})),
    ("inspect_stats", tool_stats, "Frame times, nodes, draw items, layers, textures, memory, requests.", schema()),
    ("inspect_open", tool_open,
     "Opens the inspector for the user; `dock`: right, bottom or window (a window of its own).",
     schema({"dock": {"type": "string", "enum": ["right", "bottom", "window"]}})),
    ("inspect_request", tool_request,
     "Any request of the inspector's protocol (docs/inspector.md), for what no other tool covers: IndexedDB "
     "(idb.start, idb.result), tree.path, paint.highlight…",
     schema({"op": {"type": "string"}, "args": {"type": "object"}}, ["op"])),
]

HANDLERS = {name: handler for name, handler, _, _ in TOOLS}


def tool_list():
    return [{"name": name, "description": text, "inputSchema": s} for name, _, text, s in TOOLS]


# MCP over standard input and output: JSON-RPC 2.0, a message a line.


class Server:
    def __init__(self, inspector, out=None):
        self.inspector = inspector
        self.out = out or sys.stdout
        self.write_lock = threading.Lock()

    def send(self, message):
        with self.write_lock:
            self.out.write(json.dumps(message, ensure_ascii=False) + "\n")
            self.out.flush()

    def handle(self, message):
        """The answer to one message (None for a notification)."""
        if not isinstance(message, dict):
            return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "not a request"}}
        method = message.get("method")
        rid = message.get("id")
        params = message.get("params") or {}
        if rid is None:
            return None  # notifications/initialized, notifications/cancelled: nothing to answer
        try:
            result = self.dispatch(method, params)
        except KeyError as e:
            return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": f"no method {e.args[0]}"}}
        return {"jsonrpc": "2.0", "id": rid, "result": result}

    def dispatch(self, method, params):
        if method == "initialize":
            asked = params.get("protocolVersion")
            return {
                "protocolVersion": asked if asked in PROTOCOL_VERSIONS else PROTOCOL_VERSIONS[0],
                "capabilities": {"tools": {"listChanged": False}},
                "serverInfo": {"name": "lily-inspector", "version": VERSION},
                "instructions": "The LilyFrame inspector of a FrogLight window: call inspect_context first to see "
                "what the user selected; changes are live and go on the inspector's undo stack.",
            }
        if method == "ping":
            return {}
        if method == "tools/list":
            return {"tools": tool_list()}
        if method == "tools/call":
            return self.call(params.get("name"), params.get("arguments") or {})
        raise KeyError(method)

    def call(self, name, args):
        handler = HANDLERS.get(name)
        if handler is None:
            return {"content": [{"type": "text", "text": f"no tool {name}"}], "isError": True}
        try:
            result = handler(self.inspector, args)
        except KeyError as e:
            return {"content": [{"type": "text", "text": f"{name}: missing argument {e.args[0]}"}], "isError": True}
        except (InspectorError, ConnectionError, OSError, ValueError, TypeError) as e:
            return {"content": [{"type": "text", "text": str(e)}], "isError": True}
        return {"content": [{"type": "text", "text": compact(result)}]}

    def serve(self, stream=None):
        stream = stream or sys.stdin
        for line in stream:
            line = line.strip()
            if not line:
                continue
            try:
                message = json.loads(line)
            except ValueError:
                self.send({"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "not JSON"}})
                continue
            if isinstance(message, list):
                answers = [a for a in (self.handle(m) for m in message) if a is not None]
                if answers:
                    self.send(answers)
                continue
            answer = self.handle(message)
            if answer is not None:
                self.send(answer)


def main(argv):
    url = info = None
    i = 0
    while i < len(argv):
        if argv[i] == "--url" and i + 1 < len(argv):
            url = argv[i + 1]
            i += 2
        elif argv[i] == "--info" and i + 1 < len(argv):
            info = argv[i + 1]
            i += 2
        elif argv[i] in ("-h", "--help"):
            print(__doc__)
            return 0
        else:
            print(f"inspector-mcp: unknown argument {argv[i]} (--url <ws://…>, --info <agent.json>)", file=sys.stderr)
            return 2
    Server(Inspector(url, info)).serve()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
