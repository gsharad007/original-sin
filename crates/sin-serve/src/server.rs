//! Listening on the network at home, and talking to each device on a thread
//! of its own.

use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::address::{here, is_home};
use crate::door::Code;
use crate::house::{House, Tell};
use crate::library::Library;
use crate::reply::Reply;
use crate::request::Request;
use crate::routes::answer;

/// Where it listens if it can, so that an address kept on a phone goes on
/// working.
const PORT: u16 = 8420;
/// How many connections are open at once.
const GUESTS: usize = 64;
/// How long a device may say nothing before its connection is closed.
const SILENCE: Duration = Duration::from_secs(30);

/// The house, and whether the server is closing.
type Shared = (Arc<House>, Arc<AtomicBool>);

/// The library shown to the devices at home, until this is dropped.
pub struct Server {
    port: u16,
    code: Code,
    house: Arc<House>,
    closing: Arc<AtomicBool>,
    listening: Option<JoinHandle<()>>,
}

impl Server {
    /// Opens the door to those who know the code. What they send goes into
    /// `inbox`.
    ///
    /// # Errors
    ///
    /// Fails when nothing can be listened on.
    pub fn open(code: Code, inbox: PathBuf, tell: Tell) -> io::Result<Self> {
        let any = |port| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port));
        Self::on(any(PORT).or_else(|_| any(0))?, code, (inbox, tell))
    }

    fn on(listener: TcpListener, code: Code, (inbox, tell): (PathBuf, Tell)) -> io::Result<Self> {
        let port = listener.local_addr()?.port();
        let house = Arc::new(House::new(code.clone(), inbox, tell));
        let closing = Arc::new(AtomicBool::new(false));
        let shared = (Arc::clone(&house), Arc::clone(&closing));
        let listening = Some(thread::spawn(move || listen(&listener, &shared)));
        Ok(Self { port, code, house, closing, listening })
    }

    /// Shows this library from now on, or says that the one shown is still
    /// as it is.
    pub fn show(&self, library: Option<Library>) {
        self.house.show(library);
    }

    /// The port it listens on.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// What is typed into a browser; none while this computer is on no
    /// network at home.
    #[must_use]
    pub fn address(&self) -> Option<String> {
        here().map(|address| format!("http://{address}:{}", self.port))
    }

    /// The address that lets in whoever opens it.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        self.address().map(|address| format!("{address}/?code={}", self.code.as_str()))
    }
}

impl Drop for Server {
    /// Stops listening. Those still connected are let go when they next
    /// ask for something.
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release);
        // WHY: a knock of its own wakes the listener, which then sees that it is to stop
        drop(TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))));
        let _ended = self.listening.take().map(JoinHandle::join);
    }
}

/// One of the connections, counted while it is open.
struct Guest(Arc<AtomicUsize>);

impl Guest {
    fn new(count: &Arc<AtomicUsize>) -> Option<Self> {
        count.fetch_add(1, Ordering::AcqRel);
        let guest = Self(Arc::clone(count));
        (count.load(Ordering::Acquire) <= GUESTS).then_some(guest)
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn listen(listener: &TcpListener, shared: &Shared) {
    let count = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if shared.1.load(Ordering::Acquire) {
            return;
        }
        welcome(stream, shared, Guest::new(&count));
    }
}

/// Talks to a device on a thread of its own, unless too many are here.
fn welcome(stream: io::Result<TcpStream>, shared: &Shared, guest: Option<Guest>) {
    let (Ok(stream), Some(guest)) = (stream, guest) else {
        // WHY: when no more can be opened, asking again at once would only keep the computer busy
        return thread::sleep(Duration::from_millis(50));
    };
    let (house, closing) = (Arc::clone(&shared.0), Arc::clone(&shared.1));
    drop(thread::spawn(move || {
        // WHY: a browser that hangs up in the middle is no failure
        drop(talk(&house, &stream, &closing));
        drop(guest);
    }));
}

/// Answers a device until either side has had enough.
fn talk(house: &House, stream: &TcpStream, closing: &AtomicBool) -> io::Result<()> {
    if !is_home(stream.peer_addr()?.ip()) {
        return Ok(());
    }
    prepare(stream)?;
    let (mut reader, mut writer) = (BufReader::new(stream), BufWriter::new(stream));
    while next(house, (&mut reader, &mut writer), closing)? {}
    Ok(())
}

/// Answers the next request; false once there is to be no other, as when the
/// door was shut since the last.
fn next(
    house: &House,
    (reader, writer): (&mut impl BufRead, &mut impl Write),
    closing: &AtomicBool,
) -> io::Result<bool> {
    let read = Request::read(reader)?.filter(|_| !closing.load(Ordering::Acquire));
    let Some(request) = read else { return Ok(false) };
    let (reply, whole) = hear(house, &request, reader);
    let stays = whole && request.stays() && !closing.load(Ordering::Acquire);
    reply.send(writer, stays).map(|()| stays)
}

fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(SILENCE))?;
    stream.set_write_timeout(Some(SILENCE))?;
    stream.set_nodelay(true)
}

/// The answer to a request, and whether all that was sent with it has been
/// read, so that the next request can follow.
fn hear(house: &House, request: &Request, from: &mut impl Read) -> (Reply, bool) {
    let Some(length) = request.length() else {
        return (Reply::refusal("411 Length Required", "This was not understood."), false);
    };
    let mut body = from.take(length);
    let reply = answer(house, request, &mut body);
    // WHY: a browser reads no answer until it has sent all it wanted to, unless it is a lot
    let rest = body.limit().min(MOST_IGNORED);
    drop(io::copy(&mut body.by_ref().take(rest), &mut io::sink()));
    (reply, body.limit() == 0)
}

/// How much that is sent for nothing is still read.
const MOST_IGNORED: u64 = 64 * 1024 * 1024;

#[cfg(test)]
mod tests;
