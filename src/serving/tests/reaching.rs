use std::sync::{Arc, Mutex};
use std::time::Duration;

use lemonfiber_ports::service::{Guarded, Guarding};
use tokio::net::TcpListener;

use super::{asking_its_adapter, envelope, get, serve, Running};
use crate::fake;
use crate::fixtures::{Scratch, ITEM, TOKEN};
use crate::holding::Holding;
use crate::reaching::Reaching;
use crate::serving::Door;
use crate::tls::Certificates;

/// Every line a door said.
#[derive(Clone, Default)]
struct Said(Arc<Mutex<Vec<String>>>);

impl Said {
    fn lines(&self) -> Vec<String> {
        self.0.lock().map(|said| said.clone()).unwrap_or_default()
    }
}

/// Longer than a door takes to give a connection up, which where a held port swallows a
/// connection rather than refusing it is how one is lost.
const PATIENT: Duration = Duration::from_secs(60);

/// A door enforcing `guarded`, with every line it says.
async fn telling(guarded: &Guarded) -> (Running, Said) {
    let scratch = Scratch::new();
    let holding = Arc::new(Holding::in_directory(
        scratch.path(),
        Arc::new(Certificates::in_directory(scratch.path())),
    ));
    assert!(holding.guard(guarded).await.is_ok());
    let said = Said::default();
    let heard = said.clone();
    let mut door = Door::answered_within(holding, PATIENT);
    door.reaching = Reaching::telling(move |line| {
        if let Ok(mut said) = heard.0.lock() {
            said.push(line.to_owned());
        }
    });
    (serve(door, scratch).await, said)
}

#[tokio::test]
async fn a_media_server_lost_and_back_is_said_once_each() {
    let gone = fake::unanswering();
    let at = gone.at;
    let elsewhere = fake::media_server().await;
    let mut guarded = envelope(&elsewhere, "http://127.0.0.1:1/pass", "10.80.96.3");
    guarded.upstream = format!("http://{at}");
    let (door, said) = telling(&guarded).await;

    for _ in 0..3 {
        assert_eq!(get(door.at, "/web/index.html", &[]).await.0, 502);
    }
    let lost = said.lines();
    let [line] = lost.as_slice() else {
        unreachable!("one line: {lost:?}");
    };
    assert!(
        line.starts_with(&format!("door: {at} is not reached, ")),
        "{line}"
    );
    assert!(
        line.split_once("answered 502 or 503: ")
            .is_some_and(|(_, why)| !why.is_empty()),
        "it says why: {line}"
    );

    let _back = gone.media_server();
    for _ in 0..3 {
        assert_eq!(get(door.at, "/web/index.html", &[]).await.0, 200);
    }
    assert_eq!(
        said.lines().get(1..),
        Some([format!("door: {at} is reached again")].as_slice())
    );
}

#[tokio::test]
async fn a_server_lost_is_named_without_the_request_that_met_it() {
    let upstream = fake::media_server().await;
    let adapter = fake::media_server().await;
    let gone = fake::unanswering();
    let mut guarded = asking_its_adapter(&upstream, &adapter);
    guarded.adapter = Some(format!("http://{}", gone.at));
    let (door, said) = telling(&guarded).await;
    let bearer = format!("Authorization: Bearer {TOKEN}");

    let target = format!("/Videos/{ITEM}/stream");
    assert_eq!(get(door.at, &target, &[&bearer]).await.0, 503);

    let lines = said.lines();
    let [line] = lines.as_slice() else {
        unreachable!("one line: {lines:?}");
    };
    assert!(line.contains(&gone.at.to_string()), "{line}");
    for kept in [TOKEN, ITEM, "Videos", "http"] {
        assert!(!line.contains(kept), "{kept}: {line}");
    }
}

#[tokio::test]
async fn a_server_that_breaks_off_is_not_said_to_be_lost() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|why| unreachable!("bound: {why}"));
    let at = listener
        .local_addr()
        .unwrap_or_else(|why| unreachable!("addressed: {why}"));
    tokio::spawn(async move { while listener.accept().await.is_ok() {} });
    let elsewhere = fake::media_server().await;
    let mut guarded = envelope(&elsewhere, "http://127.0.0.1:1/pass", "10.80.96.3");
    guarded.upstream = format!("http://{at}");
    let (door, said) = telling(&guarded).await;

    assert_eq!(get(door.at, "/web/index.html", &[]).await.0, 502);
    assert_eq!(said.lines(), Vec::<String>::new());
}
