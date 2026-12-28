//! Read-only previews may run with a live Library. The confirmation stays in
//! memory until every service has stopped. Only the result survives a restart.
use super::*;
use crate::clock::LocalDateTime;
use crate::store::Store;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const RESULT: &str = "settings.json.result";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub label: String,
    archive: Option<String>,
}

impl Source {
    pub(crate) fn saved(&self) -> bool {
        self.archive.is_some()
    }
}

fn live(storage: &Path) -> bool {
    source::present(&storage.join("verso/data"))
}

/// Only check the two known locations when building the Welcome steps.
pub(crate) fn available(root: &Path) -> bool {
    storage_root(root).is_ok_and(|storage| live(storage) || source::has_archive(&root.join(PRIVATE)))
}

pub(crate) fn sources(root: &Path) -> Result<Vec<Source>> {
    let storage = storage_root(root)?;
    let dir = root.join(PRIVATE);
    let mut sources = Vec::new();
    if live(storage) {
        sources.push(Source { label: "Verso on this device".into(), archive: None });
    }
    let mut copies = Vec::new();
    for id in source::archives(&dir)? {
        let stamp = fs::symlink_metadata(dir.join(format!("settings.json.{id}.source")))?
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|t| t.as_secs());
        copies.push((stamp, id));
    }
    copies.sort_unstable();
    for (stamp, id) in copies.into_iter().rev() {
        let when = stamp.and_then(LocalDateTime::at).map(|d| d.timestamp());
        let label = format!("Saved copy · {}", when.as_deref().unwrap_or(&id[..8]));
        sources.push(Source { label, archive: Some(id) });
    }
    Ok(sources)
}

pub(crate) fn preview(store: &Store, source: &Source, cancelled: &impl Fn() -> bool) -> Result<Review> {
    // Finish an in-flight Home rebuild, then leave optional covers and
    // fingerprinting for later. The import computes its own content digests.
    let pause = store.pause_library_covers();
    if let Some(guard) = &pause {
        guard.wait_until_parked(cancelled)?;
    }
    let mut review =
        Job { root: store.root(), action: Action::Preview, archive: source.archive.clone() }.plan(cancelled)?;
    review.pause = pause;
    Ok(review)
}

pub(crate) struct Confirmation {
    token: String,
    archive: Option<String>,
    // All Store clones, including detached dictionary and sync contexts, share
    // this lock. Observe its lifetime without keeping a writer or service alive.
    session: Weak<Mutex<()>>,
    // Does not retain WorkerInner. Keep background work paused while the
    // screen drops and the last Library handle joins the worker.
    _pause: Option<crate::library::worker::CoverPause>,
}

impl Confirmation {
    pub(super) fn wait_for_shutdown(&self, timeout: Duration) -> Result<()> {
        let start = Instant::now();
        while self.session.upgrade().is_some() {
            ensure!(start.elapsed() < timeout, "A previous session still holds the store");
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}

impl Review {
    pub(crate) fn confirm(&mut self, source: &Source, store: &Store) -> Confirmation {
        Confirmation {
            _pause: self.pause.take(),
            token: self.review.clone(),
            archive: source.archive.clone(),
            session: Arc::downgrade(&store.settings_write),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Outcome {
    Imported,
    Saved,
    Unchanged,
    Changed,
    Failed,
}

/// Called after the UI session has dropped, with the
/// original writer lock still held. Never queue an Apply for a future launch.
pub(crate) fn finish(root: &Path, _owner: &mut storage::WriterAdmission, request: Confirmation) -> Result<()> {
    storage_root(root)?;
    let path = root.join(PRIVATE).join(RESULT);
    let save = |result| transaction::write(&path, Some(&serde_json::to_string(&result)?));
    // On interruption a fresh preview is required, even after a rollback.
    save(Outcome::Failed)?;
    request.wait_for_shutdown(Duration::from_secs(3))?;
    let replay = request.archive.is_some();
    let job = Job { root: root.into(), action: Action::Apply(request.token), archive: request.archive };
    let report = match super::super::position::Writer::stock_import(job) {
        Err(error) if error.is::<StalePreview>() => {
            log::warn!("Verso import stopped before writing because the preview changed");
            return save(Outcome::Changed);
        }
        result => result?,
    };
    save(if report["changes"] != 0 {
        Outcome::Imported
    } else if replay {
        Outcome::Unchanged
    } else {
        Outcome::Saved
    })
}

pub(crate) fn take_outcome(root: &Path) -> Option<Outcome> {
    storage_root(root).ok()?;
    let path = root.join(PRIVATE).join(RESULT);
    let text = source::read(&path, 64).ok()??;
    let outcome = serde_json::from_str(&text).ok()?;
    transaction::write(&path, None).ok()?;
    Some(outcome)
}
