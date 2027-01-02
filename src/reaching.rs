//! Which servers the door cannot connect to, said once when one is lost and once when it
//! answers again, by its host and port alone.

use std::collections::BTreeSet;
use std::error::Error as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use http::Uri;
use hyper_util::client::legacy::Error;

/// How a line is said.
type Say = Box<dyn Fn(&str) + Send + Sync>;

/// The servers the door last failed to connect to.
pub(crate) struct Reaching {
    lost: Mutex<BTreeSet<String>>,
    say: Say,
}

impl Default for Reaching {
    fn default() -> Self {
        Self::telling(printed)
    }
}

impl Reaching {
    /// No server lost, each line said through `say`.
    pub(crate) fn telling(say: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self {
            lost: Mutex::default(),
            say: Box::new(say),
        }
    }

    /// The answer the server at `at` gave, or nothing where it gave none. Where it could not
    /// be connected to, and where it answers after that, that is said once.
    ///
    /// A request that broke off once connected says nothing about the server: whoever sent
    /// it may have broken it off.
    pub(crate) fn heard<T>(&self, at: &str, answer: Result<T, Error>) -> Option<T> {
        match answer {
            Ok(answer) => {
                self.back(at);
                Some(answer)
            }
            Err(error) => {
                if error.is_connect() {
                    self.gone(at, &error);
                }
                None
            }
        }
    }

    /// The server at `at` answers.
    fn back(&self, at: &str) {
        let mut lost = self.lost();
        if lost.is_empty() {
            return;
        }
        let server = server(at);
        if lost.remove(&server) {
            (self.say)(&format!("door: {server} is reached again"));
        }
    }

    /// The server at `at` could not be connected to, for what `error` says.
    fn gone(&self, at: &str, error: &Error) {
        let server = server(at);
        if self.lost().insert(server.clone()) {
            (self.say)(&format!(
                "door: {server} is not reached, so what needs it is answered 502 or 503: {}",
                why(error)
            ));
        }
    }

    /// The servers lost.
    fn lost(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.lost.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The host and port `at` names, and nothing else of it.
fn server(at: &str) -> String {
    let at = at.parse::<Uri>().unwrap_or_default();
    let host = at.host().unwrap_or_default();
    let port = at.port_u16().map(|port| format!(":{port}"));
    format!("{host}{}", port.unwrap_or_default())
}

/// What kept a connection from being made, as the platform says it.
fn why(error: &Error) -> String {
    let mut said = Vec::new();
    let mut next = error.source();
    while let Some(why) = next {
        said.push(why.to_string());
        next = why.source();
    }
    said.join(": ")
}

/// Say `line` where the engine keeps what a container says.
#[expect(clippy::print_stderr)]
pub(crate) fn printed(line: &str) {
    eprintln!("{line}");
}
