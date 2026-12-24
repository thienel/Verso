//! Setup previews KOReader progress and annotations before importing.
//! Settings has its own progress-only importer.
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::koreader::bulk::{Event, ImportPhase, Imported, Job, Preview, Scan, UNREADABLE_SHOWN};
use crate::platform::Waker;
use crate::store::Store;
use crate::ui::theme::INK2;
use crate::ui::widget::DrawCx;

enum Stage {
    /// Books read so far, of the books to read (0 of 0 until the list is in).
    Scanning(usize, usize),
    Preview(Box<Scan>),
    /// Writing books' states or highlights: phase, done so far, of the phase's total.
    Importing(ImportPhase, usize, usize),
    /// What was imported.
    Done(String),
    /// What went wrong.
    Failed(String),
}

pub(crate) struct Flow {
    store: Store,
    waker: Waker,
    stage: Stage,
    job: Option<Job>,
}

impl Flow {
    /// Starts the scan. `open` is the book open in the reader: it's left out.
    pub(crate) fn scan(store: Store, waker: Waker, open: Option<String>) -> Self {
        let job = Job::scan(store.clone(), open, waker.clone());
        Self { store, waker, stage: Stage::Scanning(0, 0), job: Some(job) }
    }

    /// A preview with something to import.
    pub(crate) fn importable(&self) -> bool {
        matches!(&self.stage, Stage::Preview(scan) if scan.preview.importable())
    }

    pub(crate) fn importing(&self) -> bool {
        matches!(self.stage, Stage::Importing(..))
    }

    /// Imports what the preview shows.
    pub(crate) fn import(&mut self) {
        if !self.importable() {
            return;
        }
        let Stage::Preview(scan) = std::mem::replace(&mut self.stage, Stage::Importing(ImportPhase::Progress, 0, 0))
        else {
            return;
        };
        self.stage = if scan.preview.changes > 0 {
            Stage::Importing(ImportPhase::Progress, 0, scan.preview.changes)
        } else {
            Stage::Importing(ImportPhase::Highlights, 0, scan.preview.highlight_books + scan.preview.restyle_books)
        };
        self.job = Some(Job::import(self.store.clone(), *scan, self.waker.clone()));
    }

    fn apply(&mut self, event: Event) -> Option<String> {
        match event {
            Event::Scanning(done, total) => {
                self.stage = Stage::Scanning(done, total);
                None
            }
            Event::Scanned(scan) => {
                self.stage = Stage::Preview(scan);
                None
            }
            Event::Importing(phase, done, total) => {
                self.stage = Stage::Importing(phase, done, total);
                None
            }
            Event::Imported(result) => match &result.error {
                None => {
                    let text = imported_text(&result);
                    if let Some(notice) = result.history.notice() {
                        self.stage = Stage::Failed(format!(
                            "{text}.\n\n{notice}\nDo not repeat the import just to retry history. No automatic recovery is pending."
                        ));
                        return None;
                    }
                    self.stage = Stage::Done(text.clone());
                    Some(text)
                }
                Some(e) => {
                    log::error!("KOReader import: {e:#}");
                    self.stage = Stage::Failed(format!(
                        "{}, then couldn't save: {e}.\n\nRun the import again to finish the rest.",
                        failed_text(&result),
                    ));
                    if let Some(notice) = result.history.notice()
                        && let Stage::Failed(text) = &mut self.stage
                    {
                        text.push_str(&format!("\n\n{notice} Do not repeat saved changes just to retry history."));
                    }
                    None
                }
            },
        }
    }

    /// Takes the job's events: whether the stage or the progress changed,
    /// and what was imported once the import finished.
    pub(crate) fn on_background(&mut self) -> (bool, Option<String>) {
        let Some(job) = self.job.as_ref() else { return (false, None) };
        let finished = job.finished();
        let events = job.events();
        let (mut changed, mut imported) = (false, None);
        for event in events {
            changed = true;
            if let Some(text) = self.apply(event) {
                imported = Some(text);
            }
        }
        if finished {
            self.job = None;
            // The thread ended without its result: it couldn't start.
            match self.stage {
                Stage::Scanning(..) => self.stage = Stage::Failed("Couldn't read KOReader data.".into()),
                Stage::Importing(..) => self.stage = Stage::Failed("Couldn't import from KOReader.".into()),
                _ => {}
            }
            changed = true;
        }
        (changed, imported)
    }

    /// The main text and the note under it.
    pub(crate) fn text(&self) -> (String, &'static str) {
        match &self.stage {
            Stage::Scanning(_, 0) => ("Reading KOReader data…".into(), ""),
            Stage::Scanning(done, total) => (format!("Reading KOReader data… {done} of {total}"), ""),
            Stage::Preview(scan) => preview_text(&scan.preview),
            Stage::Importing(phase, done, total) => {
                let what = match phase {
                    ImportPhase::Progress => "progress",
                    ImportPhase::Highlights => "annotations",
                };
                (format!("Importing {what}… {done} of {total}"), "")
            }
            Stage::Done(text) => (format!("{text}."), ""),
            Stage::Failed(message) => (message.clone(), ""),
        }
    }

    /// The scan or the import is running.
    pub(crate) fn busy(&self) -> bool {
        self.job.is_some()
    }

    #[cfg(test)]
    pub(crate) fn preview(&self) -> Option<&Preview> {
        match &self.stage {
            Stage::Preview(scan) => Some(&scan.preview),
            _ => None,
        }
    }
}

/// A flow's text in `body`, with its note under it in small gray.
pub(crate) fn draw_text(cx: &mut DrawCx, text: &str, note: &str, b: Rect) {
    let t = cx.theme;
    // Paragraphs are centred in their rect: give each its own height.
    let (_, h) = cx.text.measure(text, t.body, Some(b.w as f32));
    let h = (h.ceil() as i32).min(b.h);
    cx.paragraph(text, t.body, Rect { h, ..b }, HAlign::Left);
    if !note.is_empty() {
        let y = b.y + h + t.mm(3.0);
        let (_, note_h) = cx.text.measure(note, t.small, Some(b.w as f32));
        let note_h = (note_h.ceil() as i32).min(b.bottom() - y).max(0);
        cx.paragraph(note, t.small.gray(INK2), Rect { y, h: note_h, ..b }, HAlign::Left);
    }
}

/// What a finished import says: "Imported KOReader progress for 3 books
/// and annotations for 2".
fn imported_text(i: &Imported) -> String {
    match (i.written, i.highlights_written) {
        (0, 0) => "Nothing imported from KOReader".into(),
        (p, 0) => format!("Imported KOReader progress for {}", counted(p, "book")),
        (0, h) => format!("Imported KOReader annotations for {}", counted(h, "book")),
        (p, h) => format!("Imported KOReader progress for {} and annotations for {h}", counted(p, "book")),
    }
}

/// What a stopped import got through: "Imported 3 of 5 books' progress".
fn failed_text(i: &Imported) -> String {
    let mut parts = Vec::new();
    if i.total > 0 {
        parts.push(format!("{} of {}' progress", i.written, counted(i.total, "book")));
    }
    if i.highlights_total > 0 {
        parts.push(format!("{} of {}' annotations", i.highlights_written, counted(i.highlights_total, "book")));
    }
    if parts.is_empty() {
        return "Checked reading history".into();
    }
    format!("Imported {}", parts.join(" and "))
}

/// The preview: what the import will do, and the note under it.
fn preview_text(p: &Preview) -> (String, &'static str) {
    let mut lines = Vec::new();
    if p.found() == 0 && p.open_skipped == 0 {
        // Restyles of earlier imports get no line of their own, but they
        // aren't "nothing found" either: the import is offered.
        if p.unreadable == 0 && p.highlight_books == 0 && p.restyle_books == 0 {
            return (
                "No KOReader progress, highlights, notes or bookmarks found.".into(),
                "KOReader keeps each book's reading data in a .sdr folder beside the book.",
            );
        }
    } else {
        lines.push(format!("KOReader progress found for {}:", counted(p.found() + p.open_skipped, "book")));
    }
    for (count, what) in [
        (p.not_started, "not started in Verso"),
        (p.newer_in_koreader, "newer in KOReader"),
        (p.newer_in_verso, "newer in Verso (kept)"),
        (p.up_to_date, "already up to date"),
        (p.open_skipped, "open in the reader (skipped)"),
    ] {
        if count > 0 {
            lines.push(format!("    {count} {what}"));
        }
    }
    match (p.finished, p.did_not_finish) {
        (0, 0) => {}
        (f, 0) => lines.push(format!("    {f} marked finished")),
        (0, d) => lines.push(format!("    {d} marked did not finish")),
        (f, d) => lines.push(format!("    {f} marked finished, {d} did not finish")),
    }
    if p.highlight_books > 0 {
        let kinds: Vec<_> = [(p.highlights, "highlight"), (p.notes, "note"), (p.bookmarks, "bookmark")]
            .into_iter()
            .filter(|&(n, _)| n > 0)
            .map(|(n, noun)| counted(n, noun))
            .collect();
        lines.push(format!("{} with new annotations: {}", counted(p.highlight_books, "book"), kinds.join(", ")));
    }
    if p.unreadable > 0 {
        let names: Vec<_> =
            p.unreadable_books.iter().map(|b| b.file_name().unwrap_or_default().to_string_lossy()).collect();
        let more = p.unreadable - names.len().min(UNREADABLE_SHOWN);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        lines.push(format!("Couldn't read {}: {}{more}", counted(p.unreadable, "book"), names.join(", ")));
    }
    let note = if !p.importable() {
        "Nothing to import: Verso already has all of it."
    } else {
        "Imported one way; KOReader's files aren't changed."
    };
    (lines.join("\n"), note)
}

fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
fn fullest_preview() -> Preview {
    Preview {
        not_started: 118,
        newer_in_koreader: 15,
        newer_in_verso: 8,
        up_to_date: 3,
        finished: 23,
        complete_only: 2,
        did_not_finish: 4,
        abandoned_only: 1,
        open_skipped: 1,
        unreadable: 5,
        unreadable_books: (0..3).map(|i| format!("/mnt/us/documents/A long book title {i}.epub").into()).collect(),
        changes: 133,
        highlight_books: 37,
        highlights: 412,
        notes: 58,
        bookmarks: 20,
        restyle_books: 0,
    }
}

/// The fullest preview's text and note (setup's page checks it fits).
#[cfg(test)]
pub(crate) fn fullest_text() -> (String, &'static str) {
    preview_text(&fullest_preview())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_preview_writes_only_after_confirmation_and_skips_the_open_book() -> anyhow::Result<()> {
        fn settle(flow: &mut Flow) {
            let start = std::time::Instant::now();
            while flow.busy() {
                assert!(start.elapsed().as_secs() < 15, "KOReader job did not settle");
                std::thread::sleep(std::time::Duration::from_millis(10));
                flow.on_background();
            }
        }
        // Match the canonical book path when macOS exposes TMPDIR through /var.
        let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize()?)?;
        let store = Store::at(dir.path().join("data"));
        let lib = dir.path().join("lib");
        let mut books: Vec<_> = (0..2)
            .map(|i| crate::library::Book {
                path: lib.join(format!("{i}.epub")),
                ..crate::library::selection_tests::book(i)
            })
            .collect();
        for book in &mut books {
            let path = crate::koreader::metadata_path(&book.path).unwrap();
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&book.path, b"disposable source")?;
            book.stamp = crate::library::worker::stamp(&std::fs::metadata(&book.path)?)?;
            book.fingerprint = crate::library::worker::fingerprint_for_test(&book.path)?;
            std::fs::write(&path, "return { last_xpointer = '/k', percent_finished = 0.25 }")?;
        }
        store.save_library(&crate::library::LibraryIndex { books, ..Default::default() })?;
        let scan = || Flow::scan(store.clone(), Waker::new(|| {}), Some("1".into()));
        let mut cancelled = scan();
        settle(&mut cancelled);
        assert!(cancelled.importable());
        drop(cancelled);
        assert!(store.book("0").position.0.is_empty());
        let mut flow = scan();
        settle(&mut flow);
        flow.import();
        settle(&mut flow);
        assert_eq!(flow.text().0, "Imported KOReader progress for 1 book.");
        assert_eq!((store.book("0").position.0.as_str(), store.book("1").position.0.as_str()), ("/k", ""));
        Ok(())
    }

    #[test]
    fn a1_import_history_warning_does_not_offer_false_recovery() {
        let dir = tempfile::tempdir().unwrap();
        for history in [crate::stats::store::HistoryOutcome::Failed, crate::stats::store::HistoryOutcome::Uncertain] {
            let mut flow = Flow {
                store: Store::at(dir.path().into()),
                waker: Waker::new(|| {}),
                stage: Stage::Scanning(0, 0),
                job: None,
            };
            let result =
                Imported { written: 1, total: 1, highlights_written: 0, highlights_total: 0, history, error: None };
            assert!(flow.apply(Event::Imported(result)).is_none());
            let (text, _) = flow.text();
            assert!(text.starts_with("Imported KOReader progress for 1 book."), "{text}");
            assert!(text.contains(history.notice().unwrap()));
            assert!(!text.contains("Run the import again"));
        }
    }

    #[test]
    fn preview_text_names_counts_and_unreadable_books() {
        let mut full = fullest_preview();
        let (text, note) = preview_text(&full);
        assert!(text.starts_with("KOReader progress found for 148 books:\n    118 not started in Verso\n"), "{text}");
        assert!(text.contains("    23 marked finished, 4 did not finish\n"), "{text}");
        assert!(text.contains("A long book title 2.epub and 2 more"), "{text}");
        assert!(text.contains("37 books with new annotations: 412 highlights, 58 notes, 20 bookmarks"), "{text}");
        assert!(note.contains("one way"));
        full.changes = 0;
        assert!(preview_text(&full).1.contains("one way"), "highlights alone import");
        full.highlight_books = 0;
        assert!(preview_text(&full).1.starts_with("Nothing to import"));
        assert_eq!(preview_text(&Preview::default()).0, "No KOReader progress, highlights, notes or bookmarks found.");
        let restyles = Preview { restyle_books: 1, ..Default::default() };
        assert_eq!(preview_text(&restyles), (String::new(), "Imported one way; KOReader's files aren't changed."));
        let only = Preview { highlight_books: 1, notes: 1, ..Default::default() };
        assert_eq!(preview_text(&only).0, "1 book with new annotations: 1 note");
    }

    #[test]
    fn importing_progress_uses_phase_specific_wording_and_preview_denominators() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().to_path_buf());
        let mut scan = Scan::default();
        scan.preview = Preview { changes: 26, highlight_books: 22, ..Default::default() };
        let mut flow =
            Flow { store: store.clone(), waker: Waker::new(|| {}), stage: Stage::Preview(Box::new(scan)), job: None };

        // Starting import from progress + highlights begins in the progress phase with the preview's changes count.
        flow.import();
        assert!(flow.importing());
        assert_eq!(flow.text(), ("Importing progress… 0 of 26".into(), ""));
        flow.job = None;

        // Progress updates reflect each phase and its own denominator.
        assert_eq!(flow.apply(Event::Importing(ImportPhase::Progress, 12, 26)), None);
        assert_eq!(flow.text(), ("Importing progress… 12 of 26".into(), ""));
        assert_eq!(flow.apply(Event::Importing(ImportPhase::Highlights, 0, 22)), None);
        assert_eq!(flow.text(), ("Importing annotations… 0 of 22".into(), ""));
        assert_eq!(flow.apply(Event::Importing(ImportPhase::Highlights, 22, 22)), None);
        assert_eq!(flow.text(), ("Importing annotations… 22 of 22".into(), ""));

        let done = flow.apply(Event::Imported(Imported {
            history: Default::default(),
            written: 26,
            total: 26,
            highlights_written: 22,
            highlights_total: 22,
            error: None,
        }));
        assert!(!flow.importing());
        assert_eq!(done.as_deref(), Some("Imported KOReader progress for 26 books and annotations for 22"));

        // Highlights-only preview starts directly in the highlights phase.
        let mut hl_scan = Scan::default();
        hl_scan.preview = Preview { highlight_books: 4, highlights: 9, ..Default::default() };
        let mut hl_flow = Flow { store, waker: Waker::new(|| {}), stage: Stage::Preview(Box::new(hl_scan)), job: None };
        hl_flow.import();
        assert_eq!(hl_flow.text(), ("Importing annotations… 0 of 4".into(), ""));
        hl_flow.job = None;
    }
}
