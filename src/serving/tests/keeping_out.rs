use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use lemonfiber_ports::digest::sha256;
use lemonfiber_ports::service::{Guarded, Guarding as _};
use tokio::net::TcpListener;

use super::{fake, get, sent, Door, Fake};
use crate::fixtures::{self, Scratch, ITEM, KEY, OTHER, TOKEN};
use crate::holding::Holding;
use crate::kept::MOST;
use crate::listening;
use crate::tls::Certificates;

/// A door keeping [`KEY`] out in front of `upstream`, believing this machine as its
/// proxy, and what it holds.
async fn keeping_out(upstream: &Fake) -> (SocketAddr, Arc<Holding>, Scratch) {
    let scratch = Scratch::new();
    let holding = Arc::new(Holding::in_directory(
        scratch.path(),
        Arc::new(Certificates::in_directory(scratch.path())),
    ));
    let guarded = Guarded {
        upstream: upstream.address(),
        pass: "http://127.0.0.1:1/pass".to_owned(),
        proxy: "127.0.0.1".to_owned(),
        ..fixtures::keeping_out()
    };
    assert!(holding.guard(&guarded).await.is_ok());
    let door = Arc::new(Door::answered_within(
        Arc::clone(&holding),
        Duration::from_secs(1),
    ));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|why| unreachable!("bound: {why}"));
    let at = listener
        .local_addr()
        .unwrap_or_else(|why| unreachable!("addressed: {why}"));
    tokio::spawn(listening::serve(
        listener,
        door,
        None,
        Box::pin(std::future::pending()),
    ));
    (at, holding, scratch)
}

fn encoded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

#[tokio::test]
async fn a_key_kept_out_opens_nothing_wherever_it_is_carried_and_each_try_is_kept() {
    let upstream = fake::media_server().await;
    let (at, holding, _scratch) = keeping_out(&upstream).await;
    let written = encoded(KEY);
    let mut refused = 0;
    for target in [
        format!("/System/Info?ApiKey={KEY}"),
        format!("/System/Info?api_key={written}"),
        format!("/System/Info?anything={KEY}"),
        format!("/Videos/{ITEM}/stream?api_key={KEY}"),
        format!("/{KEY}"),
    ] {
        assert_eq!(get(at, &target, &[]).await.0, 403, "{target}");
        refused += 1;
    }
    for header in [
        format!("X-Emby-Token: {KEY}"),
        format!("X-MediaBrowser-Token: {KEY}"),
        format!("Authorization: MediaBrowser Token=\"{KEY}\""),
        format!("Authorization: Bearer {KEY}"),
        format!("X-Emby-Authorization: MediaBrowser Token=\"{written}\""),
        format!("X-Unheard-Of: {KEY}"),
        format!("Connection: x-hidden\r\nX-Hidden: {KEY}"),
        format!("X-{KEY}: 1"),
        format!("Upgrade: websocket\r\nX-Emby-Token: {KEY}"),
    ] {
        assert_eq!(get(at, "/socket", &[&header]).await.0, 403, "{header}");
        refused += 1;
    }
    let host = format!("GET / HTTP/1.1\r\nHost: {KEY}\r\nConnection: close\r\n\r\n");
    assert_eq!(sent(at, &host).await.0, 403);
    let whole = format!(
        "GET http://{KEY}/ HTTP/1.1\r\nHost: media.home.local\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(sent(at, &whole).await.0, 403);
    refused += 2;
    assert!(upstream.sent().is_empty());

    let tried = holding.tried().await.unwrap_or_default();
    let [one] = tried.as_slice() else {
        unreachable!("one key from one address: {tried:?}");
    };
    assert_eq!(one.key, sha256(KEY));
    assert_eq!(one.from, "127.0.0.1");
    assert_eq!(one.times, refused);
    assert!(one.first <= one.last);
}

#[tokio::test]
async fn a_try_is_kept_under_the_address_the_proxy_names() {
    let upstream = fake::media_server().await;
    let (at, holding, _scratch) = keeping_out(&upstream).await;
    let header = format!("X-Emby-Token: {KEY}");
    let from = "X-Forwarded-For: 6.6.6.6, 192.168.1.7";
    assert_eq!(get(at, "/", &[&header, from]).await.0, 403);
    let from: Vec<String> = holding
        .tried()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|one| one.from)
        .collect();
    assert_eq!(from, vec!["192.168.1.7".to_owned()]);
}

#[tokio::test]
async fn every_other_token_goes_on_as_it_did_and_is_not_kept() {
    let upstream = fake::media_server().await;
    let (at, holding, _scratch) = keeping_out(&upstream).await;
    let member = format!("Authorization: MediaBrowser Client=\"x\", Token=\"{TOKEN}\"");
    let target = format!("/Videos/{ITEM}/stream");
    assert_eq!(get(at, &target, &[&member]).await.0, 200);
    assert_eq!(get(at, "/web/index.html", &[]).await.0, 200);
    assert_eq!(upstream.sent().len(), 3);
    assert_eq!(holding.tried().await.ok(), Some(Vec::new()));
}

#[tokio::test]
async fn a_request_longer_than_the_door_searches_is_refused_and_a_long_one_goes_on() {
    let upstream = fake::media_server().await;
    let (at, _holding, _scratch) = keeping_out(&upstream).await;
    let listed = format!("X-Listed: {}", format!("{OTHER},").repeat(1_500));
    assert_eq!(get(at, "/Users", &[&listed]).await.0, 200);
    assert_eq!(upstream.sent().len(), 1);
    for beyond in [
        format!("X-Listed: {}", "x".repeat(MOST)),
        format!("X-Listed: {}", "a".repeat(4_096)),
    ] {
        assert_eq!(get(at, "/Users", &[&beyond]).await.0, 431);
    }
    assert_eq!(upstream.sent().len(), 1);
}
