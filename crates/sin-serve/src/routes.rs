//! What each address answers.

use std::io::{self, Read};

use sin_catalog::Entry;

use crate::address::is_numbered;
use crate::door::Knock;
use crate::house::House;
use crate::inbox::{Refused, Sent, Taken};
use crate::library::Library;
use crate::reply::Reply;
use crate::request::Request;
use crate::{listing, pages, pictures};

/// The answer to a request, whose body follows in `body`.
pub(crate) fn answer(house: &House, request: &Request, body: &mut dyn Read) -> Reply {
    let known = house.door.lets(request.pass());
    let answered = || if known { inside(house, request, body) } else { outside(request) };
    greeting(house, request).unwrap_or_else(answered)
}

/// What anyone is answered: whether a code is right, and what the page is
/// made of.
fn greeting(house: &House, request: &Request) -> Option<Reply> {
    if !request.header("host").is_some_and(is_numbered) {
        let why = "Open this by the computer's number.";
        return Some(Reply::refusal("421 Misdirected Request", why));
    }
    let code = request.asked("code").filter(|_| request.path == "/");
    code.map(|code| knock(house, code)).or_else(|| pages::part(&request.path))
}

fn knock(house: &House, code: &str) -> Reply {
    match house.door.knock(code) {
        Knock::Open(pass) => Reply::enter(&pass),
        Knock::Wrong => pages::door("That is not the code.").refused("403 Forbidden"),
        Knock::Wait => pages::door("Too many wrong codes. Wait a minute, then try again.")
            .refused("429 Too Many Requests"),
    }
}

/// What a device is told that has not given the code.
fn outside(request: &Request) -> Reply {
    if request.path == "/" {
        return pages::door("");
    }
    Reply::refusal("401 Unauthorized", "The code has changed.")
}

fn inside(house: &House, request: &Request, body: &mut dyn Read) -> Reply {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => pages::home(),
        ("GET", "/api/photos") => photos(house, request),
        ("GET", "/api/lists") => Reply::json(listing::lists(&house.now_shown())),
        ("GET", path) => photo(house, request, path),
        ("POST", "/api/send") => send(house, request, body),
        _ => Reply::refusal("405 Method Not Allowed", "This cannot be done here."),
    }
}

/// The first photos are asked for as they are now, the rest as they were.
fn photos(house: &House, request: &Request) -> Reply {
    let first = request.asked("from").is_none_or(|from| from == "0");
    let shown = if first { house.now_shown() } else { house.shown() };
    Reply::json(listing::photos(&shown, request))
}

/// One of the photo's pictures, as `/small/ID`, `/large/ID` or `/file/ID`.
fn photo(house: &House, request: &Request, path: &str) -> Reply {
    let shown = house.shown();
    let asked = path.trim_start_matches('/').split_once('/');
    let found = asked.and_then(|(what, id)| Some((what, shown.find(id)?)));
    let Some((what, entry)) = found else { return Reply::not_found() };
    picture(house, (&shown.library, entry), (what, request))
}

fn picture(
    house: &House,
    (library, entry): (&Library, &Entry),
    (what, request): (&str, &Request),
) -> Reply {
    match what {
        "small" => pictures::small(library, entry),
        "large" => pictures::large(library, entry, &house.easel),
        "file" => pictures::original(library, entry, request),
        _ => Reply::not_found(),
    }
}

/// Takes in a photo that is sent.
fn send(house: &House, request: &Request, body: &mut dyn Read) -> Reply {
    let shown = house.shown();
    let taken = house.inbox.take(sent(request, body), |content| shown.has(content));
    if matches!(taken, Ok(Taken::Waiting)) {
        house.arrived();
    }
    told(&taken)
}

fn sent<'a>(request: &'a Request, body: &'a mut dyn Read) -> Sent<'a> {
    Sent {
        name: request.asked("name").unwrap_or_default(),
        length: request.length().unwrap_or(0),
        changed: request.asked("changed").and_then(|changed| changed.parse().ok()),
        body,
    }
}

fn told(taken: &Result<Taken, Refused>) -> Reply {
    let (status, why) = match taken {
        Ok(Taken::Waiting) => return Reply::json("\"waiting\"".to_owned()),
        Ok(Taken::Known) => return Reply::json("\"known\"".to_owned()),
        Err(Refused::Unfit) => ("415 Unsupported Media Type", "This is no photo or video."),
        Err(Refused::Failed(error)) => ("500 Internal Server Error", why(error)),
    };
    Reply::refusal(status, why)
}

/// Why a photo could not be written, for whoever sent it.
fn why(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::StorageFull => "The computer's disk is full.",
        io::ErrorKind::UnexpectedEof | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            "It did not all arrive."
        }
        _ => "The computer could not keep it.",
    }
}

#[cfg(test)]
mod tests;
