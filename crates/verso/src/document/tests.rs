//! Engine tests: page maps, font packs and one end-to-end book test that runs
//! the `*_checks` in `tests/` on a single crengine instance.

use super::*;

mod bookmark_checks;
mod draw_checks;
mod format_checks;
mod formatting_checks;
mod hidden_checks;
mod huge_baseline;
mod layout_checks;
mod rtl_checks;
mod search_checks;

use bookmark_checks::{bookmark_checks, textless_bookmark_checks};
use draw_checks::{color_draw_checks, image_scaling_checks, viewer_image_checks};
use format_checks::{fb2_txt_checks, markdown_checks, missing_mimetype_checks, toc_checks};
use hidden_checks::hidden_ranges_checks;
use layout_checks::{
    alignment_checks, page_map_checks, partial_layout_checks, position_checks, preview_protocol_checks,
};
use rtl_checks::rtl_checks;
use search_checks::{footnote_checks, lookup_context_checks, search_checks, selection_checks};

#[test]
fn effective_shaping_promotes_only_scripts_that_need_contextual_shaping() {
    let promote = [
        ("ar", ""),
        ("ar-EG", ""),
        ("ara", ""),
        ("fa", ""),
        ("ur", ""),
        ("he", ""),
        ("iw", ""),
        ("heb", ""),
        ("yi", ""),
        ("ps", ""),
        ("pus", ""),
        ("ckb", ""),
        ("ku-Arab", ""),
        ("sd", ""),
        ("snd", ""),
        ("syr", ""),
        ("dv", ""),
        ("div", ""),
        ("hi", ""),
        ("bn", ""),
        ("th", ""),
        ("ta", ""),
        ("km", ""),
        ("lo", ""),
        ("lao", ""),
        ("my", ""),
        ("bo", ""),
        ("bod", ""),
        ("tib", ""),
        ("sa", ""),
        ("san", ""),
        ("si", ""),
        ("ml", ""),
        ("mn-Mong", ""),
        ("", "رحلة ابن بطوطة"),
        ("und", "שלום עולם"),
        ("", "नमस्ते"),
        ("", "ภาษาไทย"),
    ];
    for (lang, title) in promote {
        assert_eq!(effective_shaping(TextShaping::Light, lang, title), TextShaping::Full, "{lang:?} {title:?}");
        assert_eq!(effective_shaping(TextShaping::Full, lang, title), TextShaping::Full);
        assert_eq!(effective_shaping(TextShaping::FreeType, lang, title), TextShaping::FreeType);
    }
    let keep_light = [
        ("en", ""),
        ("fr-CA", ""),
        ("ru", ""),
        ("el", ""),
        ("ku", ""),
        ("sr-Latn", ""),
        ("zh-Hant", ""),
        ("ja", ""),
        ("ko", ""),
        ("hy", ""),
        ("ka", ""),
        ("am", ""),
        ("mn", ""),
        ("", "Plain ASCII Title"),
        ("und", "Ελληνικά"),
        ("", "東京物語"),
        ("", "Հայերեն"),
    ];
    for (lang, title) in keep_light {
        assert_eq!(effective_shaping(TextShaping::Light, lang, title), TextShaping::Light, "{lang:?} {title:?}");
        assert_eq!(effective_shaping(TextShaping::Full, lang, title), TextShaping::Full);
        assert_eq!(effective_shaping(TextShaping::FreeType, lang, title), TextShaping::FreeType);
    }
}

#[test]
fn page_map_preserves_supplied_labels_ranges_prefixes_and_explicit_fallbacks() {
    let map = PageMap {
        entries: vec![
            PageMapEntry { page: 2, label: "iv".into() },
            PageMapEntry { page: 4, label: "Page 1".into() },
            PageMapEntry { page: 7, label: "321–322".into() },
            PageMapEntry { page: 9, label: "Appendix A — Introduction to Part One".into() },
            PageMapEntry { page: 12, label: "12".into() },
            PageMapEntry { page: 12, label: "13".into() },
            PageMapEntry { page: 15, label: "  ".into() },
        ],
    };
    for (page, label) in [
        (2, "iv"),
        (3, "iv"),
        (4, "Page 1"),
        (7, "321–322"),
        (9, "Appendix A — Introduction to Part One"),
        (12, "12–13"),
        (13, "13"),
    ] {
        assert_eq!(map.format_page(page).as_deref(), Some(label));
        assert_eq!(map.format_bar(page).as_deref(), Some(label));
        assert_eq!(map.point_label(PageNumbers::Book, page).as_deref(), Some(label));
    }
    assert_eq!(map.point_label(PageNumbers::Book, 0).as_deref(), Some("Screen p. 1"));
    assert_eq!(map.point_label(PageNumbers::Book, 15).as_deref(), Some("Screen p. 16"));
    assert_eq!(PageMap::default().position_label(PageNumbers::Book, 7, 25).as_deref(), Some("Screen p. 8"));
    assert_eq!(map.position_label(PageNumbers::Screen, 7, 25).as_deref(), Some("8 / 25"));
    assert_eq!(map.position_label(PageNumbers::Screen, 0, 0), None);
    // Compatible upstream main-index infrastructure remains available behind the product gate.
    let hidden = Hidden::default().with_pages(25, std::iter::once(3..6));
    let screen = PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: &hidden };
    assert_eq!(screen.position_label(7, 25).as_deref(), Some("5 / 22"));
    assert_eq!(PageNumbering { mode: PageNumbers::Book, ..screen }.point_label(7).as_deref(), Some("321–322"));
}

#[test]
fn font_packs_are_scanned_only_in_their_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let (verso, user) = (tmp.path().join("verso/fonts"), tmp.path().join("fonts"));
    for dir in [verso.join("serif"), verso.join("sans"), user.join("mine")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(verso.join("Literata-Regular.ttf"), b"").unwrap();
    let dirs = with_font_packs(&[verso.clone(), user.clone()], Some(&verso));
    assert_eq!(dirs, [verso.clone(), verso.join("sans"), verso.join("serif"), user.clone()]);
    assert_eq!(with_font_packs(&[verso.clone(), user.clone()], None), [verso, user]);
}

/// Uses the redistributable fixture; private books are exercised on device.
#[test]
fn opens_draws_and_relays_out_a_book() {
    let paths = Paths {
        cache: Some(std::env::temp_dir().join(format!("verso-engine-test-{}", std::process::id()))),
        ..Paths::for_device()
    };
    let cache_dir = paths.cache.clone().unwrap();
    let worker_paths = paths.clone();
    let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reader.epub");
    let engine = CreEngine::new(paths, 300).expect("engine starts");
    let layout = Layout {
        width: 600,
        height: 800,
        margins: [40; 4],
        font_size: 30,
        shaping: TextShaping::Full,
        hanging_punctuation: true,
    };
    let mut doc = engine.open(&book, &layout, None).expect("book opens");
    let pages = doc.page_count();
    assert!(pages > 10, "{pages} pages");

    doc.go_to_page(5);
    assert_eq!(doc.current_page(), 5);
    let mut buf = vec![255u8; 600 * 800];
    doc.draw(&mut buf, 600, false).unwrap();
    assert!(buf.iter().filter(|&&v| v < 128).count() > 1000, "page has no text");

    let position = doc.position().unwrap();
    let progress = doc.progress();
    assert!(!position.0.is_empty());
    let info = doc.page_info().unwrap();
    assert_eq!(info.page, 5);
    assert_eq!(info.position, position);
    assert_eq!(info.progress, progress);
    assert_eq!(info.offset, doc.text_offset());
    assert_eq!(info.has_images, doc.has_images());
    assert_eq!(info.links, doc.page_links(5));
    let toc = doc.toc().unwrap();
    assert!(!toc.is_empty());
    assert!(toc.windows(2).all(|w| w[0].page <= w[1].page));
    for entry in toc.iter().take(3) {
        doc.go_to_position(&entry.position).unwrap();
    }
    doc.go_to_position(&position).unwrap();
    assert_eq!(doc.current_page(), 5);
    let metadata = doc.metadata();
    assert!(!metadata.title.is_empty());
    assert!(!engine.fonts().is_empty());
    assert!(doc.go_to_position(&Position("/no-such-element[999]".into())).is_err());
    doc.set_typography(&Typography { size_pt: 19.2, ..Typography::default() }, 150, &PageLayout::default()).unwrap();
    assert!(doc.page_count() > pages, "a bigger font should need more pages");
    doc.go_to_position(&position).unwrap();
    let typography = Typography { size_pt: 12.0, alignment: Alignment::Left, ..Typography::default() };
    doc.set_typography(&typography, 150, &PageLayout::default()).unwrap();
    doc.go_to_position(&position).unwrap();
    assert!(doc.progress().abs_diff(progress) < 100, "position should preserve text progress");
    doc.draw(&mut buf, 600, false).unwrap();
    let left = buf.clone();
    let base = Typography { alignment: Alignment::Book, ..typography };
    doc.set_typography(&base, 150, &PageLayout::default()).unwrap();
    doc.draw(&mut buf, 600, false).unwrap();
    assert_ne!(left, buf, "alignment changes rendering");
    // Every other text setting reaches the engine; contrast only redraws,
    // set on its own.
    let justified = buf.clone();
    let page_count = doc.page_count();
    for changed in [
        Typography { weight: 550, ..base.clone() },
        Typography { contrast: 8, ..base.clone() },
        Typography { line_spacing: 150, ..base.clone() },
        Typography { word_spacing: 150, ..base.clone() },
        Typography { paragraphs: Paragraphs::Spaced, ..base.clone() },
        Typography { paragraphs: Paragraphs::Spaced, spaced_indent: true, ..base.clone() },
        Typography { hyphenate: false, ..base.clone() },
    ] {
        if changed.contrast != 0 {
            doc.set_contrast(changed.contrast);
        } else {
            doc.set_typography(&changed, 150, &PageLayout::default()).unwrap();
        }
        doc.go_to_position(&position).unwrap();
        doc.draw(&mut buf, 600, false).unwrap();
        assert_ne!(justified, buf, "{changed:?} changes the page");
        if changed.contrast != 0 {
            assert_eq!(doc.page_count(), page_count, "contrast keeps the layout");
            let ink = |b: &[u8]| b.iter().map(|&g| 255 - g as u64).sum::<u64>();
            assert!(ink(&buf) > ink(&justified), "more contrast is darker");
        }
        doc.set_typography(&base, 150, &PageLayout::default()).unwrap();
    }
    doc.go_to_position(&position).unwrap();
    doc.draw(&mut buf, 600, false).unwrap();
    assert_eq!(justified, buf, "settings back as they were draw the same page");
    drop(doc);
    // Hanging punctuation is set when a book opens.
    let mut hanging = engine
        .open(&book, &Layout { hanging_punctuation: false, ..layout.clone() }, Some((&base, &PageLayout::default())))
        .unwrap();
    let mut hung = engine.open(&book, &layout, Some((&base, &PageLayout::default()))).unwrap();
    let (mut a, mut b) = (vec![255u8; 600 * 800], vec![255u8; 600 * 800]);
    hanging.go_to_page(5);
    hung.go_to_page(5);
    hanging.draw(&mut a, 600, false).unwrap();
    hung.draw(&mut b, 600, false).unwrap();
    assert_ne!(a, b, "punctuation hangs into the margin");
    drop((hanging, hung));
    // This book has no CSS of its own; the dictionary fixture's sets margins and line height.
    let styled = book.with_file_name("dictionary-words.epub");
    let mut other = engine.open(&styled, &layout, Some((&base, &PageLayout::default()))).unwrap();
    other.draw(&mut buf, 600, false).unwrap();
    let with_styles = buf.clone();
    other.set_typography(&Typography { book_styles: false, ..base.clone() }, 150, &PageLayout::default()).unwrap();
    other.draw(&mut buf, 600, false).unwrap();
    assert_ne!(with_styles, buf, "turning the book's styles off changes the page");
    drop(other);
    let mut reopened = engine.open(&book, &layout, None).unwrap();
    // A saved position keeps its saved progress; other pages are counted.
    reopened.remember_progress(position.clone(), 4321);
    reopened.go_to_position(&position).unwrap();
    let saved_info = reopened.page_info().unwrap();
    assert_eq!(saved_info.page, 5);
    assert_eq!(saved_info.position, position);
    assert_eq!(saved_info.progress, 4321);
    assert_eq!(saved_info.offset, None, "page_info doesn't count text on saved page");
    assert_eq!(reopened.current_page(), 5);
    assert_eq!(reopened.progress(), 4321);
    assert_eq!(reopened.text_offset(), None, "the saved page isn't counted on open");
    reopened.go_to_page(6);
    let next_info = reopened.page_info().unwrap();
    assert!(next_info.progress.abs_diff(progress) < 1000, "other pages are counted");
    let six = next_info.offset.expect("counted pages have an offset");
    assert_eq!(reopened.progress(), next_info.progress);
    assert_eq!(reopened.text_offset(), Some(six));
    reopened.go_to_page(7);
    assert!(reopened.text_offset().unwrap() > six, "offsets grow page by page");
    // Chapter starts: in order, within the book, independent of layout.
    let toc = reopened.toc().unwrap();
    let positions: Vec<_> = toc.iter().map(|e| e.position.clone()).collect();
    let (starts, length) = reopened.text_offsets(&positions).unwrap();
    let starts: Vec<u64> = starts.into_iter().map(|s| s.expect("TOC entries are in the text")).collect();
    assert!(starts.windows(2).all(|w| w[0] <= w[1]), "{starts:?}");
    assert!(starts.iter().all(|&s| s <= length));
    reopened
        .set_typography(&Typography { size_pt: 19.2, ..Typography::default() }, 150, &PageLayout::default())
        .unwrap();
    assert_eq!(reopened.text_offsets(&positions).unwrap(), (starts.into_iter().map(Some).collect(), length));
    reopened.go_to_page(0);
    assert_eq!(reopened.progress(), 0, "the first page is the start");
    assert_eq!(reopened.text_offset(), Some(0));
    drop(reopened);
    selection_checks(&engine, &layout);
    lookup_context_checks(&engine, &layout);
    search_checks(&engine, &layout);
    footnote_checks(&engine, &layout);
    hidden_ranges_checks(&engine, &layout);
    missing_mimetype_checks(&engine, &layout, &book, pages);
    color_draw_checks(&engine, &layout);
    image_scaling_checks(&engine, &layout);
    viewer_image_checks(&engine, &layout);
    bookmark_checks(&engine, &layout, &book);
    textless_bookmark_checks(&engine, &layout);
    alignment_checks(&engine, &layout);
    formatting_checks::check(&engine, &layout);
    rtl_checks(&engine, &layout, &cache_dir);
    position_checks(&engine, &layout, &book);
    page_map_checks(&engine, &layout, &book);
    markdown_checks(&engine, &layout, &cache_dir).unwrap();
    fb2_txt_checks(&engine, &layout, &cache_dir).unwrap();
    toc_checks(&engine, &layout).unwrap();
    partial_layout_checks(&engine, &layout);
    cache_eviction_checks(&engine, &cache_dir, &layout);
    // crengine is one per process: the book thread takes this one.
    preview_protocol_checks(engine, worker_paths, &layout);
}

/// With a tiny cache limit, background prelayout (`keep_cache_top`) leaves the
/// reader's MRU index 0 `.cr3` intact across other books and `reload_cache()`'s
/// `reserve(0)`, whereas a normal open displaces and evicts it.
fn cache_eviction_checks(engine: &CreEngine, original_cache: &std::path::Path, layout: &Layout) {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    let cr3_names = |dir: &std::path::Path| -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension().and_then(|s| s.to_str()) == Some("cr3"))
                    .then(|| p.file_name().unwrap().to_string_lossy().into_owned())
            })
            .collect();
        names.sort();
        names
    };
    let book_a = dir.path().join("reader_book.epub");
    let book_b = dir.path().join("other_one.epub");
    let book_c = dir.path().join("other_two.epub");
    for (p, seed) in [(&book_a, 1usize), (&book_b, 2), (&book_c, 3)] {
        let sections: Vec<String> = (0..8).map(|i| chapter(seed * 10 + i, 20)).collect();
        write_sections_epub(p, &sections);
    }

    engine.set_cache_for_test(&cache, 1024).unwrap();
    let mut doc = engine.open(&book_a, layout, None).unwrap();
    doc.save_cache().unwrap();
    drop(doc);
    let after_a = cr3_names(&cache);
    assert_eq!(after_a.len(), 1, "book_a should be cached: {after_a:?}");
    let a_cr3 = after_a[0].clone();

    // Prelayout saves other books with MRU index 0 pinned.
    engine.keep_cache_top(true);
    for p in [&book_b, &book_c] {
        let mut doc = engine.open(p, layout, None).unwrap();
        doc.save_cache().unwrap();
    }
    assert!(cr3_names(&cache).contains(&a_cr3), "prelayout must keep MRU index 0");

    // Reader's before_open reloads the cache index (reserve(0)): index 0 survives.
    engine.keep_cache_top(false);
    engine.reload_cache().unwrap();
    assert_eq!(cr3_names(&cache), vec![a_cr3.clone()], "reload_cache reserve(0) keeps MRU index 0 and evicts others");

    // Without keep_cache_top, opening another book displaces index 0 and evicts book_a.
    let mut doc = engine.open(&book_b, layout, None).unwrap();
    doc.save_cache().unwrap();
    drop(doc);
    engine.reload_cache().unwrap();
    let final_cr3 = cr3_names(&cache);
    assert_eq!(final_cr3.len(), 1);
    assert_ne!(final_cr3[0], a_cr3, "tiny cache limit should evict displaced book_a");

    // Restore the test suite's cache before preview_protocol_checks.
    engine.set_cache_for_test(original_cache, 64 << 20).unwrap();
}

#[test]
fn cache_limit_caps_at_256_mib_and_quarter_of_free_space() {
    use super::crengine::cache_limit_for;
    assert_eq!(cache_limit_for(Some(4 << 30)), 256 << 20);
    assert_eq!(cache_limit_for(Some(1 << 30)), 256 << 20);
    assert_eq!(cache_limit_for(Some(512 << 20)), 128 << 20);
    assert_eq!(cache_limit_for(Some(100 << 20)), 25 << 20);
    assert_eq!(cache_limit_for(Some(0)), 0);
    assert_eq!(cache_limit_for(None), 64 << 20);
}

/// A generated EPUB with one spine section per entry of `sections`.
fn write_sections_epub(path: &std::path::Path, sections: &[String]) {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    // Stored: crengine caches only files of 30 KB or more.
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("mimetype", opts).unwrap();
    out.write_all(b"application/epub+zip").unwrap();
    out.start_file("META-INF/container.xml", opts).unwrap();
    out.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    let items: String = (0..sections.len())
        .map(|i| format!(r#"<item id="s{i}" href="s{i}.xhtml" media-type="application/xhtml+xml"/>"#))
        .collect();
    let spine: String = (0..sections.len()).map(|i| format!(r#"<itemref idref="s{i}"/>"#)).collect();
    out.start_file("content.opf", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Sections</dc:title></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>"#).unwrap();
    for (i, body) in sections.iter().enumerate() {
        out.start_file(format!("s{i}.xhtml"), opts).unwrap();
        write!(out, r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>S{i}</title></head><body>{body}</body></html>"#).unwrap();
    }
    out.finish().unwrap();
}

/// A chapter of `paragraphs` varied paragraphs.
fn chapter(n: usize, paragraphs: usize) -> String {
    let words = ["river", "lantern", "harbour", "quietly", "morning", "stone", "letter", "window", "silver", "orchard"];
    let mut html = format!("<h1>Chapter {n}</h1>");
    for p in 0..paragraphs {
        html.push_str("<p>");
        for w in 0..30 + (p * 17 + n * 5) % 60 {
            html.push_str(words[(w * 7 + p + n) % words.len()]);
            html.push(' ');
        }
        html.push_str("</p>");
    }
    html
}

/// The ids of the annotations painted on `page`.
fn marked(doc: &mut CreDocument, page: usize) -> Vec<usize> {
    doc.annotation_page(page).into_iter().map(|(id, _)| id).collect()
}

fn search_all(doc: &mut CreDocument, query: &str, budget: std::time::Duration) -> (Vec<SearchHit>, usize) {
    doc.search_start(query).unwrap();
    let (mut hits, mut steps) = (Vec::new(), 0);
    loop {
        let batch = doc.search_step(budget).unwrap();
        steps += 1;
        assert!(batch.searched_pages <= batch.pages);
        hits.extend(batch.hits);
        if batch.status != SearchStatus::Searching {
            assert_eq!(batch.status, SearchStatus::Finished);
            assert_eq!(batch.searched_pages, batch.pages);
            return (hits, steps);
        }
        assert!(steps < 10_000, "search must finish");
    }
}

/// A generated EPUB 2 with one spine section per entry of `sections` and
/// `ncx` (navPoints) as its contents.
fn write_ncx_epub(path: &std::path::Path, sections: &[String], ncx: &str) {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("mimetype", opts).unwrap();
    out.write_all(b"application/epub+zip").unwrap();
    out.start_file("META-INF/container.xml", opts).unwrap();
    out.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    let items: String = (0..sections.len())
        .map(|i| format!(r#"<item id="s{i}" href="s{i}.xhtml" media-type="application/xhtml+xml"/>"#))
        .collect();
    let spine: String = (0..sections.len()).map(|i| format!(r#"<itemref idref="s{i}"/>"#)).collect();
    out.start_file("content.opf", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Contents</dc:title></metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{items}</manifest><spine toc="ncx">{spine}</spine></package>"#).unwrap();
    out.start_file("toc.ncx", opts).unwrap();
    write!(out, r#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><head/><docTitle><text>Contents</text></docTitle><navMap>{ncx}</navMap></ncx>"#).unwrap();
    for (i, body) in sections.iter().enumerate() {
        out.start_file(format!("s{i}.xhtml"), opts).unwrap();
        write!(out, r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>S{i}</title></head><body>{body}</body></html>"#).unwrap();
    }
    out.finish().unwrap();
}

#[test]
fn size_steps_by_two_above_24_pt() {
    let s = Typography::SIZE;
    let up: Vec<_> = std::iter::successors(Some(22), |&v| Some(s.next(v, true)).filter(|&n| n != v)).collect();
    assert_eq!(up, [22, 23, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48]);
    assert_eq!((s.next(26, false), s.next(24, false), s.next(6, false)), (24, 23, 6));
}
