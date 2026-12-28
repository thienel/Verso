//! Downloading and staging an update or a module: the staged components'
//! archives are downloaded into `update/download/`, checked against the
//! verified manifest, unpacked into `update/staged/` and recorded in
//! `staged.json`, written last. A module removal stages only the record.
//! Nothing outside `update/` is touched; installing is the launcher's job.
use std::fs;
use std::io::{self, BufReader, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use verso_update::check::ModuleRefusal;
use verso_update::stage::{self, DOWNLOAD_DIR, STAGED_DIR, StageError, Staged};
use verso_update::{Component, Manifest, Version};

use super::CheckError;
use crate::net::{Client, FetchError, SaveError};

/// Updating needs this much battery, or a charger.
pub const MIN_BATTERY: u8 = 20;
/// Free space kept on top of the archives and their unpacked files.
pub const SPACE_MARGIN: u64 = 20_000_000;

/// [`SPACE_MARGIN`], or `VERSO_UPDATE_MARGIN` bytes: raised to test "not
/// enough space" without filling the storage.
fn space_margin() -> u64 {
    std::env::var("VERSO_UPDATE_MARGIN").ok().and_then(|m| m.trim().parse().ok()).unwrap_or(SPACE_MARGIN)
}

/// Where a download is, for the progress screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Checking the battery, Wi-Fi, the release and free space.
    Preparing,
    /// Bytes of all archives, including parts kept from an earlier try.
    Downloading { done: u64, total: u64 },
    /// Components unpacked so far.
    Unpacking { done: usize, total: usize },
    /// Writing `staged.json`.
    Finishing,
}

/// Paces download progress for e-ink. A progress line redrawn per percent
/// changes faster than a partial refresh finishes on a fast connection: the
/// digits blur, and on i.MX overlapping refreshes leave old digits showing
/// through. So a download publishes its first and last bytes, and otherwise
/// at most once per [`Pacer::INTERVAL`].
#[derive(Debug, Default)]
pub struct Pacer {
    last: Option<Instant>,
}

impl Pacer {
    pub const INTERVAL: Duration = Duration::from_secs(1);

    /// Whether to publish now: `Some((done, total))` for download progress,
    /// `None` for any other step (always published; the next download
    /// starts afresh).
    pub fn due(&mut self, progress: Option<(u64, u64)>, now: Instant) -> bool {
        let due = match progress {
            None => {
                self.last = None;
                return true;
            }
            Some((done, total)) => {
                done >= total || self.last.is_none_or(|last| now.duration_since(last) >= Self::INTERVAL)
            }
        };
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// Why an update couldn't be downloaded and staged. The installed version
/// is unchanged in every case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// Wi-Fi, or fetching and verifying the release, as for a check.
    Check(CheckError),
    /// Below [`MIN_BATTERY`] percent and not charging.
    LowBattery(u8),
    /// Found before downloading: bytes needed in all, and free.
    NotEnoughSpace {
        needed: u64,
        free: u64,
    },
    /// The storage filled up while writing.
    DiskFull,
    /// The release is no longer newer than what's installed.
    UpToDate,
    /// The server now offers another version than the one asked for.
    ReleaseChanged(Version),
    /// The module can't be installed from the release (or removed: `Unknown`).
    Module(ModuleRefusal),
    /// The module to remove isn't installed.
    NotInstalled,
    /// An archive's download failed; what arrived is kept for a retry.
    Network(FetchError),
    /// An archive doesn't match the signed release.
    Damaged(String),
    /// Reading or writing the storage failed.
    Storage(String),
    Cancelled,
    /// Existing staging/trial/journal belongs to an earlier operation.
    Pending,
    /// The configured development source cannot run this operation.
    Unavailable,
    Superseded,
    /// Staging failed and removal/durability of the owned stage is unconfirmed.
    Uncertain,
}

impl DownloadError {
    /// Whether Try again could end differently.
    pub fn retry_helps(&self) -> bool {
        !matches!(
            self,
            DownloadError::UpToDate
                | DownloadError::Module(_)
                | DownloadError::NotInstalled
                | DownloadError::Pending
                | DownloadError::Unavailable
                | DownloadError::Superseded
                | DownloadError::Uncertain
        )
    }

    /// The update screen's heading for this failure.
    pub fn title(&self) -> &'static str {
        use FetchError as F;
        match self {
            DownloadError::Check(CheckError::NoPublishedRelease) => "No release available",
            DownloadError::Check(CheckError::WifiOff) => "Wi-Fi is off",
            DownloadError::Check(CheckError::NotConnected) => "Wi-Fi isn’t connected",
            DownloadError::Check(CheckError::NoConnection) => "Couldn’t connect to Wi-Fi",
            DownloadError::Check(CheckError::Fetch(F::Tls(_))) => "Couldn’t connect securely",
            DownloadError::Check(CheckError::Fetch(_)) => "Couldn’t reach the update server",
            DownloadError::Check(CheckError::Release(_)) | DownloadError::Damaged(_) => {
                "The update failed verification"
            }
            DownloadError::Check(CheckError::Refused(_)) => "This update can’t be installed",
            DownloadError::Uncertain => "Update recovery needs attention",
            DownloadError::Superseded => "This operation has ended",
            DownloadError::Unavailable => "Updates unavailable",
            DownloadError::Pending => "An earlier update needs attention",
            DownloadError::Check(CheckError::Save) => "Couldn’t save the update records",
            DownloadError::Check(CheckError::Unread) => "Couldn’t read the update records",
            DownloadError::LowBattery(_) => "The battery is low",
            DownloadError::NotEnoughSpace { .. } | DownloadError::DiskFull => "Not enough space",
            DownloadError::UpToDate => "Already up to date",
            DownloadError::ReleaseChanged(_) => "A newer version came out",
            DownloadError::Module(ModuleRefusal::UpdateFirst) => "Update Verso first",
            DownloadError::Module(ModuleRefusal::Installed) => "Already installed",
            DownloadError::Module(ModuleRefusal::Unknown) => "Not available",
            DownloadError::NotInstalled => "Already removed",
            DownloadError::Network(_) => "The download stopped",
            DownloadError::Storage(_) => "Couldn’t save the update",
            DownloadError::Cancelled => "Update cancelled",
        }
    }

    /// For the update screen: what happened and, where it helps, what to do.
    pub fn plain(&self) -> String {
        match self {
            DownloadError::Check(CheckError::WifiOff) => {
                "Turn on Wi-Fi in Settings → Wi-Fi & transfer, then try again.".into()
            }
            DownloadError::Check(CheckError::NotConnected) => {
                "Wi-Fi is on but hasn’t joined a network yet. Try again in a moment.".into()
            }
            DownloadError::Check(CheckError::Release(verso_update::Error::Manifest(_))) => {
                "The release information was damaged, so nothing was downloaded. Try again later.".into()
            }
            DownloadError::Check(CheckError::Release(_)) => {
                "The release isn’t signed by Verso, so nothing was downloaded.".into()
            }
            DownloadError::Check(e) => e.plain(),
            DownloadError::LowBattery(percent) => {
                format!("The battery is at {percent}%. Charge it to {MIN_BATTERY}% or plug in a charger to update.")
            }
            DownloadError::NotEnoughSpace { needed, free } => format!(
                "The update needs {} more space on the {}. Remove some books and try again.",
                super::file_size(needed.saturating_sub(*free)),
                crate::platform::device_name()
            ),
            DownloadError::DiskFull => {
                format!(
                    "The {}’s storage filled up during the download. Remove some books and try again.",
                    crate::platform::device_name()
                )
            }
            DownloadError::UpToDate => "Verso is already up to date.".into(),
            DownloadError::ReleaseChanged(v) => format!("Verso {v} came out in the meantime. Update again to get it."),
            DownloadError::Module(ModuleRefusal::UpdateFirst) => {
                "This download needs the newest Verso. Update Verso, then try again.".into()
            }
            DownloadError::Module(ModuleRefusal::Installed) => "This download is already installed.".into(),
            DownloadError::Module(ModuleRefusal::Unknown) => "This download isn’t offered any more.".into(),
            DownloadError::NotInstalled => "This download isn’t installed.".into(),
            DownloadError::Network(_) => "The download was interrupted. Try again to continue it.".into(),
            DownloadError::Damaged(_) => {
                "The downloaded update was damaged, so nothing was changed. Try again later.".into()
            }
            DownloadError::Storage(_) => {
                format!("Couldn’t save the update on the {}’s storage.", crate::platform::device_name())
            }
            DownloadError::Cancelled => "Update cancelled. The installed application was not changed.".into(),
            DownloadError::Uncertain => "Staging stopped, but cleanup could not be confirmed. An update may still be pending. Do not restart until the staged files have been reviewed locally. No installation or rollback has been confirmed.".into(),
            DownloadError::Superseded => "A different update operation now owns the result. Close this screen to review the current state.".into(),
            DownloadError::Unavailable => "Update and module changes are disabled in this development build.".into(),
            DownloadError::Pending => "Existing staged, trial or recovery files were kept. Close this screen and let the launcher finish recovery. If it cannot, review the files locally before retrying.".into(),
        }
    }
}

fn storage(e: io::Error) -> DownloadError {
    if e.kind() == io::ErrorKind::StorageFull { DownloadError::DiskFull } else { DownloadError::Storage(e.to_string()) }
}

/// Bytes free on the filesystem holding a path ([`free_space`] outside tests).
pub type FreeSpace = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

/// Keep archive selection and the launcher's evidence tied to the same
/// verified response. Only isolated unpacking tests use unsigned inputs.
pub(crate) enum DownloadSource<'a> {
    Signed(&'a super::SignedRelease),
    #[cfg(test)]
    Fixture(&'a Manifest),
}

impl DownloadSource<'_> {
    fn manifest(&self) -> &Manifest {
        match self {
            Self::Signed(release) => release.manifest(),
            #[cfg(test)]
            Self::Fixture(manifest) => manifest,
        }
    }

    fn retain(&self, root: &Path) -> io::Result<()> {
        match self {
            Self::Signed(release) => release.retain(root),
            #[cfg(test)]
            Self::Fixture(_) => Ok(()),
        }
    }
}

/// One download: a verified manifest and the record to stage from it,
/// whose components are downloaded.
pub(crate) struct Job<'a> {
    pub source: DownloadSource<'a>,
    /// The storage root (`/mnt/us`).
    pub root: &'a Path,
    /// The address the manifest was requested from: archive addresses are
    /// relative to it.
    pub manifest_url: &'a str,
    pub record: &'a Staged,
    pub client: &'a Client,
    pub free_space: &'a FreeSpace,
}

/// Downloads, verifies and stages `job`. `report` hears each step (often,
/// while downloading) and returns false to cancel. On failure the staging
/// folder is removed only after ownership is confirmed. A failed cleanup is
/// explicitly uncertain. Download parts remain for retry; damaged owned parts
/// are removed only while their identities still match.
pub(crate) fn run(job: &Job, report: &mut dyn FnMut(Step) -> bool) -> Result<(), DownloadError> {
    let download = job.root.join(DOWNLOAD_DIR);
    step(report, Step::Preparing)?;
    let owned = StageOwner::claim(job.root)?;
    let result = stage(job, &download, &owned, report);
    owned.finish(result)
}

/// Ephemeral ownership of a newly created incumbent staging directory. No new
/// persistent schema. After process death a remaining directory is retained for
/// launcher/local recovery; a later operation does not guess who created it.
struct StageOwner {
    path: PathBuf,
    identity: (u64, u64),
    keep: bool,
}
impl StageOwner {
    fn claim(root: &Path) -> Result<Self, DownloadError> {
        use std::os::unix::fs::MetadataExt;
        let path = root.join(STAGED_DIR);
        if !verso_update::identity::no_symlinks(&path) {
            return Err(DownloadError::Pending);
        }
        for marker in verso_update::launcher::JOURNAL_PATHS.iter().copied().chain([verso_update::launcher::TRIAL_PATH])
        {
            match fs::symlink_metadata(root.join(marker)) {
                Ok(_) => return Err(DownloadError::Pending),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(storage(e)),
            }
        }
        fs::create_dir_all(path.parent().expect("staging parent")).map_err(storage)?;
        fs::create_dir(&path)
            .map_err(|e| if e.kind() == io::ErrorKind::AlreadyExists { DownloadError::Pending } else { storage(e) })?;
        let metadata = fs::symlink_metadata(&path).map_err(storage)?;
        Ok(Self { path, identity: (metadata.dev(), metadata.ino()), keep: false })
    }
    fn current(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(&self.path).is_ok_and(|m| m.is_dir() && (m.dev(), m.ino()) == self.identity)
    }
    fn cleanup(&self) -> io::Result<()> {
        if !self.current() {
            return Err(io::Error::other("staging ownership changed"));
        }
        // First remove the launcher's publication marker. If either removal or
        // its parent sync fails, the result must retain explicit uncertainty.
        match fs::remove_file(self.path.join(stage::STAGED_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        fs::remove_dir_all(&self.path)?;
        stage::sync_dir(self.path.parent().expect("staging parent"))
    }
    fn finish(mut self, result: Result<(), DownloadError>) -> Result<(), DownloadError> {
        if result.is_err()
            && let Err(e) = self.cleanup()
        {
            log::error!("owned update staging cleanup is uncertain: {e}; original result: {result:?}");
            self.keep = true;
            return Err(DownloadError::Uncertain);
        }
        self.keep = true;
        result
    }
}
impl Drop for StageOwner {
    fn drop(&mut self) {
        if !self.keep
            && let Err(e) = self.cleanup()
        {
            log::warn!("removing owned update stage {}: {e}", self.path.display());
        }
    }
}

fn stage(
    job: &Job,
    download: &Path,
    owned: &StageOwner,
    report: &mut dyn FnMut(Step) -> bool,
) -> Result<(), DownloadError> {
    let staged = &owned.path;
    step(report, Step::Preparing)?;
    let components: Vec<&Component> = job
        .record
        .components
        .iter()
        .map(|c| {
            job.source
                .manifest()
                .component(&c.id)
                .ok_or_else(|| DownloadError::Damaged(format!("no component {:?}", c.id)))
        })
        .collect::<Result<_, _>>()?;
    if !verso_update::identity::no_symlinks(download) {
        return Err(DownloadError::Pending);
    }
    fs::create_dir_all(download).map_err(storage)?;
    let archives: Vec<PathBuf> = components.iter().map(|c| download.join(archive_file(c))).collect();

    // Space for the rest of the archives, all unpacked files and a margin.
    let have: Vec<u64> = archives
        .iter()
        .zip(&components)
        .map(|(path, c)| fs::metadata(path).map_or(0, |m| m.len()).min(c.archive.size))
        .collect();
    let total: u64 = components.iter().map(|c| c.archive.size).sum();
    let unpacked: u64 = components.iter().flat_map(|c| &c.files).map(|f| f.size).sum();
    let needed = total - have.iter().sum::<u64>() + unpacked + space_margin();
    let free = (job.free_space)(job.root).map_err(storage)?;
    if free < needed {
        return Err(DownloadError::NotEnoughSpace { needed, free });
    }

    let mut checked = Vec::new();
    let mut before = 0;
    for (c, path) in components.iter().zip(&archives) {
        if !verso_update::identity::no_symlinks(path) {
            return Err(DownloadError::Pending);
        }
        let url = archive_url(job.manifest_url, &c.archive.url);
        let saved = job
            .client
            .save(&url, path, c.archive.size, &mut |length| report(Step::Downloading { done: before + length, total }));
        match saved {
            Ok(()) => {}
            Err(SaveError::Cancelled) => return Err(DownloadError::Cancelled),
            Err(SaveError::Fetch(e)) => return Err(DownloadError::Network(e)),
            Err(SaveError::Io(e)) => return Err(storage(e)),
        }
        step(report, Step::Downloading { done: before + c.archive.size, total })?;
        let mut archive = Archive::open(path)?;
        if let Err(why) = check_archive(archive.file.as_mut().expect("open archive"), c) {
            archive.remove_if_unchanged();
            return Err(why);
        }
        archive.file.as_mut().expect("open archive").rewind().map_err(storage)?;
        checked.push(archive);
        before += c.archive.size;
    }

    fs::create_dir_all(staged).map_err(storage)?;
    for (i, (c, archive)) in components.iter().zip(&mut checked).enumerate() {
        step(report, Step::Unpacking { done: i, total: components.len() })?;
        if !archive.unchanged() {
            return Err(DownloadError::Damaged("The downloaded archive changed during processing.".into()));
        }
        if !owned.current() {
            return Err(DownloadError::Uncertain);
        }
        let mut cancelled = || !report(Step::Unpacking { done: i, total: components.len() });
        match stage::unpack(
            BufReader::new(archive.file.as_mut().expect("open archive")),
            c,
            &staged.join(&c.id),
            &mut cancelled,
        ) {
            Ok(()) => {}
            Err(StageError::Cancelled) => return Err(DownloadError::Cancelled),
            Err(StageError::Damaged(why)) => {
                // Signed and matching its hash, yet not what the manifest
                // lists: a broken release. Don't keep it.
                archive.remove_if_unchanged();
                return Err(DownloadError::Damaged(why));
            }
            Err(StageError::Io(e)) => return Err(storage(e)),
        }
    }
    step(report, Step::Unpacking { done: components.len(), total: components.len() })?;

    step(report, Step::Finishing)?;
    if !owned.current() {
        return Err(DownloadError::Uncertain);
    }
    if job.record.components.iter().any(|c| c.id == verso_update::check::APP) {
        job.source.retain(job.root).map_err(storage)?;
        if !owned.current() {
            return Err(DownloadError::Uncertain);
        }
    }
    job.record.write(staged).map_err(storage)?;
    for archive in &mut checked {
        archive.remove_if_unchanged();
    }
    Ok(())
}

/// Stages a module removal only into a newly claimed staging directory.
pub(crate) fn stage_plan(root: &Path, record: &Staged) -> Result<(), DownloadError> {
    let owned = StageOwner::claim(root)?;
    let result = record.write(&owned.path).map_err(storage);
    owned.finish(result)
}

/// Reports a step; an error when the person cancelled.
fn step(report: &mut dyn FnMut(Step) -> bool, s: Step) -> Result<(), DownloadError> {
    if report(s) { Ok(()) } else { Err(DownloadError::Cancelled) }
}

/// The local name of a component's archive: its hash, so a part left from
/// another release is never continued.
fn archive_file(c: &Component) -> String {
    format!("{}.tar.gz", c.archive.sha256)
}

/// Removes everything in the download folder except `keep`.
pub(crate) fn forget_other_downloads(dir: &Path, keep: &[PathBuf]) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if !keep.contains(&path) {
            let removed = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
            if let Err(e) = removed {
                log::warn!("removing {}: {e}", path.display());
            }
        }
    }
}

/// One opened network part, held through verification and unpacking. Cleanup
/// refuses replaced/changed files; it never follows a new path for the payload.
struct Archive {
    path: PathBuf,
    file: Option<fs::File>,
    stamp: fs::Metadata,
}
impl Archive {
    fn open(path: &Path) -> Result<Self, DownloadError> {
        let file = fs::File::open(path).map_err(storage)?;
        let stamp = file.metadata().map_err(storage)?;
        Ok(Self { path: path.to_owned(), file: Some(file), stamp })
    }
    fn unchanged(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(&self.path).is_ok_and(|m| {
            m.is_file()
                && (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec())
                    == (
                        self.stamp.dev(),
                        self.stamp.ino(),
                        self.stamp.len(),
                        self.stamp.mtime(),
                        self.stamp.mtime_nsec(),
                    )
        })
    }
    fn remove_if_unchanged(&mut self) {
        // Kindle FUSE may refuse unlink while an open handle is retained.
        drop(self.file.take());
        if self.unchanged()
            && let Err(e) = fs::remove_file(&self.path)
        {
            log::warn!("removing owned archive {}: {e}", self.path.display());
        }
    }
}

/// Checks a downloaded archive's size and hash against the manifest.
fn check_archive(file: &mut fs::File, c: &Component) -> Result<(), DownloadError> {
    use sha2::{Digest, Sha256};
    // 64 KiB reads: `io::copy` alone reads 8 KiB at a time.
    let mut file = io::BufReader::with_capacity(64 * 1024, file);
    let mut hasher = Sha256::new();
    let size = io::copy(&mut file, &mut hasher).map_err(storage)?;
    let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if size != c.archive.size || hash != c.archive.sha256 {
        return Err(DownloadError::Damaged(format!("{}: the archive doesn't match the release", c.id)));
    }
    Ok(())
}

/// An archive's address: relative to the folder the manifest was requested
/// from (not where a redirect led), unless it is a full address.
pub fn archive_url(manifest_url: &str, archive: &str) -> String {
    if archive.contains("://") {
        return archive.to_owned();
    }
    let base = manifest_url.rfind('/').map_or(manifest_url, |i| &manifest_url[..=i]);
    format!("{base}{archive}")
}

/// Bytes an unprivileged writer can use on the filesystem holding `path`.
pub fn free_space(path: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` a writable statvfs.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // The field types differ between targets (u32 on 32-bit ARM).
    #[allow(clippy::unnecessary_cast)]
    Ok(stat.f_bavail as u64 * stat.f_frsize as u64)
}

/// Free and total bytes on the filesystem holding `path`, for the About
/// page. `free` matches [`free_space`]: what an unprivileged writer can use,
/// which is less than the unused total because of the reserved blocks.
/// Walks up to the nearest existing ancestor, so a folder Verso has not
/// created yet still reports its filesystem rather than failing.
pub fn storage_space(path: &Path) -> io::Result<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let mut probe = path;
    let target = loop {
        if probe.exists() {
            break probe;
        }
        match probe.parent() {
            Some(parent) => probe = parent,
            None => return Err(io::Error::new(io::ErrorKind::NotFound, "no existing ancestor")),
        }
    };
    let target = std::ffi::CString::new(target.as_os_str().as_bytes()).map_err(io::Error::other)?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `target` is a valid C string and `stat` a writable statvfs.
    if unsafe { libc::statvfs(target.as_ptr(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // Cast each field before multiplying: they are u32 on 32-bit ARM, where
    // blocks * frsize overflows a Kindle-sized card otherwise.
    #[allow(clippy::unnecessary_cast)]
    let (free, total) = (stat.f_bavail as u64 * stat.f_frsize as u64, stat.f_blocks as u64 * stat.f_frsize as u64);
    Ok((free, total))
}

#[cfg(test)]
mod tests;
