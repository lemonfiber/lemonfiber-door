use lemonfiber_ports::digest::sha256;

use super::{Kept, Sought, KEYS_MOST, MOST, SURPLUS};
use crate::fixtures::{KEY, OTHER, TOKEN};

const HEX: &str = "^[0-9a-f]{32}$";

fn keeping(keys: &[&str]) -> Kept {
    let keys: Vec<String> = keys.iter().map(|key| sha256(key)).collect();
    Kept::of(&keys, HEX).unwrap_or_else(|why| unreachable!("{why}"))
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
        let kept = Kept::of(&[], shape).unwrap_or_else(|why| unreachable!("{why}"));
        assert_eq!(kept.sought(&[KEY.as_bytes()]), Sought::Clear);
        assert_eq!(kept.sought(&["a".repeat(MOST).as_bytes()]), Sought::Clear);
        assert_eq!(
            kept.sought(&["a".repeat(MOST).as_bytes(), b"/"]),
            Sought::Beyond
        );
    }
}

#[test]
fn keys_that_cannot_be_looked_for_are_refused() {
    let key = sha256(KEY);
    for (keys, shape, why) in [
        (vec![KEY.to_owned()], HEX, "a key"),
        (vec![key.to_ascii_uppercase()], HEX, "a key"),
        (vec![format!("{key}0")], HEX, "a key"),
        (
            vec![key.replacen(char::is_alphanumeric, "g", 1)],
            HEX,
            "a key",
        ),
        (vec![key.clone(); KEYS_MOST + 1], HEX, "more keys"),
        (vec![key.clone()], "^[0-9a-f]{20,32}$", "no one length"),
        (vec![key.clone()], "^[0-9a-f]+$", "no one length"),
        (vec![key.clone()], "^$", "no one length"),
        (vec![key.clone()], "(", "no one length"),
    ] {
        let refused = Kept::of(&keys, shape).err().unwrap_or_default();
        assert!(refused.contains(why), "{shape}: {refused}");
    }
    let most: Vec<String> = std::iter::repeat_n(key, KEYS_MOST).collect();
    assert!(Kept::of(&most, HEX).is_ok());
}

#[test]
fn a_key_is_made_of_what_the_shape_allows_however_it_writes_it() {
    for (shape, key, near) in [
        ("^(?:ab|cd)-(x|y)$", "ab-x", "ab+x"),
        ("^(?-u:[0-3]){4}$", "0123", "0124"),
        ("^k[\u{e9}\u{ea}]$", "k\u{e9}", "k\u{eb}"),
    ] {
        let kept = Kept::of(&[sha256(key)], shape).unwrap_or_else(|why| unreachable!("{why}"));
        let part = format!("?token={key}&x");
        assert!(
            matches!(kept.sought(&[part.as_bytes()]), Sought::Found(_)),
            "{shape}"
        );
        assert_eq!(kept.sought(&[near.as_bytes()]), Sought::Clear, "{shape}");
    }
}

#[test]
fn the_longest_request_is_searched_within_a_bound_of_stretches_and_beyond_it_refused() {
    let kept = keeping(&[KEY]);
    let long = "a".repeat(32 + SURPLUS);
    assert_eq!(kept.sought(&[long.as_bytes()]), Sought::Clear);
    assert_eq!(kept.stretches(long.as_bytes()).count(), SURPLUS + 1);
    let longer = "a".repeat(33 + SURPLUS);
    assert_eq!(kept.sought(&[longer.as_bytes()]), Sought::Beyond);
    let split = "a".repeat(33 + SURPLUS / 2);
    assert_eq!(
        kept.sought(&[split.as_bytes(), split.as_bytes()]),
        Sought::Beyond
    );
    let hidden = format!("{}%", "a".repeat(33 + SURPLUS / 2));
    assert_eq!(kept.sought(&[hidden.as_bytes()]), Sought::Beyond);

    let ids = format!("{OTHER},").repeat(MOST / 33);
    assert!(ids.len() <= MOST);
    assert_eq!(kept.sought(&[ids.as_bytes()]), Sought::Clear);
    assert!(kept.stretches(ids.as_bytes()).count() <= MOST / 33);
    let last = format!("{}{KEY}", ids.split_at(ids.len() - 33).0);
    assert!(matches!(kept.sought(&[last.as_bytes()]), Sought::Found(_)));
}
