use std::time::Duration;

use super::{fake, get, running, Fake};
use crate::fake::SLOW;
use crate::fixtures::{self, TOKEN};

const KNOWN_AT: &str = "/System/Endpoint";

/// The headers of a request to open a websocket.
const OPENING: [&str; 2] = ["Upgrade: websocket", "Connection: keep-alive, Upgrade"];

/// A door whose declaration names where `upstream` tells a member apart.
async fn telling(upstream: &Fake) -> super::Running {
    let mut guarded = fixtures::telling_members();
    guarded.upstream = upstream.address();
    running(Some(guarded), Duration::from_millis(300)).await
}

/// What the door answers a request to open a websocket on `target` carrying `header`.
async fn opened(door: &super::Running, target: &str, header: &str) -> u16 {
    let headers: Vec<&str> = OPENING
        .into_iter()
        .chain((!header.is_empty()).then_some(header))
        .collect();
    get(door.at, target, &headers).await.0
}

#[tokio::test]
async fn a_websocket_with_no_token_is_refused_and_nothing_is_asked() {
    let upstream = fake::media_server().await;
    let door = telling(&upstream).await;
    for (target, header) in [
        ("/web", ""),
        ("/web?api_key=null", ""),
        (
            "/web",
            "Authorization: MediaBrowser Client=\"x\", Token=\"\"",
        ),
        ("/web", "Authorization: MediaBrowser Client=\"x\""),
    ] {
        assert_eq!(
            opened(&door, target, header).await,
            403,
            "{target} {header}"
        );
    }
    assert!(upstream.sent().is_empty());
    assert_eq!(get(door.at, "/web", &[]).await.0, 200);
}

#[tokio::test]
async fn a_websocket_is_let_through_on_a_token_in_any_place_it_is_read_from() {
    let written = format!("/web?api_key={TOKEN}");
    let presented = format!("MediaBrowser Token=\"{TOKEN}\"");
    for (target, header) in [
        (written.as_str(), String::new()),
        ("/web", format!("X-Emby-Token: {TOKEN}")),
        ("/web", format!("X-MediaBrowser-Token: {TOKEN}")),
        ("/web", format!("Authorization: {presented}")),
        ("/web", format!("Authorization: Bearer {TOKEN}")),
        ("/web", format!("X-Emby-Authorization: {presented}")),
    ] {
        let upstream = fake::media_server().await;
        let door = telling(&upstream).await;
        assert_eq!(
            opened(&door, target, &header).await,
            200,
            "{target} {header}"
        );
        let sent = upstream.sent();
        let [asked, forwarded] = sent.as_slice() else {
            unreachable!("asked about and forwarded: {sent:?}");
        };
        let known_at = target.replace("/web", KNOWN_AT);
        assert_eq!((asked.method.as_str(), &asked.target), ("GET", &known_at));
        assert!(asked.header("upgrade").is_empty());
        assert_eq!(forwarded.target, target);
        assert_eq!(forwarded.header("upgrade"), vec!["websocket"]);
        for name in ["x-emby-token", "authorization", "x-emby-authorization"] {
            assert_eq!(asked.header(name), forwarded.header(name), "{name}");
        }
    }
}

#[tokio::test]
async fn a_token_the_media_server_refuses_is_403_and_one_it_says_nothing_of_is_503() {
    let upstream = fake::media_server().await;
    let door = telling(&upstream).await;
    let target = format!("/web?api_key={TOKEN}");
    for (answer, status) in [
        (401, 403),
        (403, 503),
        (404, 503),
        (500, 503),
        (503, 503),
        (204, 503),
        (SLOW, 503),
    ] {
        upstream.answer(KNOWN_AT, answer);
        assert_eq!(opened(&door, &target, "").await, status, "{answer}");
    }
    assert!(upstream
        .sent()
        .iter()
        .all(|sent| sent.target.starts_with(KNOWN_AT)));

    let mut unreached = fixtures::telling_members();
    unreached.upstream = "http://127.0.0.1:1".to_owned();
    let door = running(Some(unreached), Duration::from_secs(1)).await;
    assert_eq!(opened(&door, &target, "").await, 503);
}

#[tokio::test]
async fn another_upgrade_goes_on_as_an_ordinary_request() {
    let upstream = fake::media_server().await;
    let door = telling(&upstream).await;
    let headers = ["Upgrade: h2c", "Connection: Upgrade, HTTP2-Settings"];
    assert_eq!(get(door.at, "/web", &headers).await.0, 200);
    let sent = upstream.sent();
    let [forwarded] = sent.as_slice() else {
        unreachable!("one request: {sent:?}");
    };
    assert!(forwarded.header("upgrade").is_empty());
}
