//! Synthetic stock Verso records, independent of an installed application version.
//! Keep the source shapes literal so changes to Redesign's serializers cannot
//! silently update both sides of a compatibility check.
use super::unchanged;
use crate::annotations::{Collection, Color, Kind, Style};
use crate::dictionary::sets::Preferences;
use crate::document::{Alignment, pdf};
use crate::page_layout::{BarItem, PageNumbers, ProgressLine};
use crate::screens::top_drawer::Tile;
use crate::stats::{Day, aggregate::History, health::Health, store::legacy_books};
use crate::store::{AutoRotate, Store, folder_paths, normalize_settings, settings::settings_snapshot};
use anyhow::Result;
use std::fs;
use std::path::Path;

// Exercise the record readers on disposable copies. A normal Settings open
// archives the original, so inspect it through the non-archiving snapshot.
fn check_files(files: &[(&str, &str)], inspect: impl FnOnce(&Store) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    for (name, data) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
    }
    inspect(&Store::at(dir.path().to_owned()))?;
    for (name, data) in files {
        unchanged(&dir.path().join(name), data.as_bytes())?;
    }
    assert!(!dir.path().join("settings.drawer-v1.original.json").exists());
    Ok(())
}

#[test]
fn readable_shapes_do_not_grant_the_fork_ownership_of_stock_data() -> Result<()> {
    // The installed stock directory must never become a writable Redesign Store.
    check_files(
        &[
            ("verso/data/settings.json", r#"{"page_flash":5}"#),
            ("verso/data/books/story.json", r#"{"position":"/body/p[1]"}"#),
        ],
        |store| {
            let root = store.root().join("verso/data");
            assert!(settings_snapshot(&root.join("settings.json")).is_err());
            assert!(Store::at(root.clone()).book_checked("story").is_err());
            assert!(!root.join("settings.drawer-v1.original.json").exists());
            Ok(())
        },
    )
}

#[test]
fn early_settings_keep_the_single_root_and_legacy_layout() -> Result<()> {
    // beta.1 (a62ead20) also accepted older footer and margin presets.
    let data = r#"{
        "library_folder":"/mnt/us/documents/Stories","footer":false,
        "typography":{"font":"Sample","size_pt":13,"spacing":2,"justify":false,"margins":2}
    }"#;
    check_files(&[("settings.json", data)], |store| {
        let s = normalize_settings(settings_snapshot(&store.root().join("settings.json"))?);
        assert_eq!(s.typography.font, "Sample");
        assert_eq!(s.typography.size_pt, 13.0);
        // The early spacing and justify keys need explicit conversion.
        // Reading as current Settings silently returns the defaults instead.
        assert_eq!((s.typography.line_spacing, s.typography.alignment), (120, Alignment::Book));
        assert!(!s.page_layout.bottom.on);
        assert_eq!(s.page_layout.progress, ProgressLine::Off);
        assert_eq!(s.page_layout.margins.sides, 10);
        assert_eq!(folder_paths(s, None), [Path::new("/mnt/us/documents/Stories")]);
        Ok(())
    })
}

#[test]
fn stock_settings_read_shared_choices_without_an_install_manifest() -> Result<()> {
    // v0.4.0 (141e247a). Settings is a fixed header action in Redesign.
    let data = r#"{
        "library_folders":["/mnt/us/documents/Stories","/mnt/us/Books"],
        "typography":{"font":"Sample","alignment":"left","line_spacing":145},
        "ui_font":{"name":"Display","file":"/mnt/us/fonts/Display.ttf"},
        "auto_rotate":"landscape","page_numbers":"book",
        "drawer_tiles":["wifi","bluetooth","dark_mode","orientation","refresh","transfer","settings"],
        "daily_reading_goal_mins":35
    }"#;
    check_files(&[("settings.json", data)], |store| {
        let s = normalize_settings(settings_snapshot(&store.root().join("settings.json"))?);
        assert_eq!(s.typography.alignment, Alignment::Left);
        assert_eq!(s.typography.line_spacing, 145);
        assert_eq!(s.ui_font.as_ref().unwrap().file, Path::new("/mnt/us/fonts/Display.ttf"));
        assert_eq!(s.auto_rotate, AutoRotate::Landscape);
        assert_eq!(s.page_numbers(), PageNumbers::Book);
        assert_eq!(s.daily_reading_goal_mins, 35);
        assert_eq!(
            s.drawer_tiles,
            [Tile::Wifi, Tile::Bluetooth, Tile::DarkMode, Tile::Orientation, Tile::Refresh, Tile::Transfer]
        );
        assert_eq!(folder_paths(s, None), [Path::new("/mnt/us/documents/Stories"), Path::new("/mnt/us/Books")]);
        Ok(())
    })
}

#[test]
fn newer_preferences_can_be_only_partially_represented() -> Result<()> {
    // v0.6.0 (a5980758). A successful read alone cannot establish fidelity.
    let data = r#"{
        "typography":{"weight":525,"paragraph_spacing":90,"contrast":22},
        "page_layout":{"two_pages":true,"top":{"on":true,"slots":["battery",null,"clock_24h"]}},
        "drawer_tiles":["wifi","calibre","dark_mode","refresh","settings"],
        "daily_goal_kind":"pages","daily_reading_goal_pages":30,"page_chars":2400
    }"#;
    check_files(&[("settings.json", data)], |store| {
        let s = normalize_settings(settings_snapshot(&store.root().join("settings.json"))?);
        assert_eq!(s.typography.weight, 525);
        assert_eq!(s.typography.contrast, crate::document::Typography::CONTRAST.max);
        assert_eq!(s.page_layout.top.slots, [Some(BarItem::Battery), None, Some(BarItem::Clock24)]);
        let projected = serde_json::to_value(s)?;
        assert!(!projected["drawer_tiles"].as_array().unwrap().iter().any(|tile| tile == "calibre"));
        assert!(projected["page_layout"].get("two_pages").is_none());
        assert!(projected["typography"].get("paragraph_spacing").is_none());
        assert!(projected.get("daily_reading_goal_pages").is_none());
        Ok(())
    })
}

#[test]
fn index_keeps_separate_state_and_annotation_ids_across_metadata_versions() -> Result<()> {
    // beta.1 has no metadata version. Both v0.4.0 and v0.6.0 write metadata v6 in index v1.
    for metadata in [r#"{"title":"Sample"}"#, r#"{"version":6,"title":"Sample","page_progression":"rtl"}"#] {
        let index = format!(
            r#"{{"version":1,"books":[{{
            "path":"/mnt/us/documents/Story.epub","id":"stable","annotation_id":"content",
            "legacy_id":"old","fingerprint":"abc","available":true,"cover":"Pending",
            "stamp":{{"size":18,"modified_secs":12,"modified_nanos":0}},"metadata":{metadata}
        }}]}}"#
        );
        let state = r#"{"position":"/body/p[3]/text().4","page":12,"progress":3150,
            "last_opened":1735689600,"finished":true,"status_at":1735689000,"rereading":true}"#;
        let manifest = r#"{"version":1,"records":["old","mark","new"],"sources":["deleted-import"]}"#;
        let highlight = r#"{"version":1,"id":"old","book":"content","fingerprint":"abc",
            "range":{"start":"a","end":"b"},"quotation":"Sample","created":"2025-01-01","chapter":"One","note":"Keep me"}"#;
        let bookmark = r#"{"version":1,"id":"mark","book":"content","fingerprint":"abc","kind":"bookmark",
            "range":{"start":"c","end":""},"quotation":"","created":"2025-01-01","chapter":"Two"}"#;
        let styled = r#"{"version":1,"id":"new","book":"content","fingerprint":"abc","style":"underline","color":"blue",
            "range":{"start":"d","end":"e"},"quotation":"Text","created":"2025-01-01","chapter":"Two"}"#;
        check_files(
            &[
                ("library.json", &index),
                ("books/stable.json", state),
                ("annotations/book-content.json", manifest),
                ("annotations/old.json", highlight),
                ("annotations/mark.json", bookmark),
                ("annotations/new.json", styled),
            ],
            |store| {
                let index = store.library_to_edit()?;
                let book = &index.books[0];
                assert_eq!(book.legacy_id, "old");
                let s = store.book_checked(&book.id)?;
                assert_eq!(s.position.0, "/body/p[3]/text().4");
                assert_eq!((s.progress, s.last_opened, s.status_at), (3150, 1735689600, 1735689000));
                assert!(s.finished && s.rereading);
                let marks = Collection::load(store, &book.annotation_id)?;
                assert!(marks.manifest.sources.contains("deleted-import"));
                let [old, mark, new] = marks.records.as_slice() else { panic!("expected three records") };
                assert_eq!((old.kind, old.style, old.color), (Kind::Highlight, Style::Highlight, Color::Yellow));
                assert_eq!(old.note.as_deref(), Some("Keep me"));
                assert_eq!(mark.kind, Kind::Bookmark);
                assert_eq!((new.style, new.color), (Style::Underline, Color::Blue));
                Ok(())
            },
        )?;
    }
    Ok(())
}

#[test]
fn a_supported_manifest_cannot_vouch_for_an_unknown_or_misplaced_annotation() -> Result<()> {
    let manifest = r#"{"version":1,"records":["note"],"sources":["removed"]}"#;
    for header in [
        r#""book":"content""#,
        r#""book":"content","version":2"#,
        r#""book":"another","version":1"#,
        r#""book":"content","version":1,"style":"future""#,
    ] {
        let record = format!(
            r#"{{{header},"id":"note","fingerprint":"abc","range":{{"start":"a","end":"b"}},
                "quotation":"Sample","created":"2025-01-01","chapter":"One","note":"Keep me"}}"#
        );
        check_files(&[("annotations/book-content.json", manifest), ("annotations/note.json", &record)], |store| {
            assert!(Collection::load(store, "content").is_err());
            assert!(crate::annotations::sources(store, "content")?.contains("removed"));
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn main_text_progress_and_per_book_exclusions_survive_newer_fields() -> Result<()> {
    // v0.4.0 introduced raw_progress and exclusions. v0.5.0 added the temporary margin dot.
    let data = r#"{
        "position":"/body/p[4]","progress":6000,"raw_progress":4700,"hide_notes":true,
        "hidden_sections":[{"position":"/body/section[2]","level":1}],
        "pinned_at":1735689650,"did_not_finish":true,
        "reading_mark":{"side":"left","y_bp":2000,"page_position":"/body/p[4]"},
        "sync_seen":{"timestamp":1735689630,"device_id":"sample"}
    }"#;
    check_files(&[("books/story.json", data)], |store| {
        let state = store.book_checked("story")?;
        assert_eq!((state.progress, state.raw_progress, state.hide_notes), (6000, Some(4700), Some(true)));
        assert_eq!(state.hidden_sections.len(), 1);
        assert_eq!(state.hidden_sections[0].position, "/body/section[2]");
        assert_eq!(state.hidden_sections[0].level, 1);
        assert!(state.did_not_finish);
        assert_eq!(state.pinned_at, 1735689650);
        // These fields would cross application boundaries in a whole-record copy.
        assert!(state.sync_seen.is_some());
        assert_eq!(state.extra["reading_mark"]["y_bp"], 2000);
        Ok(())
    })
}

#[test]
fn a_valid_pdf_anchor_can_accompany_an_unsupported_comic_view() -> Result<()> {
    let width = r#"{"position":"pdf:12.2","pdf":{"view":"width","crop":false,"contrast":2}}"#;
    let grid = r#"{"position":"pdf:12.2","pdf":{"view":"grid","direction":"rtl"}}"#;
    check_files(&[("books/paper.json", width), ("books/comic.json", grid)], |store| {
        let paper = store.book_checked("paper")?;
        assert_eq!(pdf::parse_position(&paper.position), Some((12, 2)));
        let view = paper.pdf.unwrap();
        assert_eq!(view.view, pdf::View::Width);
        assert!(!view.crop);
        // Grid in v0.5.0+ uses quarters. Its part number need not mean the
        // same thing in any supported view, even when it parses.
        let raw = crate::store::read_authority(&store.book_path("comic"))?.unwrap();
        let anchor = serde_json::from_value(raw["position"].clone())?;
        assert_eq!(pdf::parse_position(&anchor), Some((12, 2)));
        assert!(store.book_checked("comic").is_err());
        Ok(())
    })
}

#[test]
fn dictionary_choices_retain_missing_entries_and_per_book_selection() -> Result<()> {
    let sets = r#"{"sets":[
        {"id":"default","name":"Default","languages":[],"dictionaries":[]},
        {"id":"stories","name":"Stories","languages":["en"],"dictionaries":[
            {"id":"a.ifo","disabled":false},{"id":"missing.ifo","disabled":true}]}
    ]}"#;
    let folders = r#"{"version":1,"folders":["/mnt/us/Words"]}"#;
    check_files(
        &[
            ("dictionaries.json", sets),
            ("dictionary-folders.json", folders),
            ("books/story.json", r#"{"dictionary_set":"stories"}"#),
        ],
        |store| {
            let folders = store.dictionary_folders();
            assert_eq!(folders.error, None);
            assert_eq!(folders.folders, [Path::new("/mnt/us/Words")]);
            let (prefs, migrated) = Preferences::parse(&fs::read_to_string(store.root().join("dictionaries.json"))?)?;
            assert!(!migrated);
            let book = store.book_checked("story")?;
            let set = prefs.set(book.dictionary_set.as_deref().unwrap());
            assert_eq!(set.languages, ["en"]);
            assert_eq!(set.dictionaries[0].id, "a.ifo");
            assert_eq!(set.dictionaries[1].id, "missing.ifo");
            assert!(set.dictionaries[1].disabled);
            Ok(())
        },
    )
}

#[test]
fn journal_retains_same_day_finishes_and_unknown_dates_beyond_the_summary() -> Result<()> {
    // beta.20 (77764ce2) through v0.6.0 use v1. A v0.5+ summary can be stale.
    let year = r#"{"version":1,"sessions":[{"id":7,"book_id":"story","date":"2025-01-01",
        "start":1735689600,"end":1735689780,"tz_offset_mins":60,"secs":180,"pages":4,"chars":815,"timed_secs":123}]}"#;
    let books = r#"{"version":1,"seeded":true,"books":{
        "story":{"title":"Paper","authors":"A","finished":true,"finished_dates":["2025-01-01","2025-01-01"]},
        "early":{"title":"Ink","authors":"B","finished":true,"finished_dates":[]}
    }}"#;
    let summary = r#"{"version":1,"date":"2025-01-01","today_secs":60,"today_pages":1,
        "week_start":"2024-12-30","week_secs":60,"week_pages":1}"#;
    check_files(&[("stats/2025.json", year), ("stats/books.json", books), ("stats/summary.json", summary)], |store| {
        let day = Day::parse("2025-01-01").unwrap();
        let history = History::load(&store.root(), Some(day));
        assert_eq!(history.provenance.health, Health::Complete);
        let totals = history.totals_on(day);
        assert_eq!((totals.secs, totals.pages, totals.chars, totals.timed_secs), (180, 4, 815, 123));
        // The UI counts one day, while the journal retains both events for Undo.
        assert_eq!(history.book("story").unwrap().finished_dates, [day]);
        let records = legacy_books(&store.root().join("stats/books.json"))?;
        assert_eq!(records.books["story"].finished_dates, ["2025-01-01", "2025-01-01"]);
        assert!(records.books["early"].finished);
        assert!(records.books["early"].finished_dates.is_empty());
        Ok(())
    })
}

#[test]
fn missing_or_future_record_versions_do_not_erase_other_readable_groups() -> Result<()> {
    for marker in ["", r#""version":92,"#] {
        let index = format!(r#"{{{marker}"books":[]}}"#);
        let manifest = format!(r#"{{{marker}"records":[],"sources":[]}}"#);
        let folders = format!(r#"{{{marker}"folders":[]}}"#);
        let year = format!(r#"{{{marker}"sessions":[]}}"#);
        let books = format!(r#"{{{marker}"books":{{}}}}"#);
        check_files(
            &[
                ("library.json", &index),
                ("annotations/book-content.json", &manifest),
                ("dictionary-folders.json", &folders),
                ("stats/2025.json", &year),
                ("stats/books.json", &books),
                ("books/story.json", r#"{"position":"/body/p[1]","progress":1250}"#),
            ],
            |store| {
                assert!(store.library_to_edit().is_err());
                assert!(Collection::load(store, "content").is_err());
                assert!(store.dictionary_folders().error.is_some());
                assert!(legacy_books(&store.root().join("stats/books.json")).is_err());
                let history = History::load(&store.root(), Day::parse("2025-01-01"));
                assert_eq!(history.provenance.health, Health::Unavailable);
                assert_eq!(store.book_checked("story")?.progress, 1250);
                Ok(())
            },
        )?;
    }
    Ok(())
}

#[test]
fn unversioned_state_distinguishes_an_extension_from_an_ambiguous_or_changed_protocol() -> Result<()> {
    check_files(
        &[
            ("books/extra.json", r#"{"progress":3400,"other":{"v":2}}"#),
            ("books/duplicate.json", r#"{"progress":3400,"progress":6700}"#),
            ("books/future.json", r#"{"position":"x","version":1}"#),
            ("books/protocol.json", r#"{"progress":3400,"finish_protocol":{}}"#),
        ],
        |store| {
            let state = store.book_checked("extra")?;
            assert_eq!(state.progress, 3400);
            assert_eq!(state.extra["other"]["v"], 2);
            for id in ["duplicate", "future", "protocol"] {
                assert!(store.book_checked(id).is_err(), "{id}");
            }
            Ok(())
        },
    )
}
