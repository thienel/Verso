//! Book and folder actions: deleting, naming folders, marking finished,
//! the synopsis and the details sheet.

use super::*;
use crate::screens::books::sheets::detail_pages;
use crate::screens::books::text::reading_stats;

#[test]
fn details_reconcile_only_the_selected_book_without_repainting_the_collection() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("details-refresh")?;
    let t = Theme::for_dpi(300);
    for screen in [Rect::new(0, 0, 1236, 1648), Rect::new(0, 0, 1648, 1236)] {
        let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
        let mut index = books.index.clone();
        let original = index.books[0].clone();
        let id = original.id.clone();
        books.overlay = Some(Overlay::Details(Details::new(&t, screen, &original, &BookState::default())));
        let before = books.books.clone();
        index.books[0].metadata.title = "Updated selected title".into();
        index.books[0].metadata.subtitle = "Updated selected subtitle".into();
        with_cx(&t, screen, |cx| {
            books.touching = true;
            books.receive(Snapshot { index: index.clone(), revision: 2, ..Default::default() }, cx);
            assert_eq!(books.details().unwrap().book.as_ref().unwrap().book, original);
            books.touching = false;
            books.apply_pending(cx);
            assert_eq!(books.details().unwrap().book.as_ref().unwrap().book, index.books[0]);
            assert_eq!(books.books, before, "Details does not replace its underlying collection");
            assert!(books.pending.is_some());
            if let Ok(dir) = std::env::var("VERSO_I51B_EVIDENCE") {
                let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
                books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
                crate::gfx::save_gray_png(
                    &std::path::Path::new(&dir).join(if screen.w > screen.h {
                        "details-updated-landscape.png"
                    } else {
                        "details-updated-portrait.png"
                    }),
                    screen.w as u32,
                    screen.h as u32,
                    canvas.gray_data(),
                )
                .unwrap();
            }
            // Late identity/cover work must not reset a Details page that the
            // user already chose. Exercise the real paginated long-path host.
            let mut long = index.books[0].clone();
            long.path = format!("/books/{}/source.epub", "long-folder/".repeat(100)).into();
            books.overlay = Some(Overlay::Details(Details::new(&t, screen, &long, &BookState::default())));
            let (mut canvas, mut text, mut icons) = renderers(screen.w, screen.h);
            books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
            let Some(Overlay::Details(view)) = &mut books.overlay else { unreachable!() };
            let detail = view.book.as_mut().unwrap();
            let ticket =
                detail.collection.navigate(crate::ui::widgets::pager::collection::Navigation::Page(2)).unwrap();
            detail.collection.accept(ticket);
            for cover_only in [false, true] {
                if cover_only {
                    long.cover = Cover::Unavailable("new-cover-key".into());
                } else {
                    long.fingerprint = "late-fingerprint".into();
                    long.fingerprint_attempted = true;
                }
                books.receive(
                    Snapshot {
                        index: LibraryIndex { books: vec![long.clone()], ..Default::default() },
                        revision: 2,
                        ..Default::default()
                    },
                    cx,
                );
                let selected = books.details().unwrap().book.as_ref().unwrap();
                assert_eq!(selected.book, long);
                assert_eq!(selected.collection.displayed, 2, "cache work preserves the Details page");
            }
            books.overlay = Some(Overlay::Details(Details::new(&t, screen, &index.books[0], &BookState::default())));
            // A delayed old publication must not replace a newer selection.
            books.index_revision = 2;
            let mut old = index.clone();
            old.books[0] = original.clone();
            books.receive(Snapshot { index: old, revision: 1, ..Default::default() }, cx);
            assert_eq!(books.details().unwrap().book.as_ref().unwrap().book, index.books[0]);
            // Partial scans cannot prove deletion. A complete absence can.
            index.books.retain(|b| b.id != id);
            books.receive(Snapshot { index: index.clone(), revision: 3, partial: true, ..Default::default() }, cx);
            assert!(books.details().is_some());
            books.receive(Snapshot { index: index.clone(), revision: 3, ..Default::default() }, cx);
            assert!(books.details().is_none());
            assert!(!books.books.iter().any(|b| b.id == id));
            // Home can retain its old summary while a complete index is pending;
            // full_book must not revive metadata for a deleted/pending source.
            books.home_active = true;
            books.home.books.push(library::home::Entry::new(&original, &BookState::default()));
            books.pending = Some(Snapshot { index: index.clone(), ..Default::default() });
            assert!(books.full_book(&id).is_none());
            index.books.push(Book { metadata_pending: true, ..original.clone() });
            books.pending = Some(Snapshot { index, ..Default::default() });
            assert!(books.full_book(&id).is_none());
            // An unrelated recovery report must never be treated as book Details.
            books.overlay =
                Some(Overlay::Details(Details::from_text(&t, screen, "Failure", "Retained cause".into()).recovery()));
            books.receive(Snapshot { revision: 4, ..Default::default() }, cx);
            assert_eq!(books.details().unwrap().content, "Retained cause");
        });
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn book_actions_hide_inapplicable_removal_and_keep_delete_routing() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("conditional-actions")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.navigation.folder = Some("/books/Fiction/Nested".into());
    books.refresh(&t);
    // Browsing in Library never offers the removal.
    let reading = BookState { position: crate::document::Position("saved-position".into()), ..Default::default() };
    store.save_book("0", &reading).unwrap();
    books.set_book_state("0".into(), reading);
    books.open_menu("0".into(), Point::new(600, 600), &t);
    assert!(!books.menu().unwrap().items.iter().any(|(_, l)| l == "Remove from Home"));
    assert!(books.menu().unwrap().items.iter().any(|(_, l)| l == "Mark did not finish"));
    books.overlay = None;
    books.home_active = true;
    with_cx(&t, screen, |cx| {
        for (position, hidden, finished, dnf, can_remove, can_dnf, expected_len) in [
            ("", false, false, false, false, false, 5),
            ("saved-position", false, false, false, true, true, 7),
            ("saved-position", true, false, false, false, true, 6),
            ("saved-position", false, true, false, false, false, 5),
            ("saved-position", false, false, true, false, false, 5),
        ] {
            let state = BookState {
                position: crate::document::Position(position.into()),
                hidden_from_continue: hidden,
                finished,
                did_not_finish: dnf,
                ..Default::default()
            };
            store.save_book("0", &state).unwrap();
            // The menu reads the screen's cached state, kept in step with saves.
            books.set_book_state("0".into(), state);
            books.open_menu("0".into(), Point::new(600, 600), &t);
            let menu = &books.menu().unwrap();
            assert_eq!(menu.items.iter().any(|(_, label)| label == "Remove from Home"), can_remove);
            assert_eq!(menu.items.iter().any(|(_, label)| label == "Mark did not finish"), can_dnf);
            assert_eq!(menu.items.len(), expected_len + 1);
            tap_menu_action(&mut books, "Delete…", cx);
            assert!(books.confirm().is_some(), "the last row always asks to delete");
            assert_eq!(store.book("0").hidden_from_continue, hidden);
            books.overlay = None;
        }
        let state = BookState { position: crate::document::Position("saved-position".into()), ..Default::default() };
        store.save_book("0", &state).unwrap();
        books.set_book_state("0".into(), state);
        books.open_menu("0".into(), Point::new(600, 600), &t);
        tap_menu_action(&mut books, "Remove from Home", cx);
        assert!(store.book("0").hidden_from_continue);
        assert!(books.confirm().is_none());
        // Marking did not finish persists and clears on Mark unfinished.
        let state = BookState { position: crate::document::Position("saved-position".into()), ..Default::default() };
        store.save_book("0", &state).unwrap();
        books.set_book_state("0".into(), state);
        books.open_menu("0".into(), Point::new(600, 600), &t);
        tap_menu_action(&mut books, "Mark did not finish", cx);
        assert!(store.book("0").did_not_finish && !store.book("0").finished);
        books.open_menu("0".into(), Point::new(600, 600), &t);
        tap_menu_action(&mut books, "Mark unfinished", cx);
        assert!(!store.book("0").did_not_finish && !store.book("0").finished);
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn delete_asks_first_then_removes_file_state_index_and_cover() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("delete")?;
    // The book lives in a library folder with its real stamp and a ready
    // cover under its real key, so the library worker's startup pass
    // finds nothing to change. Otherwise, if that pass finished before
    // the test, the book would be unavailable and gone from the view.
    let library = root.join("Library");
    std::fs::create_dir_all(&library)?;
    let mut settings = store.settings();
    settings.library_folders.get_or_insert_default().push(library.clone());
    store.save_settings(&settings)?;
    let file = library.join("doomed.epub");
    std::fs::write(&file, b"not really an epub")?;
    let mut index = store.library();
    index.books[0].path = file.clone();
    index.books[0].stamp = library::worker::stamp(&std::fs::metadata(&file)?)?;
    let cover = library::covers::key(&index.books[0], crate::gfx::ColorMode::Gray8, false);
    index.books[0].cover = Cover::Ready(cover.clone());
    store.save_library(&index)?;
    std::fs::create_dir_all(store.cover_path("x").parent().unwrap())?;
    std::fs::write(crate::library::covers::in_shard(store.cover_path(&cover)), b"png")?;
    std::fs::write(crate::library::covers::in_shard(store.small_cover_path(&cover)), b"png")?;
    store.save_book("0", &BookState { progress: 1234, ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books_live(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.navigation.folder = Some(library.clone());
    books.refresh(&t);
    with_cx(&t, screen, |cx| {
        assert!(books.books.iter().any(|b| b.id == "0"));
        // Cancel keeps everything.
        books.open_menu("0".into(), Point::new(600, 600), &t);
        tap_menu_action(&mut books, "Delete…", cx);
        books.run_pending_work(cx);
        wait_deleting(&mut books, cx);
        assert!(books.confirm().is_some());
        let cancel = books.confirm().unwrap().cancel.rect().center();
        tap(&mut books, cancel, cx);
        assert!(books.confirm().is_none() && file.exists());
        // Delete removes the file and reading state, and the view updates at once.
        books.open_menu("0".into(), Point::new(600, 600), &t);
        tap_menu_action(&mut books, "Delete…", cx);
        books.run_pending_work(cx);
        wait_deleting(&mut books, cx);
        let delete = books.confirm().unwrap().delete.rect().center();
        tap(&mut books, delete, cx);
        books.run_pending_work(cx);
        wait_deleting(&mut books, cx);
        assert!(books.confirm().is_none());
        assert!(!file.exists());
        assert_eq!(store.book("0").progress, 0);
        assert!(!books.books.iter().any(|b| b.id == "0"));
        assert!(!books.index.books.iter().any(|b| b.id == "0"));
        // An index published before the worker dropped the book doesn't bring it back.
        books.pending = Some(Snapshot { index: index.clone(), ..Default::default() });
        books.apply_pending(cx);
        assert!(!books.books.iter().any(|b| b.id == "0"));
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while store.library().books.iter().any(|b| b.path == file)
        || store.cover_path(&cover).exists()
        || store.small_cover_path(&cover).exists()
    {
        assert!(std::time::Instant::now() < deadline, "the library worker drops the deleted book");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn folder_name_errors_root_menu_and_stale_publications() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("folder-actions")?;
    let library = root.join("library");
    std::fs::create_dir_all(&library)?;
    let mut settings = store.settings();
    settings.library_folders = Some(vec![library.clone()]);
    store.save_settings(&settings)?;
    store.save_library(&LibraryIndex { empty_folders: vec![library.clone()], ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books_live(&t, screen, Rc::new(Worker::stub()), store.clone());
    wait_while(&mut books, &t, screen, |b| b.scanning || b.working);
    with_cx(&t, screen, |cx| {
        books.navigate(Some(library.clone()), cx);
        books.open_folder_menu(library.clone(), Point::new(200, 600), &t);
        let rect = books.menu().unwrap().rect();
        let rename = Point::new(rect.center().x, rect.y + t.mm(1.0) + 7 * t.row + t.row / 2);
        tap(&mut books, rename, cx);
        assert!(books.menu().is_some() && books.name_sheet().is_none(), "root rename is disabled");
        let delete = Point::new(rename.x, rename.y + t.row);
        tap(&mut books, delete, cx);
        assert!(books.menu().is_some() && books.confirm().is_none(), "root delete is disabled");
        books.overlay = None;
        // A folder that only contains a library folder lies outside every
        // root: nothing there could be created and ever shown.
        let parent = root.clone();
        assert!(!books.folder_creatable(&parent) && books.folder_creatable(&library));
        books.open_folder_menu(parent.clone(), Point::new(200, 600), &t);
        let rect = books.menu().unwrap().rect();
        let new_row = Point::new(rect.center().x, rect.y + t.mm(1.0) + 6 * t.row + t.row / 2);
        tap(&mut books, new_row, cx);
        assert!(books.menu().is_some() && books.name_sheet().is_none(), "New folder is disabled above a root");
        books.overlay = None;
        books.start_name(NameOperation::Create(parent.clone()), &t);
        books.on_text_input(&TextInput::Insert("Lost".into()), cx);
        books.on_text_input(&TextInput::Submit, cx);
        wait_deleting(&mut books, cx);
        assert!(!parent.join("Lost").exists());
        books.overlay = None;
        books.start_name(NameOperation::Create(books.navigation.folder.clone().unwrap()), cx.theme);
        for invalid in ["", "   ", ".hidden", "a/b", "a:b", "data.SDR", &"a".repeat(256)] {
            books.on_text_input(&TextInput::Clear, cx);
            books.on_text_input(&TextInput::Insert(invalid.into()), cx);
            assert!(!books.name_sheet().unwrap().submit.enabled, "{invalid}");
            // Both the input route and direct action owner reject before enqueue.
            books.on_text_input(&TextInput::Submit, cx);
            books.submit_name(cx);
            assert!(!books.name_sheet().unwrap().working);
            assert!(!books.working);
            assert_eq!(std::fs::read_dir(&library).unwrap().count(), 0);
        }
        books.on_text_input(&TextInput::Clear, cx);
        books.on_text_input(&TextInput::Insert("Old".into()), cx);
        books.on_text_input(&TextInput::Submit, cx);
        wait_deleting(&mut books, cx);
        assert!(books.name_sheet().is_none());
        let old = library.join("Old");
        assert!(books.collections.folders.contains_key(&old), "new zero-book folder stays out of the main collection");
        let before = books.index.clone();
        books.navigate(Some(old.clone()), cx);
        books.start_name(NameOperation::Rename(old.clone()), &t);
        books.on_text_input(&TextInput::Clear, cx);
        assert!(!books.name_sheet().unwrap().submit.enabled);
        books.on_text_input(&TextInput::Submit, cx);
        books.submit_name(cx);
        assert!(old.exists() && !books.name_sheet().unwrap().working);
        books.on_text_input(&TextInput::Insert("New".into()), cx);
        assert!(books.name_sheet().unwrap().submit.enabled);
        books.on_text_input(&TextInput::Submit, cx);
        wait_deleting(&mut books, cx);
        let new = library.join("New");
        assert!(new.exists() && !old.exists());
        assert_eq!(books.navigation.folder, Some(new.clone()));
        books.pending = Some(Snapshot { index: before, ..Default::default() });
        books.apply_pending(cx);
        assert!(books.index.empty_folders.contains(&new));
        assert!(!books.index.empty_folders.contains(&old));
        let revision = books.index_revision;
        let acknowledged = books.index.clone();
        books.pending = Some(Snapshot { index: acknowledged, revision, ..Default::default() });
        books.apply_pending(cx);
        assert_eq!(books.navigation.folder, Some(new.clone()));
        // Submitting the unchanged name closes the sheet and queues nothing.
        let queued = books.changes.len();
        books.start_name(NameOperation::Rename(new.clone()), &t);
        books.on_text_input(&TextInput::Submit, cx);
        wait_deleting(&mut books, cx);
        assert!(books.name_sheet().is_none() && books.changes.len() == queued);
        // Reuse Old after rename. An acknowledged snapshot must keep it.
        books.start_name(NameOperation::Create(library.clone()), &t);
        books.on_text_input(&TextInput::Insert("Old".into()), cx);
        books.on_text_input(&TextInput::Submit, cx);
        wait_deleting(&mut books, cx);
        let revision = books.index_revision;
        books.pending = Some(Snapshot { index: books.index.clone(), revision, ..Default::default() });
        books.apply_pending(cx);
        assert!(books.index.empty_folders.contains(&old));
        books.ask_delete_folder(new.clone(), cx);
        assert!(books.confirm().unwrap().working && new.exists());
        books.run_pending_work(cx);
        assert!(!books.has_pending_work() && new.exists(), "counting does not delete or redispatch");
        wait_deleting(&mut books, cx);
        assert!(!books.confirm().unwrap().working && new.exists());
        let cancel = books.confirm().unwrap().cancel.rect().center();
        tap(&mut books, cancel, cx);
        assert!(new.exists());
        books.ask_delete_folder(new.clone(), cx);
        books.run_pending_work(cx);
        wait_deleting(&mut books, cx);
        let delete = books.confirm().unwrap().delete.rect().center();
        tap(&mut books, delete, cx);
        assert!(books.has_pending_work() && new.exists(), "a folder tree deletes after its progress frame");
        books.run_pending_work(cx);
        // The worker may already be deleting, so the folder can be gone here.
        assert!(!books.has_pending_work());
        assert!(books.confirm().is_some_and(|c| c.working), "progress sheet stays open while deleting");
        books.run_pending_work(cx);
        assert_eq!(books.pending_deletes.len(), 1, "a confirmed delete dispatches only once");
        wait_deleting(&mut books, cx);
        assert!(books.confirm().is_none());
        assert!(!new.exists());
        assert_eq!(books.navigation.folder, Some(library.clone()));
        assert!(books.collections.folders.contains_key(&old), "new zero-book folder stays out of the main collection");
        // Once the index and a worker Home both carry the edits, drop them.
        let latest = books.index_revision;
        books.changes = vec![(latest, PathChange::AddEmpty(old.clone()))];
        books.worker_home_revision = latest - 1;
        books.pending = Some(Snapshot { index: books.index.clone(), revision: latest, ..Default::default() });
        books.apply_pending(cx);
        assert_eq!(books.changes.iter().map(|(r, _)| *r).collect::<Vec<_>>(), [latest]);
        books.worker_home_revision = latest;
        books.prune_changes();
        assert!(books.changes.is_empty());
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn deleting_the_last_book_keeps_its_empty_folder() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("last-book")?;
    let folder = root.join("Only");
    std::fs::create_dir_all(&folder)?;
    let path = folder.join("book.epub");
    std::fs::write(&path, b"book")?;
    // KOReader's sidecar would otherwise keep the folder non-empty.
    std::fs::create_dir(folder.join("book.sdr"))?;
    std::fs::write(folder.join("book.sdr/metadata.epub.lua"), b"progress")?;
    let mut b = book(0);
    b.path = path;
    store.save_library(&LibraryIndex { books: vec![b], ..Default::default() })?;
    let mut settings = store.settings();
    settings.library_folders = Some(vec![root.clone()]);
    store.save_settings(&settings)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
    with_cx(&t, screen, |cx| {
        books.navigate(Some(folder.clone()), cx);
        books.delete("0", cx);
        assert!(!folder.join("book.sdr").exists(), "the sidecar goes with its book");
        assert_eq!(books.navigation.folder, Some(folder.clone()));
        assert_eq!(books.collections.folders[&folder].count, 0);
        assert!(books.index.empty_folders.contains(&folder));
        assert!(books.books.is_empty());
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn home_delete_before_browsing_defers_the_index_and_replays_on_load() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("home-delete")?;
    let book = store.library().books.into_iter().find(|b| b.id == "20").unwrap();
    store.select_home_book(&book);
    store.save_book(&book.id, &BookState { last_opened: 7, progress: 1000, ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store.clone(), Some(LibraryWorker::stub()));
    let on_home = |books: &Books| books.home.books.iter().any(|e| e.book.id == book.id);
    with_cx(&t, screen, |cx| {
        assert!(on_home(&books));
        books.delete(&book.id, cx);
        assert!(!books.browsing_ready && books.index.books.is_empty(), "Home deletes don't load the index");
        assert!(!on_home(&books));
        // The stubbed library worker never saves, like one that hasn't caught up.
        assert!(store.library().books.iter().any(|b| b.id == book.id));
        books.reload_home();
        books.apply_pending(cx);
        assert!(!on_home(&books), "a saved summary predating the delete is patched");
        // The worker catches up: its saved summary has the delete, counted once.
        let mut index = store.library();
        index.books.retain(|b| b.id != book.id);
        let caught_up = store.rebuild_home_summary(&index).unwrap();
        books.library.post_home(caught_up.clone(), books.changes.last().unwrap().0);
        books.reload_home();
        assert!(books.library.take_home().is_none(), "the older summary is dropped");
        books.apply_pending(cx);
        assert_eq!(books.home.library_books, caught_up.library_books, "the delete isn't replayed");
        books.prepare_browsing();
        assert!(books.browsing_ready);
        assert!(!books.index.books.iter().any(|b| b.id == book.id));
        assert_eq!(books.index.books.len(), 21);
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn delete_messages_and_folder_subtitles_name_what_is_inside() {
    let folder = |books, folders, other_files| {
        folder_delete_message("Tolkien", &files::Contents { books, folders, other_files })
    };
    let selection = |books, folders, other_files, has_folders| {
        selection::selection_delete_message(&files::Contents { books, folders, other_files }, has_folders)
    };
    for (message, expected) in [
        (folder(0, 0, 0), "“Tolkien” and everything in it will be removed from this device: 0 physical folders."),
        (folder(0, 1, 0), "“Tolkien” and everything in it will be removed from this device: 1 physical folder."),
        (folder(0, 3, 0), "“Tolkien” and everything in it will be removed from this device: 3 physical folders."),
        (
            folder(1, 0, 0),
            "“Tolkien” and everything in it will be removed from this device: 1 book and its reading progress, 0 physical folders.",
        ),
        (
            folder(12, 2, 3),
            "“Tolkien” and everything in it will be removed from this device: \
                 12 books and their reading progress, 3 other files, 2 physical folders.",
        ),
        (
            folder(0, 1, 1),
            "“Tolkien” and everything in it will be removed from this device: 1 other file, 1 physical folder.",
        ),
        (selection(1, 0, 0, false), "1 book and its reading progress will be removed from this device."),
        (selection(3, 0, 0, false), "3 books and their reading progress will be removed from this device."),
        (
            selection(0, 2, 0, true),
            "The selection and everything in its folders will be removed from this device: 2 folders.",
        ),
        (
            selection(1, 1, 3, true),
            "The selection and everything in its folders will be removed from this device: \
                 1 book and its reading progress, 1 folder, 3 other files.",
        ),
    ] {
        assert_eq!(message, expected);
    }
    let mut folder = collections::Folder::default();
    assert_eq!(folder_subtitle(&folder), "No books", "a library folder may hold other files");
    folder.parent = Some("/books".into());
    assert_eq!(folder_subtitle(&folder), "Empty");
    folder.children.insert("/books/Tolkien/nested".into());
    assert_eq!(folder_subtitle(&folder), "1 folder");
    folder.count = 2;
    assert_eq!(folder_subtitle(&folder), "2 books");
}

#[test]
fn details_paginate_long_unicode_paths_and_flash_page_changes_only_in_light() {
    let theme = Theme::for_dpi(167);
    let mut text = crate::gfx::TextRenderer::new();
    let content = format!("Title\n\nAuthor\n\nFile: {}", "Папка 世界 / ".repeat(300));
    let area = Rect::new(0, 0, 400, 500);
    let pages = detail_pages(&mut text, &content, theme.body, area);
    assert!(pages.len() > 1);
    assert_eq!(pages.concat(), content);
    for page in &pages {
        assert!(text.measure(page, theme.body, Some(area.w as f32)).1 <= area.h as f32);
    }
    // Paging the sheet flashes it in light mode; dark text on black doesn't
    // need the white flash.
    let screen = Rect::new(0, 0, 600, 800);
    for (dark, mode) in [(false, RefreshMode::Full), (true, RefreshMode::Ui)] {
        let mut details = Details::from_text(&theme, screen, "Details", content.clone());
        details.pager.set(0, pages.len());
        let mut forced = Vec::new();
        let swipe = Gesture::Swipe {
            dir: crate::ui::gesture::Direction::Left,
            from: Point::new(500, 600),
            to: Point::new(100, 600),
        };
        let mut cx = EventCx {
            theme: &theme,
            screen,
            now: std::time::Instant::now(),
            battery: None,
            dark,
            toast: &mut None,
            forced: &mut forced,
            needs_redraw: &mut false,
            swipe: &mut None,
        };
        assert!(!details.on_gesture(&Gesture::Down(Point::new(500, 600)), &mut cx));
        let closed = details.on_gesture(&swipe, &mut cx);
        assert!(!closed);
        assert_eq!(details.pager.page, 1);
        assert_eq!(forced, [crate::platform::Update { rect: details.sheet.rect(), mode }], "dark: {dark}");
    }
}

#[test]
fn synopsis_html_keeps_markup_and_plain_paragraphs() {
    assert_eq!(synopsis_html("<p>A <i>saga</i>.</p>"), "<p>A <i>saga</i>.</p>");
    assert_eq!(
        synopsis_html("One & two\nlines.\r\n\r\n  Next 1 < 2.\n\n\n"),
        "<p>One &amp; two<br>lines.</p><p>Next 1 &lt; 2.</p>"
    );
    let blocks = crate::dictionary::html_blocks(&synopsis_html("First.\n\nSecond."));
    let texts: Vec<_> = blocks.iter().filter(|b| !b.text.is_empty()).map(|b| b.text.as_str()).collect();
    assert_eq!(texts, ["First.", "Second."]);
}

#[test]
fn synopsis_shows_from_the_menu_only_for_books_that_have_one() -> anyhow::Result<()> {
    let root = temp_root("library-synopsis");
    std::fs::create_dir_all(root.join("books-folder"))?;
    let store = Store::at(root.join("state"));
    let mut settings = store.settings();
    settings.library_folder = Some(root.join("books-folder"));
    store.save_settings(&settings)?;
    let with = root.join("books-folder/0.epub");
    crate::library::epub::tests::fixture(
        &with,
        r#"<package><metadata><title>T</title><description>&lt;p&gt;A &lt;i&gt;sweeping&lt;/i&gt; saga.&lt;/p&gt;</description></metadata></package>"#,
        &[],
    )?;
    let md_with = root.join("books-folder/2.md");
    std::fs::write(&md_with, "---\ntitle: Field Notes\ndescription: Plain Markdown synopsis.\n---\n\nBody\n")?;
    let mut shelf: Vec<_> = (0..2)
        .map(|i| {
            let mut b = book(i);
            b.path = root.join(format!("books-folder/{i}.epub"));
            b.metadata.synopsis = Some(i == 0);
            b
        })
        .collect();
    let mut md_book = book(2);
    md_book.path = md_with;
    md_book.metadata = library::read_metadata(&md_book.path)?;
    shelf.push(md_book);
    store.save_library(&LibraryIndex { books: shelf, ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store);
    books.pager.page = 1;
    books.refresh(&t);
    let labels =
        |books: &Books| -> Vec<String> { books.menu().unwrap().items.iter().map(|(_, l)| l.clone()).collect() };
    books.open_menu("1".into(), Point::new(600, 800), &t);
    assert!(!labels(&books).iter().any(|l| l == "Synopsis"));
    books.open_menu("0".into(), Point::new(600, 800), &t);
    let items = labels(&books);
    assert_eq!(items[..4], ["Open", "Details", "Synopsis", "Mark finished"]);
    let tap = |books: &mut Books, cx: &mut EventCx, label: &str| tap_menu_action(books, label, cx);
    with_cx(&t, screen, |cx| {
        tap(&mut books, cx, "Synopsis");
        let sheet = books.synopsis().expect("the synopsis opens");
        let crate::gfx::StyledBlock::Paragraph(heading) = &sheet.text.blocks()[0] else { panic!() };
        assert_eq!(heading.text, "Title 0");
        let crate::gfx::StyledBlock::Paragraph(p) = &sheet.text.blocks()[2] else { panic!() };
        assert_eq!(p.text, "A sweeping saga.");
        assert!(
            p.spans
                .iter()
                .any(|s| &p.text[s.bytes.clone()] == "sweeping" && s.style.contains(crate::gfx::SpanStyle::ITALIC))
        );
        let outside =
            Point::new(screen.right() - (screen.w as f32 / 360. * 24.) as i32, (screen.h as f32 / 480. * 22.) as i32);
        books.on_gesture(Gesture::Down(outside), cx);
        books.on_gesture(Gesture::Tap(outside), cx);
        assert!(books.synopsis().is_none());
        // The items after it still do what they say.
        books.open_menu("0".into(), Point::new(600, 800), &t);
        tap(&mut books, cx, "Mark finished");
        // Markdown synopsis dispatches through library::read_synopsis.
        books.open_menu("2".into(), Point::new(600, 800), &t);
        tap(&mut books, cx, "Synopsis");
        let sheet = books.synopsis().expect("markdown synopsis opens");
        let crate::gfx::StyledBlock::Paragraph(heading) = &sheet.text.blocks()[0] else { panic!() };
        assert_eq!(heading.text, "Field Notes");
        let crate::gfx::StyledBlock::Paragraph(p) = &sheet.text.blocks()[2] else { panic!() };
        assert_eq!(p.text, "Plain Markdown synopsis.");
    });
    assert!(books.store.book("0").finished);
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

// These two status fixtures exercise physical admission as well as the
// existing UI. Materialize their virtual rows inside this test's own root.
fn physical_status_fixture(store: &Store, root: &std::path::Path) -> anyhow::Result<()> {
    let base = root.join("sources");
    let mut index = store.library();
    for book in &mut index.books {
        book.path = base.join(book.path.strip_prefix("/")?);
        std::fs::create_dir_all(book.path.parent().unwrap())?;
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library3.epub"),
            &book.path,
        )?;
        book.stamp = crate::library::worker::stamp(&std::fs::metadata(&book.path)?)?;
        book.fingerprint = crate::library::worker::fingerprint_for_test(&book.path)?;
    }
    store.save_library(&index)?;
    store.save_library_folders(
        store.library_folders().iter().map(|root| base.join(root.strip_prefix("/").unwrap())).collect(),
    )
}

#[test]
fn status_waits_for_states_then_follows_marking_finished() -> anyhow::Result<()> {
    // 36 books: more states than are read on the UI thread.
    let (store, root) = warm_fixture("status", 0)?;
    physical_status_fixture(&store, &root)?;
    let reading = BookState { position: crate::document::Position("p".into()), last_opened: 5, ..Default::default() };
    store.save_book("0", &reading)?;
    store.save_book("1", &BookState { finished: true, ..reading })?;
    store.rebuild_home_summary(&store.library())?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books_live(&t, screen, Rc::new(Worker::stub()), store);
    wait_while(&mut books, &t, screen, |b| b.scanning);
    let shown = |b: &Books| b.tiles.iter().map(|t| (t.name.clone(), t.books.len())).collect::<Vec<_>>();
    with_cx(&t, screen, |cx| books.set_browse(Browse::Status, cx));
    assert!(books.status_waiting() && books.tiles.is_empty());
    assert_eq!(books.groups_empty_message(), "Loading reading states…");
    wait_while(&mut books, &t, screen, |b| b.status_waiting());
    assert_eq!(shown(&books), [("Reading".into(), 1), ("Unread".into(), 34), ("Finished".into(), 1)]);

    with_cx(&t, screen, |cx| {
        books.open_group(Some("reading".into()), None, cx);
        assert_eq!(books.books.iter().map(|b| b.id.as_str()).collect::<Vec<_>>(), ["0"]);
        // Marked finished off-thread, the book moves and its emptied group goes.
        books.mark_books("Reading", &["0".into()], true);
        wait_marking(&mut books, cx);
    });
    assert!(books.is_top_level());
    assert_eq!(shown(&books), [("Unread".into(), 34), ("Finished".into(), 2)]);
    // Returning to Home clears group tiles so Recent books aren't displaced by them.
    with_cx(&t, screen, |cx| books.open_home(cx));
    assert!(books.is_home() && books.tiles.is_empty() && books.tile(0).is_none());
    assert!(!books.books.is_empty());
    assert_eq!(books.grid_book(0).map(|b| b.id.as_str()), Some(books.books[0].id.as_str()));
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn book_details_show_reading_stats_once_recorded() {
    use crate::reader::speed::ReadingSpeed;
    let established = ReadingSpeed { chars_per_sec: 20.0, samples: 40 };
    assert_eq!(reading_stats(&BookState::default()), None, "nothing read");
    let young = BookState { reading_speed: Some(ReadingSpeed { samples: 1, ..established }), ..Default::default() };
    assert_eq!(reading_stats(&young), None, "a speed not yet established");
    // Speed only: the pace falls back to it.
    let speed = BookState { reading_speed: Some(established), ..Default::default() };
    assert_eq!(reading_stats(&speed).as_deref(), Some("Reading stats\nReading pace: 240 words/min"));
    // Recorded time: the pace comes from timed turns, not the estimate.
    let stats = crate::stats::BookStats {
        read_secs: 6 * 3600 + 12 * 60,
        read_pages: 248,
        read_chars: 250 * 60 * 5,
        timed_secs: 3600,
        days_read: 8,
        first_read: 1_795_000_000,
        ..Default::default()
    };
    let read = BookState { stats: Some(stats.clone()), ..speed.clone() };
    let first = crate::clock::LocalDateTime::at(1_795_000_000).unwrap().date();
    let text = reading_stats(&read).unwrap();
    // The day it was recorded on, after travel to another zone.
    let recorded = crate::stats::BookStats { first_read_day: "2026-11-17".into(), ..stats };
    let travelled = reading_stats(&BookState { stats: Some(recorded), ..speed }).unwrap();
    assert!(travelled.ends_with("First read: 17 Nov 2026"), "{travelled}");
    assert_eq!(
        text,
        format!(
            "Reading stats\nTime read: 6 h 12 min\nReading pace: 250 words/min\nPages read: 248\nDays read: 8\nFirst read: {first}"
        )
    );
    let book = crate::library::selection_tests::book(0);
    let t = Theme::for_dpi(300);
    let details = Details::new(&t, Rect::new(0, 0, 1272, 1696), &book, &read);
    assert!(details.content.ends_with(&format!("\n\n{text}")), "{}", details.content);
}

#[test]
fn status_text_names_new_progress_finished_and_rereading() {
    let reading = BookState { position: crate::document::Position("p".into()), progress: 3456, ..Default::default() };
    assert_eq!(status(&BookState::default()), "New");
    assert_eq!(status(&reading), "34%");
    let finished = BookState { finished: true, ..reading };
    assert_eq!(status(&finished), "Finished", "no date for books marked before dates were kept");
    let rereading = BookState { rereading: true, ..finished.clone() };
    assert_eq!(status(&rereading), "Finished · re-reading 34%");
    let at = crate::clock::LocalDateTime::at(1_795_000_000).unwrap().date();
    assert_eq!(
        status(&BookState { status_at: 1_795_000_000, ..rereading }),
        format!("Finished · {at} · re-reading 34%")
    );
    let dnf = BookState { did_not_finish: true, finished: false, rereading: false, ..finished };
    assert_eq!(status(&dnf), "Did not finish · 34%");
    assert_eq!(status(&BookState { status_at: 1_795_000_000, ..dnf }), format!("Did not finish · {at} · 34%"));
    assert_eq!(status(&BookState { did_not_finish: true, ..Default::default() }), "Did not finish");
}

#[test]
fn large_folder_menus_leave_state_reads_to_the_worker() -> anyhow::Result<()> {
    let (store, root) = warm_fixture("menu-states", 40)?;
    let index = store.library();
    let ids_in = |folder: &std::path::Path| {
        index.books.iter().filter(|b| b.path.starts_with(folder)).map(|b| b.id.clone()).collect::<Vec<_>>()
    };
    let folder = PathBuf::from("/books/F0");
    let small_folder = PathBuf::from("/books/F1");
    let large = ids_in(&folder);
    let small = ids_in(&small_folder);
    assert!(large.len() > LISTED_STATES && small.len() <= LISTED_STATES);
    for id in &large {
        store.save_book(id, &BookState { finished: true, ..Default::default() })?;
    }
    store.save_book("4", &BookState { finished: true, ..Default::default() })?;
    // A saved record outside both folders reveals a whole-library listing.
    store.save_book("8", &BookState { finished: true, ..Default::default() })?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books_live(&t, screen, Rc::new(Worker::stub()), store.clone());
    wait_while(&mut books, &t, screen, |b| b.scanning);
    let label = |books: &Books| books.menu().unwrap().items[3].1.clone();
    assert!(books.states.is_empty());

    let warm_seq = books.warm_seq;
    books.open_folder_menu(small_folder, Point::new(200, 600), &t);
    assert_eq!(label(&books), "Mark all finished");
    assert_eq!(books.warm_seq, warm_seq);
    assert!(books.states_seq.is_none() && !books.states_loaded);
    assert_eq!(books.states.len(), small.len());
    assert!(small.iter().all(|id| books.states.contains_key(id)));
    assert!(!books.states.contains_key("8"));

    books.overlay = None;
    books.open_folder_menu(folder.clone(), Point::new(200, 600), &t);
    assert_eq!(label(&books), "Mark all finished", "provisional until the worker's states land");
    assert!(books.warm_seq > warm_seq);
    assert_eq!(books.states_seq, Some(books.warm_seq));
    assert!(!books.states_loaded);
    assert_eq!(books.states.len(), small.len(), "a large folder's records are not read on the UI thread");
    assert!(!books.relabel_mark_all());

    // The live worker handles the state-only request even though the current
    // folder (/books) has no direct books, completing the library cache.
    let warm = wait_warm(&mut books);
    assert!(warm.states_complete);
    books.apply_warm(warm, &t);
    assert!(books.states_loaded && books.states.contains_key("8"));
    assert!(books.relabel_mark_all(), "the open menu is corrected when the states land");
    assert_eq!(label(&books), "Mark all unfinished");
    assert!(!books.relabel_mark_all());
    books.open_folder_menu(folder, Point::new(200, 600), &t);
    assert_eq!(label(&books), "Mark all unfinished");

    // An incomplete state reply must clear `states_seq` so later requests aren't wedged.
    books.states_loaded = false;
    books.states_seq = Some(books.warm_seq);
    books.apply_warm(
        WarmResult {
            seq: books.warm_seq,
            page: 0,
            total_items: 0,
            tiles: Vec::new(),
            states: Some(HashMap::new()),
            states_complete: false,
            opened_ranks: None,
            reads: 0,
            listed: false,
            elapsed: std::time::Duration::ZERO,
        },
        &t,
    );
    assert!(books.states_seq.is_none());
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn finishing_and_unfinishing_books_and_folders() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("mark-finished")?;
    physical_status_fixture(&store, &root)?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books_live(&t, screen, Rc::new(Worker::stub()), store.clone());
    wait_while(&mut books, &t, screen, |b| b.scanning);
    let nested = root.join("sources/books/Fiction/Nested");
    let ids = books.folder_book_ids(&nested);
    assert_eq!(ids.len(), 20);
    let label = |books: &Books| books.menu().unwrap().items[3].1.clone();
    with_cx(&t, screen, |cx| {
        // A partly finished folder offers "Mark all finished"; the book menu follows each book.
        books.mark_book(&ids[0], true, cx);
        assert!(!books.pending_marks.is_empty(), "the content check belongs to the Library worker");
        assert!(books.on_quit().is_err(), "Exit must wait for single status acknowledgement");
        wait_marking(&mut books, cx);
        assert!(store.book(&ids[0]).finished && books.is_finished(&ids[0]));
        assert!(store.book(&ids[0]).status_at > 0, "Mark finished dates the book");
        assert!(status(&store.book(&ids[0])).starts_with("Finished · "), "Details shows the date");
        assert!(crate::stats::store::read_books(&store.root()).books[&ids[0]].finished, "and the statistics");
        books.open_menu(ids[0].clone(), Point::new(200, 600), &t);
        assert_eq!(books.menu().unwrap().items[2].1, "Mark unfinished");
        books.open_menu(ids[1].clone(), Point::new(200, 600), &t);
        assert_eq!(books.menu().unwrap().items[2].1, "Mark finished");
        books.open_folder_menu(nested.clone(), Point::new(200, 600), &t);
        assert_eq!(label(&books), "Mark all finished");
        books.overlay = None;
        // Marking the folder finishes every book in it and its subfolders, and nothing else.
        books.ask_mark_folder(root.join("sources/books/Fiction"), true, cx);
        let confirm = books.confirm().expect("the confirmation is open");
        let accept = confirm.delete.rect().center();
        let cancel = confirm.cancel.rect().center();
        tap(&mut books, accept, cx);
        assert!(books.has_pending_work() && books.confirm().unwrap().working);
        cx.toast.take();
        let reads = crate::store::book_edit_reads();
        books.run_pending_work(cx);
        assert!(!books.has_pending_work());
        assert!(!books.pending_marks.is_empty(), "the confirmed batch is pending its worker reply");
        assert!(books.on_quit().is_err(), "Exit must wait for batch acknowledgement");
        assert!(books.confirm().is_some_and(|c| c.working), "progress sheet stays open while marking");
        tap(&mut books, cancel, cx);
        assert!(books.confirm().is_some(), "the sheet ignores touches while marking");
        assert!(cx.toast.is_none(), "dispatch does not report completion early");
        assert_eq!(crate::store::book_edit_reads(), reads, "dispatch performs no record reads on the UI thread");
        wait_marking(&mut books, cx);
        assert!(books.confirm().is_none(), "the progress sheet closes once the reply lands");
        assert_eq!(cx.toast.as_ref().map(|t| t.text.as_str()), Some("Marked 19 books in “Fiction” finished"));
        assert!(books.folder_book_ids(&root.join("sources/books/Fiction")).iter().all(|id| store.book(id).finished));
        assert!(!store.book("20").finished, "a book outside the folder is untouched");
        assert!(ids.iter().all(|id| store.book(id).status_at > 0), "Mark all finished dates every book");
        let named = crate::stats::store::read_books(&store.root());
        assert!(
            ids[1..].iter().all(|id| named.books.get(id).is_some_and(|b| !b.title.is_empty())),
            "statistics name subfolders' books"
        );
        books.open_folder_menu(nested.clone(), Point::new(200, 600), &t);
        assert_eq!(label(&books), "Mark all unfinished");
        books.overlay = None;
        // Unmarking one book turns the folder back to "Mark all finished"; positions stay.
        let before = store.book(&ids[3]).position.clone();
        store.save_book(&ids[3], &BookState { status_at: 1, rereading: true, ..store.book(&ids[3]) }).unwrap();
        books.mark_book(&ids[3], false, cx);
        assert!(!books.pending_marks.is_empty(), "the content check belongs to the Library worker");
        assert!(books.on_quit().is_err(), "Exit must wait for single status acknowledgement");
        wait_marking(&mut books, cx);
        let unmarked = store.book(&ids[3]);
        assert!(!unmarked.finished && !unmarked.rereading && unmarked.status_at > 1);
        assert_eq!(store.book(&ids[3]).position, before);
        books.open_folder_menu(nested.clone(), Point::new(200, 600), &t);
        assert_eq!(label(&books), "Mark all finished");
        books.overlay = None;
        books.mark_books("Nested", &ids, false);
        wait_marking(&mut books, cx);
        assert_eq!(
            cx.toast.as_ref().map(|t| t.text.as_str()),
            Some("Marked 19 books in “Nested” unfinished. Reading history kept.")
        );
        assert!(ids.iter().all(|id| !store.book(id).finished));

        // A record that can't be read stops the batch, but the earlier durable
        // change is still absorbed and the existing partial-error toast shown.
        let blocked = store.root().join("books").join(format!("{}.json", ids[1]));
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        books.mark_books("Nested", &ids, true);
        wait_marking(&mut books, cx);
        let report = &books.details().expect("retained failure report").content;
        assert!(report.starts_with("Couldn't save book status: "), "{report}");
        assert!(report.contains(". 1 book marked."), "{report}");
        assert!(books.owns_save_recovery());
        assert!(store.book(&ids[0]).finished && books.is_finished(&ids[0]));
        assert!(ids[2..].iter().all(|id| !store.book(id).finished));
        assert!(!books.is_finished(&ids[1]), "the failed record keeps its last UI state");
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn pinning_books_respects_limit_and_status_rules() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("pinning")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    books.navigation.folder = Some("/books/Fiction/Nested".into());
    books.refresh(&t);
    with_cx(&t, screen, |cx| {
        // Pin four books from Library (including an unopened one).
        for id in ["0", "1", "2", "3"] {
            books.set_pinned(id, true, cx);
            assert!(store.book(id).pinned(), "book {id} should be pinned");
        }
        assert_eq!(books.pinned_count(), 4);
        // A fifth pin is rejected.
        books.set_pinned("4", true, cx);
        assert!(!store.book("4").pinned(), "5th pin must be blocked by the cap");
        // Marking finished keeps the pin.
        books.mark_book("1", true, cx);
        assert!(store.book("1").finished && store.book("1").pinned());
        // Marking did-not-finish clears the pin and frees a slot.
        books.mark_did_not_finish("2", cx);
        assert!(store.book("2").did_not_finish && store.book("2").pinned_at == 0);
        assert_eq!(books.pinned_count(), 3);
        // A did-not-finish book isn't offered a pin, and pinning it changes nothing.
        books.open_menu("2".into(), Point::new(600, 600), &t);
        assert!(!books.menu().unwrap().items.iter().any(|(_, l)| l.contains("Pin")));
        books.overlay = None;
        books.set_pinned("2", true, cx);
        assert!(store.book("2").did_not_finish && store.book("2").pinned_at == 0);
        books.set_pinned("4", true, cx);
        assert!(store.book("4").pinned());
        // Remove from Home clears the pin.
        books.hide_from_continue("3", cx);
        assert!(store.book("3").hidden_from_continue && store.book("3").pinned_at == 0);
        // Unpinning clears the pin and updates the menu label.
        books.open_menu("0".into(), Point::new(600, 600), &t);
        assert!(books.menu().unwrap().items.iter().any(|(_, l)| l == "Unpin from Home"));
        books.overlay = None;
        books.set_pinned("0", false, cx);
        assert!(!store.book("0").pinned());
        books.open_menu("0".into(), Point::new(600, 600), &t);
        assert!(books.menu().unwrap().items.iter().any(|(_, l)| l == "Pin to Home"));
        books.overlay = None;
        // With Recent books off a pin would show nowhere, so none is offered.
        books.home_recent_books = false;
        books.open_menu("0".into(), Point::new(600, 600), &t);
        assert!(!books.menu().unwrap().items.iter().any(|(_, l)| l == "Pin to Home"));
    });
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn full_book_details_keep_path_subtitle_and_reset_only_library_caller() -> anyhow::Result<()> {
    let (store, root) = collection_fixture("details-full-overflow")?;
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1236, 1648);
    let mut books = browsing_books(&t, screen, Rc::new(Worker::stub()), store.clone());
    let mut book = store.library().books[0].clone();
    book.path = format!("/books/{}/source.epub", "完整路徑/long-folder/".repeat(80)).into();
    book.metadata.title = "A complete standalone title that needs adaptive wrapping across several lines".into();
    book.metadata.subtitle =
        "An explicit subtitle with enough words to require more than two complete lines in the approved Details column"
            .into();
    book.metadata.authors.clear();
    let original = book.metadata.clone();
    let (mut canvas, mut text, mut icons) = renderers(1236, 1648);
    with_cx(&t, screen, |cx| {
        books.navigate(Some("/books/Fiction/Nested".into()), cx);
        books.go_to_page(1, cx);
    });
    books.overlay = Some(Overlay::Details(Details::new(&t, screen, &book, &BookState::default())));
    books.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    let receipt = books.details().unwrap().capture_book();
    assert!(receipt["pages"].as_u64().unwrap() > 1);
    let path: String = receipt["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|page| page.as_array().unwrap())
        .filter(|row| row[0] == "File path")
        .map(|row| row[1].as_str().unwrap())
        .collect();
    assert_eq!(path, book.path.to_string_lossy());
    assert_eq!(receipt["subtitle"], original.subtitle);
    assert_eq!(books.details().unwrap().book.as_ref().unwrap().book.metadata, original);
    let v = crate::ui::layout::ReferenceViewport::new(screen);
    with_cx(&t, screen, |cx| tap(&mut books, v.rect(314., 0., 44., 44.).center(), cx));
    assert!(books.details().is_none() && !books.is_home());
    assert_eq!(books.pager.page, 0);
    assert_eq!(books.navigation.folder.as_deref(), Some(std::path::Path::new("/books/Fiction/Nested")));
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn synopsis_shared_pagination_respects_axes_and_keeps_real_styled_text() {
    use crate::ui::gesture::Direction;
    let t = Theme::for_dpi(167);
    let screen = Rect::new(0, 0, 360, 480);
    let html = format!(
        "<p><i>Original synopsis fixture.</i> {}</p>",
        "The harbour lights changed as the tide turned. ".repeat(500)
    );
    let mut synopsis = Synopsis::new(&t, screen, &html, "Original synopsis fixture");
    let (mut canvas, mut text, mut icons) = renderers(360, 480);
    synopsis.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
    assert!(synopsis.text.pager.pages > 3);
    synopsis.swipe = crate::store::PaginationSwipe::Vertical;
    let from = synopsis.text.body().center();
    synopsis.on_gesture(&Gesture::Down(from));
    synopsis.on_gesture(&Gesture::Swipe { dir: Direction::Left, from, to: Point::new(0, from.y) });
    assert_eq!(synopsis.text.pager.page, 0);
    synopsis.on_gesture(&Gesture::Down(from));
    synopsis.on_gesture(&Gesture::Swipe { dir: Direction::Up, from, to: Point::new(from.x, 0) });
    assert_eq!(synopsis.text.pager.page, 1);
    for _ in 0..synopsis.text.pager.pages + 1 {
        synopsis.on_key(KeyAction::PageNext);
    }
    assert_eq!(synopsis.text.pager.page, synopsis.text.pager.pages - 1);
}

#[test]
fn independent_durable_failure_reports_wait_for_explicit_acknowledgement() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("data"));
    let t = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books =
        Books::with_library(&t, screen, Rc::new(Worker::stub()), store, Some(crate::library::worker::Worker::stub()));
    with_cx(&t, screen, |cx| {
        books.retain_failure_report("First failure", "One durable result".into(), cx);
        books.retain_failure_report("Second failure", "Independent durable result".into(), cx);
        assert!(books.owns_save_recovery());
        assert!(!books.can_relayout());
        assert!(books.on_text_input(&crate::platform::TextInput::Insert("unrelated".into()), cx));
        assert_eq!(books.failure_reports.len(), 1);
        assert_eq!(books.details().unwrap().content, "One durable result");
        books.handle_gesture(Gesture::Down(Point::new(1, 1)), cx);
        books.handle_gesture(Gesture::Tap(Point::new(1, 1)), cx);
        assert_eq!(books.details().unwrap().content, "One durable result");
        books.acknowledge_failure_report();
        assert_eq!(books.details().unwrap().content, "Independent durable result");
        books.acknowledge_failure_report();
        assert!(!books.owns_save_recovery());
        assert!(books.overlay.is_none());
    });
}

#[test]
fn a1_library_history_failure_preserves_saved_rows_and_exit_feedback() -> anyhow::Result<()> {
    use crate::library::worker::MarkFinishedResult;
    use crate::stats::store::HistoryOutcome;
    let (store, root) = collection_fixture("a1-history-feedback")?;
    let theme = Theme::for_dpi(300);
    let screen = Rect::new(0, 0, 1272, 1696);
    let mut books = browsing_books(&theme, screen, Rc::new(Worker::stub()), store.clone());
    for outcome in [HistoryOutcome::Failed, HistoryOutcome::Uncertain] {
        let at = 1797552000;
        let blocked = store.root().join("stats/books.json.tmp");
        std::fs::create_dir_all(&blocked)?;
        let (changed, error, history) = store.set_finished_checked(&["0".into()], true, &|_| None, at, &|_| Ok(()));
        assert!(error.is_none());
        if outcome == HistoryOutcome::Failed {
            assert_eq!(history, outcome);
            assert_eq!(changed.len(), 1);
        }
        let state = store.book_checked("0")?;
        books.pending_marks.push_back(91);
        with_cx(&theme, screen, |cx| {
            books.apply_mark_finished(
                MarkFinishedResult {
                    seq: 91,
                    name: "Fixture".into(),
                    finished: true,
                    did_not_finish: false,
                    history_kept: false,
                    history: outcome,
                    changed: vec![("0".into(), state)],
                    error: None,
                },
                cx,
            );
            assert!(books.is_finished("0"));
            let text = &books.details().expect("existing retained report").content;
            assert!(text.starts_with(outcome.notice().unwrap()), "{text}");
            assert!(!text.contains("Couldn't save book status"));
            assert!(cx.toast.is_none(), "no full-success toast");
            assert!(books.on_quit().is_err(), "an error reply must stay visible before Exit");
            books.overlay = None;
            books.acknowledge_failure_report();
        });
        std::fs::remove_dir(blocked)?;
        books.on_quit()?;
    }
    drop(books);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
