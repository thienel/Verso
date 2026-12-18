//! The statistics files under `<data>/stats`, all written whole through
//! `store::atomic_bytes`:
//!
//! - `YYYY.json`: the sessions of one local calendar year, the source of
//!   truth. Written only by `verso-position` (`Recorder`).
//! - `books.json`: each book's name and finished dates, so the history of a
//!   deleted book keeps both. Written by `verso-position`, `Store::set_finished`,
//!   the KOReader import and the library worker (`sync_books`: names, and
//!   once the books finished before statistics existed), under one lock.
//! - `summary.json`: today's and this week's time, for Home. Derived; written
//!   only by `verso-position`, once its queue is idle, so sleep doesn't wait
//!   for it. It is current once the book's writer has stopped.
//!
//! `Recorder` takes cumulative `Sitting` snapshots. It remembers where each
//! sitting went (its own session, or the one it continued) and what it last
//! added to `BookState.stats`, so sending a sitting again never counts it
//! twice and a failed write is simply retried.
pub(crate) mod ledger;
use super::{BookStats, Day, SESSION_MERGE_GAP, Sitting, Title, Totals, Zone};
use crate::lock::MutexExt;
use crate::store::BookState;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The schema these files are written in. A file with a higher version is
/// from a newer Verso (before a rollback): reads ignore it and writers refuse
/// to replace it, so going back never loses what the newer one recorded.
pub const VERSION: u32 = 1;

/// The files that carry `VERSION`.
trait Versioned {
    fn version(&self) -> u32;
}
macro_rules! versioned {
    ($($t:ty),*) => {$(impl Versioned for $t {
        fn version(&self) -> u32 {
            self.version
        }
    })*};
}
versioned!(Year, Books, StatsSummary);

/// One sitting, or several a few minutes apart, in one book on one local day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingSession {
    /// Unique within its year.
    pub id: u64,
    pub book_id: String,
    /// The local day, `YYYY-MM-DD`.
    pub date: String,
    /// Unix seconds.
    pub start: u64,
    pub end: u64,
    /// The UTC offset when it was read, for its local times.
    pub tz_offset_mins: i16,
    pub secs: u64,
    pub pages: u64,
    pub chars: u64,
    pub timed_secs: u64,
}
impl ReadingSession {
    pub fn totals(&self) -> Totals {
        Totals { secs: self.secs, pages: self.pages, chars: self.chars, timed_secs: self.timed_secs }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Year {
    pub version: u32,
    pub sessions: Vec<ReadingSession>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookRecord {
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
    pub title: String,
    pub authors: String,
    pub finished: bool,
    /// Every day it was finished, `YYYY-MM-DD`, oldest first; a day twice
    /// when finished twice that day, so undoing one finish keeps the other.
    pub finished_dates: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Books {
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
    pub version: u32,
    /// The books finished before statistics existed were added (`sync_books`).
    pub seeded: bool,
    pub books: BTreeMap<String, BookRecord>,
}

/// Home's reading time, as of `date`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsSummary {
    pub version: u32,
    pub date: String,
    pub today_secs: u64,
    /// The Monday of `date`'s week.
    pub week_start: String,
    pub week_secs: u64,
}

/// Serializes read-modify-write of the statistics files across threads.
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock_unpoisoned()
}

pub fn dir(root: &Path) -> PathBuf {
    root.join("stats")
}
fn year_path(root: &Path, year: i32) -> PathBuf {
    dir(root).join(format!("{year}.json"))
}
/// Reads a file to show: one from a newer Verso reads as missing.
fn read<T: serde::de::DeserializeOwned + Versioned>(path: &Path) -> Option<T> {
    let value: T = crate::store::read(path)?;
    if value.version() > VERSION {
        log::warn!("ignoring {}: version {} is newer than {VERSION}", path.display(), value.version());
        return None;
    }
    Some(value)
}
/// Reads a file about to be rewritten: one from a newer Verso is an error,
/// so it's left as it is.
fn read_to_edit<T: serde::de::DeserializeOwned + Versioned>(path: &Path) -> Result<Option<T>> {
    let value: Option<T> = crate::store::read_to_edit(path)?;
    if let Some(v) = value.as_ref().filter(|v| v.version() > VERSION) {
        anyhow::bail!("not changing {}: version {} is newer than {VERSION}", path.display(), v.version());
    }
    Ok(value)
}
#[cfg(test)]
pub fn read_year(root: &Path, year: i32) -> Year {
    read(&year_path(root, year)).unwrap_or_default()
}
#[cfg(test)]
pub fn read_books(root: &Path) -> Books {
    read(&dir(root).join("books.json")).unwrap_or_default()
}
pub fn read_summary(root: &Path) -> Option<StatsSummary> {
    read(&dir(root).join("summary.json"))
}

fn valid_date(value: &str) -> bool {
    value.len() == 10 && value.is_ascii() && Day::parse(value).is_some_and(|day| day.to_string() == value)
}

/// Every legacy writer (including title sync) must retain unknown fields
/// and reject an envelope with its version marker stripped.
pub(crate) fn legacy_books(path: &Path) -> Result<Books> {
    let Some(raw) = crate::store::read_authority(path)? else { return Ok(Books::default()) };
    anyhow::ensure!(
        raw.get("version").and_then(|n| n.as_u64()) == Some(VERSION.into())
            && raw.get("books").is_some_and(|b| b.is_object()),
        "Unsupported Statistics Books schema"
    );
    let books: Books = serde_json::from_value(raw)?;
    for (id, book) in &books.books {
        anyhow::ensure!(
            !id.is_empty()
                && !book.extra.contains_key("finish_stream")
                && !book.extra.contains_key("legacy_finished_dates")
                && book.finished_dates.iter().all(|s| valid_date(s)),
            "Invalid or unsupported completion history"
        );
    }
    Ok(books)
}

/// Edits `books.json`, writing it only when something changed.
fn update_books(root: &Path, edit: impl FnOnce(&mut Books)) -> Result<()> {
    let _lock = lock();
    let before = legacy_books(&dir(root).join("books.json"))?;
    let mut books = before.clone();
    edit(&mut books);
    books.version = VERSION;
    if books == before {
        return Ok(());
    }
    crate::store::atomic(&dir(root).join("books.json"), &books)
}

/// A change to a book's finished dates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finish {
    pub id: String,
    pub finished: bool,
    /// The day finished, or of the finish undone; None when that day is
    /// unknown or no finish is undone.
    pub day: Option<Day>,
}
impl Finish {
    /// What going from `old` to `new` does to the finished dates: finishing
    /// (again) adds a day; unfinishing undoes the finish it was in. A re-read
    /// left unfinished keeps the finishes before it.
    pub fn between(id: &str, old: &BookState, new: &BookState, zone: Zone) -> Option<Self> {
        let day =
            if new.finished && (!old.finished || (old.rereading && !new.rereading) || new.status_at != old.status_at) {
                Day::finished_at(new.status_at, zone)
            } else if !new.finished && old.finished {
                Day::finished_at(old.status_at, zone).filter(|_| !old.rereading)
            } else {
                return None;
            };
        Some(Self { id: id.to_owned(), finished: new.finished, day })
    }
}

/// Applies finished changes to `books.json`, naming books whose name is given.
#[cfg(test)]
pub fn record_finished(root: &Path, changes: &[(Finish, Option<Title>)]) -> Result<()> {
    update_books(root, |books| apply_finished(books, changes))
}

/// Optional history is separate from the required BookState result. No retry
/// obligation survives this call or process termination.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum HistoryOutcome {
    #[default]
    Saved,
    Failed,
    Uncertain,
}
impl HistoryOutcome {
    pub(crate) fn notice(self) -> Option<&'static str> {
        match self {
            Self::Saved => None,
            Self::Failed => Some("Status saved; history save failed. Reading history may be incomplete."),
            Self::Uncertain => Some("Status saved; history outcome uncertain. No further history retry was made."),
        }
    }
}
impl std::fmt::Display for HistoryOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.notice().unwrap_or("Status and history saved"))
    }
}
impl std::error::Error for HistoryOutcome {}

/// Hold the incumbent Statistics lock across reduction, bounded publication and
/// exact acknowledgement. Never run the reducer twice, even after a rename error.
pub(crate) fn record_finished_bounded(root: &Path, changes: &[(Finish, Option<Title>)]) -> HistoryOutcome {
    use crate::store::{IndeterminateWrite, acknowledge_bytes, atomic_bytes_observed};
    if changes.is_empty() {
        return HistoryOutcome::Saved;
    }
    let result = (|| -> Result<()> {
        let _lock = lock();
        let path = dir(root).join("books.json");
        let before = legacy_books(&path)?;
        let mut candidate = before.clone();
        apply_finished(&mut candidate, changes);
        candidate.version = VERSION;
        if candidate == before {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&candidate)?;
        for attempt in 0..2 {
            let (rename_started, result) = atomic_bytes_observed(&path, &bytes);
            match result {
                Ok(()) => return Ok(()),
                Err(error) if rename_started => {
                    log::warn!("Finished history publication needs acknowledgement: {error:#}");
                    // Exact bytes plus positive sync, not the boolean or day,
                    // establish this operation's result. Never publish again.
                    return acknowledge_bytes(&path, &bytes).map_err(|_| IndeterminateWrite.into());
                }
                Err(error) if attempt == 1 => return Err(error),
                Err(_) => {} // Definitely before rename: retry the same bytes once.
            }
        }
        unreachable!()
    })();
    match result {
        Ok(()) => HistoryOutcome::Saved,
        Err(error) => {
            log::warn!("saving finished dates in the statistics: {error:#}");
            if error.downcast_ref::<IndeterminateWrite>().is_some() {
                HistoryOutcome::Uncertain
            } else {
                HistoryOutcome::Failed
            }
        }
    }
}

fn apply_finished(books: &mut Books, changes: &[(Finish, Option<Title>)]) {
    for (change, title) in changes {
        let record = books.books.entry(change.id.clone()).or_default();
        if let Some(title) = title {
            name(record, title);
        }
        record.finished = change.finished;
        // Legacy occurrences have no exact undo identity. Even an exact
        // day match can be an unrelated completion of a same-day reread.
        if change.finished
            && let Some(day) = change.day
        {
            record.finished_dates.push(day.to_string());
            record.finished_dates.sort();
        }
    }
}

fn name(record: &mut BookRecord, title: &Title) -> bool {
    if title.title.is_empty() || (record.title == title.title && record.authors == title.authors) {
        return false;
    }
    record.title.clone_from(&title.title);
    record.authors.clone_from(&title.authors);
    true
}

fn name_book(record: &mut BookRecord, book: &crate::library::Book) -> bool {
    if !book.metadata.title.is_empty() {
        if record.title == book.metadata.title && record.authors == book.metadata.authors {
            return false;
        }
        record.title.clone_from(&book.metadata.title);
        record.authors.clone_from(&book.metadata.authors);
        return true;
    }
    name(record, &Title::of(book))
}

/// Library worker, after each pass: names the recorded books as the library
/// now does, and the first time adds the books already finished in their
/// reading states (finished before statistics existed, or imported from
/// KOReader) with the day they were finished, when known. Stops without
/// writing when `cancelled`, to try again on the next pass.
pub fn sync_books(
    store: &crate::store::Store,
    index: &crate::library::LibraryIndex,
    cancelled: &dyn Fn() -> bool,
) -> Result<()> {
    let path = dir(&store.root()).join("books.json");
    if store.durable_finished() {
        if cancelled() {
            return Ok(());
        }
        ledger::seed_legacy(store, &store.lock_books())?;
        return ledger::name_existing(&path, |id, record| {
            if let Some(book) = index.books.iter().find(|b| b.id == id) {
                name_book(record, book);
            }
        });
    }
    let _book_guard;
    let mut guard = lock();
    let mut books = legacy_books(&path)?;
    let mut changed = false;
    if !books.seeded {
        // Keep book_state_ids / per-book I/O outside the stats lock.
        drop(guard);
        let Some(ids) = store.book_state_ids() else { return Ok(()) };
        let mut finished = Vec::new();
        for id in ids {
            if cancelled() {
                return Ok(());
            }
            let state = match store.book_checked(&id) {
                Ok(state) => state,
                // Seeded once only: a passing failure waits for a later pass
                // rather than leave the book's finish out for good.
                Err(e) if e.downcast_ref::<std::io::Error>().is_some() => return Err(e.context("seeding statistics")),
                // Unparseable for good: there is no finish to seed.
                Err(e) => {
                    log::warn!("seeding statistics without book {id}: {e:#}");
                    continue;
                }
            };
            if state.finished {
                finished.push(id);
            }
        }
        // A status owner publishes BookState before history. Never seed in
        // that interval, or from a stale scan after removal or Unfinish.
        _book_guard = store.lock_books();
        guard = lock();
        books = legacy_books(&path)?;
        if !books.seeded {
            for id in finished {
                if cancelled() {
                    return Ok(());
                }
                if books.books.get(&id).is_some_and(|r| r.finished) {
                    continue;
                }
                let state = store.book_checked(&id).context("seeding statistics")?;
                if !state.finished {
                    continue;
                }
                let day = Day::finished_at(state.status_at, crate::clock::utc_offset);
                let record = books.books.entry(id).or_default();
                record.finished = true;
                let day = day.map(|d| d.to_string());
                if let Some(day) = day.filter(|d| !record.finished_dates.contains(d)) {
                    record.finished_dates.push(day);
                    record.finished_dates.sort();
                }
            }
            books.seeded = true;
            changed = true;
        }
    }
    if books.version != VERSION {
        books.version = VERSION;
        changed = true;
    }
    if !books.books.is_empty() && !index.books.is_empty() {
        let titles: HashMap<&str, &crate::library::Book> = index.books.iter().map(|b| (b.id.as_str(), b)).collect();
        for (id, record) in &mut books.books {
            if let Some(book) = titles.get(id.as_str()) {
                changed |= name_book(record, book);
            }
        }
    }
    if changed {
        crate::store::atomic(&path, &books)?;
    }
    drop(guard);
    Ok(())
}

/// Where a sitting was written and what it last added to the book's totals.
#[derive(Clone, Copy, Debug, Default)]
struct Applied {
    /// Its year and session id.
    place: Option<(i32, u64)>,
    /// It continued a session already recorded.
    merged: bool,
    /// What that session held before.
    base: Totals,
    /// What `BookState.stats` holds of it; None until first saved there.
    state: Option<Totals>,
}

/// One book's statistics writer, owned by its `verso-position` worker.
pub struct Recorder {
    root: PathBuf,
    book_id: String,
    title: Option<Title>,
    pub(crate) durable_finished: bool,
    /// `title` is in `books.json`: checkpoints don't read it again.
    named: bool,
    applied: HashMap<u64, Applied>,
    /// Sessions were written since `write_derived` last ran.
    derived_due: bool,
    zone: Zone,
    now: fn() -> u64,
}
impl Recorder {
    pub fn new(root: PathBuf, book_id: String) -> Self {
        Self {
            root,
            book_id,
            title: None,
            durable_finished: false,
            named: false,
            applied: HashMap::new(),
            derived_due: false,
            zone: crate::clock::utc_offset,
            now: crate::update::unix_now,
        }
    }
    pub fn set_title(&mut self, title: Title) {
        self.title = Some(title);
        self.named = false;
    }
    pub fn title(&self) -> Option<&Title> {
        self.title.as_ref()
    }
    pub fn zone(&self) -> Zone {
        self.zone
    }

    /// Writes the dated sittings into their yearly files: a sitting already
    /// written updates its session; a new one continues the year's last
    /// session when that is this book's, on the same day, ended at most
    /// `SESSION_MERGE_GAP` before; otherwise it starts a session. Then
    /// `write_derived` is due.
    pub fn write_sessions(&mut self, sittings: &[Sitting]) -> Result<()> {
        let _lock = lock();
        let mut years: BTreeMap<i32, Year> = BTreeMap::new();
        let mut placed: BTreeMap<i32, Vec<(u64, Applied)>> = BTreeMap::new();
        for sitting in sittings {
            let Some(dated) = sitting.dated else { continue };
            let year = dated.day.year();
            let file = match years.entry(year) {
                std::collections::btree_map::Entry::Occupied(file) => file.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(read_to_edit(&year_path(&self.root, year))?.unwrap_or_default())
                }
            };
            let mut applied = self.applied.get(&sitting.key).copied().unwrap_or_default();
            let date = dated.day.to_string();
            let found = applied
                .place
                .and_then(|(_, id)| file.sessions.iter().position(|s| s.id == id && s.book_id == self.book_id));
            let index = match found {
                Some(index) => index,
                None => {
                    let gap = SESSION_MERGE_GAP.as_secs();
                    let continues = file.sessions.last().filter(|last| {
                        applied.place.is_none()
                            && last.book_id == self.book_id
                            && last.date == date
                            // Not across a wall clock set back.
                            && dated.start >= last.end
                            && dated.start - last.end <= gap
                    });
                    if let Some(last) = continues {
                        applied =
                            Applied { place: Some((year, last.id)), merged: true, base: last.totals(), ..applied };
                    } else {
                        // New, or its session was removed by hand: start again.
                        let id = file.sessions.iter().map(|s| s.id + 1).max().unwrap_or(1);
                        file.sessions.push(ReadingSession {
                            id,
                            book_id: self.book_id.clone(),
                            date,
                            start: dated.start,
                            end: dated.end,
                            tz_offset_mins: dated.tz_offset_mins,
                            ..Default::default()
                        });
                        applied = Applied { place: Some((year, id)), base: Totals::default(), ..applied };
                    }
                    file.sessions.len() - 1
                }
            };
            let session = &mut file.sessions[index];
            let total = applied.base.plus(sitting.totals);
            session.secs = total.secs;
            session.pages = total.pages;
            session.chars = total.chars;
            session.timed_secs = total.timed_secs;
            session.end = session.end.max(dated.end).max(session.start);
            placed.entry(year).or_default().push((sitting.key, applied));
        }
        for (year, file) in &mut years {
            file.version = VERSION;
            let result = crate::store::atomic(&year_path(&self.root, *year), file);
            // Published bytes already contain this exact placement, even if
            // durability was not acknowledged. Retain the failed obligation,
            // but never merge that same sitting into its own published totals.
            if result.is_ok()
                || result.as_ref().is_err_and(|e| e.downcast_ref::<crate::store::IndeterminateWrite>().is_some())
            {
                self.applied.extend(placed.remove(year).unwrap_or_default());
                self.derived_due = true;
            }
            result?;
            // Remembered per file: when a later year fails, a retry finds
            // these sittings in their sessions instead of merging them
            // into themselves.
        }
        // Undated sittings were written nowhere: nothing to derive.
        if !years.is_empty() {
            self.derived_due = true;
        }
        Ok(())
    }

    /// Adds to `stats` what the sittings grew by since they were last saved
    /// there. Call `state_saved` once `stats` is durable.
    pub fn apply(&self, sittings: &[Sitting], stats: &mut BookStats) {
        for sitting in sittings {
            let applied = self.applied.get(&sitting.key).copied().unwrap_or_default();
            let grew = sitting.totals.minus(applied.state.unwrap_or_default());
            // A sitting saved there before already counted its session and day.
            let first = applied.state.is_none();
            if first && !applied.merged {
                stats.sessions += 1;
            }
            stats.apply_sitting(grew, sitting.dated.filter(|_| first));
        }
    }

    pub fn state_saved(&mut self, sittings: &[Sitting]) {
        for sitting in sittings {
            self.applied.entry(sitting.key).or_default().state = Some(sitting.totals);
        }
    }

    /// After `write_sessions`: names the book in `books.json` and brings
    /// `summary.json` up to date, from the years on disk: another book's
    /// recorder may have appended since this one wrote.
    /// Still due after a failure, to try again on the next idle.
    pub fn write_derived(&mut self) -> Result<()> {
        if !self.derived_due {
            return Ok(());
        }
        if let Some(title) = self.title.as_ref().filter(|_| !self.named) {
            if self.durable_finished {
                ledger::name_one(&dir(&self.root).join("books.json"), &self.book_id, title)?;
            } else {
                update_books(&self.root, |books| {
                    name(books.books.entry(self.book_id.clone()).or_default(), title);
                })?;
            }
            self.named = true;
        }
        let now = (self.now)();
        let Some(today) = Day::at(now, self.zone) else {
            self.derived_due = false;
            return Ok(());
        };
        let monday = today.monday();
        let mut summary = StatsSummary {
            version: VERSION,
            date: today.to_string(),
            week_start: monday.to_string(),
            ..Default::default()
        };
        let mut years = vec![monday.year(), today.year()];
        years.dedup();
        // Under the lock, so a writer can't change a year between reading it
        // and writing the summary.
        let _lock = lock();
        for year in years {
            // Not `read_year`: a year that can't be read would sum as empty,
            // and the summary would be written wrong and no longer due.
            let file: Year = read_to_edit(&year_path(&self.root, year))?.unwrap_or_default();
            for session in &file.sessions {
                let Some(day) = Day::parse(&session.date) else { continue };
                if (monday..=today).contains(&day) {
                    summary.week_secs += session.secs;
                    if day == today {
                        summary.today_secs += session.secs;
                    }
                }
            }
        }
        let path = dir(&self.root).join("summary.json");
        if read_to_edit::<StatsSummary>(&path)?.as_ref() != Some(&summary) {
            crate::store::atomic(&path, &summary)?;
        }
        self.derived_due = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::Dated;

    #[test]
    fn a1_bounded_history_publication_and_acknowledgement() -> Result<()> {
        use crate::store::{AtomicFault as Fault, inject_atomic_sequence as inject_sequence};
        use HistoryOutcome::{Failed, Saved, Uncertain};
        let cases: &[(&[Fault], HistoryOutcome, usize)] = &[
            (&[], Saved, 1),
            (&[Fault::Write], Saved, 1),
            (&[Fault::Sync], Saved, 1),
            (&[Fault::Rename], Saved, 1), // injected before the rename syscall
            (&[Fault::Write, Fault::Write], Failed, 0),
            (&[Fault::PostRename], Saved, 1),
            (&[Fault::DirectorySync], Saved, 1),
            (&[Fault::PostRename, Fault::PostRename], Uncertain, 1),
            (&[Fault::DirectorySync, Fault::DirectorySync], Uncertain, 1),
            (&[Fault::Write, Fault::PostRename, Fault::PostRename], Uncertain, 1),
        ];
        for (faults, expected, count) in cases {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("stats/books.json");
            inject_sequence(&faults.iter().map(|f| (path.clone(), *f)).collect::<Vec<_>>());
            let change = Finish { id: "book".into(), finished: true, day: Day::parse("2026-12-18") };
            assert_eq!(record_finished_bounded(dir.path(), &[(change, None)]), *expected);
            let books = read_books(dir.path());
            assert_eq!(books.books.get("book").map_or(0, |b| b.finished_dates.len()), *count);
            assert!(crate::store::take_injected_faults().is_empty(), "bounded attempts exercised");
        }
        Ok(())
    }

    #[test]
    fn a1_uncertain_publication_never_attempts_another_write() -> Result<()> {
        use crate::store::{AtomicFault as Fault, inject_atomic_sequence};
        for acknowledge in [true, false] {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("stats/books.json");
            let mut faults = vec![(path.clone(), Fault::PostRename)];
            if !acknowledge {
                faults.push((path.clone(), Fault::PostRename));
            }
            faults.push((path.clone(), Fault::Write)); // sentinel: a forbidden second publication
            inject_atomic_sequence(&faults);
            let change = Finish { id: "b".into(), finished: true, day: Day::parse("2026-12-18") };
            assert_eq!(
                record_finished_bounded(dir.path(), &[(change, None)]),
                if acknowledge { HistoryOutcome::Saved } else { HistoryOutcome::Uncertain }
            );
            let remaining = crate::store::take_injected_faults();
            assert_eq!(remaining.len(), 1, "no write after the first attempted rename");
            assert!(remaining[0].1 == Fault::Write);
            assert_eq!(read_books(dir.path()).books["b"].finished_dates, ["2026-12-18"]);
        }
        Ok(())
    }

    #[test]
    fn a1_acknowledgement_refuses_a_changed_candidate_without_mutation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("books.json");
        let candidate = br#"{"version":1,"books":{}}"#;
        std::fs::write(&path, candidate)?;
        crate::store::acknowledge_bytes(&path, candidate)?;
        let other = br#"{"version":1,"books":{},"seeded":true}"#;
        std::fs::write(&path, other)?;
        assert!(crate::store::acknowledge_bytes(&path, candidate).is_err());
        assert_eq!(std::fs::read(path)?, other);
        Ok(())
    }

    #[test]
    fn a1_bounded_history_preserves_same_day_multiplicity_and_legacy_undo() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut change = Finish { id: "book".into(), finished: true, day: Day::parse("2026-12-18") };
        let apply = |change| record_finished_bounded(dir.path(), &[(change, None)]);
        assert_eq!(apply(change.clone()), HistoryOutcome::Saved);
        assert_eq!(apply(change.clone()), HistoryOutcome::Saved);
        change.finished = false;
        assert_eq!(apply(change), HistoryOutcome::Saved);
        let record = &read_books(dir.path()).books["book"];
        assert!(!record.finished);
        assert_eq!(record.finished_dates, ["2026-12-18", "2026-12-18"]);
        Ok(())
    }

    #[test]
    fn a1_bounded_history_refuses_unsupported_or_malformed_records() -> Result<()> {
        for bytes in [
            br#"{"version":2,"books":{}}"#.as_slice(),
            br#"{"version":1,"books":{"b":{"finish_stream":"newer"}}}"#,
            br#"{"version":1,"books":{"b":{"finished_dates":["bad-date"]}}}"#,
            b"{broken",
        ] {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("stats/books.json");
            std::fs::create_dir(path.parent().unwrap())?;
            std::fs::write(&path, bytes)?;
            let change = Finish { id: "b".into(), finished: true, day: None };
            assert_eq!(record_finished_bounded(dir.path(), &[(change, None)]), HistoryOutcome::Failed);
            assert_eq!(std::fs::read(&path)?, bytes);
            assert!(!path.with_extension("json.tmp").exists());
        }
        Ok(())
    }

    fn sitting(key: u64, day: &str, start: u64, end: u64, secs: u64) -> Sitting {
        let day = Day::parse(day).unwrap();
        let base = day.start(0);
        Sitting {
            key,
            dated: Some(Dated { day, start: base + start, end: base + end, tz_offset_mins: 0 }),
            totals: Totals { secs, pages: secs / 30, chars: secs * 20, timed_secs: secs },
        }
    }
    fn recorder(root: &Path) -> Recorder {
        Recorder {
            zone: |_| Some(0),
            now: || Day::parse("2026-11-25").unwrap().start(0) + 3600,
            ..Recorder::new(root.into(), "book".into())
        }
    }
    /// Writes like `verso-position`: sessions, then the book's totals.
    fn record(r: &mut Recorder, stats: &mut BookStats, sittings: &[Sitting]) {
        r.write_sessions(sittings).unwrap();
        r.apply(sittings, stats);
        r.state_saved(sittings);
        r.write_derived().unwrap();
    }
    fn sessions(root: &Path, year: i32) -> Vec<(u64, String, u64, u64, u64)> {
        read_year(root, year)
            .sessions
            .into_iter()
            .map(|s| (s.id, s.date, s.start % 86_400, s.end % 86_400, s.secs))
            .collect()
    }

    #[test]
    fn published_year_failure_retries_the_same_session_without_counting_twice() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = recorder(dir.path());
        let sitting = sitting(42, "2026-11-25", 100, 160, 60);
        let path = year_path(dir.path(), 2026);
        crate::store::inject_atomic_fault(path.clone(), crate::store::AtomicFault::PostRename);
        assert!(r.write_sessions(std::slice::from_ref(&sitting)).is_err());
        let before = std::fs::read(&path).unwrap();
        r.write_sessions(std::slice::from_ref(&sitting)).unwrap();
        crate::store::preservation_evidence("r01-year-published-retry", &before, &std::fs::read(&path).unwrap());
        let year = read_year(dir.path(), 2026);
        assert_eq!(year.sessions.len(), 1);
        assert_eq!(year.sessions[0].totals(), sitting.totals);
    }

    #[test]
    fn files_from_a_newer_version_are_ignored_and_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(super::dir(root)).unwrap();
        let newer = |name: &str, body: &str| {
            let path = super::dir(root).join(name);
            let bytes = format!(r#"{{"version":{},{body}}}"#, VERSION + 1);
            std::fs::write(&path, &bytes).unwrap();
            (path, bytes)
        };
        let files = [
            newer("2026.json", r#""sessions":[{"id":1,"book_id":"x","date":"2026-11-25","secs":5}]"#),
            newer("books.json", r#""books":{"x":{"title":"Newer"}}"#),
            newer("summary.json", r#""date":"2026-11-25","today_secs":5"#),
        ];
        assert!(read_year(root, 2026).sessions.is_empty());
        assert!(read_books(root).books.is_empty() && read_summary(root).is_none());
        let mut r = recorder(root);
        r.set_title(Title { title: "Emma".into(), authors: String::new() });
        assert!(r.write_sessions(&[sitting(0, "2026-11-25", 100, 160, 60)]).is_err());
        let finish = Finish { id: "book".into(), finished: true, day: None };
        assert!(record_finished(root, &[(finish, None)]).is_err());
        r.derived_due = true;
        assert!(r.write_derived().is_err());
        for (path, bytes) in files {
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bytes, "{}", path.display());
        }
    }

    #[test]
    fn incompatible_newer_and_malformed_stats_never_become_empty_history() {
        for bytes in [br#"{"version":99,"sessions":{},"books":[],"date":{}}"#.as_slice(), b"{truncated", b""] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::create_dir_all(super::dir(root)).unwrap();
            for name in ["2026.json", "books.json", "summary.json"] {
                let path = super::dir(root).join(name);
                std::fs::write(&path, bytes).unwrap();
                std::fs::write(path.with_extension("json.bad"), b"prior recovery").unwrap();
            }
            for _restart in 0..2 {
                let mut r = recorder(root);
                assert!(r.write_sessions(&[sitting(0, "2026-11-25", 100, 160, 60)]).is_err());
                assert!(
                    record_finished(root, &[(Finish { id: "book".into(), finished: true, day: None }, None)]).is_err()
                );
                r.derived_due = true;
                assert!(r.write_derived().is_err());
                for name in ["2026.json", "books.json", "summary.json"] {
                    let path = super::dir(root).join(name);
                    assert_eq!(std::fs::read(&path).unwrap(), bytes);
                    assert_eq!(std::fs::read(path.with_extension("json.bad")).unwrap(), b"prior recovery");
                }
            }
        }
    }

    #[test]
    fn legacy_writers_preserve_unknown_history_and_refuse_stripped_ledgers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let path = super::dir(root).join("books.json");
        std::fs::create_dir_all(path.parent().unwrap())?;
        let raw = serde_json::json!({"version":1,"seeded":true,"extra":{"v":[1,2]},
            "books":{"b":{"original":{"nested":42},"finished_dates":["2026-12-17","2026-12-17"]}}});
        crate::store::atomic(&path, &raw)?;
        let edit = || record_finished(root, &[(Finish { id: "b".into(), finished: true, day: None }, None)]);
        edit()?;
        let mut after = crate::store::read_authority(&path)?.unwrap();
        assert_eq!(after["extra"], raw["extra"]);
        for key in ["original", "finished_dates"] {
            assert_eq!(after["books"]["b"][key], raw["books"]["b"][key]);
        }
        after["books"]["b"]["finish_stream"] = serde_json::json!({});
        crate::store::atomic(&path, &after)?;
        let before = std::fs::read(&path)?;
        assert!(edit().is_err());
        crate::store::preservation_evidence("r04-stripped-ledger", &before, &std::fs::read(&path)?);
        Ok(())
    }

    #[test]
    fn summary_counts_what_another_book_wrote_since() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut first = recorder(root);
        first.write_sessions(&[sitting(0, "2026-11-25", 100, 160, 60)]).unwrap();
        let mut other = recorder(root);
        other.book_id = "other".into();
        other.write_sessions(&[sitting(0, "2026-11-25", 3000, 3100, 100)]).unwrap();
        first.write_derived().unwrap();
        let summary = read_summary(root).unwrap();
        assert_eq!((summary.today_secs, summary.week_secs), (160, 160));
    }

    #[test]
    fn summary_waits_for_a_year_that_fails_to_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut r = recorder(root);
        r.write_sessions(&[sitting(0, "2026-11-25", 100, 160, 60)]).unwrap();
        let year = year_path(root, 2026);
        let aside = root.join("aside.json");
        std::fs::rename(&year, &aside).unwrap();
        std::fs::create_dir(&year).unwrap();
        assert!(r.write_derived().is_err());
        assert!(read_summary(root).is_none());
        std::fs::remove_dir(&year).unwrap();
        std::fs::rename(&aside, &year).unwrap();
        r.write_derived().unwrap();
        let summary = read_summary(root).unwrap();
        assert_eq!((summary.today_secs, summary.week_secs), (60, 60));
    }

    #[test]
    fn checkpoints_upsert_and_nearby_sittings_merge_across_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut stats = BookStats::default();
        let mut r = recorder(root);
        r.set_title(Title { title: "Emma".into(), authors: String::new() });
        // Read while the clock was unset: nothing to name or sum.
        let undated = Sitting { key: 9, dated: None, totals: Totals { secs: 60, ..Default::default() } };
        record(&mut r, &mut BookStats::default(), &[undated]);
        assert!(read_summary(root).is_none() && read_books(root).books.is_empty());
        // A checkpoint, then the same sitting grown, twice (a retry).
        record(&mut r, &mut stats, &[sitting(0, "2026-11-24", 3600, 4200, 600)]);
        record(&mut r, &mut stats, &[sitting(0, "2026-11-24", 3600, 4500, 900)]);
        // Named once: the next checkpoints don't read books.json again.
        assert_eq!(read_books(root).books["book"].title, "Emma");
        let books = root.join("stats").join("books.json");
        let named = std::fs::read(&books).unwrap();
        std::fs::write(&books, b"{unreadable").unwrap();
        record(&mut r, &mut stats, &[sitting(0, "2026-11-24", 3600, 4500, 900)]);
        std::fs::write(&books, named).unwrap();
        assert_eq!(sessions(root, 2026), [(1, "2026-11-24".into(), 3600, 4500, 900)]);
        assert_eq!((stats.read_secs, stats.read_pages, stats.sessions, stats.days_read), (900, 30, 1, 1));
        // Reopened (or relaid out) four minutes later: the same session.
        let mut r = recorder(root);
        record(&mut r, &mut stats, &[sitting(0, "2026-11-24", 4740, 4800, 60)]);
        assert_eq!(sessions(root, 2026), [(1, "2026-11-24".into(), 3600, 4800, 960)]);
        assert_eq!((stats.read_secs, stats.sessions, stats.days_read), (960, 1, 1));
        // Six minutes after: another session. The next day: another day read.
        // The summary can't be written at first, so it is still due after.
        let mut r = recorder(root);
        let blocked = root.join("stats").join("summary.json");
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        let next = [sitting(0, "2026-11-24", 5161, 5200, 39), sitting(1, "2026-11-25", 60, 100, 40)];
        r.write_sessions(&next).unwrap();
        r.apply(&next, &mut stats);
        r.state_saved(&next);
        assert!(r.write_derived().is_err());
        std::fs::remove_dir(&blocked).unwrap();
        r.write_derived().unwrap();
        let ids: Vec<_> = sessions(root, 2026).iter().map(|s| (s.0, s.4)).collect();
        assert_eq!(ids, [(1, 960), (2, 39), (3, 40)]);
        assert_eq!((stats.read_secs, stats.sessions, stats.days_read), (1039, 3, 2));
        assert_eq!((stats.first_read % 86_400, stats.last_read_day.as_str()), (3600, "2026-11-25"));
        assert_eq!(stats.first_read_day, Day::of(stats.first_read, 0).to_string());
        let summary = read_summary(root).unwrap();
        assert_eq!((summary.date.as_str(), summary.week_start.as_str()), ("2026-11-25", "2026-11-23"));
        assert_eq!((summary.today_secs, summary.week_secs), (40, 1039));
        // A sitting across New Year goes to both years' files. When the
        // second can't be written, the retry doesn't count the first twice.
        let new_year = [sitting(2, "2026-12-31", 86_300, 86_400, 100), sitting(3, "2027-01-01", 0, 50, 50)];
        let blocked = root.join("stats").join("2027.json");
        std::fs::create_dir(&blocked).unwrap();
        assert!(r.write_sessions(&new_year).is_err());
        std::fs::remove_dir(&blocked).unwrap();
        record(&mut r, &mut stats, &new_year);
        assert_eq!(sessions(root, 2027), [(1, "2027-01-01".into(), 0, 50, 50)]);
        assert_eq!(sessions(root, 2026).iter().map(|s| s.4).collect::<Vec<_>>(), [960, 39, 40, 100]);
        // Reopened after the clock was set back: before the last session
        // ended, so not part of it.
        let mut r = recorder(root);
        record(&mut r, &mut stats, &[sitting(0, "2027-01-01", 20, 45, 25)]);
        assert_eq!(sessions(root, 2027).iter().map(|s| (s.0, s.4)).collect::<Vec<_>>(), [(1, 50), (2, 25)]);
    }

    #[test]
    fn the_library_names_books_and_adds_those_finished_before_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let store = crate::store::Store::at(root.into());
        let at = |day: &str| Day::parse(day).unwrap().start(0) + 12 * 3600;
        let finished = |status_at| BookState { finished: true, status_at, ..Default::default() };
        store.save_book("1", &finished(at("2025-03-01"))).unwrap();
        store.save_book("2", &finished(0)).unwrap();
        store.save_book("3", &BookState::default()).unwrap();
        // Finished again since the update: its record already knows both days.
        store.save_book("4", &finished(at("2026-11-24"))).unwrap();
        let again = ["2025-03-01", "2026-11-24"]
            .map(|day| (Finish { id: "4".into(), finished: true, day: Day::parse(day) }, None));
        record_finished(root, &again).unwrap();
        // Opened and read before the pass: its record only names it.
        store.save_book("5", &finished(at("2025-06-01"))).unwrap();
        update_books(root, |books| _ = books.books.insert("5".into(), BookRecord::default())).unwrap();
        let mut index = crate::library::LibraryIndex {
            books: (1..=5).map(crate::library::selection_tests::book).collect(),
            ..Default::default()
        };
        // Shutdown during the pass: nothing yet.
        sync_books(&store, &index, &|| true).unwrap();
        assert!(!read_books(root).seeded);
        // A record that can't be read waits for a later pass; one that never
        // parses is left out.
        let unreadable = root.join("books/6.json");
        std::fs::create_dir(&unreadable).unwrap();
        std::fs::write(root.join("books/7.json"), b"{").unwrap();
        assert!(sync_books(&store, &index, &|| false).is_err());
        assert!(!read_books(root).seeded);
        std::fs::remove_dir(&unreadable).unwrap();
        sync_books(&store, &index, &|| false).unwrap();
        let books = read_books(root);
        let summary: Vec<_> = books
            .books
            .iter()
            .map(|(id, r)| (id.as_str(), r.title.as_str(), r.finished, r.finished_dates.join(",")))
            .collect();
        assert_eq!(
            summary,
            [
                ("1", "Title 1", true, "2025-03-01".into()),
                ("2", "Title 2", true, String::new()),
                ("4", "Title 4", true, "2025-03-01,2026-11-24".into()),
                ("5", "Title 5", true, "2025-06-01".into()),
            ]
        );
        // Once: later passes only follow the library's names.
        store.save_book("3", &finished(at("2026-11-30"))).unwrap();
        index.books[0].metadata.title = "Emma".into();
        sync_books(&store, &index, &|| false).unwrap();
        let books = read_books(root);
        assert_eq!((books.books["1"].title.as_str(), books.books.contains_key("3")), ("Emma", false));
    }

    #[test]
    fn completing_a_reread_in_the_same_second_is_a_new_finish() {
        let before = BookState { finished: true, rereading: true, status_at: 1797465600, ..Default::default() };
        let mut after = before.clone();
        assert!(after.mark_finished(true, before.status_at));
        let effect = Finish::between("book", &before, &after, |_| Some(0)).unwrap();
        assert!(effect.finished);
        assert!(Finish::between("book", &after, &after, |_| Some(0)).is_none());
    }

    #[test]
    fn finished_dates_follow_finishing_undoing_and_rereading() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let at = |day: &str| Day::parse(day).unwrap().start(0) + 3600;
        let utc: Zone = |_| Some(0);
        let west: Zone = |_| Some(-2 * 3600);
        let mut old = BookState::default();
        let finish = |old: &mut BookState, finished: bool, when: u64, zone: Zone| {
            let mut new = old.clone();
            new.mark_finished(finished, when);
            let change = Finish::between("b", old, &new, zone);
            *old = new;
            let title = Title { title: "Emma".into(), authors: "Jane Austen".into() };
            record_finished(root, &[(change.unwrap(), Some(title))]).unwrap();
            let record = read_books(root).books["b"].clone();
            (record.finished, record.finished_dates)
        };
        // Finished years ago (in KOReader).
        assert_eq!(finish(&mut old, true, at("2015-03-01"), utc), (true, vec!["2015-03-01".into()]));
        // A different zone must not turn ambiguous same-day occurrences
        // into an inferred Undo target. Retain both historical reads.
        old.rereading = true;
        assert_eq!(finish(&mut old, true, at("2026-11-24"), utc).1, ["2015-03-01", "2026-11-24"]);
        old.rereading = true;
        assert_eq!(finish(&mut old, true, at("2026-11-24") + 60, utc).1, ["2015-03-01", "2026-11-24", "2026-11-24"]);
        let undone = finish(&mut old, false, at("2026-11-24") + 120, west);
        assert_eq!(undone, (false, vec!["2015-03-01".into(), "2026-11-24".into(), "2026-11-24".into()]));
        // A re-read left unfinished keeps the finishes before it.
        finish(&mut old, true, at("2026-11-25"), utc);
        old.rereading = true;
        let kept = finish(&mut old, false, at("2026-11-30"), utc).1;
        assert_eq!(kept, ["2015-03-01", "2026-11-24", "2026-11-24", "2026-11-25"]);
        finish(&mut old, true, at("2026-11-25") + 120, utc);
        let exact = finish(&mut old, false, at("2026-11-25") + 180, utc);
        assert_eq!(exact.1, ["2015-03-01", "2026-11-24", "2026-11-24", "2026-11-25", "2026-11-25"]);
        assert!(!exact.0);
        assert_eq!(read_books(root).books["b"].title, "Emma");
        // Nothing changes without a change of state.
        assert_eq!(Finish::between("b", &old, &old, utc), None);
    }
}
