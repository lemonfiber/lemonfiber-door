//! What a request to open a websocket is asked about first: whether the media server
//! accepts the token it carries, at the path its declaration names for that.

use super::Rules;
use crate::target;

/// What stands between a request to open a websocket and the media server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Joined {
    /// Nothing: the declaration names no path that tells a member apart.
    Unasked,
    /// It carries no token the door reads.
    Nobody,
    /// The path and query it is asked about at, carrying the token parameters it carried.
    Asked(String),
}

impl Rules {
    /// What a request to open a websocket on `raw` is asked about, its headers given as
    /// [`Self::decide`] is given them.
    pub(crate) fn joined(
        &self,
        raw: &str,
        authorization: &[&[u8]],
        headers: &[(&str, &[u8])],
    ) -> Joined {
        let Some(known_at) = &self.guarded.declared.token.known_at else {
            return Joined::Unasked;
        };
        let pairs = target::split(raw)
            .map(|target| target::pairs(target.query))
            .unwrap_or_default();
        self.fielded(authorization, headers)
            .and_then(|fielded| {
                let (read, _) = self.read(authorization, &pairs, headers, &fielded)?;
                read.token?;
                Some(Joined::Asked(self.bearing(
                    known_at.clone(),
                    &pairs,
                    read.bearer,
                )))
            })
            .unwrap_or(Joined::Nobody)
    }
}
