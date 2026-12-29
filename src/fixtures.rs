//! Envelopes the tests apply: one shaped as Jellyfin's filler declares its bytes, and
//! the same with the token presented another way.

use std::fmt::Write as _;

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    Addressee, Answers, BytePath, Declared, Guarded, Held, LivePath, Locations, Naming, Ports,
    Presentation, Question, Statuses, Token, TokenField,
};

/// Where the tests' media server is.
pub(crate) const UPSTREAM: &str = "http://jellyfin:8096";

/// The one proxy the tests' guard believes.
pub(crate) const PROXY: &str = "10.80.96.3";

/// Where the tests' guard asks about a pass.
pub(crate) const PASS: &str = "http://10.80.96.34:8090/pass";

/// An item's id as Jellyfin writes it.
pub(crate) const ITEM: &str = "0123456789abcdef0123456789abcdef";

/// Another item's id.
pub(crate) const OTHER: &str = "fedcba9876543210fedcba9876543210";

/// A member's token as Jellyfin issues it.
pub(crate) const TOKEN: &str = "abcdefabcdefabcdefabcdefabcdef12";

const PREFIXED: &str = "(?i)^(?:/emby|/mediabrowser)?";

const ITEM_ID: &str = "(?i)^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$";

const HEX: &str = "^[0-9a-f]{32}$";

fn refusing() -> Vec<Naming> {
    ["itemId", "LiveStreamId"]
        .map(|parameter| Naming {
            parameter: parameter.to_owned(),
            held: Held::Refused,
        })
        .to_vec()
}

fn byte_path(route: &str, exempt: Vec<String>, naming: Vec<Naming>) -> BytePath {
    BytePath {
        pattern: format!("{PREFIXED}/{route}"),
        query: None,
        space: None,
        item: ITEM_ID.to_owned(),
        exempt,
        naming,
    }
}

/// A declaration shaped as Jellyfin's filler declares it.
pub(crate) fn declared() -> Declared {
    let mut trickplay = refusing();
    trickplay.push(Naming {
        parameter: "MediaSourceId".to_owned(),
        held: Held::Asked {
            shape: HEX.to_owned(),
        },
    });
    Declared {
        bytes: vec![
            byte_path("Videos/(?P<item>[^/]+)/Trickplay(?:/|$)", Vec::new(), trickplay),
            byte_path(
                "(?:Videos|Audio|LiveTv/LiveStreamFiles|LiveTv/LiveRecordings)/(?P<item>[^/]+)(?:/|$)",
                vec![format!("{PREFIXED}/Videos/(?:ActiveEncodings|MergeVersions)$")],
                refusing(),
            ),
            byte_path(
                "Items/(?P<item>[^/]+)/(?:Images|Download|File)(?:/|$)",
                Vec::new(),
                refusing(),
            ),
        ],
        live: vec![LivePath {
            pattern: format!("{PREFIXED}/LiveTv/LiveStreamFiles/(?P<stream>[^/]+)/stream\\."),
            parameter: None,
            stream: HEX.to_owned(),
            bound: Vec::new(),
        }],
        refused: vec![
            format!("{PREFIXED}/(?:Artists|Genres|MusicGenres|Persons|Studios)/[^/]+/Images(?:/|$)"),
            format!("{PREFIXED}/Branding/Splashscreen/?$"),
        ],
        question: Some(Question {
            method: Method::Get,
            path: "/Items/{item}".to_owned(),
            to: Addressee::Upstream,
            answers: Answers {
                may: vec![Statuses { from: 200, to: 299 }],
                may_not: vec![Statuses::only(404)],
                no_session: vec![Statuses::only(401)],
                not_from_there: vec![Statuses::only(403)],
            },
        }),
        token: Token {
            presented: Presentation::Header {
                name: "Authorization".to_owned(),
                value: r#"MediaBrowser Token="{token}""#.to_owned(),
            },
            shape: HEX.to_owned(),
            parameters: vec!["ApiKey".to_owned(), "api_key".to_owned()],
            headers: Vec::new(),
            fields: Vec::new(),
            known_at: None,
        },
        locations: Locations {
            stream: "{base}/Videos/{item}/master.m3u8".to_owned(),
            poster: "{base}/Items/{item}/Images/Primary".to_owned(),
            backdrop: "{base}/Items/{item}/Images/Backdrop".to_owned(),
            playlist: None,
        },
        ports: Ports {
            upstream: 8096,
            encrypted: Some(8920),
            internal_tls: Some(8920),
        },
    }
}

/// A key lemonfiber made at the tests' media server for a service of its own.
pub(crate) const KEY: &str = "00112233445566778899aabbccddeeff";

/// The declaration naming every place Jellyfin 10.11 reads a token from.
pub(crate) fn fielded() -> Declared {
    let mut declared = declared();
    declared.token.headers = ["X-Emby-Token", "X-MediaBrowser-Token"]
        .map(str::to_owned)
        .to_vec();
    declared.token.fields = ["Authorization", "X-Emby-Authorization"]
        .map(|header| TokenField {
            header: header.to_owned(),
            schemes: vec!["MediaBrowser".to_owned(), "Emby".to_owned()],
            field: "Token".to_owned(),
        })
        .to_vec();
    declared
}

/// The envelope around [`fielded`] naming where a member is told apart.
pub(crate) fn telling_members() -> Guarded {
    let mut declared = fielded();
    declared.token.known_at = Some("/System/Endpoint".to_owned());
    guarded(declared)
}

/// The envelope around [`fielded`] keeping [`KEY`] out.
pub(crate) fn keeping_out() -> Guarded {
    let mut guarded = guarded(fielded());
    guarded.kept_out = vec![lemonfiber_ports::digest::sha256(KEY)];
    guarded
}

/// The envelope the tests apply, around `declared`.
pub(crate) fn guarded(declared: Declared) -> Guarded {
    Guarded {
        declared,
        upstream: UPSTREAM.to_owned(),
        adapter: None,
        proxy: PROXY.to_owned(),
        pass: PASS.to_owned(),
        kept_out: Vec::new(),
    }
}

/// The envelope shaped as Jellyfin's, with its token presented as `presented`.
pub(crate) fn presenting(presented: Presentation) -> Guarded {
    let mut declared = declared();
    declared.token.presented = presented;
    guarded(declared)
}

/// 128 random bits in lower-case hexadecimal, made afresh for each call.
pub(crate) fn minted() -> String {
    let mut bytes = [0_u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    format!("{:032x}", u128::from_le_bytes(bytes))
}

/// `text` with every byte percent-encoded.
pub(crate) fn encoded(text: &str) -> String {
    text.bytes().fold(String::new(), |mut encoded, byte| {
        let _ = write!(encoded, "%{byte:02X}");
        encoded
    })
}

/// A directory of its own for one test, removed after it.
pub(crate) struct Scratch(std::path::PathBuf);

impl Scratch {
    /// A new, empty one.
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("door-{}-{}", std::process::id(), minted()));
        let _ = std::fs::create_dir_all(&path);
        Self(path)
    }

    /// Where it is.
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
