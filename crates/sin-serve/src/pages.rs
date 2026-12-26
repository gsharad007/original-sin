//! The page the devices show, and what it is made of. It holds nothing of
//! the library, so anyone may have it.

use crate::reply::Reply;

const HTML: &str = "text/html; charset=utf-8";

/// The page the photos are looked at on.
pub(crate) fn home() -> Reply {
    Reply::page(HTML, include_str!("pages/home.html"))
}

/// The page that asks for the code, saying why it asks again.
pub(crate) fn door(said: &str) -> Reply {
    let page = include_str!("pages/door.html").replace("{{said}}", said);
    Reply::written(HTML, page)
}

/// What the pages are made of, if this is a part of them.
pub(crate) fn part(path: &str) -> Option<Reply> {
    Some(match path {
        "/home.js" => Reply::page("text/javascript", include_str!("pages/home.js")),
        "/home.css" => Reply::page("text/css", include_str!("pages/home.css")),
        "/icon.svg" => Reply::page("image/svg+xml", include_str!("pages/icon.svg")),
        _ => return None,
    })
}
