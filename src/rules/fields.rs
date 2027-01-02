//! A member's token in one field of a header, `Scheme A="1", Token="2"`, read as the
//! media server reads it: under any case of a declared scheme, quoted or not, and
//! percent-decoded once.

use lemonfiber_ports::service::TokenField;

use super::{names_bearer, Rules, AUTHORIZATION};
use crate::target::unescaped;

/// What a header the declaration names a field of holds there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Fielded {
    /// No such field, or another scheme.
    Absent,
    /// A token of the declared shape.
    Token(String),
    /// Nothing, or a value of another shape.
    Misread,
}

impl Rules {
    /// What each header the declaration names a field of holds there, one entry for each
    /// the request carries; nothing where it carries one of them twice or one names its
    /// field more than once. An `Authorization` header naming the bearer scheme is read as
    /// that alone.
    pub(super) fn fielded(
        &self,
        authorization: &[&[u8]],
        headers: &[(&str, &[u8])],
    ) -> Option<Vec<Fielded>> {
        let mut read = Vec::new();
        for field in &self.guarded.declared.token.fields {
            let carried = if field.header.eq_ignore_ascii_case(AUTHORIZATION) {
                authorization.to_vec()
            } else {
                super::reading::values(headers, &field.header)
            };
            match carried.as_slice() {
                [] => {}
                [one] if names_bearer(one) => {}
                [one] => read.push(self.field(one, field)?),
                _ => return None,
            }
        }
        Some(read)
    }

    /// Whether the declaration names a field of `header`.
    pub(super) fn by_field(&self, header: &str) -> bool {
        self.guarded
            .declared
            .token
            .fields
            .iter()
            .any(|field| field.header.eq_ignore_ascii_case(header))
    }

    /// What `header` holds in `field`; nothing where it names it more than once.
    fn field(&self, header: &[u8], field: &TokenField) -> Option<Fielded> {
        let header = header.trim_ascii_start();
        let scheme = header
            .split(u8::is_ascii_whitespace)
            .next()
            .unwrap_or_default();
        if !field
            .schemes
            .iter()
            .any(|declared| declared.as_bytes().eq_ignore_ascii_case(scheme))
        {
            return Some(Fielded::Absent);
        }
        let list = header.get(scheme.len()..).unwrap_or_default();
        let mut named = after(list, field.field.as_bytes());
        let Some(value) = named.next() else {
            return Some(Fielded::Absent);
        };
        if named.next().is_some() {
            return None;
        }
        let value = value.split(|byte| *byte == b',').next().unwrap_or_default();
        Some(
            String::from_utf8(unescaped(unquoted(value.trim_ascii())))
                .ok()
                .filter(|value| self.shaped(value))
                .map_or(Fielded::Misread, Fielded::Token),
        )
    }
}

/// What follows the `=` of each place `list` names `field`, in any case and as a whole
/// name.
fn after<'a>(list: &'a [u8], field: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
    (0..list.len()).filter_map(move |at| {
        let (before, from) = list.split_at_checked(at)?;
        let (name, rest) = from.split_at_checked(field.len())?;
        let whole = !before
            .last()
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
        (whole && name.eq_ignore_ascii_case(field))
            .then(|| rest.trim_ascii_start().strip_prefix(b"="))
            .flatten()
    })
}

/// `value` without the quotes around it.
fn unquoted(mut value: &[u8]) -> &[u8] {
    while let Some(rest) = value.strip_prefix(b"\"") {
        value = rest;
    }
    while let Some(rest) = value.strip_suffix(b"\"") {
        value = rest;
    }
    value
}
