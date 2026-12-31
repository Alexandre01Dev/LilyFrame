//! The two links to a page host, sockets of this machine, and the program's end of the main one: who the page host is, what
//! its page needs before its first script, then what it asks and says, handed to who answers the document (`meet::Answers`).
//!
//! A message is four bytes of length, one of kind, and a body (`lilyframe_host::electron`, whose own reader makes room for
//! 512 MB on the word of five bytes). Here the room is made as the bytes come, with a limit for each kind.

use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lilyframe_host::electron::{EVENT, FORGET, FROM_PAGE, HELLO, INIT, REQUEST};
use lilyframe_host::json::{self, Json};

use super::Compiled;
use super::host::{End, Shared};
use super::meet::{Answers, Sends};

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut PollFd, count: u32, timeout: i32) -> i32;
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut std::ffi::c_void, bytes: *mut u32) -> i32;
    fn setsockopt(fd: i32, level: i32, name: i32, value: *const std::ffi::c_void, bytes: u32) -> i32;
}

const POLLIN: i16 = 1;
const POLLOUT: i16 = 4;
const SOL_SOCKET: i32 = 0xFFFF;
const SO_NOSIGPIPE: i32 = 0x1022;
const SOL_LOCAL: i32 = 0;
const LOCAL_PEERPID: i32 = 2;

/// Which of `fds` have something for `events`, or are closed: waits until `until`, without end when None.
fn wait<const N: usize>(fds: [RawFd; N], events: i16, until: Option<Instant>) -> std::io::Result<[bool; N]> {
    loop {
        let mut asked = fds.map(|fd| PollFd { fd, events, revents: 0 });
        // (Rounded up: less than a millisecond left is still waited for.)
        let left =
            until.map_or(-1, |at| at.saturating_duration_since(Instant::now()).as_micros().div_ceil(1000).min(60_000) as i32);
        // SAFETY: `N` entries, for as long as the call.
        let found = unsafe { poll(asked.as_mut_ptr(), N as u32, left) };
        if found > 0 {
            return Ok(asked.map(|p| p.revents != 0));
        }
        if found < 0 {
            let why = std::io::Error::last_os_error();
            // (A signal of the application's.)
            if why.kind() != ErrorKind::Interrupted {
                return Err(why);
            }
        }
        if until.is_some_and(|at| Instant::now() >= at) {
            return Err(ErrorKind::TimedOut.into());
        }
    }
}

/// Waits until somebody links, a little: whether there is one.
fn knocks(listener: &UnixListener, most: Duration) -> bool {
    wait([listener.as_raw_fd()], POLLIN, Some(Instant::now() + most)).is_ok()
}

/// One end of a link. It never waits in a read or a write but in `wait`, which can be given a time.
pub struct Socket(UnixStream);

impl Socket {
    pub fn new(stream: UnixStream) -> std::io::Result<Socket> {
        stream.set_nonblocking(true)?;
        let yes = 1i32;
        // (What is written to a page host that is gone is an error here, never a signal that ends the application.)
        // SAFETY: a socket's descriptor, a number of the size said.
        let set = unsafe { setsockopt(stream.as_raw_fd(), SOL_SOCKET, SO_NOSIGPIPE, (&raw const yes).cast(), 4) };
        if set != 0 { Err(std::io::Error::last_os_error()) } else { Ok(Socket(stream)) }
    }

    /// The number of the process at the other end.
    pub fn peer(&self) -> Option<i32> {
        let (mut pid, mut bytes) = (0i32, 4u32);
        // SAFETY: a socket's descriptor, an out value of the size said.
        let got = unsafe { getsockopt(self.0.as_raw_fd(), SOL_LOCAL, LOCAL_PEERPID, (&raw mut pid).cast(), &mut bytes) };
        (got == 0 && pid > 0).then_some(pid)
    }

    /// Whoever waits on it here is freed. (Not so by the other end's shutdown: on a Mac a writer waits on when the link is
    /// full, until that end is closed.)
    pub fn shut(&self) {
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }

    /// Whether there is something to read now.
    pub fn ready(&self) -> bool {
        wait([self.0.as_raw_fd()], POLLIN, Some(Instant::now())).is_ok()
    }

    pub fn until(&self, until: Option<Instant>) -> Reader<'_> {
        Reader(self, until)
    }

    /// Writes a message, its body in parts; it is whole before `until`, or it is an error and the link is of no use any more.
    pub fn write(&self, kind: u8, parts: &[&[u8]], until: Option<Instant>) -> std::io::Result<()> {
        let bytes = 1 + parts.iter().map(|p| p.len()).sum::<usize>();
        let length = u32::try_from(bytes).map_err(|_| std::io::Error::other("a message too long"))?;
        // (A small message goes in one piece; the body of a large one is not copied to be sent.)
        const SMALL: usize = 32 << 10;
        let mut piece = Vec::with_capacity(4 + bytes.min(SMALL));
        piece.extend_from_slice(&length.to_le_bytes());
        piece.push(kind);
        for part in parts {
            if piece.len() + part.len() <= SMALL {
                piece.extend_from_slice(part);
            } else {
                self.write_all(&piece, until)?;
                piece.clear();
                self.write_all(part, until)?;
            }
        }
        self.write_all(&piece, until)
    }

    fn write_all(&self, mut bytes: &[u8], until: Option<Instant>) -> std::io::Result<()> {
        while !bytes.is_empty() {
            match (&self.0).write(bytes) {
                Ok(0) => return Err(ErrorKind::WriteZero.into()),
                Ok(n) => bytes = &bytes[n..],
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    wait([self.0.as_raw_fd()], POLLOUT, until)?;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
            // (Said here too: one that takes a byte at a time never makes `wait` wait long.)
            if !bytes.is_empty() && until.is_some_and(|at| Instant::now() >= at) {
                return Err(ErrorKind::TimedOut.into());
            }
        }
        Ok(())
    }
}

/// Reads a socket until a time.
pub struct Reader<'a>(&'a Socket, Option<Instant>);

impl Read for Reader<'_> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        loop {
            match (&self.0.0).read(into) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    wait([self.0.0.as_raw_fd()], POLLIN, self.1)?;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                read => return read,
            }
            if self.1.is_some_and(|at| Instant::now() >= at) {
                return Err(ErrorKind::TimedOut.into());
            }
        }
    }
}

/// The longest body of a kind: up to `kept` it is given, up to `most` it is read over and dropped, past it an error.
/// A kind that does not exist is `NO_KIND`.
#[derive(Clone, Copy, PartialEq)]
pub struct Room {
    pub kept: usize,
    pub most: usize,
}

pub const NO_KIND: Room = Room { kept: 0, most: 0 };

impl Room {
    pub const fn whole(bytes: usize) -> Room {
        Room { kept: bytes, most: bytes }
    }
}

/// The next message; None: the link was closed after the last one. What no page host sends is `InvalidData`.
pub fn read(from: &mut impl Read, room: impl Fn(u8) -> Room) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let wrong = |why: String| std::io::Error::new(ErrorKind::InvalidData, why);
    loop {
        let mut head = [0u8; 5];
        let mut got = 0;
        while got < head.len() {
            match from.read(&mut head[got..])? {
                0 if got == 0 => return Ok(None),
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                n => got += n,
            }
        }
        let [a, b, c, d, kind] = head;
        let Some(length) = (u32::from_le_bytes([a, b, c, d]) as usize).checked_sub(1) else {
            return Err(wrong("an empty message".to_owned()));
        };
        let room = room(kind);
        if room == NO_KIND {
            return Err(wrong(format!("a message of a kind that does not exist ({kind})")));
        }
        if length > room.most {
            return Err(wrong(format!("a message of {length} bytes (kind {kind})")));
        }
        let mut body = from.take(length as u64);
        if length > room.kept {
            if std::io::copy(&mut body, &mut std::io::sink())? < length as u64 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            continue;
        }
        // (The room grows with what came, not with what was said.)
        let mut bytes = Vec::with_capacity(length.min(16 << 10));
        if body.read_to_end(&mut bytes)? < length {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        return Ok(Some((kind, bytes)));
    }
}

/// Text cut to `most` bytes, between two characters.
pub fn cut(text: &str, most: usize) -> &str {
    &text[..text.floor_char_boundary(most)]
}

/// How long the page host has to link, and to be linked to.
const LINKED: Duration = Duration::from_secs(10);
/// How long a message waits to be read by the page host.
pub const WRITTEN: Duration = Duration::from_secs(10);
const HELLO_ROOM: Room = Room::whole(4 << 10);
/// What a page posts to the program: a storage of 5 MB and a form come this way from honest sites.
const SAID_ROOM: Room = Room { kept: 8 << 20, most: 64 << 20 };
const EVENT_ROOM: Room = Room { kept: 1 << 20, most: 64 << 20 };
const REQUEST_ROOM: Room = Room::whole(64 << 20);
/// How deep the engine's own small messages go.
const DEPTH: u32 = 16;
const TITLE: usize = 4 << 10;
const OPENED: usize = 8 << 10;

/// The program's end of the main link, on its thread.
pub struct Main {
    pub shared: Arc<Shared>,
    pub answers: Arc<dyn Answers>,
    pub listener: UnixListener,
    pub listener_file: PathBuf,
    /// Where froglight says the addresses it would open in the user's browser.
    pub opened: UnixDatagram,
    pub child: i32,
    pub secret: String,
    pub init: String,
}

impl Main {
    /// Links, calls `linked`, then hands over what comes until the link is closed.
    pub fn run(self, linked: impl FnOnce(Instant) -> Result<(), String>) {
        let Main { shared, answers, listener, listener_file, opened, child, secret, init } = self;
        let until = Instant::now() + LINKED;
        let met = meet(&shared, &listener, child, &secret, until);
        // (From here on nobody else can link: whatever knows the secret and the name is too late.)
        drop(listener);
        let _ = std::fs::remove_file(&listener_file);
        let socket = match met {
            Ok(Some(socket)) => socket,
            Ok(None) => return,
            Err(why) => return shared.end(End::Rule(why)),
        };
        if !shared.takes(&socket) || !shared.send(INIT, &[init.as_bytes()]) {
            return;
        }
        if let Err(why) = linked(until) {
            return shared.end(End::Rule(why));
        }
        let to: Arc<dyn Sends> = shared.clone();
        loop {
            match wait([socket.0.as_raw_fd(), opened.as_raw_fd()], POLLIN, None) {
                Ok([main, other]) => {
                    if other {
                        opens(&shared, &opened);
                    }
                    if !main {
                        continue;
                    }
                }
                Err(_) => return shared.end(End::Closed),
            }
            let room = |kind| match kind {
                FROM_PAGE => SAID_ROOM,
                EVENT => EVENT_ROOM,
                REQUEST => REQUEST_ROOM,
                FORGET => Room::whole(8),
                _ => NO_KIND,
            };
            let heard = match read(&mut socket.until(None), room) {
                Ok(Some((kind, body))) => hear(&shared, &*answers, &to, kind, &body),
                Err(e) if e.kind() == ErrorKind::InvalidData => Err(e.to_string()),
                Ok(None) | Err(_) => return shared.end(End::Closed),
            };
            if let Err(why) = heard {
                return shared.end(End::Rule(format!("the page's process sent {why}")));
            }
        }
    }
}

/// The link of the process `child`, which says the secret first; None: it is over.
fn meet(
    shared: &Shared,
    listener: &UnixListener,
    child: i32,
    secret: &str,
    until: Instant,
) -> Result<Option<Arc<Socket>>, String> {
    let socket = loop {
        if shared.is_over() {
            return Ok(None);
        }
        if Instant::now() >= until {
            return Err("the page's process did not start in time".to_owned());
        }
        // (By small steps: a listener cannot be told that the process is over.)
        if !knocks(listener, Duration::from_millis(20)) {
            continue;
        }
        let Ok((stream, _)) = listener.accept() else { continue };
        // Another's is closed, whatever it knows, and the wait goes on.
        if let Ok(socket) = Socket::new(stream)
            && socket.peer() == Some(child)
        {
            break Arc::new(socket);
        }
    };
    if !shared.shuts(&socket) {
        return Ok(None);
    }
    let first = read(&mut socket.until(Some(until)), |kind| if kind == HELLO { HELLO_ROOM } else { NO_KIND });
    let said = match first {
        Ok(Some((_, body))) => String::from_utf8(body).ok().and_then(|t| json::parse_limited(&t, DEPTH)),
        Err(e) if e.kind() == ErrorKind::TimedOut => return Err("the page's process did not say who it is".to_owned()),
        Err(e) if e.kind() == ErrorKind::InvalidData => return Err(format!("the page's process sent {e}")),
        Ok(None) | Err(_) => {
            shared.end(End::Closed);
            return Ok(None);
        }
    };
    let said = said.ok_or("the page's process did not say who it is")?;
    let window = said.get("window").and_then(Json::num) == Some(f64::from(super::host::WINDOW));
    if !window || said.get("token").and_then(Json::str) != Some(secret) {
        return Err("the page's process did not say the secret it was given".to_owned());
    }
    Ok(Some(socket))
}

/// One message of the page host's; the error is what it is, as `Main::run` ends the sentence.
fn hear(shared: &Shared, answers: &dyn Answers, to: &Arc<dyn Sends>, kind: u8, body: &[u8]) -> Result<(), String> {
    let text = |bytes| std::str::from_utf8(bytes).map_err(|_| format!("a message that is no text (kind {kind})"));
    let number = |bytes: &[u8]| bytes.first_chunk::<8>().map(|n| u64::from_le_bytes(*n)).ok_or("a request without a number");
    match kind {
        REQUEST => answers.asked(to, number(body)?, text(&body[8..])?),
        FORGET => answers.forgotten(number(body)?),
        FROM_PAGE => answers.said(to, text(body)?),
        _ => {
            let body = text(body)?;
            let event = json::parse_limited(body, DEPTH).ok_or("an event that is no JSON")?;
            let said = |member: &str| event.get(member).and_then(Json::str);
            match said("ev").unwrap_or_default() {
                "page-title-updated" => {
                    let title = cut(said("title").unwrap_or_default(), TITLE).to_owned();
                    shared.tell(|news| news.title = Some(title));
                }
                "did-finish-load" => shared.tell(|news| news.loaded = true),
                "compiled" => {
                    let number = |member: &str| event.get(member).and_then(Json::num).filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0);
                    let from = ["cache", "partial"].into_iter().find(|from| said("from") == Some(from)).unwrap_or("all");
                    let (reused, total) = (number("reused") as u32, number("total") as u32);
                    let compiled = Compiled { from, reused: reused.min(total), total, ms: number("ms") as f32 };
                    shared.tell(|news| news.compiled = Some(compiled));
                }
                "view-out-failed" => {
                    let why = cut(said("why").unwrap_or("it did not say why"), 200).to_owned();
                    shared.end(End::Rule(format!("the page cannot be drawn: {why}")));
                }
                name @ ("frame-loaded" | "frame-gone" | "held") => answers.event(name, body),
                _ => {}
            }
        }
    }
    Ok(())
}

/// The addresses that came by the other socket, one a datagram: whoever may write in the document's folder may send one, so
/// the application asks for a press or a key of the user's before it does anything with it (`Host::gesture`).
fn opens(shared: &Shared, opened: &UnixDatagram) {
    let mut bytes = vec![0u8; OPENED + 1];
    // (A few at a time: the page's own messages have their turn.)
    for _ in 0..8 {
        let Ok(n) = opened.recv(&mut bytes) else { return };
        if let Some(address) = bytes.get(..n).filter(|b| b.len() <= OPENED).and_then(|b| std::str::from_utf8(b).ok()) {
            shared.tell(|news| news.open(address));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: u8, body: &[u8]) -> Vec<u8> {
        let mut out = (body.len() as u32 + 1).to_le_bytes().to_vec();
        out.push(kind);
        out.extend_from_slice(body);
        out
    }

    fn room(kind: u8) -> Room {
        match kind {
            1 => Room { kept: 4, most: 10 },
            2 => Room::whole(3),
            _ => NO_KIND,
        }
    }

    #[test]
    fn a_message_has_the_room_of_its_kind() {
        let all = [message(1, b"abcd"), message(1, b"too long"), message(2, b""), message(2, b"xyz")].concat();
        let mut from = &all[..];
        let mut next = || read(&mut from, room).unwrap();
        // (The second is read over.)
        assert_eq!(
            [next(), next(), next(), next()],
            [Some((1, b"abcd".into())), Some((2, vec![])), Some((2, b"xyz".into())), None]
        );
        let wrong = |bytes: &[u8]| read(&mut &bytes[..], room).unwrap_err().kind();
        assert_eq!(wrong(&message(1, b"longer than ten")), ErrorKind::InvalidData);
        assert_eq!(wrong(&message(3, b"")), ErrorKind::InvalidData);
        assert_eq!(wrong(&[0, 0, 0, 0, 1]), ErrorKind::InvalidData);
        assert_eq!(wrong(&[255, 255, 255, 255, 1]), ErrorKind::InvalidData);
        // Cut short: in its head, in its body, in one that is read over.
        assert_eq!(wrong(&[5, 0]), ErrorKind::UnexpectedEof);
        assert_eq!(wrong(&message(1, b"abcd")[..7]), ErrorKind::UnexpectedEof);
        assert_eq!(wrong(&message(1, b"too long")[..9]), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn a_link_waits_for_a_time_and_no_longer() {
        let (a, b) = UnixStream::pair().unwrap();
        let (a, b) = (Socket::new(a).unwrap(), Socket::new(b).unwrap());
        assert_eq!(a.peer(), Some(std::process::id() as i32));
        let soon = || Some(Instant::now() + Duration::from_millis(30));
        assert_eq!(read(&mut b.until(soon()), room).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(!b.ready());
        a.write(2, &[b"x", b"yz"], None).unwrap();
        assert!(b.ready());
        assert_eq!(read(&mut b.until(soon()), room).unwrap(), Some((2, b"xyz".to_vec())));
        // Nobody reads: the writing gives up.
        let large = vec![7u8; 4 << 20];
        assert_eq!(a.write(1, &[b"head", &large], soon()).unwrap_err().kind(), ErrorKind::TimedOut);
        // Shut on this side, as at the end of a page host, it frees whoever writes without a time.
        std::thread::scope(|s| {
            let writes = s.spawn(|| a.write(1, &[&large], None));
            std::thread::sleep(Duration::from_millis(50));
            a.shut();
            assert!(writes.join().unwrap().is_err());
        });
        assert!(read(&mut b.until(None), room).is_err(), "cut in the middle of a message");
    }

    #[test]
    fn a_large_message_goes_whole() {
        let (a, b) = UnixStream::pair().unwrap();
        let (a, b) = (Socket::new(a).unwrap(), Socket::new(b).unwrap());
        let large: Vec<u8> = (0..3_000_000u32).map(|i| i as u8).collect();
        std::thread::scope(|s| {
            s.spawn(|| a.write(9, &[b"head", &large, b"tail"], None).unwrap());
            let (kind, body) = read(&mut b.until(None), |_| Room::whole(8 << 20)).unwrap().unwrap();
            assert!(kind == 9 && body.starts_with(b"head") && body.ends_with(b"tail") && body[4..4 + large.len()] == large[..]);
        });
    }
}
