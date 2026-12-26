//! Effects of letting the devices at home look at the library: the server
//! that answers them, and the folder that what they send waits in.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sin_serve::{Code, Library, Server, Tell, Told, square};

use self::folders::Folders;
use super::{Post, cache_folder, clock, detach, phone};
use crate::app::App;
use crate::app::home::{Cmd, Doorway, Msg};

mod folders;

/// How much longer than copying the library took it is before it is copied
/// again, so that showing it never takes much of the window's time.
const REST: u32 = 20;

/// The server while it is on, and when the library was last copied for it.
pub(super) struct Home {
    folders: Folders,
    server: Option<Server>,
    copied: Option<(Instant, Duration)>,
}

impl Default for Home {
    fn default() -> Self {
        Self::new(phone::staged_in("Sent from phones"))
    }
}

impl Home {
    const fn new(folder: PathBuf) -> Self {
        Self { folders: Folders::new(folder), server: None, copied: None }
    }

    pub(super) fn run(&mut self, command: Cmd, (post, app): (Post, &App)) {
        let folders = self.folders.clone();
        match command {
            Cmd::Open(code) => post.send(Msg::Opened(self.open(&code, &post))),
            Cmd::Shut => self.server = None,
            Cmd::Show => self.show(app),
            Cmd::Count => detach(move || post.send(Msg::Waiting(folders.waiting()))),
            Cmd::Gather => detach(move || post.send(gathered(&folders))),
        }
    }

    /// Opens the door, once the one before is shut.
    fn open(&mut self, code: &str, post: &Post) -> Result<Doorway, String> {
        (self.server, self.copied) = (None, None);
        let code = Code::parse(code).map_or_else(Code::random, Ok)?;
        let arriving = self.folders.arriving();
        let server = Server::open(code.clone(), arriving, self.tell(post.clone()));
        let server = server.map_err(|error| error.to_string())?;
        let doorway = doorway(&server, &code);
        self.server = Some(server);
        Ok(doorway)
    }

    /// What the server does when a device looks, or sends something.
    fn tell(&self, post: Post) -> Tell {
        let folders = self.folders.clone();
        Arc::new(move |told| match told {
            Told::Looked => post.send(Msg::Looked),
            Told::Arrived => post.send(Msg::Waiting(folders.waiting())),
        })
    }

    /// Shows the library as it is now, unless it was copied only just now
    /// or some other folder is looked at.
    fn show(&mut self, app: &App) {
        let Some(server) = &self.server else { return };
        let rested = self.copied.is_none_or(|(at, took)| at.elapsed() >= took * REST);
        if !rested || app.visiting.is_some() {
            return server.show(None);
        }
        let from = clock::instant();
        server.show(library(app));
        self.copied = Some((clock::instant(), from.elapsed()));
    }
}

fn gathered(folders: &Folders) -> Msg {
    Msg::Gathered(folders.gather().map_err(|error| error.to_string()))
}

fn doorway(server: &Server, code: &Code) -> Doorway {
    let link = server.link();
    Doorway {
        code: code.as_str().to_owned(),
        spelled: code.to_string(),
        address: server.address(),
        square: link.as_deref().map(square).unwrap_or_default(),
        link,
    }
}

/// The library that is open.
fn library(app: &App) -> Option<Library> {
    let library = &app.library;
    let root = library.root.clone().filter(|_| library.is_open())?;
    let (catalog, overview) = (library.catalog.clone(), library.overview.clone());
    Some(Library { root, catalog, overview, today: library.today, cache: cache_folder() })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;
    use crate::shell::tests::{Inbox, post, wait_for};

    fn heard(inbox: &Inbox) -> Msg {
        wait_for(inbox, |msg| match msg {
            crate::app::Msg::Home(msg) => Some(msg),
            _ => None,
        })
    }

    /// What this computer is answered, as a device that knows the pass.
    fn asked(home: &Home, first: &str, rest: &str) -> String {
        let port = home.server.as_ref().map(Server::port).expect("open");
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("open");
        let head = format!("{first} HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n");
        stream.write_all(format!("{head}{rest}").as_bytes()).expect("sent");
        let mut told = String::new();
        stream.read_to_string(&mut told).expect("told");
        told
    }

    /// The way in over an empty folder, and an app.
    fn home() -> (tempfile::TempDir, Home, App) {
        let folder = tempfile::tempdir().expect("temp");
        let home = Home::new(folder.path().into());
        (folder, home, App::default())
    }

    #[test]
    fn a_phone_is_let_in_and_what_it_sends_waits_to_be_imported() {
        let (_folder, mut home, app) = home();
        let (post, inbox) = post();
        home.run(Cmd::Open("abcdefgh".into()), (post.clone(), &app));
        let Msg::Opened(Ok(doorway)) = heard(&inbox) else { panic!("open") };
        assert_eq!((doorway.code.as_str(), doorway.spelled.as_str()), ("abcdefgh", "abcd efgh"));
        // WHY: a machine that builds may be on no network at home, which has no link to show
        assert!(doorway.link.iter().all(|link| link.ends_with("/?code=abcdefgh")));
        assert_eq!(doorway.link.is_some(), doorway.square.len() > 20);
        let entered = asked(&home, "GET /?code=abcdefgh", "\r\n");
        let pass = entered.split("Set-Cookie: ").nth(1).and_then(|rest| rest.split(';').next());
        let cookie = format!("cookie: {}\r\n", pass.expect("a pass"));
        let sent = asked(
            &home,
            "POST /api/send?name=a.jpg",
            &format!("{cookie}content-length: 3\r\n\r\none"),
        );
        assert!(sent.ends_with("\"waiting\""), "{sent}");
        assert!(matches!(heard(&inbox), Msg::Waiting(1)));
        home.run(Cmd::Gather, (post.clone(), &app));
        let Msg::Gathered(Ok(gathered)) = heard(&inbox) else { panic!("gathered") };
        assert_eq!(std::fs::read(gathered.join("a.jpg")).expect("read"), b"one");
        home.run(Cmd::Count, (post.clone(), &app));
        assert!(matches!(heard(&inbox), Msg::Waiting(1)), "until it is imported");
        home.run(Cmd::Shut, (post, &app));
        assert!(home.server.is_none());
    }

    #[test]
    fn the_library_is_not_copied_again_at_once() {
        let (_folder, mut home, app) = home();
        home.run(Cmd::Show, (post().0, &app));
        assert!(home.copied.is_none(), "no one can look");
        home.run(Cmd::Open(String::new()), (post().0, &app));
        home.run(Cmd::Show, (post().0, &app));
        let first = home.copied.expect("copied");
        home.copied = Some((first.0, Duration::from_secs(60)));
        home.run(Cmd::Show, (post().0, &app));
        assert_eq!(home.copied, Some((first.0, Duration::from_secs(60))));
        let visiting = App { visiting: Some("/other".into()), ..App::default() };
        home.copied = None;
        home.run(Cmd::Show, (post().0, &visiting));
        assert!(home.copied.is_none(), "only the library is shown");
    }
}
