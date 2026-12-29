//! A media server and a pass service the tests run the door in front of, each on a port
//! of its own, recording every request it is sent.
//!
//! The media server answers a question, `/Items/<id>`, with the status the test set for
//! that item, 200 where it set none, or after a minute where it set [`SLOW`], and
//! `/System/Endpoint` in the same way under that path; `/socket`
//! with an upgrade that echoes what it is sent; a path ending in `.m3u8` with a playlist;
//! and anything else with `200`, a body naming the target it was sent, and a session
//! header the household must never see. The pass service answers `204` where the request
//! it is told of carries `lfpass=good`, the same with the fixtures' token as the session
//! where it carries `lfpass=opens` and with a session of no token's shape where it
//! carries `lfpass=odd`, and `403` otherwise.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http::{Request, Response, StatusCode};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use lemonfiber_ports::service::MAY;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

/// What a test sets an item's answer to for the media server to answer it a minute late.
pub(crate) const SLOW: u16 = 0;

/// One request a fake was sent: its method, its target as sent, and its headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sent {
    /// Its method.
    pub(crate) method: String,
    /// Its target, as its bytes arrived.
    pub(crate) target: String,
    /// Its headers, each name lower-case, every value of it in order.
    pub(crate) headers: BTreeMap<String, Vec<String>>,
}

impl Sent {
    /// The values of `name` it carried.
    pub(crate) fn header(&self, name: &str) -> Vec<String> {
        self.headers.get(name).cloned().unwrap_or_default()
    }
}

/// A fake on a port of its own.
#[derive(Debug, Clone)]
pub(crate) struct Fake {
    /// Where it listens.
    pub(crate) at: SocketAddr,
    sent: Arc<Mutex<Vec<Sent>>>,
    statuses: Arc<Mutex<BTreeMap<String, u16>>>,
}

impl Fake {
    /// Every request it was sent, in order.
    pub(crate) fn sent(&self) -> Vec<Sent> {
        self.sent
            .lock()
            .map(|sent| sent.clone())
            .unwrap_or_default()
    }

    /// Answer the question about `item` with `status`.
    pub(crate) fn answer(&self, item: &str, status: u16) {
        if let Ok(mut statuses) = self.statuses.lock() {
            statuses.insert(item.to_owned(), status);
        }
    }

    /// Its address, as the envelope names it.
    pub(crate) fn address(&self) -> String {
        format!("http://{}", self.at)
    }
}

/// Which fake it is.
#[derive(Debug, Clone, Copy)]
enum Kind {
    MediaServer,
    Pass,
}

/// A media server, listening.
pub(crate) async fn media_server() -> Fake {
    started(Kind::MediaServer).await
}

/// A pass service, listening.
pub(crate) async fn pass_service() -> Fake {
    started(Kind::Pass).await
}

/// A port of this machine held bound and never listened on, so nothing answers a
/// connection to it for as long as it is held and no other test is handed it meanwhile.
pub(crate) struct Unanswering {
    /// Where it is.
    pub(crate) at: SocketAddr,
    held: tokio::net::TcpSocket,
}

impl Unanswering {
    /// A media server listening there from now on.
    pub(crate) fn media_server(self) -> Fake {
        let listener = self
            .held
            .listen(16)
            .unwrap_or_else(|why| unreachable!("a held port is listened on: {why}"));
        listening(listener, Kind::MediaServer)
    }
}

/// An address nothing answers at while it is held.
pub(crate) fn unanswering() -> Unanswering {
    let held = tokio::net::TcpSocket::new_v4()
        .and_then(|socket| {
            socket.bind(SocketAddr::from(([127, 0, 0, 1], 0)))?;
            Ok(socket)
        })
        .unwrap_or_else(|why| unreachable!("a port is bound: {why}"));
    let at = held
        .local_addr()
        .unwrap_or_else(|why| unreachable!("a bound port has an address: {why}"));
    Unanswering { at, held }
}

/// An address nothing listens on.
pub(crate) async fn nobody() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await;
    let at = listener.as_ref().map(TcpListener::local_addr);
    match at {
        Ok(Ok(at)) => at,
        _ => unreachable!("a port is bound"),
    }
}

async fn started(kind: Kind) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap_or_else(|why| unreachable!("a port is bound: {why}"));
    listening(listener, kind)
}

fn listening(listener: TcpListener, kind: Kind) -> Fake {
    let at = listener
        .local_addr()
        .unwrap_or_else(|why| unreachable!("it has an address: {why}"));
    let fake = Fake {
        at,
        sent: Arc::new(Mutex::new(Vec::new())),
        statuses: Arc::new(Mutex::new(BTreeMap::new())),
    };
    let serving = fake.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let fake = serving.clone();
            tokio::spawn(async move {
                let service = service_fn(move |request| {
                    let fake = fake.clone();
                    async move { Ok::<_, Infallible>(answered(&fake, kind, request).await) }
                });
                let _ = Builder::new(TokioExecutor::new())
                    .serve_connection_with_upgrades(TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    fake
}

async fn answered(
    fake: &Fake,
    kind: Kind,
    mut request: Request<Incoming>,
) -> Response<Full<Bytes>> {
    let target = request
        .uri()
        .path_and_query()
        .map(|target| target.as_str().to_owned())
        .unwrap_or_default();
    let mut headers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, value) in request.headers() {
        headers
            .entry(name.as_str().to_owned())
            .or_default()
            .push(String::from_utf8_lossy(value.as_bytes()).into_owned());
    }
    let sent = Sent {
        method: request.method().as_str().to_owned(),
        target: target.clone(),
        headers,
    };
    if let Ok(mut all) = fake.sent.lock() {
        all.push(sent.clone());
    }
    match kind {
        Kind::Pass => pass_answer(&sent),
        Kind::MediaServer if target == "/socket" => {
            let upgrading = hyper::upgrade::on(&mut request);
            tokio::spawn(async move {
                if let Ok(upgraded) = upgrading.await {
                    let mut io = TokioIo::new(upgraded);
                    let mut buffer = [0_u8; 64];
                    while let Ok(read) = io.read(&mut buffer).await {
                        if read == 0
                            || io
                                .write_all(buffer.get(..read).unwrap_or_default())
                                .await
                                .is_err()
                        {
                            break;
                        }
                    }
                }
            });
            let mut answer = reply(101, "");
            answer.headers_mut().insert(
                http::header::UPGRADE,
                http::HeaderValue::from_static("echo"),
            );
            answer.headers_mut().insert(
                http::header::CONNECTION,
                http::HeaderValue::from_static("upgrade"),
            );
            answer
        }
        Kind::MediaServer
            if target
                .split('?')
                .next()
                .and_then(|path| std::path::Path::new(path).extension())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("m3u8")) =>
        {
            playlist(&target, &sent)
        }
        Kind::MediaServer => {
            let item = target
                .strip_prefix("/Items/")
                .or_else(|| {
                    target.strip_prefix(&MAY.replace("{space}", "item").replace("{item}", ""))
                })
                .map(|rest| {
                    rest.split(['?', '/', '&'])
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                })
                .or_else(|| {
                    target
                        .starts_with("/System/Endpoint")
                        .then(|| "/System/Endpoint".to_owned())
                });
            let status = item
                .and_then(|item| fake.statuses.lock().ok()?.get(&item).copied())
                .unwrap_or(200);
            if status == SLOW {
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
            let mut answer = echoing(status, &target);
            answer.headers_mut().insert(
                http::header::CONNECTION,
                http::HeaderValue::from_static("close, x-private"),
            );
            answer
                .headers_mut()
                .insert("x-private", http::HeaderValue::from_static("1"));
            answer.headers_mut().insert(
                "lemonfiber-session",
                http::HeaderValue::from_static("upstream"),
            );
            answer
                .headers_mut()
                .insert("keep-alive", http::HeaderValue::from_static("timeout=5"));
            answer
        }
    }
}

/// The pass service's answer to `sent`, as the module says.
fn pass_answer(sent: &Sent) -> Response<Full<Bytes>> {
    let told = sent.header("x-forwarded-uri").concat();
    let carries = |pass: &str| told.contains(&format!("lfpass={pass}"));
    let session = if carries("opens") {
        Some(crate::fixtures::TOKEN)
    } else if carries("odd") {
        Some("not a token")
    } else {
        None
    };
    let mut answer = reply(
        if carries("good") || session.is_some() {
            204
        } else {
            403
        },
        "",
    );
    if let Some(session) = session {
        let named = http::HeaderName::from_bytes(lemonfiber_sidecar::pass::SESSION.as_bytes())
            .unwrap_or_else(|why| unreachable!("a header name: {why}"));
        answer
            .headers_mut()
            .insert(named, http::HeaderValue::from_static(session));
    }
    answer
}

/// An answer with `status` naming `target`, or where its query says `echo=`, one echoing
/// the fixtures' token, `text` in a subtitle's body and `header` in a header of its own,
/// or with `echo=media` a video segment.
fn echoing(status: u16, target: &str) -> Response<Full<Bytes>> {
    let echo = target
        .split_once("echo=")
        .map(|(_, echo)| echo.split('&').next().unwrap_or_default())
        .unwrap_or_default();
    let token = crate::fixtures::TOKEN;
    let (body, kind) = match echo {
        "text" => (
            format!("WEBVTT\n\n{}\n", token.to_ascii_uppercase()),
            Some("text/vtt"),
        ),
        "media" => ("G@\u{1}".to_owned(), Some("video/mp2t")),
        _ => (target.to_owned(), None),
    };
    let mut answer = reply(status, &body);
    if let Some(kind) = kind {
        answer.headers_mut().insert(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static(kind),
        );
    }
    if echo == "header" {
        answer
            .headers_mut()
            .insert("x-echo", http::HeaderValue::from_static(token));
    }
    answer
}

/// A playlist, answered as the query's `shape` says: `encoded` with a coding the door
/// cannot write into, `partial` as a part of one, `long` beyond what the door writes into,
/// `binary` as bytes that are not text, `many` with more lines than the door writes
/// into, `echoing` writing the fixtures' token into its addresses, `leaking` writing it
/// into a comment, and otherwise whole, each with its length and validators.
fn playlist(target: &str, sent: &Sent) -> Response<Full<Bytes>> {
    let shape = target
        .split_once("shape=")
        .map(|(_, shape)| shape.split('&').next().unwrap_or_default())
        .unwrap_or_default();
    let body = match shape {
        "long" => Bytes::from(vec![b'#'; crate::playlist::MOST + 1]),
        "binary" => Bytes::from_static(b"#EXTM3U\n\xff.ts\n"),
        "many" => Bytes::from("s\n".repeat(crate::playlist::LINES_MOST + 1)),
        "echoing" => Bytes::from(echoed(crate::fixtures::TOKEN)),
        "leaking" => Bytes::from(format!("#EXTM3U\n# {}\nseg.ts\n", crate::fixtures::TOKEN)),
        _ => Bytes::from(PLAYLIST),
    };
    let length = body.len();
    let mut answer = Response::new(Full::new(body));
    let headers = answer.headers_mut();
    let kind = if sent.method == "HEAD" {
        "Audio/MPEGURL"
    } else {
        "application/vnd.apple.mpegurl; charset=utf-8"
    };
    headers.insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static(kind),
    );
    headers.insert(
        http::header::CONTENT_LENGTH,
        http::HeaderValue::from(length),
    );
    headers.insert(http::header::ETAG, http::HeaderValue::from_static("\"p\""));
    headers.insert(
        http::header::LAST_MODIFIED,
        http::HeaderValue::from_static("Mon, 02 Nov 2026 10:00:00 GMT"),
    );
    headers.insert(
        http::header::ACCEPT_RANGES,
        http::HeaderValue::from_static("bytes"),
    );
    headers.insert("x-kept", http::HeaderValue::from_static("1"));
    match shape {
        "encoded" => {
            headers.insert(
                http::header::CONTENT_ENCODING,
                http::HeaderValue::from_static("gzip"),
            );
        }
        "identity" => {
            headers.insert(
                http::header::CONTENT_ENCODING,
                http::HeaderValue::from_static("Identity"),
            );
        }
        "partial" => *answer.status_mut() = StatusCode::PARTIAL_CONTENT,
        "unchanged" => *answer.status_mut() = StatusCode::NOT_MODIFIED,
        _ => {}
    }
    answer
}

/// A playlist that writes `token` into its addresses under every spelling of the
/// fixtures' token parameters.
fn echoed(token: &str) -> String {
    format!(
        "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4?ApiKey={token}\"\nmain.m3u8?MediaSourceId=1&api_key={token}\nseg.ts?APIKEY={token}&x=1\nseg2.ts?api%5Fkey={token}\n"
    )
}

/// The playlist the media server answers whole.
pub(crate) const PLAYLIST: &str = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\nseg.ts?x=1\nhttp://media.home.local/own.ts\nhttps://elsewhere.example/off.ts\n";

fn reply(status: u16, body: &str) -> Response<Full<Bytes>> {
    let mut answer = Response::new(Full::new(Bytes::from(body.to_owned())));
    *answer.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
    answer
}
