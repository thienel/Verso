//! Bounded, read-only provenance for the existing statistics journal. Missing,
//! invalid and newer records never prove zero. No recovery writes occur here.
use super::{
    Day,
    store::{self, Books, ReadingSession, Year},
};
use serde::de::DeserializeOwned;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    Complete,
    Partial,
    Unverified,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provenance {
    pub health: Health,
    pub clock_set: bool,
    pub loaded_at: std::time::SystemTime,
    /// Actual failed reads/validation/budget limits, retained with the snapshot.
    pub issues: Vec<String>,
}
impl Provenance {
    pub fn verified(clock_set: bool) -> Self {
        Self { health: Health::Complete, clock_set, loaded_at: std::time::SystemTime::now(), issues: Vec::new() }
    }
    pub fn usable(&self) -> bool {
        matches!(self.health, Health::Complete | Health::Partial)
    }
}
const FILE_BYTES: u64 = 8 * 1024 * 1024;
const TOTAL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILES: usize = 128;
const MAX_SESSIONS: usize = 250_000;

fn read<T: DeserializeOwned>(path: &Path, bytes: &mut u64) -> Result<T, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > FILE_BYTES || bytes.saturating_add(len) > TOTAL_BYTES {
        return Err("history read budget exceeded".into());
    }
    let mut data = Vec::new();
    file.take(FILE_BYTES + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    *bytes += data.len() as u64;
    if data.len() as u64 > FILE_BYTES || *bytes > TOTAL_BYTES {
        return Err("history read budget exceeded".into());
    }
    let raw: serde_json::Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let version = raw.get("version").and_then(|v| v.as_u64()).ok_or("missing journal schema")?;
    if version == 2 && path.file_name().is_some_and(|n| n == "books.json") {
        store::ledger::validate(&raw).map_err(|e| e.to_string())?;
    } else if version > u64::from(store::VERSION) {
        return Err(format!("unsupported journal schema {version}"));
    }
    // Serde's legacy defaults remain appropriate for old writers, but cannot
    // establish complete history when a whole collection is absent.
    if !raw.get("sessions").is_some_and(|v| v.is_array()) && !raw.get("books").is_some_and(|v| v.is_object()) {
        return Err("missing journal collection".into());
    }
    if let Some(sessions) = raw.get("sessions").and_then(|v| v.as_array()) {
        for s in sessions {
            for field in
                ["id", "book_id", "date", "start", "end", "tz_offset_mins", "secs", "pages", "chars", "timed_secs"]
            {
                if s.get(field).is_none() {
                    return Err(format!("incomplete session: missing {field}"));
                }
            }
        }
    }
    if let Some(books) = raw.get("books").and_then(|v| v.as_object()) {
        for book in books.values() {
            for field in ["title", "authors", "finished", "finished_dates"] {
                if book.get(field).is_none() {
                    return Err(format!("incomplete book record: missing {field}"));
                }
            }
        }
    }
    serde_json::from_value(raw).map_err(|e| e.to_string())
}

fn stamp(path: &Path) -> Option<(u64, u64, Option<std::time::SystemTime>)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| (m.ino(), m.len(), m.modified().ok()))
}

pub(super) fn load(root: &Path, today: Option<Day>) -> (Vec<ReadingSession>, Books, Provenance) {
    let directory = store::dir(root);
    let directory_stamp = stamp(&directory);
    let mut p = Provenance::verified(today.is_some());
    let mut bytes = 0;
    let mut sessions = Vec::new();
    let mut counters = super::Totals::default();
    let mut valid = 0;
    let mut files = Vec::new();
    match std::fs::read_dir(store::dir(root)) {
        Ok(entries) => {
            for (n, entry) in entries.enumerate() {
                if n >= MAX_FILES {
                    p.issues.push("history file budget exceeded".into());
                    break;
                }
                match entry {
                    Ok(entry) => {
                        let name = entry.file_name();
                        if let Some(year) = name
                            .to_str()
                            .and_then(|s| s.strip_suffix(".json"))
                            .filter(|s| s.len() == 4)
                            .and_then(|s| s.parse::<i32>().ok())
                        {
                            files.push((year, entry.path()));
                        }
                    }
                    Err(e) => p.issues.push(e.to_string()),
                }
            }
        }
        Err(e) => {
            p.health = if e.kind() == std::io::ErrorKind::NotFound { Health::Unverified } else { Health::Unavailable };
            p.issues.push(e.to_string());
            return (sessions, Books::default(), p);
        }
    }
    // All journal writers atomically replace files. Compare bounded file and
    // directory identities before/after; never hold the writer lock during IO.
    let before: Vec<_> = std::iter::once(store::dir(root))
        .chain(std::iter::once(store::dir(root).join("books.json")))
        .chain(files.iter().map(|(_, path)| path.clone()))
        .map(|path| {
            let signature = if path == directory { directory_stamp } else { stamp(&path) };
            (path, signature)
        })
        .collect();
    files.sort_by_key(|(year, _)| *year);
    // A hole between known journal years cannot be certified as a zero year.
    if files.windows(2).any(|w| w[1].0 != w[0].0 + 1) {
        p.issues.push("missing intervening journal year".into());
    }
    for (year, path) in &files {
        match read::<Year>(path, &mut bytes) {
            Ok(file) => {
                valid += 1;
                let mut ids = std::collections::HashSet::new();
                for s in file.sessions {
                    if sessions.len() >= MAX_SESSIONS {
                        p.issues.push("history session budget exceeded".into());
                        break;
                    }
                    if Day::parse(&s.date).is_none_or(|d| d.year() != *year || d.to_string() != s.date)
                        || s.book_id.is_empty()
                        || s.end < s.start
                        || !(-1440..=1440).contains(&s.tz_offset_mins)
                        || !ids.insert(s.id)
                    {
                        p.issues.push(format!("invalid session {} in {year}", s.id));
                        continue;
                    }
                    let next = (
                        counters.secs.checked_add(s.secs).filter(|v| v.checked_add(30).is_some()),
                        counters.pages.checked_add(s.pages),
                        counters.chars.checked_add(s.chars).filter(|v| v.checked_mul(12).is_some()),
                        counters.timed_secs.checked_add(s.timed_secs),
                    );
                    if let (Some(secs), Some(pages), Some(chars), Some(timed_secs)) = next {
                        counters = super::Totals { secs, pages, chars, timed_secs };
                        sessions.push(s);
                    } else {
                        p.issues.push(format!("counter overflow in session {} in {year}", s.id));
                    }
                }
            }
            Err(e) => p.issues.push(format!("{}: {e}", path.display())),
        }
    }
    let books = match read::<Books>(&store::dir(root).join("books.json"), &mut bytes) {
        Ok(mut books) => {
            valid += 1;
            for (id, book) in &mut books.books {
                book.finished_dates.retain(|date| {
                    let good = Day::parse(date).is_some();
                    if !good {
                        p.issues.push(format!("invalid finish date for {id}"));
                    }
                    good
                });
            }
            books
        }
        Err(e) => {
            p.issues.push(format!("books.json: {e}"));
            Books::default()
        }
    };
    // Relevant missing edge years are unknown too, including a new local year
    // before its first session and older dated finishes retained by import.
    let earliest = files
        .first()
        .map(|(year, _)| *year)
        .into_iter()
        .chain(
            books.books.values().flat_map(|b| b.finished_dates.iter()).filter_map(|d| Day::parse(d).map(|d| d.year())),
        )
        .chain(today.map(|d| d.year()))
        .min();
    if let (Some(first), Some(today)) = (earliest, today) {
        for year in first..=today.year() {
            if !files.iter().any(|(y, _)| *y == year) {
                p.issues.push(format!("missing relevant journal year {year}"));
            }
        }
    }
    // Explicit valid empty collections prove an empty snapshot. Mere absence
    // of every yearly file does not prove that timing was never recorded.
    if files.is_empty() {
        p.issues.push("no verified yearly journal".into());
    }
    if before.iter().any(|(path, signature)| stamp(path) != *signature) {
        p.issues.push("journal changed during read; retry required".into());
    }
    p.health = match (valid, p.issues.is_empty()) {
        (_, true) => Health::Complete,
        (0, false) => Health::Unavailable,
        _ => Health::Partial,
    };
    for issue in &p.issues {
        log::warn!("reading history: {issue}");
    }
    (sessions, books, p)
}
