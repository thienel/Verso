//! Keep the decision on one screen. Details can page without moving the
//! confirmation button or repeating the read-only scan.
use super::{DIVIDER, DrawCx, HAlign, INK, INK2, Pages, Rect, Review, Source};
use crate::screens::stats::short_duration;
use crate::store::migration::Report;

const ORIGINAL: &str = "Your original Verso data will stay intact.";

fn fields(report: &Report) -> Vec<(&'static str, String)> {
    let mut rows = Vec::with_capacity(4);
    for (label, n) in [
        ("Books", report.matched_books),
        ("Reading progress", report.positions),
        ("Notes & highlights", report.annotations),
    ] {
        if n > 0 {
            rows.push((label, n.to_string()));
        }
    }
    if report.reading_seconds > 0 {
        rows.push(("Reading history", short_duration(report.reading_seconds)));
    } else if report.sessions > 0 {
        rows.push(("Reading history", count(report.sessions, "session")));
    }
    if report.preferences && report.positions == 0 && report.annotations == 0 && report.sessions == 0 {
        rows.push(("Settings", "Included".into()));
    }
    rows
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn warning(conflicts: usize, invalid: usize) -> String {
    let mut warnings = Vec::new();
    if conflicts > 0 {
        warnings.push(format!("{} kept", count(conflicts, "local change")));
    }
    if invalid > 0 {
        warnings.push(format!("{} skipped", count(invalid, "record")));
    }
    warnings.join(" · ")
}

pub(super) fn summary(review: &Review, source: &Source, area: Rect, cx: &mut DrawCx) -> Rect {
    let t = cx.theme;
    let report = &review.report;
    let (rows, note) = if review.changes > 0 {
        (fields(report), ORIGINAL)
    } else {
        (Vec::new(), if source.saved() { "No new data to import." } else { "Save a private copy for a future update." })
    };
    let warning = warning(report.conflicts, review.invalid);
    let mut body = area;
    if source.saved() {
        let (heading, rest) = body.split_top(t.px(26.));
        cx.line(&source.label, t.small.gray(INK2), heading, HAlign::Left);
        body = rest;
    }
    let note_h = paragraph_h(note, area.w, cx);
    let warning_h = if warning.is_empty() { 0 } else { paragraph_h(&warning, area.w, cx) };
    let room = body.h - note_h - warning_h - t.control_target();
    let height = (room / rows.len().max(1) as i32).min(t.px(40.));
    for (label, value) in rows {
        let (row, rest) = body.split_top(height);
        let width = cx.text.width(&value, t.section).ceil() as i32 + t.px(6.);
        let (number, name) = row.split_right(width);
        cx.line(label, t.body, name, HAlign::Left);
        cx.line(&value, t.section, number, HAlign::Right);
        cx.hline(row.bottom(), row.x, row.right(), t.hairline, DIVIDER);
        body = rest;
    }
    if warning_h > 0 {
        let (row, rest) = body.split_top(warning_h);
        cx.paragraph(&warning, t.small.gray(INK), row, HAlign::Left);
        body = rest;
    }
    let (row, rest) = body.split_top(note_h);
    cx.paragraph(note, t.small.gray(INK2), row, HAlign::Left);
    rest.split_top(t.control_target()).0
}

fn paragraph_h(label: &str, width: i32, cx: &mut DrawCx) -> i32 {
    cx.text.measure(label, cx.theme.small, Some(width as f32)).1.ceil() as i32 + cx.theme.px(10.)
}

pub(super) fn details(review: &Review, source: &Source, area: Rect, pages: &mut Pages, cx: &mut DrawCx) {
    let t = cx.theme;
    let r = &review.report;
    let (heading, list) = area.split_top(t.px(32.));
    cx.line(&source.label, t.section, heading, HAlign::Left);
    let mut lines = Vec::new();
    if r.matched_books > 0 {
        lines.push(format!("{} matched by content. Book files stay in place.", count(r.matched_books, "book")));
    }
    if r.sessions > 0 {
        lines.push(format!("Reading history includes {}.", count(r.sessions, "new session")));
    }
    if r.preferences {
        lines.push("Compatible settings will be imported.".to_owned());
    }
    if r.conflicts > 0 {
        lines.push(format!("Redesign will keep your local data for {}.", count(r.conflicts, "conflict")));
    }
    if review.invalid > 0 {
        lines.push(format!("Redesign will skip {} it couldn’t read.", count(review.invalid, "record")));
    }
    if !source.saved() {
        lines.push("Redesign saves a private copy without sign-in details.".into());
    } else {
        lines.push("You can use this copy again after an update.".into());
    }
    for chunk in r.deferred.iter().copied().collect::<Vec<_>>().chunks(4) {
        lines.push(format!("Saved for later · {}", chunk.join(", ")));
    }
    pages.measure_rows(list, lines.iter().map(|s| paragraph_h(s, list.w, cx)), 2, t);
    for (i, row) in pages.rows() {
        cx.paragraph(&lines[i], t.small.gray(INK2), row, HAlign::Left);
    }
}

#[cfg(test)]
pub(super) fn required_height(text: &mut crate::gfx::TextRenderer, t: &super::Theme, width: i32) -> i32 {
    use crate::ui::fit::text_h;
    let warning = warning(99999, 99999);
    t.px(26.)
        + 4 * text_h(text, "Reading progress", t.section, width)
        + text_h(text, &warning, t.small, width)
        + text_h(text, ORIGINAL, t.small, width)
        + 2 * t.px(10.)
}
#[cfg(test)]
#[test]
fn preview_only_shows_available_data_and_actionable_warnings() {
    let mut r = Report::default();
    assert!(fields(&r).is_empty());
    assert!(warning(0, 0).is_empty());
    r.preferences = true;
    assert_eq!(fields(&r), [("Settings", "Included".into())]);
    r.positions = 2;
    r.sessions = 5;
    r.reading_seconds = 7620;
    assert_eq!(fields(&r), [("Reading progress", "2".into()), ("Reading history", "2h 7m".into())]);
    assert_eq!(warning(0, 1), "1 record skipped");
}
