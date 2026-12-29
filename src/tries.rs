//! Who tried a key the door keeps out: the key's SHA-256, the address it came from, when
//! it was first and last tried and how often, and nothing of the request that carried it.
//! The newest hundred are kept, each for thirty days after its last, in a file written at
//! most once a minute.

use std::cmp::Reverse;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use lemonfiber_ports::service::Tried;
use tokio::time::Instant;

use crate::keeping;

/// The file they are kept in.
pub(crate) const RECORD: &str = "tried.json";

/// The most that are kept.
pub(crate) const MOST: usize = 100;

/// How long one is kept after its last, in seconds.
pub(crate) const KEPT_FOR: u64 = 30 * 24 * 60 * 60;

/// How long there is at least between two writes.
pub(crate) const BETWEEN: Duration = Duration::from_secs(60);

/// How often those kept long enough are dropped where nobody asks.
const SWEEPING: Duration = Duration::from_secs(60 * 60);

/// The tries the door keeps.
pub(crate) struct Tries {
    state: PathBuf,
    held: Mutex<Held>,
}

/// Every try, whether a write of them is owed, and when they were last written.
#[derive(Default)]
struct Held {
    tries: Vec<Tried>,
    owed: bool,
    written: Option<Instant>,
}

impl Held {
    /// Drop each whose last was longer than [`KEPT_FOR`] before `now`, and say whether
    /// any was.
    fn aged(&mut self, now: u64) -> bool {
        let before = self.tries.len();
        self.tries
            .retain(|one| now.saturating_sub(one.last) <= KEPT_FOR);
        self.tries.len() != before
    }
}

impl Tries {
    /// Those kept in `state`; none where there are none it can read.
    pub(crate) fn in_directory(state: &Path) -> Self {
        let tries = std::fs::read(state.join(RECORD))
            .ok()
            .and_then(|kept| serde_json::from_slice(&kept).ok())
            .unwrap_or_default();
        Self {
            state: state.to_path_buf(),
            held: Mutex::new(Held {
                tries,
                ..Held::default()
            }),
        }
    }

    /// Note that the key with SHA-256 `key` was tried from `from` at `now`, in seconds
    /// since the Unix epoch.
    pub(crate) fn noted(self: &Arc<Self>, key: &str, from: IpAddr, now: u64) {
        let from = from.to_string();
        let mut held = self.held();
        held.aged(now);
        let before = held
            .tries
            .iter()
            .position(|one| one.key == key && one.from == from)
            .map(|at| held.tries.remove(at));
        let tried = before.map_or_else(
            || Tried {
                key: key.to_owned(),
                from,
                first: now,
                last: now,
                times: 1,
            },
            |one| Tried {
                last: now,
                times: one.times.saturating_add(1),
                ..one
            },
        );
        held.tries.insert(0, tried);
        held.tries.sort_by_key(|one| Reverse(one.last));
        held.tries.truncate(MOST);
        self.owe(&mut held);
    }

    /// Every try kept at `now`, the newest first.
    pub(crate) fn tried(self: &Arc<Self>, now: u64) -> Vec<Tried> {
        let mut held = self.held();
        if held.aged(now) {
            self.owe(&mut held);
        }
        held.tries.clone()
    }

    /// Drop those kept long enough, now and every hour.
    pub(crate) async fn swept(self: &Arc<Self>) {
        loop {
            self.tried(now());
            tokio::time::sleep(SWEEPING).await;
        }
    }

    /// Have them written once [`BETWEEN`] has passed since they last were, where no write
    /// is owed already.
    fn owe(self: &Arc<Self>, held: &mut Held) {
        if held.owed {
            return;
        }
        held.owed = true;
        let wait = held
            .written
            .map_or(Duration::ZERO, |at| BETWEEN.saturating_sub(at.elapsed()));
        let tries = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            tries.write().await;
        });
    }

    /// Write every try to its file.
    async fn write(&self) {
        let written = {
            let mut held = self.held();
            held.owed = false;
            held.written = Some(Instant::now());
            serde_json::to_vec(&held.tries).unwrap_or_default()
        };
        if !keeping::kept(&self.state, RECORD, written).await {
            unwritten();
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Now, in seconds since the Unix epoch.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Say that the tries could not be written.
#[expect(clippy::print_stderr)]
fn unwritten() {
    eprintln!("door: {RECORD} could not be written, so a restart forgets who tried a key");
}

#[cfg(test)]
mod tests;
