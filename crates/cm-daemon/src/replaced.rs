//! A headless `cm-daemon` whose own program file was replaced or removed (a package upgrade or
//! removal while it ran) leaves as soon as it is idle, so the next client starts the new version
//! (0.4.0 E3). Found on Dec 5, 2026 in the 0.3.9 install test: after a `.deb` upgrade the 0.3.8
//! daemon kept answering as 0.3.8, and after `purge` it kept running from the deleted folder.
//!
//! The upgrade itself never stops the daemon: it may be recording or running a job, and an
//! unattended upgrade must not end a recording. "Idle" means no recording (self-test included)
//! and no running job; queued jobs are persisted and the next daemon picks them up.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How often the daemon looks at its program file.
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// The program file as it was when the daemon started: its path and a stamp (size, modified).
#[derive(Debug, Clone, PartialEq)]
pub struct ExeStamp {
    path: PathBuf,
    stamp: Option<(u64, Option<SystemTime>)>,
}

fn stamp_of(path: &Path) -> Option<(u64, Option<SystemTime>)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()))
}

impl ExeStamp {
    /// The running program (`std::env::current_exe`), or `None` when it cannot be read; then the
    /// check is off.
    pub fn current() -> Option<ExeStamp> {
        std::env::current_exe().ok().map(|p| ExeStamp::of(&p))
    }

    /// The file at `path` as it is now.
    pub fn of(path: &Path) -> ExeStamp {
        ExeStamp {
            path: path.to_path_buf(),
            stamp: stamp_of(path),
        }
    }

    /// The file is gone, or another file (other size or time) now has its path.
    pub fn changed(&self) -> bool {
        self.stamp.is_some() && stamp_of(&self.path) != self.stamp
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.4.0 E3: a replaced or removed program file is noticed; an unchanged one is not.
    #[test]
    fn a_replaced_or_removed_program_is_noticed() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("cm-daemon");
        std::fs::write(&exe, b"old version").unwrap();
        let s = ExeStamp::of(&exe);
        assert!(!s.changed());
        // A package upgrade renames a new file over the old path.
        let new = d.path().join(".new");
        std::fs::write(&new, b"the new version, longer").unwrap();
        std::fs::rename(&new, &exe).unwrap();
        assert!(s.changed());
        // A removal (purge).
        let s = ExeStamp::of(&exe);
        std::fs::remove_file(&exe).unwrap();
        assert!(s.changed());
        // A path that could not be read at start never counts as changed.
        assert!(!ExeStamp::of(&d.path().join("missing")).changed());
    }
}
