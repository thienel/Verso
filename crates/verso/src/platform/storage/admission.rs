//! Kernel-owned namespace exclusion. Never unlink the lock inode: a stale file
//! is harmless, while unlink/recreate could admit two owners of different inodes.
use anyhow::{Context, Result, ensure};
use std::fs::{File, OpenOptions};
use std::path::Path;

pub struct WriterAdmission {
    _file: File,
}
impl WriterAdmission {
    pub fn acquire(root: &Path) -> Result<Self> {
        ensure!(verso_update::identity::writable(root), "Unsafe writer namespace");
        std::fs::create_dir_all(root).context("Could not open the application data namespace")?;
        let root = std::fs::canonicalize(root)?;
        let path = root.join(".writer.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&path)
            .context("Could not open the application writer lock")?;
        ensure!(file.metadata()?.is_file(), "Invalid application writer lock");
        file.try_lock().context("Application data is already in use, or writer ownership is unavailable. Close the other Redesign instance before retrying")?;
        Ok(Self { _file: file })
    }
}
use std::os::unix::fs::OpenOptionsExt;

/// Compare listed namespaces conservatively across FAT ASCII case variants.
/// Non-ASCII/short-name aliases are rejected by the Transfer spelling owner.
pub(crate) fn relative_namespace(path: &Path, root: &Path) -> Option<std::path::PathBuf> {
    let path: Vec<_> = path.components().collect();
    let root: Vec<_> = root.components().collect();
    if path.len() < root.len()
        || !path
            .iter()
            .zip(&root)
            .all(|(a, b)| a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy()))
    {
        return None;
    }
    Some(path[root.len()..].iter().collect())
}
fn resolved_destination(path: &Path) -> Result<std::path::PathBuf> {
    match std::fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let parent = path.parent().context("Unresolved application namespace")?;
            Ok(resolved_destination(parent)?.join(path.file_name().context("Invalid application namespace")?))
        }
        Err(e) => Err(e.into()),
    }
}
/// Deleting or moving the lock inode/its parent could admit a replacement
/// writer while the current process still owns the detached inode.
pub(crate) fn protect_namespace_source(path: &Path, root: &Path) -> Result<()> {
    let path = resolved_destination(path)?;
    let root = resolved_destination(root)?;
    ensure!(
        relative_namespace(&root, &path).is_none() && relative_namespace(&path, &root.join(".writer.lock")).is_none(),
        "This source contains active application writer ownership. Fully exit Redesign before changing it offline."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_ownership_survives_stale_files_and_releases_on_failed_startup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("data");
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join(".writer.lock"), b"stale pid 123")?;
        let first = WriterAdmission::acquire(&root)?;
        assert!(WriterAdmission::acquire(&root).is_err());
        // A second spelling of the same namespace cannot acquire another lock.
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&root, &alias)?;
        assert!(WriterAdmission::acquire(&alias).is_err());
        drop(first); // also the failed-startup/normal-return path
        let second = WriterAdmission::acquire(&root)?;
        assert!(root.join(".writer.lock").exists());
        drop(second);
        let _third = WriterAdmission::acquire(&root)?;
        crate::store::preservation_evidence(
            "r02-stale-lock-file-not-truncated",
            b"stale pid 123",
            &std::fs::read(root.join(".writer.lock"))?,
        );
        Ok(())
    }
    #[test]
    fn lock_symlink_is_refused_without_touching_target() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("original");
        std::fs::write(&target, b"unchanged")?;
        std::os::unix::fs::symlink(&target, dir.path().join(".writer.lock"))?;
        assert!(WriterAdmission::acquire(dir.path()).is_err());
        assert_eq!(std::fs::read(target)?, b"unchanged");
        Ok(())
    }
    #[test]
    fn admission_child_probe() -> Result<()> {
        let Some(root) = std::env::var_os("VERSO_TEST_ADMISSION_ROOT") else { return Ok(()) };
        let result = WriterAdmission::acquire(Path::new(&root));
        if std::env::var_os("VERSO_TEST_ADMISSION_BLOCKED").is_some() {
            ensure!(result.is_err(), "unsafe second process admitted");
        } else {
            let _owner = result?;
            use std::io::{Read, Write};
            println!("ADMITTED");
            std::io::stdout().flush()?;
            let mut stop = [0];
            let _ = std::io::stdin().read(&mut stop)?;
        }
        Ok(())
    }
    #[test]
    fn separate_process_is_excluded_and_killed_owner_releases_lock() -> Result<()> {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir()?;
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--exact", "platform::storage::admission::tests::admission_child_probe", "--nocapture"])
            .env("VERSO_TEST_ADMISSION_ROOT", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        loop {
            ensure!(output.read_line(&mut line)? != 0, "child failed before acquiring ownership");
            if line.contains("ADMITTED") {
                break;
            }
            line.clear();
        }
        assert!(WriterAdmission::acquire(dir.path()).is_err());
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "platform::storage::admission::tests::admission_child_probe", "--nocapture"])
            .env("VERSO_TEST_ADMISSION_ROOT", dir.path())
            .env("VERSO_TEST_ADMISSION_BLOCKED", "1")
            .stdout(Stdio::null())
            .status()?;
        assert!(status.success());
        child.kill()?;
        child.wait()?;
        let _owner = WriterAdmission::acquire(dir.path())?;
        Ok(())
    }
}
