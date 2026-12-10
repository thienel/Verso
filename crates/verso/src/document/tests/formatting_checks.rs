//! Publisher CSS matrix on a real EPUB, through the production shim and cache.
use super::*;
use crate::document::ParagraphChoices;
use crate::page_layout::PageLayout;

fn locate(doc: &mut CreDocument, text: &str) -> TextRange {
    doc.search_start(text).unwrap();
    loop {
        let batch = doc.search_step(std::time::Duration::from_secs(1)).unwrap();
        if let Some(hit) = batch.hits.first() {
            return hit.range.clone();
        }
        assert_eq!(batch.status, SearchStatus::Searching, "missing {text}");
    }
}

pub(super) fn check(engine: &CreEngine, layout: &Layout) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/publisher-format.epub");
    let page = PageLayout::default();
    let base = Typography::default();
    let mut doc = engine.open(&path, layout, Some((&base, &page))).unwrap();
    let names = [
        "Headingmark0",
        "Firstmark",
        "Bodymark",
        "Centermark",
        "Rightmark",
        "Ragmark",
        "Specificmark",
        "Decoratedmark",
        "Quotemark",
        "Sheetmark",
        "Inlinemark",
        "Endmark",
    ];
    let positions: Vec<_> = names.iter().map(|name| locate(&mut doc, name)).collect();
    let snapshot = |doc: &CreDocument| positions.iter().map(|r| doc.style_probe(&r.start)).collect::<Vec<_>>();
    let publisher = snapshot(&doc);
    assert!(publisher[2][2] > 0 && publisher[1][2] == 0, "publisher first paragraph differs");
    assert!(publisher[6][2] > publisher[2][2], "publisher important indent differs");
    assert!(publisher[8][2] < 0, "quotation hanging indent");
    assert_ne!(publisher[2][0], publisher[3][0]);
    assert_ne!(publisher[3][0], publisher[4][0]);
    assert!(publisher[0][13..21].iter().all(|v| *v > 0), "publisher body box");
    let mut rows = Vec::new();
    for styles in [true, false] {
        for alignment in Alignment::ALL {
            for mode in 0..5 {
                for margins in [true, false] {
                    let mut t = Typography { book_styles: styles, alignment, book_margins: margins, ..base.clone() };
                    if mode != 0 {
                        t.set_custom_paragraphs(ParagraphChoices {
                            indent: mode == 1 || mode == 3,
                            spaced: mode == 2 || mode == 3,
                        });
                    }
                    doc.set_typography(&t, 300, &page).unwrap();
                    let actual = snapshot(&doc);
                    let label = format!("styles={styles} align={alignment:?} paragraphs={mode} margins={margins}");
                    for i in [0, 3, 4, 9, 10, 11] {
                        assert_eq!(actual[i][0], publisher[i][0], "{label} {}", names[i]);
                    }
                    if alignment == Alignment::Book {
                        for i in 0..names.len() {
                            assert_eq!(actual[i][0], publisher[i][0], "{label} {}", names[i]);
                        }
                    }
                    if mode == 0 {
                        for i in 0..names.len() {
                            assert_eq!(actual[i][1..3], publisher[i][1..3], "indent {label} {}", names[i]);
                            assert_eq!(actual[i][9..13], publisher[i][9..13], "gap {label} {}", names[i]);
                        }
                    } else {
                        for i in [1, 2, 3, 4, 5, 6, 7, 9, 10, 11] {
                            assert_eq!(actual[i][10], 0, "top {label}");
                            assert_eq!(actual[i][12] > 0, mode == 2 || mode == 3, "gap {label}");
                            if mode == 2 || mode == 4 {
                                assert_eq!(actual[i][2], 0, "indent {label}");
                            }
                        }
                        assert_eq!(actual[1][2], 0, "first after heading {label}");
                        assert_eq!(actual[2][2] > 0, mode == 1 || mode == 3, "consecutive indent {label}");
                    }
                    if margins {
                        assert_eq!(actual[0][13..21], publisher[0][13..21], "body {label}");
                    } else {
                        assert_eq!(actual[0][13..21], [0; 8], "body {label}");
                    }
                    if !styles {
                        assert!(actual[7][3] < publisher[7][3], "unrelated publisher font size stays off {label}");
                        assert!(actual[7][4] < publisher[7][4], "unrelated publisher bold stays off {label}");
                        assert!(actual[10][3] < publisher[10][3], "inline font size stays off {label}");
                    }
                    let mut reopened = engine.open(&path, layout, Some((&t, &page))).unwrap();
                    assert_eq!(snapshot(&reopened), actual, "cache {label}");
                    assert_eq!(reopened.page_count(), doc.page_count(), "page count {label}");
                    let mut bytes = vec![255; (layout.width * layout.height) as usize];
                    let mut cached = bytes.clone();
                    doc.go_to_page(1);
                    reopened.go_to_page(1);
                    doc.draw(&mut bytes, layout.width as usize, false).unwrap();
                    reopened.draw(&mut cached, layout.width as usize, false).unwrap();
                    assert_eq!(bytes, cached, "render {label}");
                    drop(reopened); // Flush the completed layout, never a preview.
                    let mut warm = engine.open(&path, layout, Some((&t, &page))).unwrap();
                    assert_eq!(snapshot(&warm), actual, "durable cache {label}");
                    warm.go_to_page(1);
                    warm.draw(&mut cached, layout.width as usize, false).unwrap();
                    assert_eq!(bytes, cached, "durable cache pixels {label}");
                    rows.push(serde_json::json!({"case":label,"pages":doc.page_count(),"computed_styles":actual}));
                }
            }
        }
    }
    // Consecutive previews on meaningful publisher CSS must finalize to the
    // same layout as a fresh open, without replacing the pinned DOM anchor.
    let anchor = positions[2].start.clone();
    doc.go_to_position(&anchor).unwrap();
    let partial = doc.begin_partial(&anchor).unwrap();
    let mut final_t = base.clone();
    if partial {
        for spacing in [110, 140, 90] {
            final_t.word_spacing = spacing;
            final_t.book_styles = false;
            final_t.set_custom_paragraphs(ParagraphChoices { indent: false, spaced: false });
            doc.set_typography_partial(&final_t, 300, &page).unwrap();
            let mut pixels = vec![255; (layout.width * layout.height) as usize];
            doc.draw(&mut pixels, layout.width as usize, false).unwrap();
        }
        doc.finish_partial(&final_t, 300, &page).unwrap();
        let mut fresh = engine.open(&path, layout, Some((&final_t, &page))).unwrap();
        assert_eq!(snapshot(&doc), snapshot(&fresh));
        assert_eq!(doc.page_count(), fresh.page_count());
        fresh.go_to_position(&anchor).unwrap();
        assert_eq!(doc.current_page(), fresh.current_page());
    }
    rows.push(serde_json::json!({"publisher_partial_preview":partial,"anchor":anchor.0}));
    if let Some(path) = std::env::var_os("VERSO_FORMAT_EVIDENCE") {
        std::fs::write(path, serde_json::to_vec_pretty(&rows).unwrap()).unwrap();
    }
}
