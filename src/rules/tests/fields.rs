use lemonfiber_ports::service::{Addressee, Presentation, MAY};

use super::{check_of, Carrying, Check, Decision, Rules, REFUSED};
use crate::fixtures::{self, ITEM, OTHER, TOKEN};

fn jellyfin() -> Rules {
    Rules::of(fixtures::guarded(fixtures::fielded())).unwrap_or_else(|why| unreachable!("{why:?}"))
}

/// Emby's: its token presented in a header of its own, its question asked at its adapter.
fn emby() -> Rules {
    let mut declared = fixtures::fielded();
    declared.token.presented = Presentation::Header {
        name: "X-Emby-Token".to_owned(),
        value: "{token}".to_owned(),
    };
    declared.token.headers = vec!["X-MediaBrowser-Token".to_owned()];
    for path in &mut declared.bytes {
        path.space = Some("item".to_owned());
    }
    if let Some(question) = &mut declared.question {
        question.to = Addressee::Adapter;
        question.path = MAY.to_owned();
    }
    let mut guarded = fixtures::guarded(declared);
    guarded.adapter = Some("http://adapter:8080".to_owned());
    Rules::of(guarded).unwrap_or_else(|why| unreachable!("{why:?}"))
}

fn stream() -> String {
    format!("/Videos/{ITEM}/stream")
}

/// What `rules` make of `raw` carrying `header`, as the door hands both to them.
fn decided(rules: &Rules, raw: &str, header: &str, value: &str) -> Decision {
    let headers = [(header, value.as_bytes())];
    let authorization: &[&[u8]] = if header.eq_ignore_ascii_case("Authorization") {
        &[value.as_bytes()]
    } else {
        &[]
    };
    rules.decide("GET", raw, authorization, &headers)
}

/// The member's token the adapter is asked with about a stream carrying `value`.
fn asked_with(header: &str, value: &str) -> Option<String> {
    match decided(&emby(), &stream(), header, value) {
        Decision::Forward(going) => match going.check {
            Check::Question {
                carrying: Carrying::Token(Some((_, token))),
                ..
            } => Some(token),
            _ => None,
        },
        _ => None,
    }
}

fn goes(decision: &Decision) -> bool {
    matches!(decision, Decision::Forward(_))
}

#[test]
fn a_declared_field_is_read_as_the_media_server_reads_it() {
    let encoded: String = TOKEN.bytes().map(|byte| format!("%{byte:02x}")).collect();
    for header in ["Authorization", "X-Emby-Authorization"] {
        for value in [
            format!(r#"MediaBrowser Token="{TOKEN}""#),
            format!(r#"mediabrowser token="{TOKEN}""#),
            format!(r#"Emby Client="x", Device="a, b", Token="{TOKEN}""#),
            format!(r#"MediaBrowser  Token = {TOKEN} , Client="x""#),
            format!(r#" MediaBrowser Token=""{TOKEN}"""#),
            format!(r#"MediaBrowser AccessToken="x", Token="{encoded}""#),
        ] {
            assert_eq!(
                asked_with(header, &value).as_deref(),
                Some(TOKEN),
                "{header}: {value}"
            );
        }
    }
}

#[test]
fn a_header_naming_its_field_twice_or_carried_twice_is_refused_on_every_path() {
    let twice = format!(r#"MediaBrowser Token="{TOKEN}", Client="x", token="{TOKEN}""#);
    for rules in [jellyfin(), emby()] {
        for raw in ["/Users", &stream()] {
            for header in ["Authorization", "X-Emby-Authorization"] {
                assert_eq!(
                    decided(&rules, raw, header, &twice),
                    Decision::Refuse(REFUSED),
                    "{header} on {raw}"
                );
            }
        }
        let once = format!(r#"MediaBrowser Token="{TOKEN}""#);
        let both = [
            ("X-Emby-Authorization", once.as_bytes()),
            ("x-emby-authorization", once.as_bytes()),
        ];
        assert_eq!(
            rules.decide("GET", "/Users", &[], &both),
            Decision::Refuse(REFUSED)
        );
    }
}

#[test]
fn a_field_holding_no_token_goes_on_only_alone_and_where_nothing_is_asked() {
    for value in [
        r#"MediaBrowser Client="x", Token="""#,
        "MediaBrowser Token=",
        r#"MediaBrowser Token="not-a-token""#,
        r#"MediaBrowser Token="%ff""#,
    ] {
        for header in ["Authorization", "X-Emby-Authorization"] {
            for rules in [jellyfin(), emby()] {
                assert!(
                    goes(&decided(&rules, "/Users/AuthenticateByName", header, value)),
                    "{header}: {value}"
                );
                for raw in [
                    stream(),
                    format!("/Users?api_key={TOKEN}"),
                    format!("{}?api_key={TOKEN}", stream()),
                ] {
                    assert_eq!(
                        decided(&rules, &raw, header, value),
                        Decision::Refuse(REFUSED),
                        "{header}: {value} on {raw}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_token_in_a_field_is_held_against_every_other_place() {
    let value = format!(r#"MediaBrowser Token="{TOKEN}""#);
    for header in ["Authorization", "X-Emby-Authorization"] {
        assert!(goes(&decided(
            &jellyfin(),
            &format!("/Users?ApiKey={TOKEN}"),
            header,
            &value
        )));
        assert_eq!(
            decided(
                &jellyfin(),
                &format!("/Users?ApiKey={OTHER}"),
                header,
                &value
            ),
            Decision::Refuse(REFUSED)
        );
    }
    let bearer = format!("Bearer {TOKEN}");
    let headers = [
        ("Authorization", bearer.as_bytes()),
        ("X-Emby-Authorization", value.as_bytes()),
    ];
    assert!(goes(&jellyfin().decide(
        "GET",
        "/Users",
        &[bearer.as_bytes()],
        &headers
    )));
}

#[test]
fn a_header_with_another_scheme_or_without_its_field_is_no_token() {
    for value in [
        r#"MediaBrowser Client="x""#,
        "MediaBrowser",
        "Basic Token=x",
        "",
        "MediaBrowser Token",
    ] {
        for header in ["Authorization", "X-Emby-Authorization"] {
            assert!(goes(&decided(&emby(), "/Users", header, value)), "{value}");
            assert_eq!(
                decided(&emby(), &stream(), header, value),
                Decision::Refuse(REFUSED),
                "{value}"
            );
            assert!(
                matches!(
                    check_of(decided(&jellyfin(), &stream(), header, value)),
                    Check::Question { .. }
                ),
                "{value}"
            );
        }
    }
}
