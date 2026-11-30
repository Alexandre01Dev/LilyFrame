//! The inspector served to agents (docs/inspector.md, "Plugins and agents"). It speaks the UI's protocol over a
//! WebSocket on the loopback interface: `ws://127.0.0.1:<port>/inspector?token=…`. An LLM agent connects there,
//! directly or through the MCP bridge (`scripts/inspector-mcp.py`). It sends the same requests as the UI, gets the same
//! answers, and gets the events, so it follows what the user picks.
//!
//! The server owns no thread. The host calls `poll` on its own loop, which:
//!
//! - takes new connections;
//! - reads what came;
//! - answers the handshakes;
//! - hands back the requests;
//! - writes what is waiting to be sent.
//!
//! Every socket is non-blocking, so a slow or stuck agent never holds the window's frame.
//!
//! Who may connect:
//!
//! - only from the loopback interface;
//! - only with the token made at start, in the query (`?token=`) or as `Authorization: Bearer <token>`;
//! - never from a browser: a handshake with an `Origin` header is refused, so no web page can reach the inspector even
//!   if it guessed the port;
//! - at most `MAX_CONNECTIONS` at once.
//!
//! A message is at most `MAX_MESSAGE` bytes. The host writes the token to a file only its user can read (`write_info`),
//! where the bridge finds it.
//!
//! `AgentClient` is the other end, for the inspector in a window of its own: another process shows the UI and passes
//! its requests to the inspected page's host over this endpoint, as an agent would.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The protocol's path.
pub const PATH: &str = "/inspector";
/// Agents connected at once; the next is refused.
pub const MAX_CONNECTIONS: usize = 8;
/// A handshake's head, in bytes.
const MAX_HANDSHAKE: usize = 8 * 1024;
/// A message, all its fragments together, in bytes.
pub const MAX_MESSAGE: usize = 4 << 20;
/// What may wait to be sent to one agent before it is dropped as stuck.
const MAX_PENDING_OUT: usize = 64 << 20;
/// The GUID RFC 6455 appends to the client's key.
const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

const OP_CONTINUATION: u8 = 0x0;
const OP_TEXT: u8 = 0x1;
const OP_BINARY: u8 = 0x2;
const OP_CLOSE: u8 = 0x8;
const OP_PING: u8 = 0x9;
const OP_PONG: u8 = 0xA;

/// What `poll` saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentEvent {
    /// An agent finished its handshake. `name` is what it called itself (`?name=`), or "agent".
    Connected { id: u64, name: String },
    /// A request (or a batch, a JSON array), as text.
    Request { id: u64, text: String },
    /// An agent left, or was dropped.
    Left { id: u64, name: String },
}

/// A connection's state.
struct Conn {
    id: u64,
    stream: TcpStream,
    name: String,
    /// The handshake is done.
    open: bool,
    /// Bytes read and not yet understood.
    input: Vec<u8>,
    /// Bytes waiting to be written.
    output: Vec<u8>,
    /// A fragmented message's parts so far, and its opcode.
    message: Vec<u8>,
    message_op: Option<u8>,
    /// Dropped after what is waiting is written (a refused handshake's answer, a close).
    closing: bool,
    /// Gone: removed at the end of the poll.
    dead: bool,
}

/// The server. Dropping it closes every connection and removes the file `write_info` wrote.
pub struct AgentServer {
    listener: TcpListener,
    port: u16,
    token: String,
    conns: Vec<Conn>,
    next_id: u64,
    info_file: Option<PathBuf>,
}

impl AgentServer {
    /// Listens on 127.0.0.1:`port` (0: a port the system picks), with a new random token.
    pub fn bind(port: u16) -> io::Result<AgentServer> {
        AgentServer::bind_with_token(port, &new_token())
    }

    /// Listens with the given token (tests, or a host that keeps one).
    pub fn bind_with_token(port: u16, token: &str) -> io::Result<AgentServer> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(AgentServer { listener, port, token: token.to_string(), conns: Vec::new(), next_id: 1, info_file: None })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// The address an agent connects to, with the token.
    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}{PATH}?token={}", self.port, self.token)
    }

    /// The agents connected (their handshakes done).
    pub fn connected(&self) -> usize {
        self.conns.iter().filter(|c| c.open && !c.dead).count()
    }

    /// The name of agent `id`, while it is connected.
    pub fn name_of(&self, id: u64) -> Option<&str> {
        self.conns.iter().find(|c| c.id == id && c.open).map(|c| c.name.as_str())
    }

    /// Writes `agent.json` (`{"url", "port", "token", "pid"}`) into `folder`, readable by its owner only, where the
    /// bridge finds it. It is removed when the server is dropped.
    pub fn write_info(&mut self, folder: &Path) -> io::Result<PathBuf> {
        let path = folder.join("agent.json");
        let text = format!(
            "{{\"url\":{},\"port\":{},\"token\":{},\"pid\":{}}}\n",
            crate::json::quote(&self.url()),
            self.port,
            crate::json::quote(&self.token),
            std::process::id()
        );
        let _ = std::fs::remove_file(&path);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        file.write_all(text.as_bytes())?;
        self.info_file = Some(path.clone());
        Ok(path)
    }

    /// Takes new connections, reads and answers what came, writes what waits. Never blocks.
    pub fn poll(&mut self) -> Vec<AgentEvent> {
        let mut events = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((stream, addr)) => {
                    // Loopback only (the listener is bound there; a second check costs nothing), and so many at once.
                    let live = self.conns.iter().filter(|c| !c.dead).count();
                    if !addr.ip().is_loopback() || live >= MAX_CONNECTIONS || stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    let _ = stream.set_nodelay(true);
                    let id = self.next_id;
                    self.next_id += 1;
                    self.conns.push(Conn {
                        id,
                        stream,
                        name: String::new(),
                        open: false,
                        input: Vec::new(),
                        output: Vec::new(),
                        message: Vec::new(),
                        message_op: None,
                        closing: false,
                        dead: false,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        let token = self.token.clone();
        for c in &mut self.conns {
            c.read();
            if !c.dead && !c.closing {
                c.understand(&token, self.port, &mut events);
            }
            c.flush();
            if c.dead && c.open {
                c.open = false;
                events.push(AgentEvent::Left { id: c.id, name: c.name.clone() });
            }
        }
        self.conns.retain(|c| !c.dead);
        events
    }

    /// Sends a text message to agent `id` (an answer). False when it is not connected.
    pub fn send(&mut self, id: u64, text: &str) -> bool {
        let Some(c) = self.conns.iter_mut().find(|c| c.id == id && c.open && !c.closing && !c.dead) else { return false };
        c.queue(&encode_frame(OP_TEXT, text.as_bytes(), None));
        c.flush();
        true
    }

    /// Closes agent `id`'s connection (a normal close, 1000): it is dropped once that is written, and `poll` says it left.
    pub fn close(&mut self, id: u64) {
        if let Some(c) = self.conns.iter_mut().find(|c| c.id == id && c.open && !c.closing && !c.dead) {
            c.queue(&encode_frame(OP_CLOSE, &1000u16.to_be_bytes(), None));
            c.closing = true;
            c.flush();
        }
    }

    /// Sends a text message to every agent connected (an event).
    pub fn broadcast(&mut self, text: &str) {
        let frame = encode_frame(OP_TEXT, text.as_bytes(), None);
        for c in self.conns.iter_mut().filter(|c| c.open && !c.closing && !c.dead) {
            c.queue(&frame);
            c.flush();
        }
    }
}

impl Drop for AgentServer {
    fn drop(&mut self) {
        for c in &mut self.conns {
            if c.open {
                c.queue(&encode_frame(OP_CLOSE, &1001u16.to_be_bytes(), None));
                c.flush();
            }
        }
        if let Some(p) = self.info_file.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Conn {
    fn read(&mut self) {
        let mut buf = [0u8; 16 * 1024];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => {
                    self.dead = true;
                    return;
                }
                Ok(k) => {
                    self.input.extend_from_slice(&buf[..k]);
                    let cap = if self.open { MAX_MESSAGE + 14 } else { MAX_HANDSHAKE };
                    if self.input.len() > cap {
                        if self.open {
                            self.fail(1009);
                        } else {
                            self.refuse(431, "Request Header Fields Too Large");
                        }
                        return;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.dead = true;
                    return;
                }
            }
        }
    }

    /// The handshake, then the frames that are complete.
    fn understand(&mut self, token: &str, port: u16, events: &mut Vec<AgentEvent>) {
        if !self.open {
            let Some(end) = find(&self.input, b"\r\n\r\n") else { return };
            let head = String::from_utf8_lossy(&self.input[..end]).into_owned();
            self.input.drain(..end + 4);
            match parse_handshake(&head, token, port) {
                Ok(h) => {
                    let answer = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                        accept_key(&h.key)
                    );
                    self.queue(answer.as_bytes());
                    self.open = true;
                    self.name = h.name;
                    events.push(AgentEvent::Connected { id: self.id, name: self.name.clone() });
                }
                Err((code, reason)) => {
                    self.refuse(code, reason);
                    return;
                }
            }
        }
        loop {
            let (frame, used) = match decode_frame(&self.input, true) {
                Ok(Some(f)) => f,
                Ok(None) => return,
                Err(code) => {
                    self.fail(code);
                    return;
                }
            };
            self.input.drain(..used);
            match frame.opcode {
                OP_TEXT | OP_BINARY | OP_CONTINUATION => {
                    // A new message while one is in pieces, or a piece of none: the stream is broken.
                    match (frame.opcode, self.message_op) {
                        (OP_CONTINUATION, None) => return self.fail(1002),
                        (OP_TEXT | OP_BINARY, Some(_)) => return self.fail(1002),
                        (OP_CONTINUATION, Some(_)) => {}
                        (op, None) => self.message_op = Some(op),
                        _ => {}
                    }
                    if self.message.len() + frame.payload.len() > MAX_MESSAGE {
                        return self.fail(1009);
                    }
                    self.message.extend_from_slice(&frame.payload);
                    if frame.fin {
                        self.message_op = None;
                        match String::from_utf8(std::mem::take(&mut self.message)) {
                            Ok(text) => events.push(AgentEvent::Request { id: self.id, text }),
                            Err(_) => return self.fail(1007),
                        }
                    }
                }
                OP_PING => self.queue(&encode_frame(OP_PONG, &frame.payload, None)),
                OP_PONG => {}
                OP_CLOSE => {
                    let code = if frame.payload.len() >= 2 { [frame.payload[0], frame.payload[1]] } else { 1000u16.to_be_bytes() };
                    self.queue(&encode_frame(OP_CLOSE, &code, None));
                    self.closing = true;
                    return;
                }
                _ => return self.fail(1002),
            }
        }
    }

    /// A refused handshake: an HTTP answer, then the connection is dropped.
    fn refuse(&mut self, code: u16, reason: &str) {
        let body = format!("{code} {reason}\n");
        let answer = format!(
            "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        self.input.clear();
        self.queue(answer.as_bytes());
        self.closing = true;
    }

    /// A broken stream: a close frame with `code`, then the connection is dropped.
    fn fail(&mut self, code: u16) {
        self.input.clear();
        self.message.clear();
        if self.open {
            self.queue(&encode_frame(OP_CLOSE, &code.to_be_bytes(), None));
        }
        self.closing = true;
    }

    fn queue(&mut self, bytes: &[u8]) {
        if self.output.len() + bytes.len() > MAX_PENDING_OUT {
            // It reads nothing of what it is sent: dropped rather than kept growing.
            self.dead = true;
            return;
        }
        self.output.extend_from_slice(bytes);
    }

    fn flush(&mut self) {
        while !self.output.is_empty() && !self.dead {
            match self.stream.write(&self.output) {
                Ok(0) => self.dead = true,
                Ok(k) => {
                    self.output.drain(..k);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => self.dead = true,
            }
        }
        if self.closing && self.output.is_empty() {
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
            self.dead = true;
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// A handshake accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handshake {
    pub key: String,
    pub name: String,
}

/// Reads a handshake's head (the request line and the headers, without the blank line). The token must match. `port`
/// is the server's: the `Host` header must name the loopback interface (a page that rebinds a name to 127.0.0.1 still
/// sends its own name). Refused: `(HTTP status, reason)`.
pub fn parse_handshake(head: &str, token: &str, port: u16) -> Result<Handshake, (u16, &'static str)> {
    let mut lines = head.split("\r\n");
    let request = lines.next().unwrap_or("");
    let mut parts = request.split(' ');
    let (method, target, version) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if method != "GET" || !version.starts_with("HTTP/1.") || parts.next().is_some() {
        return Err((400, "Bad Request"));
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != PATH {
        return Err((404, "Not Found"));
    }
    let mut key = None;
    let mut upgrade = false;
    let mut connection = false;
    let mut version13 = false;
    let mut host = None;
    let mut bearer = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { return Err((400, "Bad Request")) };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "upgrade" => upgrade = value.eq_ignore_ascii_case("websocket"),
            "connection" => connection = value.split(',').any(|v| v.trim().eq_ignore_ascii_case("upgrade")),
            "sec-websocket-version" => version13 = value == "13",
            "sec-websocket-key" => key = Some(value.to_string()),
            "host" => host = Some(value.to_ascii_lowercase()),
            // Browsers always send it: no web page may reach the inspector.
            "origin" => return Err((403, "Forbidden")),
            "authorization" => {
                bearer = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer ")).map(|t| t.trim().to_string());
            }
            _ => {}
        }
    }
    let host_ok = host.as_deref().is_some_and(|h| loopback_host(h, port));
    if !host_ok {
        return Err((403, "Forbidden"));
    }
    if !upgrade || !connection || !version13 {
        return Err((400, "Bad Request"));
    }
    let Some(key) = key.filter(|k| base64_decoded_len(k) == Some(16)) else { return Err((400, "Bad Request")) };
    let mut given = bearer;
    let mut name = String::from("agent");
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "token" if given.is_none() => given = Some(percent_decode(v)),
            "name" => name = clean_name(&percent_decode(v)),
            _ => {}
        }
    }
    if !given.is_some_and(|g| same(g.as_bytes(), token.as_bytes())) {
        return Err((401, "Unauthorized"));
    }
    Ok(Handshake { key, name })
}

/// Compares in a time that does not depend on where the two differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// An agent's name as the UI shows it: letters, digits, spaces and `-_.`, at most 40 characters.
fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).take(40).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "agent".into() } else { n }
}

fn percent_decode(s: &str) -> String {
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && hex(b[i + 1]).is_some() && hex(b[i + 2]).is_some() => {
                out.push(hex(b[i + 1]).unwrap() << 4 | hex(b[i + 2]).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a `Host` header names the loopback interface (and, when it gives one, the server's port).
fn loopback_host(h: &str, port: u16) -> bool {
    let (name, given) = match h.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((addr, tail)) => (format!("[{addr}]"), tail.strip_prefix(':')),
            None => return false,
        },
        None => match h.rsplit_once(':') {
            Some((n, p)) => (n.to_string(), Some(p)),
            None => (h.to_string(), None),
        },
    };
    if given.is_some_and(|p| p.parse::<u16>().ok() != Some(port)) {
        return false;
    }
    matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// `Sec-WebSocket-Accept` for a client's `Sec-WebSocket-Key`.
pub fn accept_key(key: &str) -> String {
    base64(&sha1(format!("{key}{WS_GUID}").as_bytes()))
}

/// A frame decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// Decodes the frame at the start of `bytes`: `Ok(None)` while it is incomplete, `Ok(Some((frame, bytes used)))`, or
/// the close code a broken frame earns. `from_client`: frames must be masked (RFC 6455 5.1), and are unmasked here.
pub fn decode_frame(bytes: &[u8], from_client: bool) -> Result<Option<(Frame, usize)>, u16> {
    if bytes.len() < 2 {
        return Ok(None);
    }
    let fin = bytes[0] & 0x80 != 0;
    if bytes[0] & 0x70 != 0 {
        return Err(1002); // No extension was agreed.
    }
    let opcode = bytes[0] & 0x0F;
    let masked = bytes[1] & 0x80 != 0;
    if masked != from_client {
        return Err(1002);
    }
    let mut at = 2;
    let len = match bytes[1] & 0x7F {
        126 => {
            if bytes.len() < 4 {
                return Ok(None);
            }
            at = 4;
            u16::from_be_bytes([bytes[2], bytes[3]]) as u64
        }
        127 => {
            if bytes.len() < 10 {
                return Ok(None);
            }
            at = 10;
            u64::from_be_bytes(bytes[2..10].try_into().unwrap())
        }
        l => l as u64,
    };
    let control = opcode & 0x8 != 0;
    if control && (len > 125 || !fin) {
        return Err(1002);
    }
    if !matches!(opcode, OP_CONTINUATION | OP_TEXT | OP_BINARY | OP_CLOSE | OP_PING | OP_PONG) {
        return Err(1002);
    }
    if len > MAX_MESSAGE as u64 {
        return Err(1009);
    }
    let len = len as usize;
    let mask = if masked {
        if bytes.len() < at + 4 {
            return Ok(None);
        }
        let m = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        at += 4;
        Some(m)
    } else {
        None
    };
    if bytes.len() < at + len {
        return Ok(None);
    }
    let mut payload = bytes[at..at + len].to_vec();
    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i & 3];
        }
    }
    Ok(Some((Frame { fin, opcode, payload }, at + len)))
}

/// A whole frame (FIN set): masked with `mask` as a client sends it, plain as the server does.
pub fn encode_frame(opcode: u8, payload: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode);
    let m = if mask.is_some() { 0x80 } else { 0 };
    match payload.len() {
        l if l < 126 => out.push(m | l as u8),
        l if l <= 0xFFFF => {
            out.push(m | 126);
            out.extend_from_slice(&(l as u16).to_be_bytes());
        }
        l => {
            out.push(m | 127);
            out.extend_from_slice(&(l as u64).to_be_bytes());
        }
    }
    match mask {
        Some(k) => {
            out.extend_from_slice(&k);
            out.extend(payload.iter().enumerate().map(|(i, b)| b ^ k[i & 3]));
        }
        None => out.extend_from_slice(payload),
    }
    out
}

/// A new token: 128 random bits, as hex.
pub fn new_token() -> String {
    random_bytes::<16>().iter().map(|b| format!("{b:02x}")).collect()
}

/// `N` random bytes from the system's source (the standard library's hasher keys where /dev/urandom is missing).
fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    let from_os = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).is_ok();
    if !from_os {
        // Elsewhere, the standard library's hasher keys, which it draws from the system's random source.
        use std::hash::{BuildHasher, Hasher};
        for half in bytes.chunks_mut(8) {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
            h.write_u32(std::process::id());
            let k = h.finish().to_le_bytes();
            half.copy_from_slice(&k[..half.len()]);
        }
    }
    bytes
}

/// SHA-1 (only for the handshake's accept key, as RFC 6455 asks; nothing here relies on its strength).
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding.
pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// How many bytes a padded base64 text holds; None when it is not base64.
fn base64_decoded_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() % 4 != 0 {
        return None;
    }
    let pad = b.iter().rev().take_while(|&&c| c == b'=').count();
    if pad > 2 || !b[..b.len() - pad].iter().all(|c| B64.contains(c)) {
        return None;
    }
    Some(b.len() / 4 * 3 - pad)
}

/// A client of an `AgentServer`: what a detached inspector window (another process) talks to the inspected page's host
/// with. A thread of its own reads; the writes are the caller's (and the reader's pongs), one frame at a time.
pub struct AgentClient {
    writer: Arc<Mutex<TcpStream>>,
    closed: Arc<AtomicBool>,
}

impl AgentClient {
    /// Connects to `url` (`ws://127.0.0.1:<port>/inspector?token=…&name=…`, a loopback address only) and does the
    /// handshake before it returns. Then `on_message` runs on the reading thread with each text message, and once with
    /// None when the link is closed (by either end, or broken).
    pub fn connect(url: &str, mut on_message: impl FnMut(Option<String>) + Send + 'static) -> io::Result<AgentClient> {
        let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidInput, format!("{why}: {url}"));
        let rest = url.strip_prefix("ws://").ok_or_else(|| bad("not a ws:// address"))?;
        let (authority, target) = rest.split_at(rest.find('/').ok_or_else(|| bad("no path"))?);
        let (host, port) = authority.rsplit_once(':').ok_or_else(|| bad("no port"))?;
        let port: u16 = port.parse().map_err(|_| bad("not a port"))?;
        if !matches!(host, "127.0.0.1" | "localhost") {
            return Err(bad("not the loopback interface"));
        }
        let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(3))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let key = base64(&random_bytes::<16>());
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(request.as_bytes())?;
        // The answer's head, and whatever came after it (the first frames).
        let mut got = Vec::new();
        let end = loop {
            if let Some(i) = find(&got, b"\r\n\r\n") {
                break i;
            }
            if got.len() > MAX_HANDSHAKE {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "the handshake's answer is too long"));
            }
            let mut chunk = [0u8; 1024];
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "closed during the handshake"));
            }
            got.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&got[..end]).into_owned();
        let status = head.lines().next().unwrap_or("");
        if !status.starts_with("HTTP/1.1 101") {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("refused: {status}")));
        }
        let accept = head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim().eq_ignore_ascii_case("sec-websocket-accept").then(|| v.trim().to_string())
        });
        if accept.as_deref() != Some(accept_key(&key).as_str()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the handshake's accept key is wrong"));
        }
        stream.set_read_timeout(None)?;
        let leftover = got[end + 4..].to_vec();
        let writer = Arc::new(Mutex::new(stream.try_clone()?));
        let closed = Arc::new(AtomicBool::new(false));
        let (w, c) = (writer.clone(), closed.clone());
        std::thread::Builder::new().name("inspector-link".into()).spawn(move || {
            read_frames(stream, leftover, &w, &mut on_message);
            c.store(true, Ordering::SeqCst);
            on_message(None);
        })?;
        Ok(AgentClient { writer, closed })
    }

    /// Sends one text message.
    pub fn send(&self, text: &str) -> io::Result<()> {
        if self.is_closed() {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "the link is closed"));
        }
        let frame = encode_frame(OP_TEXT, text.as_bytes(), Some(random_bytes::<4>()));
        self.writer.lock().map_err(|_| io::Error::other("poisoned"))?.write_all(&frame)
    }

    /// Whether the link is closed (the reading thread has ended).
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Closes the link (a close frame, then the socket shut): the reading thread ends.
    pub fn close(&self) {
        if let Ok(mut s) = self.writer.lock() {
            let _ = s.write_all(&encode_frame(OP_CLOSE, &1000u16.to_be_bytes(), Some(random_bytes::<4>())));
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Drop for AgentClient {
    fn drop(&mut self) {
        self.close();
    }
}

/// The client's reading: text messages (fragmented or not) to `on_message`, pings answered, until a close or an error.
fn read_frames(mut stream: TcpStream, mut buf: Vec<u8>, writer: &Mutex<TcpStream>, on_message: &mut dyn FnMut(Option<String>)) {
    let mut message: Option<Vec<u8>> = None;
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        loop {
            let (frame, used) = match decode_frame(&buf, false) {
                Ok(Some(f)) => f,
                Ok(None) => break,
                Err(_) => return,
            };
            buf.drain(..used);
            match frame.opcode {
                OP_TEXT => {
                    if frame.fin {
                        on_message(Some(String::from_utf8_lossy(&frame.payload).into_owned()));
                    } else {
                        message = Some(frame.payload);
                    }
                }
                OP_CONTINUATION => {
                    let Some(m) = message.as_mut() else { return };
                    m.extend_from_slice(&frame.payload);
                    if m.len() > MAX_MESSAGE {
                        return;
                    }
                    if frame.fin {
                        let m = message.take().unwrap();
                        on_message(Some(String::from_utf8_lossy(&m).into_owned()));
                    }
                }
                OP_PING => {
                    if let Ok(mut w) = writer.lock() {
                        let _ = w.write_all(&encode_frame(OP_PONG, &frame.payload, Some(random_bytes::<4>())));
                    }
                }
                OP_CLOSE => {
                    if let Ok(mut w) = writer.lock() {
                        let _ = w.write_all(&encode_frame(OP_CLOSE, &frame.payload.get(..2).unwrap_or(&[]), Some(random_bytes::<4>())));
                        let _ = w.shutdown(std::net::Shutdown::Both);
                    }
                    return;
                }
                _ => {}
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

#[cfg(test)]
#[path = "inspect_agent_tests.rs"]
mod tests;
