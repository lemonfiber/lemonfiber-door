//! The keys lemonfiber made at the media server for services of its own, which nobody
//! uses through the door: each held as its SHA-256 alone, and a request searched for one
//! as it came and with percent-encoding undone.
//!
//! A key is of the one length the declared token shape has, so every stretch of that
//! length made of bytes the shape allows is hashed and compared.

use regex_syntax::hir::{Class, Hir, HirKind};
use ring::digest::{digest, SHA256};
use subtle::ConstantTimeEq as _;

use crate::target::unescaped;

/// The most of a request the door reads, in bytes: its target and every header.
pub const MOST: usize = 64 << 10;

/// The most stretches the door hashes that begin inside a longer run of bytes a key may
/// hold; a run exactly as long as a key adds none.
pub const SURPLUS: usize = 1 << 10;

/// The most keys an envelope keeps out.
const KEYS_MOST: usize = 64;

/// The digits of a SHA-256 in hexadecimal.
const DIGITS: usize = 64;

/// Why an envelope's keys are refused where one is no SHA-256.
const NO_DIGEST: &str = "a key it keeps out is not named by a SHA-256 in lower-case hexadecimal";

/// Why an envelope's keys are refused where there are more than [`KEYS_MOST`].
const TOO_MANY: &str = "it keeps out more keys than the door compares";

/// Why an envelope's keys are refused where they have no one length.
const NO_LENGTH: &str = "it keeps keys out, and the token shape it declares has no one length";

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

/// The keys kept out, and what a stretch that could be one is made of.
#[derive(Debug)]
pub struct Kept {
    keys: Vec<(String, Vec<u8>)>,
    length: usize,
    allowed: Vec<bool>,
}

impl Kept {
    /// The keys whose SHA-256 `keys` gives, each a token of `shape`.
    ///
    /// # Errors
    ///
    /// Where one is no SHA-256 in lower-case hexadecimal, there are more than the door
    /// compares, or `shape` has no one length.
    pub fn of(keys: &[String], shape: &str) -> Result<Self, &'static str> {
        if keys.is_empty() {
            return Ok(Self {
                keys: Vec::new(),
                length: 0,
                allowed: Vec::new(),
            });
        }
        if keys.len() > KEYS_MOST {
            return Err(TOO_MANY);
        }
        let keys = keys
            .iter()
            .map(|key| Some((key.clone(), named(key)?)))
            .collect::<Option<_>>()
            .ok_or(NO_DIGEST)?;
        let shape = regex_syntax::parse(shape).map_err(|_| NO_LENGTH)?;
        let within = shape.properties();
        let length = within
            .maximum_len()
            .filter(|most| *most > 0 && within.minimum_len() == Some(*most))
            .ok_or(NO_LENGTH)?;
        let allowed = (0..=u8::MAX).map(|byte| allows(&shape, byte)).collect();
        Ok(Self {
            keys,
            length,
            allowed,
        })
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
        if every().map(|part| self.surplus(part)).sum::<usize>() > SURPLUS {
            return Sought::Beyond;
        }
        every()
            .flat_map(|part| self.stretches(part))
            .find_map(|stretch| self.key(stretch))
            .map_or(Sought::Clear, Sought::Found)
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
        self.runs(part)
            .flat_map(move |run| run.windows(self.length))
    }

    /// How many stretches of `part` could be a key beyond the first of each run.
    fn surplus(&self, part: &[u8]) -> usize {
        self.runs(part)
            .map(|run| run.len().saturating_sub(self.length))
            .sum()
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
