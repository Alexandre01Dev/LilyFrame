//! The node runtime's input and output off the isolate's thread: a pool for fs and dns, and a thread for each stream
//! (a socket's or a child's pipe) reading it, another writing it. Each one tells the isolate through its event channel.

use super::Event;
use super::sys::{Arg, Done, Failure, Payload};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Job = Box<dyn FnOnce() + Send>;

/// The threads fs's and dns's callbacks wait on (libuv's pool: four).
pub struct Pool {
    jobs: Option<Sender<Job>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Pool {
    pub fn new() -> Pool {
        Pool { jobs: None, threads: Vec::new() }
    }

    /// `work` on a thread of the pool, its result sent as the request `req`'s.
    pub fn run(&mut self, events: &Sender<Event>, req: u32, work: impl FnOnce() -> Done + Send + 'static) {
        if self.jobs.is_none() {
            let (tx, rx) = mpsc::channel::<Job>();
            let rx = Arc::new(Mutex::new(rx));
            for i in 0..4 {
                let rx = rx.clone();
                let t = std::thread::Builder::new().name(format!("lfjs-node-pool-{i}")).stack_size(256 * 1024).spawn(move || {
                    loop {
                        let job = { rx.lock().ok().and_then(|r| r.recv().ok()) };
                        match job {
                            Some(job) => job(),
                            None => break,
                        }
                    }
                });
                if let Ok(t) = t {
                    self.threads.push(t);
                }
            }
            self.jobs = Some(tx);
        }
        let events = events.clone();
        let job: Job = Box::new(move || {
            let _ = events.send(Event::Op(req, work()));
        });
        if let Some(j) = &self.jobs {
            let _ = j.send(job);
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.jobs = None;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// A connected socket.
pub enum Sock {
    Unix(UnixStream),
    Tcp(TcpStream),
}

impl Sock {
    pub fn try_clone(&self) -> std::io::Result<Sock> {
        Ok(match self {
            Sock::Unix(s) => Sock::Unix(s.try_clone()?),
            Sock::Tcp(s) => Sock::Tcp(s.try_clone()?),
        })
    }
    pub fn shutdown(&self, how: Shutdown) {
        let _ = match self {
            Sock::Unix(s) => s.shutdown(how),
            Sock::Tcp(s) => s.shutdown(how),
        };
    }
    /// The local address and port (and family), or the peer's with `remote`.
    pub fn address(&self, remote: bool) -> Option<(String, u16, u8)> {
        match self {
            Sock::Unix(s) => {
                let a = if remote { s.peer_addr() } else { s.local_addr() }.ok()?;
                Some((a.as_pathname().map(super::sys::os_str).unwrap_or_default(), 0, 0))
            }
            Sock::Tcp(s) => {
                let a = if remote { s.peer_addr() } else { s.local_addr() }.ok()?;
                Some((a.ip().to_string(), a.port(), if a.is_ipv4() { 4 } else { 6 }))
            }
        }
    }
    pub fn set_no_delay(&self, on: bool) {
        if let Sock::Tcp(s) = self {
            let _ = s.set_nodelay(on);
        }
    }
}

impl Read for Sock {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Sock::Unix(s) => s.read(buf),
            Sock::Tcp(s) => s.read(buf),
        }
    }
}

impl Write for Sock {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Sock::Unix(s) => s.write(buf),
            Sock::Tcp(s) => s.write(buf),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Reads `from` until its end, each chunk an event of `id`'s.
pub fn read_loop(id: u32, mut from: impl Read + Send + 'static, events: Sender<Event>) {
    let _ = std::thread::Builder::new().name(format!("lfjs-node-read-{id}")).stack_size(128 * 1024).spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match from.read(&mut buf) {
                Ok(0) => {
                    let _ = events.send(Event::End(id));
                    break;
                }
                Ok(n) => {
                    if events.send(Event::Data(id, buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    // A socket closed by this side reads as reset or not connected: an end.
                    let _ = match e.raw_os_error() {
                        Some(libc::ENOTCONN) | Some(libc::EBADF) => events.send(Event::End(id)),
                        _ => events.send(Event::Error(id, Failure::io(&e, "read"))),
                    };
                    break;
                }
            }
        }
    });
}

pub enum WriteCmd {
    Data(Vec<u8>),
    End,
}

/// The writing half of a stream: its thread writes what it is given in order, each chunk an event once written.
pub struct Writer {
    pub tx: Sender<WriteCmd>,
}

pub fn writer(id: u32, mut to: Box<dyn Write + Send>, end: Option<Box<dyn FnOnce() + Send>>, events: Sender<Event>) -> Writer {
    let (tx, rx) = mpsc::channel::<WriteCmd>();
    let _ = std::thread::Builder::new().name(format!("lfjs-node-write-{id}")).stack_size(128 * 1024).spawn(move || {
        let mut end = end;
        while let Ok(cmd) = rx.recv() {
            match cmd {
                WriteCmd::Data(b) => {
                    if let Err(e) = to.write_all(&b) {
                        let _ = events.send(Event::Error(id, Failure::io(&e, "write")));
                        break;
                    }
                    let _ = events.send(Event::Written(id));
                }
                WriteCmd::End => {
                    let _ = to.flush();
                    if let Some(f) = end.take() {
                        f();
                    }
                    break;
                }
            }
        }
        drop(to);
    });
    Writer { tx }
}

/// Connects to `path` (a Unix socket) or `host`:`port` on a thread of its own; the socket then sent to the isolate.
pub fn connect(id: u32, path: Option<String>, host: String, port: u16, events: Sender<Event>) {
    let _ = std::thread::Builder::new().name(format!("lfjs-node-connect-{id}")).stack_size(128 * 1024).spawn(move || {
        let sock = match &path {
            Some(p) => UnixStream::connect(p).map(Sock::Unix).map_err(|e| Failure::io(&e, "connect").path(p)),
            None => {
                let addrs: Vec<_> = match (host.as_str(), port).to_socket_addrs() {
                    Ok(a) => a.collect(),
                    Err(_) => {
                        let _ = events.send(Event::Error(id, Failure::text(libc::ENOENT, &format!("getaddrinfo ENOTFOUND {host}"))));
                        return;
                    }
                };
                let mut last = Failure::new(libc::ECONNREFUSED, "connect");
                let mut ok = None;
                for a in addrs {
                    match TcpStream::connect_timeout(&a, Duration::from_secs(30)) {
                        Ok(s) => {
                            ok = Some(s);
                            break;
                        }
                        Err(e) => last = Failure::io(&e, "connect").path(&format!("{}:{}", a.ip(), a.port())),
                    }
                }
                ok.map(Sock::Tcp).ok_or(last)
            }
        };
        match sock {
            Ok(s) => match s.try_clone() {
                Ok(reader) => {
                    if events.send(Event::Connected(id, s)).is_ok() {
                        read_loop(id, reader, events);
                    }
                }
                Err(e) => {
                    let _ = events.send(Event::Error(id, Failure::io(&e, "connect")));
                }
            },
            Err(f) => {
                let _ = events.send(Event::Error(id, f));
            }
        }
    });
}

static NEXT_ACCEPTED: AtomicU32 = AtomicU32::new(1 << 30);

/// A listening socket: its thread accepts until closed.
pub struct Server {
    closed: Arc<AtomicBool>,
    path: Option<String>,
    port: u16,
}

impl Server {
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        // The accepting thread wakes on a connection.
        match &self.path {
            Some(p) => {
                let _ = UnixStream::connect(p);
                let _ = std::fs::remove_file(p);
            }
            None => {
                let _ = TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(200));
            }
        }
    }
}

/// Listens on `path` or `host`:`port`; the port bound (the one the system chose for 0).
pub fn listen(id: u32, path: Option<String>, host: String, port: u16, events: Sender<Event>) -> Result<(Server, u16), Failure> {
    let closed = Arc::new(AtomicBool::new(false));
    let c = closed.clone();
    let spawn = |f: Box<dyn FnOnce() + Send>| {
        let _ = std::thread::Builder::new().name(format!("lfjs-node-accept-{id}")).stack_size(128 * 1024).spawn(f);
    };
    match path {
        Some(p) => {
            let l = UnixListener::bind(&p).map_err(|e| Failure::io(&e, "listen").path(&p))?;
            spawn(Box::new(move || {
                for conn in l.incoming() {
                    if c.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(s) = conn {
                        accepted(id, Sock::Unix(s), &events);
                    }
                }
            }));
            Ok((Server { closed, path: Some(p), port: 0 }, 0))
        }
        None => {
            let h = if host.is_empty() || host == "::" { "0.0.0.0".to_string() } else { host };
            let l = TcpListener::bind((h.as_str(), port)).map_err(|e| Failure::io(&e, "listen").path(&format!("{h}:{port}")))?;
            let bound = l.local_addr().map(|a| a.port()).unwrap_or(port);
            spawn(Box::new(move || {
                for conn in l.incoming() {
                    if c.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(s) = conn {
                        accepted(id, Sock::Tcp(s), &events);
                    }
                }
            }));
            Ok((Server { closed, path: None, port: bound }, bound))
        }
    }
}

fn accepted(server: u32, s: Sock, events: &Sender<Event>) {
    let id = NEXT_ACCEPTED.fetch_add(1, Ordering::Relaxed);
    let Ok(reader) = s.try_clone() else { return };
    if events.send(Event::Accepted(server, id, s)).is_ok() {
        read_loop(id, reader, events.clone());
    }
}

/// How a child's standard stream is set: a pipe (the id the script knows it by), nothing, or the host's.
#[derive(Clone, Copy)]
pub enum Stdio3 {
    Pipe(u32),
    Ignore,
    Inherit,
}

impl Stdio3 {
    pub fn of(a: &Arg) -> Stdio3 {
        match a.int() {
            n if n > 0 => Stdio3::Pipe(n as u32),
            -1 => Stdio3::Inherit,
            _ => Stdio3::Ignore,
        }
    }
    fn stdio(self) -> Stdio {
        match self {
            Stdio3::Pipe(_) => Stdio::piped(),
            Stdio3::Ignore => Stdio::null(),
            Stdio3::Inherit => Stdio::inherit(),
        }
    }
}

pub struct SpawnOptions {
    pub file: String,
    pub args: Vec<String>,
    pub argv0: Option<String>,
    pub cwd: Option<String>,
    pub env: Option<Vec<(String, String)>>,
    pub stdio: [Stdio3; 3],
    pub detached: bool,
}

fn command(o: &SpawnOptions) -> Command {
    let mut c = Command::new(&o.file);
    c.args(&o.args);
    if let Some(a) = &o.argv0 {
        c.arg0(a);
    }
    if let Some(d) = &o.cwd {
        c.current_dir(d);
    }
    if let Some(env) = &o.env {
        c.env_clear();
        c.envs(env.iter().map(|(k, v)| (k, v)));
    }
    c.stdin(o.stdio[0].stdio());
    c.stdout(o.stdio[1].stdio());
    c.stderr(o.stdio[2].stdio());
    if o.detached {
        // SAFETY: setsid is async-signal-safe.
        unsafe {
            c.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    c
}

fn spawn_failure(e: &std::io::Error, o: &SpawnOptions) -> Failure {
    let mut f = Failure::io(e, "spawn");
    f.syscall = "spawn";
    f.path = Some(o.file.clone());
    f.message = Some(format!("spawn {} {}", o.file, super::sys::errno_name(f.errno)));
    f
}

/// A child started: its pid, its stdin's writer if piped; its outputs read and its end waited on threads of their own.
pub fn spawn(id: u32, o: &SpawnOptions, events: &Sender<Event>) -> Result<(u32, Option<(u32, Writer)>), Failure> {
    let mut child = command(o).spawn().map_err(|e| spawn_failure(&e, o))?;
    let pid = child.id();
    let mut stdin = None;
    if let (Stdio3::Pipe(sid), Some(w)) = (o.stdio[0], child.stdin.take()) {
        stdin = Some((sid, writer(sid, Box::new(w), None, events.clone())));
    }
    if let (Stdio3::Pipe(sid), Some(r)) = (o.stdio[1], child.stdout.take()) {
        read_loop(sid, r, events.clone());
    }
    if let (Stdio3::Pipe(sid), Some(r)) = (o.stdio[2], child.stderr.take()) {
        read_loop(sid, r, events.clone());
    }
    let events = events.clone();
    let _ = std::thread::Builder::new().name(format!("lfjs-node-wait-{id}")).stack_size(128 * 1024).spawn(move || {
        use std::os::unix::process::ExitStatusExt;
        let (code, signal) = match child.wait() {
            Ok(s) => (s.code(), s.signal()),
            Err(_) => (Some(-1), None),
        };
        let _ = events.send(Event::Exited(id, code, signal));
    });
    Ok((pid, stdin))
}

pub struct SyncResult {
    pub pid: u32,
    pub status: Option<i32>,
    pub signal: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
}

/// A child run to its end (spawnSync, execSync, execFileSync): `input` written to it, its outputs kept.
pub fn spawn_sync(o: &SpawnOptions, input: Option<Vec<u8>>, timeout: Option<Duration>, kill_signal: i32) -> Result<SyncResult, Failure> {
    let mut c = command(o);
    if input.is_some() {
        c.stdin(Stdio::piped());
    }
    let mut child = c.spawn().map_err(|e| spawn_failure(&e, o))?;
    let pid = child.id();
    if let (Some(bytes), Some(mut w)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = w.write_all(&bytes);
        });
    }
    let collect = |r: Option<Box<dyn Read + Send>>| {
        r.map(|mut r| {
            std::thread::spawn(move || {
                let mut out = Vec::new();
                let _ = r.read_to_end(&mut out);
                out
            })
        })
    };
    let out = collect(child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let err = collect(child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {}
            Err(_) => break None,
        }
        if let Some(t) = timeout
            && started.elapsed() >= t
            && !timed_out
        {
            timed_out = true;
            // SAFETY: the child's pid, not reaped yet.
            unsafe { libc::kill(pid as libc::pid_t, kill_signal) };
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    use std::os::unix::process::ExitStatusExt;
    Ok(SyncResult {
        pid,
        status: status.and_then(|s| s.code()),
        signal: status.and_then(|s| s.signal()),
        stdout: out.and_then(|t| t.join().ok()).unwrap_or_default(),
        stderr: err.and_then(|t| t.join().ok()).unwrap_or_default(),
        timed_out,
    })
}

/// dns.lookup: the addresses of `host` (family 4, 6 or 0 for both).
pub fn lookup(host: &str, family: u8) -> Done {
    let addrs = (host, 0).to_socket_addrs().map_err(|_| {
        let mut f = Failure::new(libc::ENOENT, "getaddrinfo");
        f.message = Some(format!("getaddrinfo ENOTFOUND {host}"));
        f
    })?;
    let mut out = Vec::new();
    for a in addrs {
        let fam = if a.is_ipv4() { 4 } else { 6 };
        if family == 0 || family == fam {
            out.push((a.ip().to_string(), fam));
        }
    }
    if out.is_empty() {
        let mut f = Failure::new(libc::ENOENT, "getaddrinfo");
        f.message = Some(format!("getaddrinfo ENOTFOUND {host}"));
        return Err(f);
    }
    Ok(Payload::Addrs(out))
}
