//! What stops the door: the engine asking its container to stop, or an interrupt.

use std::future::Future;

use tokio::signal::unix::{signal, SignalKind};

/// Resolves once the door is asked to stop, listening for it from the moment this
/// returns.
///
/// # Errors
///
/// Where neither signal can be listened for.
pub fn stopped() -> std::io::Result<impl Future<Output = ()> + Send> {
    let mut terminated = signal(SignalKind::terminate())?;
    let mut interrupted = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminated.recv() => {}
            _ = interrupted.recv() => {}
        }
    })
}

#[cfg(test)]
mod tests;
