//! A scripted stand-in for the network, for tests.

use std::sync::Mutex;

use crate::http::{Failure, Request, Transport};
use crate::oauth::{Client, Session, Tokens};

/// Answers each request with the first rule whose key appears in its URL.
/// A reply of `!404` fails with that status.
pub(crate) struct Script {
    rules: Vec<(String, Vec<u8>)>,
    sent: Mutex<Vec<Request>>,
}

impl Script {
    pub(crate) fn new(rules: &[(&str, &str)]) -> Self {
        let rules = rules.iter().map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec())).collect();
        Self { rules, sent: Mutex::new(Vec::new()) }
    }

    pub(crate) fn with_bytes(mut self, key: &str, body: Vec<u8>) -> Self {
        self.rules.insert(0, (key.to_owned(), body));
        self
    }

    pub(crate) fn sent(&self) -> Vec<Request> {
        self.sent.lock().map(|sent| sent.clone()).unwrap_or_default()
    }

    fn answer(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        if let Ok(mut sent) = self.sent.lock() {
            sent.push(request.clone());
        }
        let (_, body) = self
            .rules
            .iter()
            .find(|(key, _)| request.url.contains(key.as_str()))
            .ok_or_else(|| Failure::Network(format!("no route to {}", request.url)))?;
        body.strip_prefix(b"!").map_or_else(
            || Ok(body.clone()),
            |code| {
                Err(Failure::Status(
                    String::from_utf8_lossy(code).parse().unwrap_or(500),
                    "scripted failure".into(),
                ))
            },
        )
    }
}

impl Transport for Script {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.answer(request)
    }
}

/// A session signed in with a token that lasts an hour.
pub(crate) fn session() -> Session {
    let tokens = Tokens {
        access_token: "t".into(),
        refresh_token: Some("r".into()),
        expires_in: Some(3600),
    };
    Session::new(Client::default(), tokens)
}
