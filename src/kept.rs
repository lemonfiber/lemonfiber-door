//! The keys lemonfiber made at the media server for services of its own, which nobody
//! uses through the door: each held as its SHA-256 alone, and a request searched for one
//! as it came and with percent-encoding undone.
//!
//! Where the declared token shape has one length, every stretch of that length made of
//! bytes the shape allows is hashed and compared. Where it has none, every whole run of
//! such bytes is: a reader of a token of any length takes the run it stands in.

use regex_syntax::hir::{Class, Hir, HirKind};
use ring::digest::{digest, SHA256};
use subtle::ConstantTimeEq as _;

use crate::target::unescaped;

/// The most of a request the door reads, in bytes: its target and every header.
pub const MOST: usize = 64 << 10;

/// The most stretches of one request the door hashes.
pub const STRETCHES: usize = 2 << 10;

/// The most keys the door looks for.
const KEYS_MOST: usize = 64;

/// The digits of a SHA-256 in hexadecimal.
const DIGITS: usize = 64;

/// What a request searched for a key is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sought<'a> {
    /// It carries none.
    Clear,
    /// It carries the key with this SHA-256.
    Found(&'a str),
    /// It is longer than the door reads, or holds more stretches than the door hashes.
    Beyond,
}

/// The keys kept out, and what a stretch that could be one is.
#[derive(Debug)]
pub struct Kept {
    keys: Vec<(String, Vec<u8>)>,
    least: usize,
    most: Option<usize>,
    allowed: Vec<bool>,
}

impl Kept {
    /// The keys whose SHA-256 `keys` gives, each a token of `shape`: those the door can
    /// look for, being named by a SHA-256 in lower-case hexadecimal and among the first
    /// it compares, and none where `shape` cannot be read.
    #[must_use]
    pub fn of(keys: &[String], shape: &str) -> Self {
        let Ok(shape) = regex_syntax::parse(shape) else {
            return Self {
                keys: Vec::new(),
                least: 1,
                most: None,
                allowed: Vec::new(),
            };
        };
        let within = shape.properties();
        Self {
            keys: keys
                .iter()
                .filter_map(|key| Some((key.clone(), named(key)?)))
                .take(KEYS_MOST)
                .collect(),
            least: within.minimum_len().unwrap_or_default().max(1),
            most: within.maximum_len(),
            allowed: (0..=u8::MAX).map(|byte| allows(&shape, byte)).collect(),
        }
    }

    /// The SHA-256 of each key it looks for.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.keys.iter().map(|(key, _)| key.clone()).collect()
    }

    /// What a request is whose target and headers are `parts`, each searched as it came
    /// and with percent-encoding undone.
    #[must_use]
    pub fn sought(&self, parts: &[&[u8]]) -> Sought<'_> {
        if parts.iter().map(|part| part.len()).sum::<usize>() > MOST {
            return Sought::Beyond;
        }
        if self.keys.is_empty() {
            return Sought::Clear;
        }
        let undone: Vec<Vec<u8>> = parts
            .iter()
            .filter(|part| part.contains(&b'%'))
            .map(|part| unescaped(part))
            .collect();
        let every = || {
            parts
                .iter()
                .copied()
                .chain(undone.iter().map(Vec::as_slice))
        };
        let stretches = || every().flat_map(|part| self.stretches(part));
        if stretches().nth(STRETCHES).is_some() {
            return Sought::Beyond;
        }
        let found = stretches().find_map(|stretch| self.key(stretch));
        found.map_or(Sought::Clear, Sought::Found)
    }

    /// Every run of bytes of `part` a key may hold.
    fn runs<'p>(&'p self, part: &'p [u8]) -> impl Iterator<Item = &'p [u8]> {
        part.split(move |byte| {
            !self
                .allowed
                .get(usize::from(*byte))
                .copied()
                .unwrap_or_default()
        })
    }

    /// Every stretch of `part` that could be a key.
    fn stretches<'p>(&'p self, part: &'p [u8]) -> impl Iterator<Item = &'p [u8]> {
        let one_length = self.most == Some(self.least);
        self.runs(part)
            .filter(move |run| {
                run.len() >= self.least
                    && (one_length || self.most.is_none_or(|most| run.len() <= most))
            })
            .flat_map(move |run| run.windows(if one_length { self.least } else { run.len() }))
    }

    /// The SHA-256 of the key `stretch` is, every key compared whichever it is.
    fn key(&self, stretch: &[u8]) -> Option<&str> {
        let offered = digest(&SHA256, stretch);
        self.keys.iter().fold(None, |found, (name, held)| {
            if bool::from(held.as_slice().ct_eq(offered.as_ref())) {
                Some(name.as_str())
            } else {
                found
            }
        })
    }
}

/// The bytes `key` names, where it is a SHA-256 in lower-case hexadecimal.
fn named(key: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = key
        .chars()
        .map(|digit| {
            (!digit.is_ascii_uppercase())
                .then(|| digit.to_digit(16))
                .flatten()
                .and_then(|value| u8::try_from(value).ok())
        })
        .collect::<Option<_>>()?;
    (digits.len() == DIGITS).then(|| {
        digits
            .chunks_exact(2)
            .map(|pair| pair.iter().fold(0_u8, |byte, digit| byte << 4 | digit))
            .collect()
    })
}

/// Whether a value `shape` matches may hold `byte`; a character beyond ASCII allows every
/// byte beyond it.
fn allows(shape: &Hir, byte: u8) -> bool {
    match shape.kind() {
        HirKind::Empty | HirKind::Look(_) => false,
        HirKind::Literal(literal) => literal.0.contains(&byte),
        HirKind::Class(Class::Bytes(class)) => class
            .iter()
            .any(|range| (range.start()..=range.end()).contains(&byte)),
        HirKind::Class(Class::Unicode(class)) => class.iter().any(|range| {
            if byte.is_ascii() {
                (range.start()..=range.end()).contains(&char::from(byte))
            } else {
                !range.end().is_ascii()
            }
        }),
        HirKind::Repetition(repeated) => allows(&repeated.sub, byte),
        HirKind::Capture(captured) => allows(&captured.sub, byte),
        HirKind::Concat(parts) | HirKind::Alternation(parts) => {
            parts.iter().any(|part| allows(part, byte))
        }
    }
}

#[cfg(test)]
mod tests;
