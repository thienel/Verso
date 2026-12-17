//! Books v2 owner. Compiled only in the disposable protocol tests until
//! launcher admission and every writer can participate in the same protocol.
use super::{BookRecord, dir, legacy_books, lock, valid_date};
use crate::store::{
    BookWrite,
    finished::{Protocol, acknowledge, publish, validate_event, validate_stream},
    read_authority,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::Path;

const BOOKS_VERSION: u64 = 2;

fn migrate(path: &Path) -> Result<Value> {
    let mut books = legacy_books(path)?;
    books.version = BOOKS_VERSION as u32;
    for record in books.books.values_mut() {
        record.extra.insert("legacy_finished_dates".into(), json!(record.finished_dates));
        record.finished_dates.sort();
    }
    Ok(serde_json::to_value(books)?)
}

/// Reconstruct from permanent events. A null target intentionally leaves
/// earlier reads intact (legacy, DNF, or abandoning a reread).
fn projection(id: &str, row: &Value) -> Result<Vec<String>> {
    let mut dates: Vec<String> = serde_json::from_value(row["legacy_finished_dates"].clone())?;
    ensure!(dates.iter().all(|s| valid_date(s)), "Invalid archived history");
    if let Some(stream) = row.get("finish_stream") {
        let stream_id = stream["stream_id"].as_str().context("Missing stream")?;
        validate_stream(stream_id)?;
        let events = stream["events"].as_array().context("Missing events")?;
        ensure!(stream["last_sequence"] == json!(events.len()), "Invalid ledger cursor");
        let mut reads = Vec::new();
        let mut eligible = None;
        for (index, event) in events.iter().enumerate() {
            validate_event(event, id, stream_id, index as u64 + 1)?;
            if event["kind"] == "finish" {
                eligible = event["id"].as_str();
                reads.push(event["local_day"].as_str());
            } else {
                if let Some(target) = event["undoes"].as_str() {
                    ensure!(eligible == Some(target), "Invalid Undo");
                    reads.pop().context("Missing finish")?;
                }
                eligible = None;
            }
        }
        dates.extend(reads.into_iter().flatten().map(str::to_owned));
    }
    dates.sort();
    Ok(dates)
}

fn validate(books: &Value) -> Result<()> {
    ensure!(books["version"] == BOOKS_VERSION && books["seeded"].is_boolean(), "Unsupported Statistics Books");
    let mut streams = std::collections::HashSet::new();
    for (id, row) in books["books"].as_object().context("Missing books")? {
        ensure!(
            !id.is_empty()
                && row["title"].is_string()
                && row["authors"].is_string()
                && row["finished"].is_boolean()
                && row["finished_dates"] == json!(projection(id, row)?),
            "Invalid Books projection"
        );
        if let Some(stream) = row.get("finish_stream") {
            ensure!(streams.insert(stream["stream_id"].as_str().context("Missing stream")?), "Shared stream");
        }
    }
    Ok(())
}

/// The caller has checked source identity under BookWrite. Never acquire it
/// here. The no-write pass preflights history before admitting an operation.
pub(crate) fn reconcile(
    _owner: &BookWrite,
    root: &Path,
    book: &crate::library::Book,
    protocol: Option<&Protocol>,
    finished: bool,
    commit: bool,
) -> Result<()> {
    let id = book.id.as_str();
    let _statistics = lock();
    let path = dir(root).join("books.json");
    let original = read_authority(&path)?;
    let mut books = match &original {
        Some(raw) if raw["version"] == BOOKS_VERSION => raw.clone(),
        _ => migrate(&path)?,
    };
    validate(&books)?;
    let Some(p) = protocol else {
        ensure!(books["books"][id].get("finish_stream").is_none(), "Identity recovery required");
        return Ok(());
    };
    let row = books["books"].as_object_mut().unwrap().entry(id).or_insert_with(|| {
        let mut fresh = BookRecord::default();
        super::name_book(&mut fresh, book);
        let mut row = json!(fresh);
        row["legacy_finished_dates"] = json!([]);
        row
    });
    if row.get("finish_stream").is_none() {
        row["finish_stream"] = json!({"stream_id":p.stream_id,"last_sequence":0,"events":[]});
    }
    let stream = &mut row["finish_stream"];
    ensure!(stream["stream_id"] == p.stream_id, "Identity recovery required");
    let last = stream["last_sequence"].as_u64().context("Missing cursor")?;
    let events = stream["events"].as_array_mut().context("Missing ledger")?;
    let sequence = p.next_sequence - 1;
    if let Some(event) = p.pending.first() {
        if last == sequence {
            ensure!(events.last() == Some(event), "Conflicting event payload");
        } else {
            ensure!(last.checked_add(1) == Some(sequence), "Sequence gap or stale replay");
            events.push(event.clone());
        }
    } else {
        ensure!(last == sequence, "Book and ledger disagree");
    }
    if let Some(reference) = &p.current_finish {
        ensure!(events.last().is_some_and(|e| e["kind"] == "finish" && e["id"] == *reference), "Wrong current finish");
    }
    stream["last_sequence"] = json!(sequence);
    row["finished_dates"] = json!(projection(id, row)?);
    row["finished"] = json!(finished);
    validate(&books)?;
    if commit {
        if original.as_ref() != Some(&books) {
            publish(&path, &books)?;
        } else {
            // A rename may have succeeded just before its acknowledgement failed.
            acknowledge(&path)?;
        }
    }
    Ok(())
}
