//! Where and how `mewkit agents model set|reset|adopt` writes a config file:
//! the locks that serialize it, the file a symlinked user config resolves
//! to, and the permissions the rewrite keeps.
use std::io;
use std::path::{Path, PathBuf};

use mewkit_core::fsx::atomic_write;
use mewkit_core::lock::ScopeLock;

use super::ConfigLevel;
use crate::failure::Failure;

/// A chain longer than this is a loop, as the OS treats it (`ELOOP`).
const MAX_LINK_HOPS: usize = 40;

/// The lock beside the user config. Every worktree and project shares one
/// `~/.meowkit/config.yaml`, so a project install's lock cannot serialize
/// writes to it.
fn user_config_lock(config: &Path) -> PathBuf {
    config.with_file_name("config.lock")
}

/// Create `dir` (and missing parents) when absent, the last component 0700:
/// a new `~/.meowkit/` holds only the user's own settings.
fn create_private_dir(dir: &Path) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut b = std::fs::DirBuilder::new();
        b.mode(0o700);
        b
    };
    #[cfg(not(unix))]
    let builder = std::fs::DirBuilder::new();
    match builder.create(dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        other => other,
    }
}

fn acquire(file: &Path) -> Result<ScopeLock, Failure> {
    ScopeLock::acquire(file).map_err(|e| Failure::failed(e.to_string()))
}

/// The file a write to `file` should replace. A symlink (a dotfile manager's
/// link) resolves hop by hop to its target, even one not yet created, so the
/// atomic rename replaces the target and the link stays a link.
fn write_through(file: &Path) -> io::Result<PathBuf> {
    let mut current = file.to_path_buf();
    for _ in 0..MAX_LINK_HOPS {
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = std::fs::read_link(&current)?;
                current = match current.parent() {
                    Some(dir) if target.is_relative() => dir.join(target),
                    _ => target,
                };
            }
            _ => return Ok(current),
        }
    }
    Err(io::Error::other(format!(
        "{} is a symlink loop",
        file.display()
    )))
}

/// The POSIX permission bits of the existing `file`, `None` when it does
/// not exist (or on Windows, where modes are not kept).
fn existing_mode(file: &Path) -> io::Result<Option<u32>> {
    match std::fs::metadata(file) {
        #[cfg(unix)]
        Ok(meta) => {
            use std::os::unix::fs::PermissionsExt;
            Ok(Some(meta.permissions().mode() & 0o7777))
        }
        #[cfg(not(unix))]
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The scope lock, and for a user-config write also the lock beside that
/// file, which every project and worktree on the machine shares. A missing
/// `~/.meowkit/` is created 0700 first.
pub fn take_locks(
    scope_lock: &Path,
    level: ConfigLevel,
    file: &Path,
) -> Result<Vec<ScopeLock>, Failure> {
    let mut locks = vec![acquire(scope_lock)?];
    if level == ConfigLevel::User {
        if let Some(dir) = file.parent() {
            create_private_dir(dir)
                .map_err(|e| Failure::failed(format!("cannot create {}: {e}", dir.display())))?;
        }
        let lock = user_config_lock(file);
        locks.push(acquire(&lock)?);
    }
    Ok(locks)
}

/// Replace `file` with `text` atomically. A project config keeps its mode
/// (0644 when new); a user config is 0600. A symlinked user config is written
/// through to its target, so a dotfile manager's link survives. A project
/// config is never followed out of the project: its link is replaced.
pub fn write_config(file: &Path, level: ConfigLevel, text: &str) -> Result<(), Failure> {
    let cannot =
        |e: std::io::Error| Failure::failed(format!("cannot write {}: {e}", file.display()));
    let (dest, mode) = match level {
        ConfigLevel::User => (write_through(file).map_err(cannot)?, Some(0o600)),
        ConfigLevel::Project => (file.to_path_buf(), existing_mode(file).map_err(cannot)?),
    };
    atomic_write(&dest, text.as_bytes(), mode).map_err(cannot)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_link_chain_resolves_to_its_last_target_even_when_absent() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::os::unix::fs::symlink("b.yaml", d.join("a.yaml")).unwrap();
        std::os::unix::fs::symlink(d.join("c.yaml"), d.join("b.yaml")).unwrap();
        assert_eq!(write_through(&d.join("a.yaml")).unwrap(), d.join("c.yaml"));
        std::os::unix::fs::symlink("loop", d.join("loop")).unwrap();
        assert!(write_through(&d.join("loop")).is_err());
    }

    #[test]
    fn a_new_private_dir_is_0700() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let new = dir.path().join("home/.meowkit");
        create_private_dir(&new).unwrap();
        let mode = std::fs::metadata(&new).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }
}
