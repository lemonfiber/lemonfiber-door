//! Which requests to open a websocket the door refused because no member stood behind
//! them, said at once and then at most once a minute, with how many since it started and
//! nothing of the requests themselves.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

/// How long there is at least between two lines.
const BETWEEN: Duration = Duration::from_secs(60);

/// How a line is said.
type Say = Box<dyn Fn(&str) + Send + Sync>;

/// Why a websocket was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unjoined {
    /// It carried no token, or one the media server does not accept.
    Nobody,
    /// The media server did not say whether it accepts the token.
    Unknown,
}

/// How many were refused, for each reason, and when that was last said.
#[derive(Default)]
struct Count {
    nobody: u64,
    unknown: u64,
    said: Option<Instant>,
}

/// The websockets refused.
pub(crate) struct Joining {
    count: Mutex<Count>,
    say: Say,
}

impl Default for Joining {
    fn default() -> Self {
        Self::telling(crate::reaching::printed)
    }
}

impl Joining {
    /// None refused, each line said through `say`.
    pub(crate) fn telling(say: impl Fn(&str) + Send + Sync + 'static) -> Self {
        Self {
            count: Mutex::default(),
            say: Box::new(say),
        }
    }

    /// Count one refused for `why`, and say how many were where [`BETWEEN`] has passed.
    pub(crate) fn refused(&self, why: Unjoined) {
        let mut count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        match why {
            Unjoined::Nobody => count.nobody = count.nobody.saturating_add(1),
            Unjoined::Unknown => count.unknown = count.unknown.saturating_add(1),
        }
        if count.said.is_some_and(|at| at.elapsed() < BETWEEN) {
            return;
        }
        count.said = Some(Instant::now());
        (self.say)(&format!(
            "door: websockets refused since it started: {} with no token the media server \
             accepts, {} because the media server did not say whether it does",
            count.nobody, count.unknown
        ));
    }
}

#[cfg(test)]
mod tests;
