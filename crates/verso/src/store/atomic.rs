//! Durable, atomic record writes (`<path>.tmp`, sync, rename, sync the
//! folder) and the reads that go with them. `Store::freeze` stops every
//! write under a data folder here.
use crate::lock::MutexExt;
use anyhow::{Context, Result};
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(s) => Some(s),
            Err(e) => {
                let _ = e;
                log::warn!("ignoring an invalid record at {}", path.display());
                None
            }
        },
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("reading {}: {e}", path.display());
            }
            None
        }
    }
}
/// Reads a record for editing without changing its source or recovery copies.
/// Only absence permits initialization; malformed or incompatible data blocks
/// the caller's write, including when a newer schema no longer deserializes.
pub(crate) fn read_to_edit<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    anyhow::ensure!(verso_update::identity::writable(path), "unsafe record path: {}", path.display());
    read_checked(path)
}
/// Reads a record that a caller decides a write from, leaving the file as it
/// is: only a missing file is None. One that can't be read (an `io::Error`
/// underneath) or doesn't parse is an error, never a default.
pub(crate) fn read_checked<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(anyhow::Error::from(e).context(format!("reading {}", path.display()))),
    };
    serde_json::from_slice(&bytes).map(Some).map_err(|_| anyhow::anyhow!("invalid stored record"))
}
pub(crate) fn atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    atomic_bytes(path, &serde_json::to_vec(value)?)
}
/// Data folders frozen by `Store::freeze`. A list of folders, not one
/// switch, so tests with their own folders don't affect each other.
static FROZEN: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Stops every save under `root` (`Store::freeze`).
pub(super) fn freeze(root: PathBuf) {
    FROZEN.lock_unpoisoned().push(root);
}

/// Whether `path` is in a frozen data folder: its save is skipped.
pub(crate) fn frozen(path: &Path) -> bool {
    let frozen = FROZEN.lock_unpoisoned();
    if frozen.is_empty() || !frozen.iter().any(|root| path.starts_with(root)) {
        return false;
    }
    log::debug!("not saving {}: restarting to apply edits", path.display());
    true
}

/// Folders `atomic_bytes` has written to, and whether each takes a
/// directory fsync. Every page turn saves a record, and on the Kindle's FUSE
/// storage each check is a round trip, so they are made once per folder.
static FOLDERS: std::sync::Mutex<std::collections::BTreeMap<PathBuf, bool>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    PathBuf::from(tmp)
}

/// Syncs `parent` so renames inside it are durable, caching whether `parent`
/// accepts directory fsync (FAT/FUSE on the Kindle may return `EINVAL`/`ENOSYS`).
fn sync_dir(parent: &Path, known: Option<bool>) -> Result<()> {
    let syncs = known.unwrap_or(true)
        && match std::fs::File::open(parent)?.sync_all() {
            Ok(()) => true,
            Err(e) if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) => false,
            Err(e) => return Err(e.into()),
        };
    if known != Some(syncs) {
        FOLDERS.lock_unpoisoned().insert(parent.to_owned(), syncs);
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    static BATCH_SYNCS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn batch_sync_count() -> usize {
    BATCH_SYNCS.with(std::cell::Cell::get)
}

/// Flushes dirty data written to `dir` before a multi-file batch rename.
fn sync_batch_data(dir: &Path) -> Result<()> {
    #[cfg(test)]
    BATCH_SYNCS.with(|n| n.set(n.get() + 1));
    crate::platform::storage::sync_storage(dir)
}

/// Every record under the data folder is written here (or by `atomic` /
/// `atomic_batch`), so `Store::freeze` stops all of them at once.
pub(crate) fn atomic_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    atomic_bytes_inner(path, bytes, None)
}

/// The history owner needs to distinguish definite nonpublication from any
/// attempted rename. Existing callers retain their original error contract.
pub(crate) fn atomic_bytes_observed(path: &Path, bytes: &[u8]) -> (bool, Result<()>) {
    let mut rename_started = false;
    let result = atomic_bytes_inner(path, bytes, Some(&mut rename_started));
    (rename_started, result)
}

fn atomic_bytes_inner(path: &Path, bytes: &[u8], mut rename_started: Option<&mut bool>) -> Result<()> {
    if frozen(path) {
        anyhow::ensure!(rename_started.is_none(), "History storage is unavailable");
        return Ok(());
    }
    anyhow::ensure!(verso_update::identity::writable(path), "unsafe record path: {}", path.display());
    anyhow::ensure!(verso_update::identity::writable(&tmp_path(path)), "redirected temporary record");
    let parent = path.parent().context("record has no parent directory")?;
    let mut known = FOLDERS.lock_unpoisoned().get(parent).copied();
    if known.is_none() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(path);
    let mut f = match create_record(&tmp) {
        // Removed since it was last written to.
        Err(e) if known.is_some() && e.kind() == std::io::ErrorKind::NotFound => {
            known = None;
            std::fs::create_dir_all(parent)?;
            create_record(&tmp)?
        }
        f => f?,
    };
    if let Err(e) = fault(path, Fault::Write)
        .and_then(|()| f.write_all(bytes))
        .and_then(|()| fault(path, Fault::Sync))
        .and_then(|()| f.sync_all())
    {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    let renamed = fault(path, Fault::Rename).and_then(|()| {
        if let Some(started) = rename_started.as_mut() {
            **started = true;
        }
        std::fs::rename(&tmp, path)
    });
    if let Err(e) = renamed {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    // On Linux VFAT (Kobo's /mnt/onboard), rename attaches the inode to the
    // target directory entry and only marks it dirty; syncing the parent
    // directory does not flush that inode's size or start cluster. Syncing the
    // renamed file itself writes them into the target entry before power can cut.
    fault(path, Fault::PostRename).and_then(|()| f.sync_all()).map_err(|_| IndeterminateWrite)?;
    drop(f);
    fault(path, Fault::DirectorySync)
        .and_then(|()| sync_dir(parent, known).map_err(std::io::Error::other))
        .map_err(|_| IndeterminateWrite.into())
}

/// Positively acknowledge only the exact candidate still present. The caller
/// holds its record-owner lock throughout publication, read-back and sync.
/// An unsupported directory sync is not positive acknowledgement here.
pub(crate) fn acknowledge_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Read;
    anyhow::ensure!(!frozen(path) && verso_update::identity::writable(path), "History storage is unavailable");
    let mut file = std::fs::File::open(path)?;
    let mut current = Vec::new();
    Read::by_ref(&mut file).take(bytes.len() as u64 + 1).read_to_end(&mut current)?;
    anyhow::ensure!(current == bytes, "History candidate changed");
    fault(path, Fault::PostRename).and_then(|()| file.sync_all())?;
    fault(path, Fault::DirectorySync).and_then(|()| std::fs::File::open(path.parent().unwrap())?.sync_all())?;
    Ok(())
}

/// Acknowledge edits inside a directory even when retry found no entries left.
pub(crate) fn acknowledge_directory(dir: &Path) -> Result<()> {
    fault(dir, Fault::DirectorySync)
        .and_then(|()| sync_dir(dir, None).map_err(std::io::Error::other))
        .map_err(|_| IndeterminateWrite.into())
}

/// Acknowledge a removal, including a retry whose unlink already happened.
/// Absence of the entry alone says nothing about the preceding directory sync.
pub(crate) fn acknowledge_removal(path: &Path) -> Result<()> {
    let mut parent = path.parent().context("record has no parent directory")?;
    loop {
        match std::fs::symlink_metadata(parent) {
            Ok(metadata) => {
                anyhow::ensure!(
                    metadata.is_dir() && !metadata.file_type().is_symlink(),
                    "removal ancestor is not a directory"
                );
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                parent = parent.parent().context("no existing removal ancestor")?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    fault(path, Fault::DirectorySync)
        .and_then(|()| sync_dir(parent, None).map_err(std::io::Error::other))
        .map_err(|_| IndeterminateWrite.into())
}

/// Writes `files` (unique `(filename, bytes)` pairs inside `dir`) with one data
/// durability barrier before any rename:
/// 1. Write every `<name>.tmp` without per-file fsync.
/// 2. Flush data once (`f.sync_all()` for a single file, or `sync_batch_data`
///    for multiple files) so no crash can expose a partial final file.
/// 3. Rename `<name>.tmp` → `<name>` in order, stopping at the first error and
///    removing all unrenamed `.tmp` files.
/// 4. Sync `dir` once (respecting the cached `FOLDERS` dir-sync check).
///
/// Returns `(written, error)` where `written` is how many files were renamed
/// into place and `error` carries the failing file index (`None` for a batch or
/// directory sync failure).
pub(crate) fn atomic_batch(dir: &Path, files: &[(String, Vec<u8>)]) -> (usize, Option<(Option<usize>, anyhow::Error)>) {
    atomic_batch_with_progress(dir, files, &mut |_, _| {})
}

pub(super) fn atomic_batch_with_progress(
    dir: &Path,
    files: &[(String, Vec<u8>)],
    progress: &mut dyn FnMut(usize, usize),
) -> (usize, Option<(Option<usize>, anyhow::Error)>) {
    if files.is_empty() {
        return (0, None);
    }
    let total = files.len();
    if frozen(dir) {
        progress(total, total);
        return (total, None);
    }
    for (i, (name, _)) in files.iter().enumerate() {
        let path = dir.join(name);
        if !verso_update::identity::writable(&path) || !verso_update::identity::writable(&tmp_path(&path)) {
            return (0, Some((Some(i), anyhow::anyhow!("unsafe batch record destination"))));
        }
    }
    if let [(name, bytes)] = files {
        return match atomic_bytes(&dir.join(name), bytes) {
            Ok(()) => {
                progress(1, 1);
                (1, None)
            }
            Err(e) => (0, Some((Some(0), e))),
        };
    }

    let mut known = FOLDERS.lock_unpoisoned().get(dir).copied();
    let mut dir_created = false;
    if known.is_none() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            return (0, Some((Some(0), e.into())));
        }
        dir_created = true;
    }

    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(files.len());
    for (i, (name, bytes)) in files.iter().enumerate() {
        let path = dir.join(name);
        let tmp = tmp_path(&path);
        let mut f = match create_record(&tmp) {
            Err(e) if !dir_created && e.kind() == std::io::ErrorKind::NotFound => {
                known = None;
                dir_created = true;
                match std::fs::create_dir_all(dir).and_then(|()| std::fs::File::create(&tmp)) {
                    Ok(f) => f,
                    Err(e) => {
                        for (t, _) in &staged {
                            let _ = std::fs::remove_file(t);
                        }
                        return (0, Some((Some(i), e.into())));
                    }
                }
            }
            Ok(f) => f,
            Err(e) => {
                for (t, _) in &staged {
                    let _ = std::fs::remove_file(t);
                }
                return (0, Some((Some(i), e.into())));
            }
        };
        if let Err(e) = f.write_all(bytes) {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            for (t, _) in &staged {
                let _ = std::fs::remove_file(t);
            }
            return (0, Some((Some(i), e.into())));
        }
        staged.push((tmp, path));
    }

    if let Err(e) = sync_batch_data(dir) {
        for (t, _) in &staged {
            let _ = std::fs::remove_file(t);
        }
        return (0, Some((None, e)));
    }

    let mut written = 0;
    let mut rename_error = None;
    for (i, (tmp, path)) in staged.iter().enumerate() {
        if let Err(e) = std::fs::rename(tmp, path) {
            for (leftover, _) in &staged[i..] {
                let _ = std::fs::remove_file(leftover);
            }
            rename_error = Some((Some(i), e.into()));
            break;
        }
        written += 1;
        progress(written, total);
    }

    if written > 0 {
        // Flush the renamed inodes too: on Linux VFAT, `sync_dir` does not
        // write their size and start cluster into the target directory entries.
        let post_sync = crate::platform::storage::sync_storage(dir);
        let dir_sync = sync_dir(dir, known);
        if rename_error.is_none() {
            if let Err(e) = post_sync {
                return (written, Some((None, e)));
            }
            if let Err(e) = dir_sync {
                return (written, Some((None, e)));
            }
        }
    }
    (written, rename_error)
}

/// The target may already contain the complete new record. Read-back is not a
/// durability acknowledgement; the Settings owner quarantines its session.
#[derive(Debug)]
pub(crate) struct IndeterminateWrite;
impl std::fmt::Display for IndeterminateWrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Storage outcome is indeterminate; restart before editing again")
    }
}
impl std::error::Error for IndeterminateWrite {}

fn create_record(path: &Path) -> std::io::Result<std::fs::File> {
    let private = path
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with("settings.json") || s.starts_with("settings.drawer-v1.original.json"));
    if !private {
        return std::fs::File::create(path);
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    if let Some(parent) = path.parent() {
        protect_directory(parent)?;
    }
    let file = options.open(path)?;
    protect_file(&file)?;
    Ok(file)
}

/// Enforce private modes on POSIX storage. FAT/exFAT and Kindle FUSE may lack
/// per-file permissions: modes there are a best effort, never confidentiality.
pub(super) fn protect_file(file: &std::fs::File) -> std::io::Result<()> {
    protect_mode(file, 0o600)
}
pub(super) fn protect_directory(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { protect_mode(&std::fs::File::open(path)?, 0o700) } else { Ok(()) }
}
fn protect_mode(file: &std::fs::File, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Remove unintended access without granting bits the owner explicitly
        // removed (a read-only record/directory must remain read-only).
        let current = file.metadata()?.permissions().mode() & 0o777;
        let mode = current & mode;
        let chmod = if current == mode { Ok(()) } else { file.set_permissions(std::fs::Permissions::from_mode(mode)) };
        let mut mount_modes = false;
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
            // SAFETY: fstatfs initializes this value on success; fd stays open.
            if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } == 0 {
                let kind = unsafe { fs.assume_init() }.f_type as u64;
                mount_modes = matches!(kind, 0x4d44 | 0x2011bab0 | 0x65735546);
            }
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::fd::AsRawFd;
            let mut fs = std::mem::MaybeUninit::<libc::statfs>::uninit();
            // SAFETY: fstatfs initializes this value on success; fd stays open.
            if unsafe { libc::fstatfs(file.as_raw_fd(), fs.as_mut_ptr()) } == 0 {
                let fs = unsafe { fs.assume_init() };
                let name = unsafe { std::ffi::CStr::from_ptr(fs.f_fstypename.as_ptr()) };
                mount_modes = matches!(name.to_bytes(), b"msdos" | b"exfat");
            }
        }
        if !mount_modes {
            chmod?;
            if file.metadata()?.permissions().mode() & 0o077 != 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "private record permissions unavailable",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn protect_existing(path: &Path) -> Result<()> {
    anyhow::ensure!(verso_update::identity::writable(path), "redirected private record");
    match std::fs::File::open(path) {
        Ok(file) => protect_file(&file).map_err(Into::into),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fault {
    Write,
    Sync,
    Rename,
    PostRename,
    DirectorySync,
}
#[cfg(test)]
thread_local! { static FAULT: std::cell::RefCell<std::collections::VecDeque<(PathBuf, Fault)>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) }; }
#[cfg(test)]
pub(crate) fn inject(path: PathBuf, stage: Fault) {
    inject_sequence(&[(path, stage)]);
}
#[cfg(test)]
pub(crate) fn inject_sequence(faults: &[(PathBuf, Fault)]) {
    FAULT.with(|f| *f.borrow_mut() = faults.iter().cloned().collect());
}
#[cfg(test)]
pub(crate) fn take_injected_faults() -> std::collections::VecDeque<(PathBuf, Fault)> {
    FAULT.with(|f| std::mem::take(&mut *f.borrow_mut()))
}
fn fault(_path: &Path, _stage: Fault) -> std::io::Result<()> {
    #[cfg(test)]
    if FAULT.with(|f| f.borrow().front().is_some_and(|(path, stage)| path == _path && *stage == _stage)) {
        FAULT.with(|f| f.borrow_mut().pop_front());
        return Err(std::io::Error::from_raw_os_error(libc::ENOSPC));
    }
    Ok(())
}
