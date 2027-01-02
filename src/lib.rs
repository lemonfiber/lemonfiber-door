//! The guarded door: the one service the household reaches the media server's bytes
//! through, holding each request to the declaration the core applies over
//! `stream.guard@1`.

pub(crate) mod client;
mod door;
pub(crate) mod holding;
pub(crate) mod joining;
pub(crate) mod keeping;
#[doc(hidden)]
pub mod kept;
pub(crate) mod listening;
#[doc(hidden)]
pub mod playlist;
pub(crate) mod reaching;
pub(crate) mod rules;
pub(crate) mod serving;
pub(crate) mod speaking;
mod stopping;
pub(crate) mod target;
pub(crate) mod tls;
pub(crate) mod tries;

pub use door::{run, Ports};
pub use stopping::stopped;

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
pub(crate) mod fixtures;
