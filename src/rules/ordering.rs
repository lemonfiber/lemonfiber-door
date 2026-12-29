//! A path put in order before it goes on unasked: read from each of its segments on, so a
//! declared path is recognised wherever in it that path begins.

use regex::Regex;

use super::{Bytes, Check, Decision, Going, Presenting, Rules, ITEM, REFUSED};

/// The most segments a path that goes on unasked has.
const SEGMENTS_MOST: usize = 64;

impl Rules {
    /// A request on `path`, which reads `decoded` decoded once, passed on as `target`
    /// `presenting` its session with nothing asked; refused where a declared path begins
    /// further on in either.
    pub(super) fn unasked(
        &self,
        path: &str,
        decoded: &str,
        target: String,
        presenting: Presenting,
    ) -> Decision {
        if self.further_on(path) || self.further_on(decoded) {
            return Decision::Refuse(REFUSED);
        }
        Decision::Forward(Box::new(Going {
            target,
            presenting,
            check: Check::Nothing,
            pass_service: None,
            writing: None,
        }))
    }

    /// Whether a declared path begins in `path` at a segment after its first, other than
    /// as the name of a file, or `path` has more segments than are read.
    fn further_on(&self, path: &str) -> bool {
        if path.matches('/').count() > SEGMENTS_MOST {
            return true;
        }
        let names_a_file = path.rsplit('/').next().and_then(stem).is_some();
        path.match_indices('/')
            .skip(1)
            .filter_map(|(at, _)| path.get(at..))
            .any(|rest| {
                let matching = |pattern: &Regex| pattern.is_match(rest);
                self.live.iter().any(|live| matching(&live.pattern))
                    || self.bytes.iter().any(|bytes| {
                        matching(&bytes.pattern) && !(names_a_file && bytes.ends_in_a_name(rest))
                    })
                    || (!names_a_file && self.refused.iter().any(matching))
            })
    }
}

impl Bytes {
    /// Whether `path` ends where this has its item, and what stands there without its
    /// extension is no item.
    fn ends_in_a_name(&self, path: &str) -> bool {
        self.pattern
            .captures(path)
            .and_then(|captured| captured.name(ITEM))
            .filter(|item| item.end() == path.len())
            .and_then(|item| stem(item.as_str()))
            .is_some_and(|name| !self.item.is_match(name))
    }
}

/// `segment` up to its first dot, where it is a file's name: letters, digits, `_` and `-`
/// before a dot and after it.
fn stem(segment: &str) -> Option<&str> {
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    };
    segment
        .split_once('.')
        .filter(|(stem, rest)| plain(stem) && rest.split('.').all(plain))
        .map(|(stem, _)| stem)
}
