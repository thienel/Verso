//! Sleep preferences retain native preparation/rendering and independent cover/picture fit.
//! Mode-specific rows are hidden without changing their stored values; picture status belongs
//! after Background, and cover-only edits never request picture preparation.
use std::sync::Arc;

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::library::sleep;
use crate::screens::{Action, EventCx};
use crate::store::{SleepBackground, SleepFit, SleepOrder, SleepShow, Store};
use crate::ui::theme::{INK2, PAPER, ROW, RULE};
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
    "Put PNG or JPEG pictures in verso/sleep over USB, or with Wi-Fi transfer → Files → Sleep pictures.";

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

/// One compact explanation shared by both fit pickers. The same landscape image
/// is contained in Fit and proportionally enlarged then center-cropped in Fill.
/// It is a diagram, independent of native sleep decoding and cache rendering.
pub(super) fn draw_fit_preview(cx: &mut DrawCx, rect: Rect) {
    let t = cx.theme;
    let gap = t.px(16.);
    let cell_w = (rect.w - gap) / 2;
    for (i, label) in ["Fit", "Fill"].iter().enumerate() {
        let cell = Rect::new(rect.x + i as i32 * (cell_w + gap), rect.y, cell_w, rect.h);
        let h = (rect.h - t.px(20.)).max(t.px(20.));
        let w = (h * 3 / 4).min(cell_w);
        let viewport = Rect::new(cell.x + (cell_w - w) / 2, cell.y, w, h);
        cx.fill(viewport, PAPER);
        let image =
            if i == 0 { Rect::new(viewport.x, viewport.y + (h - w * 2 / 3) / 2, w, w * 2 / 3) } else { viewport };
        cx.fill(image, ROW);
        // A centered subject stays recognizable in both representations; Fill
        // scales it with the image and clips the landscape edges to the viewport.
        let subject = if i == 0 { (image.h / 2).max(1) } else { (h / 2).max(1) };
        cx.fill(
            Rect::new(image.x + (image.w - subject) / 2, image.y + (image.h - subject) / 2, subject, subject),
            INK2,
        );
        cx.canvas.stroke_rounded_rect(viewport, 0., t.hairline.max(1) as f32, RULE);
        cx.line(label, t.small, Rect::new(cell.x, viewport.bottom() + t.px(3.), cell.w, t.px(17.)), HAlign::Center);
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::tests::with_cx;
    use super::*;
    use crate::ui::theme::Theme;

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
