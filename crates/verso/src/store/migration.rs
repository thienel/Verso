//! Optional stock-reader import. Preview and apply independently build the same
//! plan under startup admission. Only confirmation of the reviewed digest may
//! publish changes. No running Store, dictionary service or Reader can see a
//! partially applied batch. Keep the archived source available for future readers.
mod books;
mod interactive;
pub(crate) use interactive::{Confirmation, Outcome, Source, available, finish, preview, sources, take_outcome};
mod history;
mod preferences;
mod source;
#[cfg(test)]
mod tests;
mod transaction;

use super::authority::unique_json;
use crate::platform::storage;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use source::Snapshot;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
use transaction::Changes;

pub(crate) const PRIVATE: &str = ".stock-import";
const PENDING: &str = "settings.json.pending";

#[derive(Default, Serialize)]
pub(crate) struct Report {
    pub matched_books: usize,
    pub positions: usize,
    pub annotations: usize,
    pub sessions: usize,
    // Presentation only. Keep the serialized migration report stable.
    #[serde(skip)]
    pub reading_seconds: u64,
    #[serde(skip)]
    pub preferences: bool,
    pub conflicts: usize,
    pub deferred: BTreeSet<&'static str>,
}
impl Report {
    fn defer(&mut self, group: &'static str) {
        self.deferred.insert(group);
    }
}

#[derive(Serialize)]
pub(crate) struct Review {
    pub report: Report,
    pub records: usize,
    pub invalid: usize,
    pub changes: usize,
    review: String,
    archive: String,
    applied: bool,
    #[serde(skip)]
    pause: Option<crate::library::worker::CoverPause>,
}

#[derive(Debug)]
struct StalePreview;

impl std::fmt::Display for StalePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Import changed. Preview again")
    }
}
impl std::error::Error for StalePreview {}

enum Action {
    Recover,
    Archives,
    Preview,
    Apply(String),
    Restore(String),
}

pub(super) struct Job {
    root: PathBuf,
    action: Action,
    archive: Option<String>,
}

impl Job {
    pub(super) fn run(self) -> Result<Value> {
        let root = self.root.as_path();
        storage_root(root)?;
        let dir = root.join(PRIVATE);
        if let Some(token) = source::read(&dir.join(PENDING), 64)? {
            transaction::restore(root, &token, true)?;
            ensure!(matches!(self.action, Action::Recover), "Previous import rolled back. Preview again");
        }
        match self.action {
            Action::Recover => return Ok(json!({"recovered":true})),
            Action::Archives => return Ok(json!({"archives": source::archives(&dir)?})),
            Action::Restore(token) => {
                transaction::restore(root, &token, false)?;
                return Ok(json!({"restored":true}));
            }
            _ => {}
        }
        Ok(serde_json::to_value(self.plan(&|| false)?)?)
    }

    // Only the offline writer enters this path with an Apply command.
    fn plan(self, cancelled: &impl Fn() -> bool) -> Result<Review> {
        let root = self.root.as_path();
        let storage = storage_root(root)?;
        let dir = root.join(PRIVATE);
        ensure!(!dir.join(PENDING).try_exists()?, "Pending import recovery");
        ensure!(!cancelled(), "Preview cancelled");
        let snapshot = match &self.archive {
            Some(id) => Snapshot::load(&dir, id)?,
            None => Snapshot::capture(&storage.join("verso/data"), cancelled)?,
        };
        ensure!(!cancelled(), "Preview cancelled");
        let archive = serde_json::to_string(&snapshot)?;
        let id = source::digest(&archive);
        let mut changes = Changes::new(root, id.clone());
        let mut report = Report::default();
        let settings = preferences::plan(storage, &snapshot, &mut changes, &mut report)?;
        report.preferences = changes.len() > 0;
        books::plan(storage, root, &settings, &snapshot, &mut changes, &mut report, cancelled)?;
        let token = changes.review()?;
        let applied = matches!(self.action, Action::Apply(_));
        if let Action::Apply(confirmation) = self.action {
            ensure!(token == confirmation, StalePreview);
            if self.archive.is_none() {
                let reread = Snapshot::capture(&storage.join("verso/data"), cancelled)?;
                ensure!(reread == snapshot, StalePreview);
            }
            changes.commit(&confirmation, &archive)?;
        }
        Ok(Review {
            pause: None,
            applied,
            review: token,
            archive: id,
            records: snapshot.files.len(),
            invalid: snapshot.invalid,
            changes: changes.len(),
            report,
        })
    }
}

fn storage_root(root: &Path) -> Result<&Path> {
    let storage = root.parent().and_then(Path::parent).context("Missing storage root")?;
    ensure!(
        storage.is_absolute()
            && root == storage.join(verso_update::identity::PREFIX).join("data")
            && verso_update::identity::writable(root),
        "Import requires a separate Redesign installation"
    );
    Ok(storage)
}

/// Maintenance entry point. The launcher preflight has already returned.
/// Ordinary startup performs a single marker check and never probes stock data.
pub(crate) fn startup(root: &Path, _owner: &mut storage::WriterAdmission, mode: Option<&str>) -> Result<Option<Value>> {
    let explicit = mode == Some("--verso-import");
    let (action, archive) = if explicit {
        let args: Vec<_> = std::env::args().skip(2).collect();
        match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["archives"] => (Action::Archives, None),
            ["preview"] | ["preview", _] => (Action::Preview, args.get(1).cloned()),
            ["apply", token] | ["apply", token, _] => (Action::Apply((*token).into()), args.get(2).cloned()),
            ["restore", token] => (Action::Restore((*token).into()), None),
            _ => anyhow::bail!("Expected archives, preview [archive], apply REVIEW [archive] or restore REVIEW"),
        }
    } else {
        if !root.join(PRIVATE).join(PENDING).try_exists()? {
            return Ok(None);
        }
        (Action::Recover, None)
    };
    let report = super::position::Writer::stock_import(Job { root: root.into(), action, archive })?;
    Ok(explicit.then_some(report))
}
