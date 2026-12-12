#!/usr/bin/env python3
"""Tests of the inspector's MCP bridge (inspector-mcp.py): its WebSocket frames, its MCP dispatch, its tools against a
stand-in inspector, a stand-in endpoint over a real socket (answers, events, a restart), and random input for its
decoders. Standard library only:

    python3 scripts/inspector-mcp.test.py

With FROGLIGHT set to a FrogLight binary (and FROG_JSBRIDGE where FrogLight does not find the bridge itself), it also
runs the bridge against FrogLight showing examples/Inspector/site with `--inspect-port 0`.
"""

import base64
import hashlib
import importlib.util
import io
import json
import os
import random
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("inspector_mcp", os.path.join(HERE, "inspector-mcp.py"))
mcp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mcp)


class Frames(unittest.TestCase):
    def test_the_accept_key_is_rfc_6455s(self):
        self.assertEqual(mcp.accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")

    def test_frames_of_every_length_read_back_masked_or_not(self):
        for n in (0, 1, 125, 126, 127, 65535, 65536, 70000):
            payload = bytes(random.Random(n).randrange(256) for _ in range(n))
            for mask in (None, b"\x01\x02\x03\x04"):
                frame = mcp.encode_frame(0x1, payload, mask)
                fin, opcode, back, used = mcp.decode_frame(frame + b"rest")
                self.assertTrue(fin)
                self.assertEqual((opcode, back, used), (0x1, payload, len(frame)))
                # Cut anywhere, it waits for the rest.
                for cut in {0, 1, 2, len(frame) // 2, len(frame) - 1}:
                    if cut < len(frame):
                        self.assertIsNone(mcp.decode_frame(frame[:cut]))

    def test_a_frame_too_large_is_refused(self):
        head = bytes([0x81, 127]) + struct.pack(">Q", mcp.MAX_MESSAGE + 1)
        with self.assertRaises(mcp.InspectorError):
            mcp.decode_frame(head)

    def test_random_bytes_never_break_the_decoder(self):
        rng = random.Random(20261130)
        for _ in range(3000):
            data = bytes(rng.randrange(256) for _ in range(rng.randrange(0, 40)))
            try:
                frame = mcp.decode_frame(data)
            except mcp.InspectorError:
                continue
            if frame is not None:
                self.assertLessEqual(frame[3], len(data))


class FakeInspector:
    """Stands for `Inspector`: records the requests, answers from a table."""

    def __init__(self, answers=None):
        self.asked = []
        self.answers = answers or {}

    def request(self, op, **args):
        self.asked.append((op, {k: v for k, v in args.items() if v is not None}))
        answer = self.answers.get(op)
        if isinstance(answer, Exception):
            raise answer
        return answer(args) if callable(answer) else answer

    def connection(self):
        return None


DESCRIBED = {
    "rules": [
        {"rule": "inline", "declarations": [{"property": "color", "value": "red"}, {"property": "margin", "value": "0", "important": True}]},
        {"rule": "3", "declarations": [{"property": "border-radius", "value": "12px"}, {"property": "padding", "value": "4px", "overridden": True}]},
        {"rule": "1", "declarations": [{"property": "padding", "value": "8px"}, {"property": "gap", "value": "2px", "disabled": True}]},
    ]
}


class Tools(unittest.TestCase):
    def call(self, fake, name, **args):
        server = mcp.Server(fake, out=io.StringIO())
        return server.call(name, args)

    def test_a_node_is_named_found_by_selector_or_the_selection(self):
        fake = FakeInspector({"node.query": {"nodes": [{"node": "e7", "label": "div.card"}]}, "agent.context": {"selection": "e3"}})
        self.assertEqual(mcp.node_of(fake, {"node": "e1"}), "e1")
        self.assertEqual(mcp.node_of(fake, {"selector": ".card"}), "e7")
        self.assertEqual(fake.asked[-1], ("node.query", {"text": ".card", "limit": 1}))
        self.assertEqual(mcp.node_of(fake, {}), "e3")
        fake.answers["node.query"] = {"nodes": []}
        with self.assertRaises(mcp.InspectorError):
            mcp.node_of(fake, {"selector": ".none"})
        fake.answers["agent.context"] = {"selection": None}
        with self.assertRaises(mcp.InspectorError):
            mcp.node_of(fake, {})

    def test_an_inline_style_keeps_its_other_declarations(self):
        fake = FakeInspector({"node.describe": DESCRIBED, "inline.set": {"ok": True}})
        self.call(fake, "inspect_set_style", node="e1", property="color", value="blue")
        self.assertEqual(fake.asked[-1], ("inline.set", {"node": "e1", "text": "margin: 0 !important; color: blue"}))
        self.call(fake, "inspect_set_style", node="e1", property="outline", value="1px solid red")
        self.assertEqual(fake.asked[-1][1]["text"], "color: red; margin: 0 !important; outline: 1px solid red")
        # An empty value removes it.
        self.call(fake, "inspect_set_style", node="e1", property="color", value="")
        self.assertEqual(fake.asked[-1][1]["text"], "margin: 0 !important")

    def test_a_rules_declaration_is_the_one_that_applies(self):
        fake = FakeInspector({"node.describe": DESCRIBED, "style.set": {"ok": True}, "style.toggle": {"ok": True}})
        self.call(fake, "inspect_set_style", node="e1", property="padding", value="2px", where="rule")
        self.assertEqual(fake.asked[-1], ("style.set", {"node": "e1", "rule": "1", "decl": 0, "property": "padding", "value": "2px"}))
        self.call(fake, "inspect_set_style", node="e1", property="gap", value="1px", rule="1", decl=-1)
        self.assertEqual(fake.asked[-1], ("style.set", {"node": "e1", "rule": "1", "decl": -1, "property": "gap", "value": "1px"}))
        self.call(fake, "inspect_toggle_style", node="e1", property="border-radius", on=False)
        self.assertEqual(fake.asked[-1], ("style.toggle", {"node": "e1", "rule": "3", "decl": 0, "on": False}))
        # Back on: the declaration switched off.
        self.call(fake, "inspect_toggle_style", node="e1", property="gap", on=True)
        self.assertEqual(fake.asked[-1], ("style.toggle", {"node": "e1", "rule": "1", "decl": 1, "on": True}))
        answer = self.call(fake, "inspect_toggle_style", node="e1", property="float", on=False)
        self.assertTrue(answer["isError"])

    def test_undo_takes_steps_and_answers_whats_left(self):
        fake = FakeInspector({"undo": {"ok": True}, "changes": ["one"]})
        answer = self.call(fake, "inspect_undo", steps=3)
        self.assertEqual([op for op, _ in fake.asked], ["undo", "undo", "undo", "changes"])
        self.assertEqual(json.loads(answer["content"][0]["text"]), {"changes": ["one"]})

    def test_storage_device_network_and_sources_pick_their_request(self):
        fake = FakeInspector()
        for name, args, op in [
            ("inspect_storage", {}, "storage.list"),
            ("inspect_storage", {"action": "set", "key": "k", "value": "v", "kind": "session"}, "storage.set"),
            ("inspect_storage", {"action": "usage"}, "storage.usage"),
            ("inspect_device", {}, "device.get"),
            ("inspect_device", {"on": True, "device": "iPhone 15"}, "device.set"),
            ("inspect_network", {}, "network.list"),
            ("inspect_network", {"request": "r:4"}, "network.body"),
            ("inspect_sources", {}, "sources.list"),
            ("inspect_sources", {"path": "app.js"}, "sources.read"),
            ("inspect_request", {"op": "tree.path", "args": {"node": "e4"}}, "tree.path"),
        ]:
            answer = self.call(fake, name, **args)
            self.assertFalse(answer.get("isError"), (name, answer))
            self.assertEqual(fake.asked[-1][0], op, name)
        self.assertEqual(fake.asked[1][1], {"kind": "session", "key": "k", "value": "v"})
        self.assertTrue(self.call(fake, "inspect_storage", action="drop")["isError"])

    def test_errors_and_long_answers_come_back_as_text(self):
        fake = FakeInspector({"node.describe": mcp.InspectorError("node.describe: no such node"), "stats": "x" * (mcp.MAX_ANSWER + 10)})
        answer = self.call(fake, "inspect_describe", node="e9")
        self.assertTrue(answer["isError"])
        self.assertIn("no such node", answer["content"][0]["text"])
        self.assertTrue(self.call(fake, "inspect_query")["isError"], "a missing argument says so")
        self.assertIn("cut at", self.call(fake, "inspect_stats")["content"][0]["text"])
        self.assertTrue(self.call(fake, "inspect_nothing")["isError"])


class Protocol(unittest.TestCase):
    def test_initialize_list_and_unknown_methods(self):
        out = io.StringIO()
        server = mcp.Server(FakeInspector(), out=out)
        lines = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "resources/list"},
            {"jsonrpc": "2.0", "id": 4, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}},
            {"jsonrpc": "2.0", "id": 5, "method": "ping"},
        ]
        server.serve(io.StringIO("\n".join(json.dumps(l) for l in lines) + "\nnot json\n"))
        answers = [json.loads(l) for l in out.getvalue().splitlines()]
        self.assertEqual([a.get("id") for a in answers], [1, 2, 3, 4, 5, None], "a notification is not answered")
        self.assertEqual(answers[0]["result"]["protocolVersion"], "2025-03-26")
        self.assertEqual(answers[3]["result"]["protocolVersion"], mcp.PROTOCOL_VERSIONS[0])
        tools = answers[1]["result"]["tools"]
        names = [t["name"] for t in tools]
        self.assertEqual(len(names), len(set(names)))
        for wanted in ("inspect_context", "inspect_select", "inspect_describe", "inspect_tree", "inspect_set_style",
                       "inspect_toggle_style", "inspect_hide", "inspect_undo", "inspect_paint_at", "inspect_eval",
                       "inspect_device", "inspect_network", "inspect_storage", "inspect_sources", "inspect_events"):
            self.assertIn(wanted, names)
        for t in tools:
            self.assertEqual(t["inputSchema"]["type"], "object")
            self.assertTrue(t["description"])
            for r in t["inputSchema"]["required"]:
                self.assertIn(r, t["inputSchema"]["properties"])
        self.assertEqual(answers[2]["error"]["code"], -32601)
        self.assertEqual(answers[5]["error"]["code"], -32700)

    def test_random_messages_never_stop_the_server(self):
        rng = random.Random(1130)
        out = io.StringIO()
        server = mcp.Server(FakeInspector(), out=out)
        pieces = ['{', '}', '[', ']', '"id"', ':', '1', ',', '"method"', '"tools/call"', '"params"', '{"name":"inspect_tree"}',
                  'null', '"arguments"', '{"node":5}', '"x"', 'true', '"jsonrpc":"2.0"']
        lines = ["".join(rng.choice(pieces) for _ in range(rng.randrange(1, 12))) for _ in range(2000)]
        lines += ['{"id":1,"method":"tools/call","params":{"name":"inspect_tree","arguments":[]}}', '[1,2]', '"text"', '{"id":2}']
        server.serve(io.StringIO("\n".join(lines) + "\n"))
        for line in out.getvalue().splitlines():
            json.loads(line)


class StandIn:
    """An endpoint over a real socket: checks the token, answers `hello` and `node.select`, sends an event after a
    select. `restart` closes every connection and takes a new token (FrogLight run again)."""

    def __init__(self, token="t0"):
        self.token = token
        self.listener = socket.socket()
        self.listener.bind(("127.0.0.1", 0))
        self.listener.listen()
        self.port = self.listener.getsockname()[1]
        self.conns = []
        self.heard = []
        threading.Thread(target=self.accept, daemon=True).start()

    def url(self):
        return f"ws://127.0.0.1:{self.port}/inspector?token={self.token}"

    def accept(self):
        while True:
            try:
                c, _ = self.listener.accept()
            except OSError:
                return
            threading.Thread(target=self.serve, args=(c,), daemon=True).start()

    def serve(self, c):
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = c.recv(4096)
            if not chunk:
                return
            head += chunk
        lines = head.decode().split("\r\n")
        if f"token={self.token}" not in lines[0] or any(l.lower().startswith("origin:") for l in lines):
            c.sendall(b"HTTP/1.1 403 Forbidden\r\n\r\n")
            c.close()
            return
        key = next(l.split(":", 1)[1].strip() for l in lines if l.lower().startswith("sec-websocket-key"))
        c.sendall(f"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                  f"Sec-WebSocket-Accept: {mcp.accept_key(key)}\r\n\r\n".encode())
        self.conns.append(c)
        data = bytearray()
        # A ping first: the client answers it.
        c.sendall(mcp.encode_frame(0x9, b"hi"))
        while True:
            frame = mcp.decode_frame(data)
            if frame is None:
                try:
                    chunk = c.recv(65536)
                except OSError:
                    return
                if not chunk:
                    return
                data += chunk
                continue
            _, opcode, payload, used = frame
            del data[:used]
            if opcode == 0xA:
                self.heard.append(("pong", payload))
                continue
            if opcode == 0x8:
                return
            for r in json.loads(payload):
                self.heard.append(r)
                if r["op"] == "hello":
                    out = [{"id": r["id"], "result": {"host": "stand-in", "token": self.token}}]
                elif r["op"] == "node.select":
                    out = [{"id": r["id"], "result": {"ok": True}}]
                elif r["op"] == "slow":
                    continue
                else:
                    out = [{"id": r["id"], "error": f"unknown request {r['op']}"}]
                # The answer in two fragments, the second after a moment.
                text = json.dumps(out).encode()
                c.sendall(bytes([0x01, len(text[:5])]) + text[:5])
                time.sleep(0.01)
                rest = text[5:]
                c.sendall(mcp.encode_frame(0x0, rest))
                if r["op"] == "node.select":
                    c.sendall(mcp.encode_frame(0x1, json.dumps([{"event": "hovered", "node": "e1"}, {"event": "picked", "node": r["node"]}]).encode()))

    def push(self, event):
        """An event of the host's own, to every connection (a change FrogLight's --watch brought up)."""
        for c in self.conns:
            c.sendall(mcp.encode_frame(0x1, json.dumps([event]).encode()))

    def restart(self, token):
        self.token = token
        for c in self.conns:
            try:
                c.shutdown(socket.SHUT_RDWR)
                c.close()
            except OSError:
                pass
        self.conns = []


class Endpoint(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.saved = {k: os.environ.get(k) for k in ("LILYFRAME_CACHE", "LILY_INSPECT_URL")}
        os.environ["LILYFRAME_CACHE"] = self.folder
        os.environ.pop("LILY_INSPECT_URL", None)

    def tearDown(self):
        for k, v in self.saved.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v

    def write_info(self, url):
        os.makedirs(os.path.join(self.folder, "inspector"), exist_ok=True)
        with open(os.path.join(self.folder, "inspector", "agent.json"), "w") as f:
            json.dump({"url": url, "port": 0, "token": "", "pid": 1}, f)

    def test_no_endpoint_says_how_to_start_one(self):
        with self.assertRaises(mcp.InspectorError) as e:
            mcp.find_endpoint()
        self.assertIn("--inspect-port", str(e.exception))
        answer = mcp.Server(mcp.Inspector(), out=io.StringIO()).call("inspect_context", {})
        self.assertTrue(answer["isError"])

    def test_the_url_is_found_given_or_read_from_agent_json(self):
        self.write_info("ws://127.0.0.1:1/inspector?token=a")
        self.assertEqual(mcp.find_endpoint(), "ws://127.0.0.1:1/inspector?token=a")
        self.assertEqual(mcp.find_endpoint(url="ws://127.0.0.1:2/inspector?token=b"), "ws://127.0.0.1:2/inspector?token=b")
        os.environ["LILY_INSPECT_URL"] = "ws://127.0.0.1:3/inspector?token=c"
        self.assertEqual(mcp.find_endpoint(), "ws://127.0.0.1:3/inspector?token=c")

    def test_only_the_loopback_interface(self):
        with self.assertRaises(mcp.InspectorError):
            mcp.Connection("ws://example.com:80/inspector?token=x")
        with self.assertRaises(mcp.InspectorError):
            mcp.Connection("http://127.0.0.1:80/")

    def test_answers_events_and_a_restart(self):
        stand_in = StandIn("t0")
        self.write_info(stand_in.url())
        inspector = mcp.Inspector()
        self.assertEqual(inspector.request("hello")["token"], "t0")
        heard = stand_in.heard
        self.assertIn(("pong", b"hi"), heard, "a ping is answered")
        hello = next(r for r in heard if isinstance(r, dict))
        self.assertEqual(hello, {"id": 1, "op": "hello"})
        with self.assertRaises(mcp.InspectorError) as e:
            inspector.request("nothing")
        self.assertIn("unknown request nothing", str(e.exception))
        # A pick waited for: the hover events are left out.
        threading.Timer(0.2, lambda: inspector.request("node.select", node="e5")).start()
        events = mcp.tool_events(inspector, {"wait_seconds": 5})
        self.assertEqual(events["events"], [{"event": "picked", "node": "e5"}])
        self.assertEqual(mcp.tool_events(inspector, {})["events"], [], "read once")
        # FrogLight run again: another token in agent.json; the bridge connects again by itself.
        stand_in.restart("t1")
        self.write_info(stand_in.url())
        time.sleep(0.1)
        self.assertEqual(inspector.request("hello")["token"], "t1")
        # A request that is never answered times out.
        with self.assertRaises(mcp.InspectorError):
            inspector.connection().request("slow", timeout=0.2)
        stand_in.listener.close()

    def test_a_hot_reload_is_waited_for_and_read_once(self):
        stand_in = StandIn("t0")
        self.write_info(stand_in.url())
        inspector = mcp.Inspector()
        inspector.request("hello")
        reload = {"event": "hotreload", "status": "reloaded", "kind": "restyle", "ms": 41.0, "files": ["site.css"]}
        threading.Timer(0.2, lambda: (stand_in.push({"event": "changed"}), stand_in.push(reload))).start()
        answer = mcp.tool_hot_reload(inspector, {"wait_seconds": 5})
        self.assertEqual(answer["last"], reload)
        self.assertEqual(answer["reloads"], [reload], "other events are left out")
        self.assertEqual(mcp.tool_hot_reload(inspector, {"wait_seconds": 0})["reloads"], [], "read once")
        started = time.time()
        self.assertIn("--watch", mcp.tool_hot_reload(inspector, {"wait_seconds": 0.3})["note"])
        self.assertLess(time.time() - started, 3, "waits no longer than asked")
        stand_in.listener.close()

    def test_a_wrong_token_is_refused_with_a_hint(self):
        stand_in = StandIn("right")
        with self.assertRaises(mcp.InspectorError) as e:
            mcp.Connection(f"ws://127.0.0.1:{stand_in.port}/inspector?token=wrong")
        self.assertIn("token", str(e.exception))
        stand_in.listener.close()

    def test_random_messages_from_the_endpoint_are_ignored(self):
        rng = random.Random(77)
        conn = mcp.Connection.__new__(mcp.Connection)
        conn.events = __import__("collections").deque(maxlen=500)
        conn.event_seq = 0
        conn.waiting = {}
        conn.changed = threading.Condition()
        pieces = ['[', ']', '{', '}', '"event"', '"id"', ':', '1', ',', '"x"', 'null', '"result"', '"error"']
        for _ in range(2000):
            conn._receive("".join(rng.choice(pieces) for _ in range(rng.randrange(0, 14))))


@unittest.skipUnless(os.environ.get("FROGLIGHT"), "FROGLIGHT names no FrogLight binary")
class AgainstFrogLight(unittest.TestCase):
    """The bridge against FrogLight itself, its inspector closed: what the model asks is answered, what it shows opens
    the inspector."""

    def test_a_session(self):
        folder = tempfile.mkdtemp()
        site = os.path.join(HERE, "..", "examples", "Inspector", "site")
        env = dict(os.environ, LILYFRAME_CACHE=folder, LILY_INSPECT_MOTION="0")
        froglight = subprocess.Popen(
            [os.environ["FROGLIGHT"], "--site", site, "--size", "1000x700", "--inspect-port", "0", "--exit-after", "40"],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            info = os.path.join(folder, "inspector", "agent.json")
            until = time.time() + 20
            while not os.path.exists(info):
                self.assertLess(time.time(), until, "FrogLight wrote agent.json")
                time.sleep(0.1)
            time.sleep(1.5)
            os.environ["LILYFRAME_CACHE"] = folder
            server = mcp.Server(mcp.Inspector(), out=io.StringIO())

            def tool(name, **args):
                answer = server.call(name, args)
                self.assertFalse(answer.get("isError"), (name, answer))
                text = answer["content"][0]["text"]
                return json.loads(text) if text[:1] in "[{" else text

            context = tool("inspect_context")
            self.assertEqual(context["title"], "Inspector demo")
            self.assertIsNone(context["selection"])
            cards = tool("inspect_query", text=".card")
            self.assertEqual(cards["count"], 3)
            card = cards["nodes"][0]["node"]
            tool("inspect_set_style", node=card, property="outline", value="2px solid red")
            tool("inspect_toggle_style", node=card, property="border-radius", on=False)
            self.assertEqual(len(tool("inspect_changes")["changes"]), 2)
            painted = tool("inspect_paint_at", x=100, y=150)
            self.assertTrue(any(i.get("node") == card for i in painted["items"]), painted)
            evaluated = tool("inspect_eval", code="document.querySelectorAll('.card').length")
            self.assertEqual((evaluated["type"], evaluated["value"]), ("number", "3"))
            self.assertTrue(any(r["key"] == "theme" for r in tool("inspect_storage")["items"]))
            urls = [r["url"] for r in tool("inspect_network")["records"]]
            self.assertTrue(any(u.endswith("stats.json") for u in urls), urls)
            self.assertEqual(tool("inspect_undo", steps=2)["changes"], [])
            selected = tool("inspect_select", selector=".card")
            self.assertEqual(selected["selection"], card)
            events = tool("inspect_events")["events"]
            self.assertIn({"event": "select", "node": card, "by": "mcp"}, events)
        finally:
            froglight.terminate()
            out, _ = froglight.communicate(timeout=10)
        self.assertIn("inspector: agents at ws://127.0.0.1:", out)
        self.assertIn("inspector: open", out, "the selection opened the inspector")


@unittest.skipUnless(os.environ.get("FROGLIGHT"), "FROGLIGHT names no FrogLight binary")
class HotReloadAgainstFrogLight(unittest.TestCase):
    """A site's style sheet saved while FrogLight watches it (--watch): the model waits for it and gets the change,
    with the window's capture."""

    def test_a_saved_style_sheet_is_answered(self):
        folder = tempfile.mkdtemp()
        site = os.path.join(folder, "site")
        os.makedirs(site)
        with open(os.path.join(site, "index.html"), "w") as f:
            f.write('<!DOCTYPE html><html><head><title>Watched</title><link rel="stylesheet" href="site.css"></head>'
                    '<body><h1>Watched</h1></body></html>')
        with open(os.path.join(site, "site.css"), "w") as f:
            f.write("h1 { color: green }")
        shot = os.path.join(folder, "shot.bmp")
        env = dict(os.environ, LILYFRAME_CACHE=folder, LILY_INSPECT_MOTION="0")
        froglight = subprocess.Popen(
            [os.environ["FROGLIGHT"], "--site", site, "--size", "640x480", "--hidden", "--inspect-port", "0",
             "--watch-capture", shot, "--exit-after", "40"],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            info = os.path.join(folder, "inspector", "agent.json")
            until = time.time() + 20
            while not os.path.exists(info):
                self.assertLess(time.time(), until, "FrogLight wrote agent.json")
                time.sleep(0.1)
            time.sleep(1.5)
            os.environ["LILYFRAME_CACHE"] = folder
            inspector = mcp.Inspector()
            inspector.request("hello")
            with open(os.path.join(site, "site.css"), "w") as f:
                f.write("h1 { color: red; font-size: 60px }")
            answer = mcp.tool_hot_reload(inspector, {"wait_seconds": 15})
            last = answer.get("last")
            self.assertIsNotNone(last, answer)
            self.assertEqual((last["status"], last["kind"], last["files"]), ("reloaded", "restyle", ["site.css"]))
            self.assertTrue(last["logicStatePreserved"])
            self.assertTrue(last["captured"] and os.path.exists(last["capture"]), last)
        finally:
            froglight.terminate()
            out, _ = froglight.communicate(timeout=10)
        self.assertIn('HOTRELOAD {"event":"reloaded","kind":"restyle"', out)


if __name__ == "__main__":
    unittest.main()
