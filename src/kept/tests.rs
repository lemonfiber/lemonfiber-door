use lemonfiber_ports::digest::sha256;

use super::{Kept, Sought, KEYS_MOST, MOST, STRETCHES};
use crate::fixtures::{KEY, OTHER, TOKEN};

const HEX: &str = "^[0-9a-f]{32}$";

fn keeping(keys: &[&str]) -> Kept {
    let keys: Vec<String> = keys.iter().map(|key| sha256(key)).collect();
    Kept::of(&keys, HEX)
}

fn encoded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

#[test]
fn a_key_is_found_wherever_it_stands_as_it_came_or_with_its_encoding_undone() {
    let kept = keeping(&[TOKEN, KEY]);
    let found = sha256(KEY);
    let half = KEY.split_at(16);
    for part in [
        KEY.to_owned(),
        format!("/System/Info?api_key={KEY}"),
        format!("/{KEY}/x"),
        format!("MediaBrowser Client=\"x\", Token=\"{KEY}\""),
        format!("0123{KEY}4567"),
        encoded(KEY),
        format!("/System/Info?api_key={}", encoded(KEY)),
        format!("{}{}", half.0, encoded(half.1)),
        format!("%zz%{KEY}"),
    ] {
        assert_eq!(
            kept.sought(&[b"/", part.as_bytes(), b"last"]),
            Sought::Found(&found),
            "{part}"
        );
    }
}

#[test]
fn what_is_no_key_is_clear() {
    let kept = keeping(&[KEY]);
    let short = KEY.split_at(31).0;
    let (first, second) = KEY.split_at(16);
    for part in [
        String::new(),
        TOKEN.to_owned(),
        OTHER.to_owned(),
        short.to_owned(),
        KEY.to_ascii_uppercase(),
        encoded(&encoded(KEY)),
        format!("{first}-{second}"),
        sha256(KEY),
        "\u{e9}\u{4e2d}".to_owned(),
    ] {
        assert_eq!(kept.sought(&[part.as_bytes()]), Sought::Clear, "{part}");
    }
    assert_eq!(
        kept.sought(&[first.as_bytes(), second.as_bytes()]),
        Sought::Clear
    );
}

#[test]
fn nothing_is_looked_for_where_no_key_is_kept_out() {
    for shape in [HEX, "^.+$"] {
        let kept = Kept::of(&[], shape);
        assert_eq!(kept.sought(&[KEY.as_bytes()]), Sought::Clear);
        assert_eq!(kept.sought(&["a".repeat(MOST).as_bytes()]), Sought::Clear);
        assert_eq!(
            kept.sought(&["a".repeat(MOST).as_bytes(), b"/"]),
            Sought::Beyond
        );
    }
}

#[test]
fn a_key_that_cannot_be_looked_for_is_left_out_and_the_others_are_looked_for() {
    let key = sha256(KEY);
    for unnamed in [
        KEY.to_owned(),
        key.to_ascii_uppercase(),
        format!("{key}0"),
        key.replacen(char::is_alphanumeric, "g", 1),
    ] {
        let kept = Kept::of(&[unnamed.clone(), key.clone()], HEX);
        assert_eq!(kept.keys(), vec![key.clone()], "{unnamed}");
        assert_eq!(kept.sought(&[KEY.as_bytes()]), Sought::Found(&key));
    }
    let many: Vec<String> = (0..=KEYS_MOST).map(|at| sha256(&at.to_string())).collect();
    assert_eq!(Kept::of(&many, HEX).keys().len(), KEYS_MOST);
    let unread = Kept::of(&[key], "(");
    assert!(unread.keys().is_empty());
    assert_eq!(unread.sought(&[KEY.as_bytes()]), Sought::Clear);
}

#[test]
fn a_key_is_made_of_what_the_shape_allows_however_it_writes_it() {
    for (shape, key, near) in [
        ("^(?:ab|cd)-(x|y)$", "ab-x", "ab+x"),
        ("^(?-u:[0-3]){4}$", "0123", "0124"),
        ("^k[\u{e9}\u{ea}]$", "k\u{e9}", "k\u{eb}"),
    ] {
        let kept = Kept::of(&[sha256(key)], shape);
        let part = format!("?token={key}&x");
        assert!(
            matches!(kept.sought(&[part.as_bytes()]), Sought::Found(_)),
            "{shape}"
        );
        assert_eq!(kept.sought(&[near.as_bytes()]), Sought::Clear, "{shape}");
    }
}

#[test]
fn a_key_of_a_shape_with_no_one_length_is_found_as_the_whole_run_it_stands_in() {
    let key = "Zq3_x-9.TokenOfNoOneLength";
    let found = sha256(key);
    for shape in ["^[A-Za-z0-9_.-]{20,2048}$", "^[A-Za-z0-9_.-]+$"] {
        let kept = Kept::of(&[sha256(key)], shape);
        for part in [
            key.to_owned(),
            format!("/library?X-Plex-Token={key}&x=1"),
            format!("/library/{key}/x"),
            format!("Other Token=\"{key}\", Client=x"),
            format!("/library?X-Plex-Token={}", encoded(key)),
            format!("/library?X-Plex-Token={key}%2Cx"),
            format!("/library?X-Plex-Token={key}%41"),
        ] {
            assert_eq!(
                kept.sought(&[part.as_bytes()]),
                Sought::Found(&found),
                "{shape}: {part}"
            );
        }
        for part in [
            String::new(),
            format!("a{key}"),
            format!("{key}a"),
            key.to_ascii_lowercase(),
            "a".repeat(MOST),
        ] {
            assert_eq!(kept.sought(&[part.as_bytes()]), Sought::Clear, "{shape}");
        }
    }
}

#[test]
fn the_longest_request_is_searched_within_a_bound_of_stretches_and_beyond_it_refused() {
    let kept = keeping(&[KEY]);
    let long = "a".repeat(31 + STRETCHES);
    assert_eq!(kept.stretches(long.as_bytes()).count(), STRETCHES);
    assert_eq!(kept.sought(&[long.as_bytes()]), Sought::Clear);
    let longer = "a".repeat(32 + STRETCHES);
    assert_eq!(kept.sought(&[longer.as_bytes()]), Sought::Beyond);
    let half = "a".repeat(32 + STRETCHES / 2);
    assert_eq!(
        kept.sought(&[half.as_bytes(), half.as_bytes()]),
        Sought::Beyond
    );
    let twice = format!("{half}%");
    assert_eq!(kept.sought(&[twice.as_bytes()]), Sought::Beyond);

    let ids = format!("{OTHER},").repeat(MOST / 33);
    assert!(ids.len() <= MOST);
    assert_eq!(kept.sought(&[ids.as_bytes()]), Sought::Clear);
    let last = format!("{}{KEY}", ids.split_at(ids.len() - 33).0);
    assert!(matches!(kept.sought(&[last.as_bytes()]), Sought::Found(_)));

    let any_length = Kept::of(&[sha256(KEY)], "^[0-9a-f]+$");
    let runs = "a,".repeat(STRETCHES);
    assert_eq!(any_length.sought(&[runs.as_bytes()]), Sought::Clear);
    let more = "a,".repeat(STRETCHES + 1);
    assert_eq!(any_length.sought(&[more.as_bytes()]), Sought::Beyond);
}
