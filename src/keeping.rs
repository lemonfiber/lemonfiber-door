//! What the door keeps in its state directory: a file written whole, from a copy made
//! afresh and renamed over the one before it, readable by the door's user alone.

use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

/// Who may read what it keeps: its own user alone.
const OWNER_ONLY: u32 = 0o600;

/// Whether `written` is kept as `name` in `state`.
pub(crate) async fn kept(state: &Path, name: &str, written: Vec<u8>) -> bool {
    let record = state.join(name);
    let writing = state.join(format!("{name}.writing"));
    let done = tokio::task::spawn_blocking(move || {
        match std::fs::remove_file(&writing) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(OWNER_ONLY)
            .open(&writing)?;
        out.write_all(&written)?;
        out.sync_all()?;
        std::fs::rename(&writing, &record)
    })
    .await;
    matches!(done, Ok(Ok(())))
}
