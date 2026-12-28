//! Sleep preferences retain native preparation/rendering and independent cover/picture fit.
//! Mode-specific rows are hidden without changing their stored values; picture status belongs
//! after Background, and cover-only edits never request picture preparation.
use std::sync::Arc;

use crate::geom::Rect;
use crate::library::sleep;
use crate::screens::{Action, EventCx};
use crate::store::{SleepBackground, SleepFit, SleepOrder, SleepShow, Store};
use crate::ui::widget::DrawCx;

use super::PageId;
use super::model::{Page, Row, RowEvent, RowId, Section};

const SLEEP_SHOWS: [(SleepShow, &str); 3] = [
    (SleepShow::BookCover, "Book cover"),
    (SleepShow::Pictures, "Pictures"),
    (SleepShow::CoverWhileReading, "Cover while reading"),
];
const SLEEP_ORDERS: [(SleepOrder, &str); 2] = [(SleepOrder::Shuffle, "Shuffle"), (SleepOrder::InOrder, "In order")];
const SLEEP_FITS: [(SleepFit, &str); 2] = [(SleepFit::Fit, "Fit"), (SleepFit::Fill, "Fill")];
const SLEEP_BACKGROUNDS: [(SleepBackground, &str); 3] = [
    (SleepBackground::Transparent, "Transparent"),
    (SleepBackground::White, "White"),
    (SleepBackground::Black, "Black"),
];
const FIT_NOTE: &str = "Fit keeps the complete image. Fill scales proportionally and crops the center.";
const SLEEP_FOLDER_NOTE: &str =
    "Add PNG or JPEG files to verso-redesign/sleep over USB or use File transfer → Files → Sleep pictures.";

pub(super) fn sleep_summary(s: &crate::store::Settings) -> &'static str {
    SLEEP_SHOWS.iter().find(|(show, _)| *show == s.sleep_show).map_or("Book cover", |(_, name)| name)
}

pub(super) struct SleepPage {
    store: Store,
    pub(super) pictures: Arc<sleep::Pictures>,
    preparing: bool,
}
impl SleepPage {
    pub(super) fn new(store: Store) -> Self {
        let pictures = store.running_library_worker().map(|w| w.sleep_pictures()).unwrap_or_default();
        let preparing = store.running_library_worker().is_some_and(|w| w.sleep_pictures_preparing());
        Self { store, pictures, preparing }
    }
}
impl Page for SleepPage {
    fn id(&self) -> PageId {
        PageId::SleepScreen
    }
    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let covers = s.sleep_show != SleepShow::Pictures;
        let pictures = s.sleep_show != SleepShow::BookCover;
        let mut rows = vec![
            Row::picker("show", "Show", names(&SLEEP_SHOWS), Some(choice_index(&SLEEP_SHOWS, s.sleep_show)))
                .search("Sleep screen shows")
                .keywords(&["screensaver", "wallpaper", "cover", "pictures"])
                .note(match s.sleep_show {
                    SleepShow::BookCover => "The cover of the current or last-read book.",
                    SleepShow::Pictures => "Pictures show when ready. Otherwise the book cover is used.",
                    SleepShow::CoverWhileReading => "The open book’s cover while reading; pictures elsewhere.",
                }),
        ];
        if covers {
            rows.push(
                Row::picker(
                    "cover_fit",
                    "Cover fit",
                    names(&SLEEP_FITS),
                    Some(choice_index(&SLEEP_FITS, s.sleep_cover_fit)),
                )
                .search("Sleep cover fit")
                .keywords(&["screensaver", "crop", "zoom", "scale", "bars", "fit"])
                .variants([FIT_NOTE, FIT_NOTE]),
            );
        }
        if pictures {
            rows.extend([
                Row::picker("fit", "Picture fit", names(&SLEEP_FITS), Some(choice_index(&SLEEP_FITS, s.sleep_fit)))
                    .search("Sleep picture fit")
                    .keywords(&["screensaver", "crop", "scale"])
                    .variants([FIT_NOTE, FIT_NOTE]),
                Row::picker(
                    "order",
                    "Picture order",
                    names(&SLEEP_ORDERS),
                    Some(choice_index(&SLEEP_ORDERS, s.sleep_order)),
                )
                .search("Sleep picture order")
                .keywords(&["screensaver", "shuffle", "random"])
                .variants([
                    "Shuffle shows every picture before repeating.",
                    "In order follows natural filename order.",
                ]),
                Row::picker(
                    "background",
                    "Background",
                    names(&SLEEP_BACKGROUNDS),
                    Some(choice_index(&SLEEP_BACKGROUNDS, s.sleep_background)),
                )
                .search("Sleep picture background")
                .keywords(&["screensaver", "transparent", "overlay", "white", "black"])
                .variants([
                    "Transparent keeps the screen you left through transparent pixels and Fit bars.",
                    "White shows through transparent pixels and Fit bars.",
                    "Black shows through transparent pixels and Fit bars.",
                ]),
                Row::text(
                    "pictures_ready",
                    sleep_note(self.pictures.ready.len(), self.pictures.skipped, self.preparing),
                ),
            ]);
        }
        let picture_start = rows.iter().position(|row| row.id == "fit");
        if let Some(start) = picture_start {
            let mut pictures = rows.split_off(start);
            pictures.swap(0, 1);
            vec![Section::labelled("Sleep image", rows), Section::labelled("Pictures", pictures)]
        } else {
            vec![Section::labelled("Sleep image", rows)]
        }
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let RowEvent::Choose(i) = event else { return Action::None };
        let settings = self.store.settings();
        let allowed = match id {
            "show" => i < SLEEP_SHOWS.len(),
            "cover_fit" => settings.sleep_show != SleepShow::Pictures && i < SLEEP_FITS.len(),
            "fit" => settings.sleep_show != SleepShow::BookCover && i < SLEEP_FITS.len(),
            "order" => settings.sleep_show != SleepShow::BookCover && i < SLEEP_ORDERS.len(),
            "background" => settings.sleep_show != SleepShow::BookCover && i < SLEEP_BACKGROUNDS.len(),
            _ => false,
        };
        if !allowed {
            return Action::None;
        }
        let saved = super::save(&self.store, cx, "sleep screen", |s| match id {
            "show" => s.sleep_show = SLEEP_SHOWS[i].0,
            "cover_fit" => s.sleep_cover_fit = SLEEP_FITS[i].0,
            "fit" => s.sleep_fit = SLEEP_FITS[i].0,
            "order" => s.sleep_order = SLEEP_ORDERS[i].0,
            "background" => s.sleep_background = SLEEP_BACKGROUNDS[i].0,
            _ => {}
        });
        if saved && let Some(worker) = self.store.running_library_worker() {
            match id {
                "cover_fit" => worker.prepare_last_sleep_cover(),
                // Order and background are selected at sleep, without decoding pictures.
                "show" | "fit" => worker.prepare_sleep_pictures(),
                _ => {}
            }
        }
        Action::None
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(worker) = self.store.running_library_worker() {
            let pictures = worker.sleep_pictures();
            let preparing = worker.sleep_pictures_preparing();
            if !Arc::ptr_eq(&pictures, &self.pictures) || preparing != self.preparing {
                self.pictures = pictures;
                self.preparing = preparing;
                cx.redraw();
            }
        }
    }
}

fn names<T>(list: &[(T, &'static str)]) -> Vec<&'static str> {
    list.iter().map(|&(_, name)| name).collect()
}
fn choice_index<T: PartialEq>(list: &[(T, &str)], value: T) -> usize {
    list.iter().position(|(v, _)| *v == value).unwrap_or(0)
}
fn sleep_note(ready: usize, skipped: usize, preparing: bool) -> String {
    let ready = match (ready, preparing) {
        (0, true) => "Preparing pictures; the book cover is used until a picture is ready".to_owned(),
        (n, true) => format!("Preparing pictures; {n} ready"),
        (0, false) => "No pictures ready; the book cover is used instead".to_owned(),
        (1, false) => "Ready: 1 picture".to_owned(),
        (n, false) => format!("Ready: {n} pictures"),
    };
    let skipped = if skipped == 0 { String::new() } else { format!(", {skipped} skipped") };
    format!("{ready}{skipped}. {SLEEP_FOLDER_NOTE}")
}

/// One 96×60 monochrome landscape, inverse-mapped through contain/cover.
/// Pixel-center sampling clips the shared source without antialiased gray pixels.
pub(super) fn draw_fit_preview(cx: &mut DrawCx, viewport: Rect, fill: bool) {
    let scale = if fill { viewport.h as f32 / 60. } else { viewport.w as f32 / 96. };
    let ox = viewport.x as f32 + (viewport.w as f32 - 96. * scale) / 2.;
    let oy = viewport.y as f32 + (viewport.h as f32 - 60. * scale) / 2.;
    for y in viewport.y..viewport.bottom() {
        for x in viewport.x..viewport.right() {
            let sx = (x as f32 + 0.5 - ox) / scale;
            let sy = (y as f32 + 0.5 - oy) / scale;
            let black = landscape_ink(sx, sy);
            cx.fill(Rect::new(x, y, 1, 1), if black { 0 } else { 255 });
        }
    }
    // Outline the visible image bounds without changing the source transform.
    let image =
        if fill { viewport } else { Rect::new(viewport.x, viewport.y + viewport.h / 4, viewport.w, viewport.h / 2) };
    let edge = cx.theme.px(1.).max(1);
    for r in [
        Rect::new(image.x, image.y, image.w, edge),
        Rect::new(image.x, image.bottom() - edge, image.w, edge),
        Rect::new(image.x, image.y, edge, image.h),
        Rect::new(image.right() - edge, image.y, edge, image.h),
    ] {
        cx.fill(r, 0);
    }
    cx.canvas.stroke_rounded_rect(viewport, 0., cx.theme.hairline.max(1) as f32, 0);
}

fn landscape_ink(x: f32, y: f32) -> bool {
    if !(0. ..96.).contains(&x) || !(0. ..60.).contains(&y) {
        return false;
    }
    let sun = (x - 25.).powi(2) + (y - 13.).powi(2) <= 49.;
    let ridge = [(0., 48.), (20., 27.), (38., 44.), (57., 22.), (79., 45.), (96., 32.)];
    let mountain = ridge
        .windows(2)
        .any(|p| x >= p[0].0 && x <= p[1].0 && y >= p[0].1 + (x - p[0].0) * (p[1].1 - p[0].1) / (p[1].0 - p[0].0));
    let tree =
        ((20. ..=41.).contains(&y) && (x - 86.).abs() <= (y - 20.) / 3.) || ((84. ..88.).contains(&x) && y >= 38.);
    sun || mountain || tree
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::with_cx;
    use super::*;
    use crate::ui::theme::Theme;

    #[test]
    fn landscape_source_keeps_peripheral_landmarks_and_cover_crops_them() {
        assert!(landscape_ink(19., 13.));
        assert!(landscape_ink(25., 13.));
        assert!(landscape_ink(86., 30.));
        // Cover exposes source x24..72; sun straddles24, tree lies beyond72.

        assert!(!landscape_ink(-1., 13.));
    }

    #[test]
    fn sleep_modes_hide_controls_without_changing_independent_values() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let mut page = SleepPage::new(store.clone());
        let ids = |page: &SleepPage| page.sections().iter().flat_map(|s| &s.rows).map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&page), vec!["show", "cover_fit"]);
        let t = Theme::for_dpi(167);
        with_cx(&t, Rect::new(0, 0, 600, 800), &mut false, |cx| {
            page.on_row("show", RowEvent::Choose(2), cx);
            page.on_row("cover_fit", RowEvent::Choose(1), cx);
            page.on_row("fit", RowEvent::Choose(0), cx);
            page.on_row("background", RowEvent::Choose(2), cx);
            page.on_row("show", RowEvent::Choose(1), cx);
        });
        assert_eq!(ids(&page), vec!["show", "order", "fit", "background", "pictures_ready"]);
        assert_eq!((store.settings().sleep_cover_fit, store.settings().sleep_fit), (SleepFit::Fill, SleepFit::Fit));
        with_cx(&t, Rect::new(0, 0, 600, 800), &mut false, |cx| {
            page.on_row("cover_fit", RowEvent::Choose(0), cx); // stale hidden control cannot edit
            page.on_row("show", RowEvent::Choose(0), cx);
        });
        assert_eq!(
            (store.settings().sleep_cover_fit, store.settings().sleep_fit, store.settings().sleep_background),
            (SleepFit::Fill, SleepFit::Fit, SleepBackground::Black)
        );
        assert_eq!(ids(&page), vec!["show", "cover_fit"]);
        assert!(sleep_note(0, 2, false).contains("No pictures ready; the book cover is used instead, 2 skipped"));
    }
}
