//! Resolve physical content first. Never use a filename, stamp or annotation
//! identity as a substitute for the book's digest.
use super::*;
use crate::{
    annotations::{Annotation, Manifest, valid_id},
    document::pdf,
    library::{Book, LibraryIndex, format::BookFormat, worker},
    store::Settings,
};

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    annotation_id: String,
    fingerprint: String,
}
impl Entry {
    fn notes(&self) -> &str {
        if self.annotation_id.is_empty() { &self.id } else { &self.annotation_id }
    }
}

fn counts<'a>(keys: impl Iterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for key in keys {
        *counts.entry(key.to_ascii_lowercase()).or_insert(0) += 1;
    }
    counts
}

pub(super) fn plan(
    storage: &Path,
    root: &Path,
    settings: &Settings,
    snapshot: &Snapshot,
    changes: &mut Changes,
    report: &mut Report,
    cancelled: &impl Fn() -> bool,
) -> Result<()> {
    let raw = snapshot.get("library.json").unwrap_or(Value::Null);
    let Some(list) = raw["books"].as_array().filter(|_| raw["version"] == LibraryIndex::VERSION) else {
        if snapshot.files.keys().any(|n| n == "library.json" || n.contains('/')) {
            report.defer("book identities");
        }
        return Ok(());
    };
    let entries: Vec<Entry> = list.iter().filter_map(|b| serde_json::from_value(b.clone()).ok()).collect();
    if entries.len() != list.len() {
        report.defer("library records");
    }
    let ids = counts(entries.iter().map(|b| b.id.as_str()));
    let fingerprints = counts(entries.iter().map(|b| b.fingerprint.as_str()));
    let notes = counts(entries.iter().map(Entry::notes));
    let roots = settings
        .library_folders
        .clone()
        .or_else(|| settings.library_folder.clone().map(|p| vec![p]))
        .unwrap_or_else(|| vec![storage.join("documents")]);
    let roots = crate::library::collections::distinct_roots(&roots);
    if !roots.iter().all(|r| storage::kindle_content_at(r, storage)) {
        report.defer("library roots");
        return Ok(());
    }
    let mut previous = LibraryIndex::default();
    if let Some(text) = source::read(&root.join("library.json"), source::RECORD)? {
        previous = serde_json::from_value(unique_json(text.as_bytes())?)?;
        ensure!(previous.version == LibraryIndex::VERSION, "Incompatible destination index");
        let mut unique = BTreeSet::new();
        let mut unique_notes = BTreeSet::new();
        for book in &previous.books {
            let key = if book.annotation_id.is_empty() { &book.id } else { &book.annotation_id };
            ensure!(
                valid_id(&book.id)
                    && valid_id(key)
                    && unique.insert(book.id.to_ascii_lowercase())
                    && unique_notes.insert(key.to_ascii_lowercase()),
                "Ambiguous destination identities"
            );
        }
    }
    let scan = worker::scan_roots(&roots, Some(storage), &settings.text_files(), &previous, false, cancelled, |_| {})
        .context("Library scan interrupted")?;
    if !scan.index.uncertain_paths.is_empty() {
        report.defer("incomplete library scan");
        return Ok(());
    }
    let mut candidates = BTreeMap::new();
    for book in scan.index.books.iter().filter(|b| b.available) {
        if !storage::kindle_content_at(&book.path, storage) {
            continue;
        }
        let fp = worker::fingerprint(&book.path, cancelled)?;
        ensure!(worker::stamp(&fs::metadata(&book.path)?)? == book.stamp, "Book changed during scan");
        candidates.entry(fp).and_modify(|b| *b = None).or_insert(Some(book));
    }
    let set_ids: BTreeSet<_> = changes
        .get("dictionaries.json")?
        .as_deref()
        .and_then(|s| crate::dictionary::sets::Preferences::parse(s).ok())
        .map(|(p, _)| p.sets.into_iter().map(|s| s.id).collect())
        .unwrap_or_default();
    let mut mapping = BTreeMap::new();
    let mut proof = BTreeMap::new();
    let mut kept = BTreeSet::new();
    for entry in &entries {
        ensure!(!cancelled(), "Preview cancelled");
        let Some(Some(book)) = candidates.get(&entry.fingerprint) else {
            report.defer("unmatched or duplicate books");
            continue;
        };
        if !valid_id(&entry.id)
            || !valid_id(&book.id)
            || ids[&entry.id.to_ascii_lowercase()] != 1
            || fingerprints[&entry.fingerprint.to_ascii_lowercase()] != 1
            || (!book.fingerprint.is_empty() && book.fingerprint != entry.fingerprint)
        {
            report.defer("ambiguous book identities");
            continue;
        }
        proof.insert(&entry.id, (&entry.fingerprint, &book.id, &book.annotation_id, &book.path));
        mapping.insert(entry.id.clone(), book.id.clone());
        report.matched_books += 1;
        if let Some(raw) = snapshot.get(&format!("books/{}.json", entry.id))
            && !state(changes, book, raw, &set_ids, report)?
        {
            kept.insert(book.id.clone());
        }
        if valid_id(entry.notes()) && valid_id(&book.annotation_id) && notes[&entry.notes().to_ascii_lowercase()] == 1 {
            annotations(changes, snapshot, entry, book, report)?;
        } else {
            report.defer("annotation identities");
        }
    }
    if snapshot
        .files
        .keys()
        .filter_map(|n| n.strip_prefix("books/")?.strip_suffix(".json"))
        .any(|id| !mapping.contains_key(id))
    {
        report.defer("unmatched reading state");
    }
    changes.bind(&serde_json::to_string(&proof)?);
    super::history::plan(snapshot, changes, &mapping, &kept, report)?;
    if report.positions > 0 {
        for cache in ["home.json", "opened.json"] {
            changes.invalidate(cache)?;
        }
    }
    Ok(())
}

fn state(
    changes: &mut Changes,
    book: &Book,
    mut raw: Value,
    sets: &BTreeSet<String>,
    report: &mut Report,
) -> Result<bool> {
    let name = format!("books/{}.json", book.id);
    if !raw.is_object() {
        report.defer("unsupported reading state");
        return Ok(false);
    }
    let Ok(state) = crate::store::legacy_book(raw.clone()) else {
        report.defer("unsupported reading state");
        return Ok(false);
    };
    let fixed = matches!(BookFormat::from_path(&book.path), Some(BookFormat::Pdf | BookFormat::Comic));
    if state.progress > 10_000
        || state.raw_progress.is_some_and(|n| n > 10_000)
        || (state.did_not_finish && state.finished)
        || (state.rereading && !state.finished)
        || (!fixed && (state.position.0.starts_with("pdf:") || state.pdf.is_some()))
        || raw["pdf"].get("panels").is_some_and(|value| value != false)
        || raw["pdf"].get("direction").is_some_and(|value| !value.is_null() && value != "ltr")
        || (fixed
            && !state.position.0.is_empty()
            && !pdf::accepts_import(
                &book.path,
                &state.position,
                state.pdf.as_ref().map(|p| p.view).unwrap_or_default(),
            ))
    {
        report.defer("unsupported reading state");
        return Ok(false);
    }
    if state.dictionary_set.as_ref().is_some_and(|id| id != "default" && !sets.contains(id)) {
        raw.as_object_mut().unwrap().remove("dictionary_set");
        report.defer("dictionary selection");
    }
    if !state.extra.is_empty() {
        report.defer("additional book fields");
    }
    let mut keep_status = false;
    if let Some(old) = changes.get(&name)? {
        let mut local = unique_json(old.as_bytes())?;
        ensure!(local.is_object(), "Invalid destination reading state");
        if local == raw {
            return Ok(true);
        }
        let existing = crate::store::legacy_book(local.clone())?;
        // A status change can be newer than the last page turn. Do not
        // replace local notes, settings or service markers with a whole file.
        keep_status = existing.status_at.max(existing.last_opened) >= state.status_at;
        let newer = state.last_opened > existing.last_opened
            && !state.position.0.is_empty()
            && (existing.last_opened > 0 || (existing.position.0.is_empty() && existing.progress == 0));
        let mut copy = |keys: &[&str]| {
            for &key in keys {
                if let Some(value) = raw.get(key) {
                    local[key] = value.clone();
                } else {
                    local.as_object_mut().unwrap().remove(key);
                }
            }
        };
        if newer {
            copy(&[
                "position",
                "page",
                "progress",
                "raw_progress",
                "last_opened",
                "pdf",
                "hidden_sections",
                "hide_notes",
                "reading_mark",
            ]);
        }
        if !keep_status {
            copy(&["status_at", "finished", "did_not_finish", "rereading"]);
        }
        if !newer || keep_status {
            report.conflicts += 1;
        }
        if !newer && keep_status {
            return Ok(false);
        }
        raw = local;
    }
    changes.put(&name, &raw)?;
    report.positions += 1;
    Ok(!keep_status)
}

fn annotations(
    changes: &mut Changes,
    snapshot: &Snapshot,
    entry: &Entry,
    book: &Book,
    report: &mut Report,
) -> Result<()> {
    let Some(raw) = snapshot.get(&format!("annotations/book-{}.json", entry.notes())) else { return Ok(()) };
    let Ok(source) = serde_json::from_value::<Manifest>(raw) else {
        report.defer("annotation manifest");
        return Ok(());
    };
    if source.version != 1 {
        report.defer("annotation manifest");
        return Ok(());
    }
    let name = format!("annotations/book-{}.json", book.annotation_id);
    let mut local = changes
        .get(&name)?
        .as_deref()
        .map(|s| unique_json(s.as_bytes()))
        .transpose()?
        .unwrap_or(json!({"version":1,"records":[],"sources":[]}));
    let mut manifest: Manifest = serde_json::from_value(local.clone())?;
    ensure!(
        local.is_object() && manifest.version == 1 && manifest.records.iter().all(|id| valid_id(id)),
        "Unsupported destination annotations"
    );
    let original = manifest.clone();
    let mut seen: BTreeSet<_> = manifest.records.iter().cloned().collect();
    for id in source.records {
        if !valid_id(&id) || id.to_ascii_lowercase().starts_with("book-") {
            report.defer("invalid annotation ID");
            continue;
        }
        let Some(mut raw) = snapshot.get(&format!("annotations/{id}.json")) else {
            report.defer("missing annotation");
            continue;
        };
        let Ok(mark) = serde_json::from_value::<Annotation>(raw.clone()) else {
            report.defer("unsupported annotation");
            continue;
        };
        if !raw.is_object()
            || mark.version != 1
            || mark.id != id
            || mark.book != entry.notes()
            || mark.range.start.0.is_empty()
            || (!mark.fingerprint.is_empty() && mark.fingerprint != entry.fingerprint)
        {
            report.defer("unverified annotation");
            continue;
        }
        let origin = source::digest(&serde_json::to_string(&(&entry.fingerprint, &id))?);
        if manifest.sources.contains(&origin)
            || mark.provenance.as_ref().is_some_and(|p| manifest.sources.contains(&p.entry))
        {
            continue;
        }
        // Keep stock IDs out of the shared immutable record namespace. The
        // source marker survives local deletion, so a retry cannot revive it.
        if seen.contains(&id) {
            report.conflicts += 1;
            continue;
        }
        let dest = format!("annotations/{origin}.json");
        raw["id"] = json!(origin);
        raw["book"] = json!(book.annotation_id);
        if let Some(existing) = changes.get(&dest)? {
            if unique_json(existing.as_bytes())? != raw {
                report.conflicts += 1;
                continue;
            }
        } else {
            changes.put(&dest, &raw)?;
        }
        manifest.sources.insert(origin.clone());
        if let Some(p) = mark.provenance {
            manifest.sources.insert(p.entry);
        }
        if seen.insert(origin.clone()) {
            manifest.records.push(origin);
            report.annotations += 1;
        }
    }
    manifest.sources.extend(source.sources);
    if manifest.sources != original.sources || manifest.records != original.records {
        local["records"] = json!(manifest.records);
        local["sources"] = json!(manifest.sources);
        changes.put(&name, &local)?;
    }
    Ok(())
}
