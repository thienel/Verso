//! Merge the original journals. Aggregated calendar days do not distinguish
//! multiple completions, and session numbers are local to one reader and year.
use super::*;
use crate::stats::{
    Day,
    store::{self, ReadingSession, Year},
};

fn valid(session: &ReadingSession, year: i32) -> bool {
    session.date.len() == 10
        && Day::parse(&session.date).is_some_and(|d| d.year() == year && d.to_string() == session.date)
        && !session.book_id.is_empty()
        && session.end >= session.start
        && (-1440..=1440).contains(&session.tz_offset_mins)
        && [session.secs, session.chars, session.timed_secs, session.pages].iter().all(|v| *v <= u32::MAX as u64)
}

fn year(
    name: &str,
    number: i32,
    source: Value,
    mapping: &BTreeMap<String, String>,
    changes: &mut Changes,
    report: &mut Report,
) -> Result<()> {
    let Some(incoming) = source["sessions"].as_array().filter(|_| source["version"] == 1) else {
        report.defer("session journal");
        return Ok(());
    };
    let mut local = changes
        .get(name)?
        .as_deref()
        .map(|s| unique_json(s.as_bytes()))
        .transpose()?
        .unwrap_or(json!({"version":1,"sessions":[]}));
    let existing: Year = serde_json::from_value(local.clone())?;
    let mut ids = BTreeSet::new();
    ensure!(
        existing.version == 1 && existing.sessions.iter().all(|s| valid(s, number) && ids.insert(s.id)),
        "Invalid destination sessions"
    );
    let mut highest = ids.last().copied().unwrap_or(0);
    let mut seen: BTreeMap<_, _> =
        existing.sessions.into_iter().map(|s| ((s.book_id.clone(), s.date.clone(), s.start), s)).collect();
    let sessions = local["sessions"].as_array_mut().context("Missing destination sessions")?;
    let count = sessions.len();
    let mut imported = BTreeSet::new();
    for raw in incoming {
        let Ok(mut session) = serde_json::from_value::<ReadingSession>(raw.clone()) else {
            report.defer("session");
            continue;
        };
        let Some(id) = mapping.get(&session.book_id) else {
            report.defer("unmatched history");
            continue;
        };
        if !raw.is_object() || !valid(&session, number) || !imported.insert(session.id) || session.id == u64::MAX {
            report.defer("invalid session");
            continue;
        }
        session.book_id = id.clone();
        let key = (id.clone(), session.date.clone(), session.start);
        if let Some(old) = seen.get(&key) {
            session.id = old.id;
            if old != &session {
                report.conflicts += 1;
            }
            continue;
        }
        if !ids.insert(session.id) {
            session.id = highest.checked_add(1).filter(|&n| n < u64::MAX).context("Session numbers exhausted")?;
            ids.insert(session.id);
        }
        highest = highest.max(session.id);
        let mut raw = raw.clone();
        raw["book_id"] = json!(id);
        raw["id"] = json!(session.id);
        sessions.push(raw);
        report.reading_seconds = report.reading_seconds.saturating_add(session.secs);
        seen.insert(key, session);
        report.sessions += 1;
    }
    if sessions.len() > count {
        changes.put(name, &local)?;
    }
    Ok(())
}

pub(super) fn plan(
    snapshot: &Snapshot,
    changes: &mut Changes,
    mapping: &BTreeMap<String, String>,
    kept: &BTreeSet<String>,
    report: &mut Report,
) -> Result<()> {
    for name in snapshot.files.keys() {
        if let Some(n) = name.strip_prefix("stats/").and_then(|n| n.strip_suffix(".json")).and_then(|n| n.parse().ok())
        {
            year(name, n, snapshot.get(name).context("Missing journal")?, mapping, changes, report)?;
        }
    }
    if report.sessions > 0 {
        changes.invalidate("stats/summary.json")?;
    }
    let name = "stats/books.json";
    let Some(raw) = snapshot.get(name) else { return Ok(()) };
    let Ok(stock) = store::parse_books(raw) else {
        report.defer("completion history");
        return Ok(());
    };
    let mut local = match changes.get(name)? {
        Some(text) => store::parse_books(unique_json(text.as_bytes())?)?,
        None => store::Books { version: 1, seeded: stock.seeded, ..Default::default() },
    };
    let count = local.books.len();
    for (old, entry) in stock.books {
        let Some(id) = mapping.get(&old) else {
            report.defer("unmatched history");
            continue;
        };
        if let Some(existing) = local.books.get(id) {
            if existing != &entry {
                report.conflicts += 1;
            }
        } else if kept.contains(id) {
            report.defer("local book status");
        } else {
            local.books.insert(id.clone(), entry);
        }
    }
    if local.books.len() > count {
        changes.put(name, &local)?;
    }
    Ok(())
}
