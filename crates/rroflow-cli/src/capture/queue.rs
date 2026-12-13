//! Serialized event admission and retained-byte accounting for the SDK outbox.
use super::{MAX_EVENT, write_once};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::path::Path;

pub(super) const MAX_RETAINED_EVENT_BYTES: u64 = 1024 * 1024 * 1024;

pub(crate) fn private_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path)?;
    ensure!(
        !std::fs::symlink_metadata(path)?.file_type().is_symlink(),
        "spool must not be a symlink"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn record_lock(spool: &Path) -> Result<std::fs::File> {
    let path = spool.join("record.lock");
    if path.try_exists()? {
        ensure!(
            std::fs::symlink_metadata(&path)?.file_type().is_file(),
            "SDK record lock must be a regular file"
        );
    }
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    lock.lock().context("cannot lock SDK queue for recording")?;
    Ok(lock)
}

pub(super) fn write_queued(spool: &Path, id: &str, encoded: &[u8], limit: u64) -> Result<()> {
    let _lock = record_lock(spool)?;
    let path = spool.join(format!("{id}.json"));
    if path.try_exists()? {
        let metadata = std::fs::symlink_metadata(&path)?;
        ensure!(
            metadata.file_type().is_file() && metadata.len() <= MAX_EVENT as u64,
            "invalid SDK queue entry"
        );
        return write_once(&path, encoded);
    }
    let retained = stats(spool)?.retained_bytes;
    let projected = retained
        .checked_add(u64::try_from(encoded.len())?)
        .context("SDK queue size overflow")?;
    ensure!(
        projected <= limit,
        "SDK queue event-byte limit reached; retained events were not discarded; free space through an approved retention procedure"
    );
    write_once(&path, encoded)
}

#[derive(Default, Serialize)]
pub(crate) struct QueueStats {
    pub pending_events: u64,
    pub pending_bytes: u64,
    pub retained_bytes: u64,
}

pub(crate) fn stats(spool: &Path) -> Result<QueueStats> {
    private_dir(spool)?;
    let mut stats = QueueStats::default();
    for entry in std::fs::read_dir(spool)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let meta = std::fs::symlink_metadata(&path)?;
            ensure!(
                meta.file_type().is_file() && meta.len() <= MAX_EVENT as u64,
                "invalid SDK queue entry"
            );
            stats.retained_bytes += meta.len();
            if !path.with_extension("acked").exists() {
                stats.pending_events += 1;
                stats.pending_bytes += meta.len();
            }
        }
    }
    Ok(stats)
}
