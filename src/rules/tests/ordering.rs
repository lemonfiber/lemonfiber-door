use super::{decided, forward, Check, Decision, Rules, REFUSED};
use crate::fixtures::{self, ITEM, TOKEN};

const STREAM: &str = "fedcba9876543210fedcba9876543210";

#[test]
fn paths_are_compared_after_they_are_put_in_order() {
    for path in [
        format!("/a/Videos/{ITEM}/stream"),
        format!("/A/videos/{ITEM}/stream.mkv"),
        format!("/a/b/Items/{ITEM}/Download"),
        format!("/a/a/Videos/{ITEM}/stream"),
        format!("/a/emby/Videos/{ITEM}/stream"),
        format!("/emby/emby/Videos/{ITEM}/stream"),
        format!("/emby/Videos/ActiveEncodings/Videos/{ITEM}/stream"),
        format!("/emby/mediabrowser/Audio/{ITEM}/universal"),
        format!("/web/Videos/{ITEM}/stream"),
        format!("/a%2FVideos%2F{ITEM}%2Fstream"),
        format!("/a/Videos/({ITEM})/stream"),
        format!("/a/Videos/{ITEM}"),
        format!("/a/Videos/{ITEM}.mkv"),
        format!("/a/Videos/({ITEM}).mkv"),
        "/a/Videos/name.js/stream".to_owned(),
        "/a/Videos/name.js/".to_owned(),
        format!("/a/Videos/{ITEM}/stream%2Fa.js"),
        format!("/a/Items/{ITEM}/Images/Primary"),
        format!("/a/LiveTv/LiveStreamFiles/{STREAM}/stream.ts"),
        "/a/Artists/Name/Images/Primary".to_owned(),
        "/a/Artists/Name/Images/Primary/0.jpg".to_owned(),
        "/a/Branding/Splashscreen".to_owned(),
    ] {
        for raw in [path.clone(), format!("{path}?api_key={TOKEN}")] {
            assert_eq!(decided(&raw), Decision::Refuse(REFUSED), "{raw}");
        }
    }
}

#[test]
fn a_path_no_declared_path_begins_in_goes_on_as_it_arrived() {
    for path in [
        "/",
        "/web/index.html",
        "/web/videos/videos.js",
        "/web/assets/audio/silence.mp3",
        "/web/artists/a/images/b.min.js",
        "/emby/Videos/ActiveEncodings",
        "/mediabrowser/Videos/MergeVersions",
        "/web/modules/name.min.js",
        "/emby/Users/AuthenticateByName",
        "/Users/1/Items/2",
        "/Sessions/Playing/Progress",
    ] {
        assert_eq!(decided(path), forward(path, Check::Nothing), "{path}");
    }
}

#[test]
fn a_path_put_in_order_is_refused_for_every_method() {
    let rules = Rules::of(fixtures::guarded(fixtures::declared())).unwrap_or_else(|why| {
        unreachable!("the fixture compiles: {why:?}");
    });
    for method in ["GET", "HEAD", "POST", "DELETE", "OPTIONS"] {
        assert_eq!(
            rules.decide(method, &format!("/a/Videos/{ITEM}/stream"), &[], &[]),
            Decision::Refuse(REFUSED),
            "{method}"
        );
        assert_eq!(
            rules.decide(method, "/emby/Videos/ActiveEncodings", &[], &[]),
            forward("/emby/Videos/ActiveEncodings", Check::Nothing),
            "{method}"
        );
    }
}

#[test]
fn a_path_of_more_segments_than_are_read_is_refused() {
    let most = "/a".repeat(64);
    assert_eq!(decided(&most), forward(&most, Check::Nothing));
    assert_eq!(decided(&format!("{most}/a")), Decision::Refuse(REFUSED));
}

#[test]
fn a_byte_path_begun_behind_an_exempt_one_is_refused() {
    let mut declared = fixtures::declared();
    for bytes in &mut declared.bytes {
        bytes.exempt = vec!["(?i)^/Videos/ActiveEncodings(?:/|$)".to_owned()];
    }
    let rules = Rules::of(fixtures::guarded(declared)).unwrap_or_else(|why| {
        unreachable!("the fixture compiles: {why:?}");
    });
    let exempt = "/Videos/ActiveEncodings/Delete";
    assert_eq!(
        rules.decide("POST", exempt, &[], &[]),
        forward(exempt, Check::Nothing)
    );
    let behind = format!("/Videos/ActiveEncodings/Videos/{ITEM}/stream");
    assert_eq!(
        rules.decide("GET", &behind, &[], &[]),
        Decision::Refuse(REFUSED)
    );
}
