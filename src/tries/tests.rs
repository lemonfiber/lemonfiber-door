use std::net::IpAddr;
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::time::Duration;

use lemonfiber_ports::service::Tried;

use super::{now, Tries, BETWEEN, KEPT_FOR, MOST, RECORD};
use crate::fixtures::Scratch;

const NOON: u64 = 1_800_000_000;

fn at(last: u8) -> IpAddr {
    IpAddr::from([192, 168, 1, last])
}

fn tries(scratch: &Scratch) -> Arc<Tries> {
    Arc::new(Tries::in_directory(scratch.path()))
}

fn recorded(scratch: &Scratch) -> Option<Vec<Tried>> {
    serde_json::from_slice(&std::fs::read(scratch.path().join(RECORD)).ok()?).ok()
}

/// What is recorded once it reads as `wanted` says, or as it is after five seconds.
async fn once(scratch: &Scratch, wanted: impl Fn(&[Tried]) -> bool) -> Vec<Tried> {
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let read = recorded(scratch).unwrap_or_default();
        if wanted(&read) || std::time::Instant::now() > until {
            return read;
        }
        let waited = tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(5)));
        assert!(waited.await.is_ok());
    }
}

#[tokio::test]
async fn a_try_is_counted_by_its_key_and_the_address_it_came_from() {
    let scratch = Scratch::new();
    let kept = tries(&scratch);
    kept.noted("one", at(2), NOON);
    kept.noted("two", at(2), NOON + 1);
    kept.noted("one", at(3), NOON + 2);
    kept.noted("one", at(2), NOON + 3);
    let said: Vec<(String, String, u64, u64, u64)> = kept
        .tried(NOON + 4)
        .into_iter()
        .map(|one| (one.key, one.from, one.first, one.last, one.times))
        .collect();
    let row = |key: &str, from: &str, first, last, times| {
        (key.to_owned(), from.to_owned(), first, last, times)
    };
    assert_eq!(
        said,
        vec![
            row("one", "192.168.1.2", NOON, NOON + 3, 2),
            row("one", "192.168.1.3", NOON + 2, NOON + 2, 1),
            row("two", "192.168.1.2", NOON + 1, NOON + 1, 1),
        ]
    );
}

#[tokio::test]
async fn the_newest_hundred_are_kept() {
    let scratch = Scratch::new();
    let kept = tries(&scratch);
    for last in 0..=100 {
        kept.noted("one", at(last), NOON);
    }
    let said = kept.tried(NOON);
    assert_eq!(said.len(), MOST);
    assert!(said.iter().any(|one| one.from == "192.168.1.100"));
    assert!(!said.iter().any(|one| one.from == "192.168.1.0"));
}

#[tokio::test]
async fn a_try_is_dropped_once_it_is_old_from_the_file_too() {
    let scratch = Scratch::new();
    let old = now().saturating_sub(KEPT_FOR + 60);
    let written = serde_json::to_vec(&[
        serde_json::json!({ "key": "one", "from": "192.168.1.2", "first": old, "last": old, "times": 1 }),
        serde_json::json!({ "key": "one", "from": "192.168.1.3", "first": old, "last": now(), "times": 2 }),
    ])
    .unwrap_or_default();
    let _ = std::fs::write(scratch.path().join(RECORD), written);
    let kept = tries(&scratch);
    let sweeping = Arc::clone(&kept);
    let swept = tokio::spawn(async move { sweeping.swept().await });
    let read = once(&scratch, |read| read.len() == 1).await;
    swept.abort();
    assert_eq!(read.len(), 1);
    assert!(read.iter().all(|one| one.from == "192.168.1.3"));
    kept.noted("one", at(4), NOON);
    kept.noted("one", at(4), NOON + KEPT_FOR + 1);
    assert_eq!(
        kept.tried(NOON + KEPT_FOR + 1)
            .iter()
            .filter(|one| one.from == "192.168.1.4")
            .map(|one| one.times)
            .collect::<Vec<_>>(),
        vec![1]
    );
}

#[tokio::test(start_paused = true)]
async fn they_are_written_owner_only_at_once_and_then_at_most_once_a_minute() {
    let scratch = Scratch::new();
    let kept = tries(&scratch);
    kept.noted("one", at(2), NOON);
    let first = once(&scratch, |read| read.len() == 1).await;
    assert_eq!(first.len(), 1);
    let mode = std::fs::metadata(scratch.path().join(RECORD))
        .map(|held| held.permissions().mode() & 0o777)
        .ok();
    assert_eq!(mode, Some(0o600));

    kept.noted("one", at(3), NOON);
    kept.noted("one", at(4), NOON);
    tokio::time::sleep(BETWEEN.saturating_sub(Duration::from_secs(2))).await;
    assert_eq!(recorded(&scratch).map(|read| read.len()), Some(1));
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(once(&scratch, |read| read.len() == 3).await.len(), 3);
    assert_eq!(tries(&scratch).tried(NOON), kept.tried(NOON));
}

#[tokio::test]
async fn a_record_that_cannot_be_written_or_read_still_answers_what_is_held() {
    let scratch = Scratch::new();
    let _ = std::fs::create_dir_all(scratch.path().join(RECORD).join("x"));
    let kept = tries(&scratch);
    kept.noted("one", at(2), NOON);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(kept.tried(NOON).len(), 1);
    assert!(recorded(&scratch).is_none());
}
