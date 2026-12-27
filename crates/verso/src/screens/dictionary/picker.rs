//! The dictionary picker that takes the lookup card's place: the
//! dictionaries that matched (or the sets to choose from), paged, with Back
//! and Manage dictionaries. The card builds the rows; this lays them out
//! and says what was tapped.
use crate::{
    geom::Rect,
    gfx::HAlign,
    ui::{
        gesture::Gesture,
        theme::{INK2, Theme},
        widget::DrawCx,
        widgets::{Button, ButtonKind, List, ListEvent, Pager, Row},
    },
};

/// What a gesture on the picker asks the card to do.
pub enum PickerEvent {
    Manage,
    Close,
    /// It switched between matches and sets: the rows are wanted again.
    Rows,
    /// The match at this index was tapped.
    Match(usize),
    /// The set at this index was tapped.
    Set(usize),
}

pub struct DictionaryPicker {
    /// Lists the sets rather than the matches.
    pub(super) sets: bool,
    pub(super) list: List,
    pub(super) pager: Pager,
    pub(super) set: super::pickers::DropDown,
    set_name: String,
    pub(super) back: Button,
    pub(super) manage: Button,
    status: Rect,
    pub(super) navigation: super::pagination::Navigation,
    pub(super) screen: Rect,
    initial: bool,
    matches_page: usize,
    heights: Vec<i32>,
    area: Rect,
    restore_first: Option<usize>,
}

impl DictionaryPicker {
    pub fn new() -> Self {
        let button = |label| Button::new(label, ButtonKind::Secondary);
        Self {
            sets: false,
            list: List::new(vec![]),
            pager: Pager::new(1),
            set: Default::default(),
            set_name: String::new(),
            back: button("Back"),
            manage: Button::control("Manage dictionaries", ButtonKind::Text),
            status: Rect::default(),
            navigation: Default::default(),
            screen: Rect::default(),
            initial: true,
            matches_page: 0,
            heights: vec![],
            area: Rect::default(),
            restore_first: None,
        }
    }

    pub fn place(&mut self, area: Rect, t: &Theme) {
        self.area = area;
        let page = self.list.page;
        let footer = Rect::new(area.x, area.bottom() - t.control_target(), area.w, t.control_target());
        self.back.place_with_hit(Rect::default(), Rect::default());
        self.manage.place(footer, t);
        self.set.place(if self.sets { Rect::default() } else { Rect { h: t.control_target(), ..area } });
        self.status = Rect::default();
        self.pager.reference = true;
        self.pager.compact = true;
        let pager = Rect::new(area.x, footer.y - t.control_target(), area.w, t.control_target());
        self.pager.place(pager, t);
        let top = area.y + if self.sets { 0 } else { t.control_target() };
        let full = Rect::new(area.x, top, area.w, footer.y - top);
        self.list.place(full, t.control_target(), 0);
        if self.heights.len() == self.list.rows.len() {
            self.list.place_lookup_rows(full, self.heights.clone());
        }
        if self.list.page_count() > 1 {
            let paged = Rect { h: (full.h - t.control_target()).max(1), ..full };
            self.list.place(paged, t.control_target(), 0);
            if self.heights.len() == self.list.rows.len() {
                self.list.place_lookup_rows(paged, self.heights.clone());
            }
        }
        self.list.page = page.min(self.list.page_count().saturating_sub(1));
        if !self.list.rows.is_empty()
            && let Some(index) = self.restore_first.take()
        {
            self.list.page = self.list.page_of_index(index);
        }
        if self.initial && !self.list.rows.is_empty() && !self.heights.is_empty() {
            if let Some(i) = self.list.rows.iter().position(|r| r.mark) {
                self.list.page = self.list.page_of_index(i);
            }
            self.initial = false;
        }
        self.pager.set(self.list.page, self.list.page_count());
    }

    /// Shows `rows` (matches or sets, as `sets` says), keeping the page
    /// when it still exists. `set_name` is the set the matches are from.
    pub fn set_rows(&mut self, rows: Vec<Row>, set_name: &str) {
        self.manage.label = if self.sets { "Manage sets" } else { "Manage dictionaries" }.into();
        self.set_name = set_name.into();
        if self
            .list
            .rows
            .iter()
            .map(|r| (&r.label, &r.sub, r.enabled))
            .ne(rows.iter().map(|r| (&r.label, &r.sub, r.enabled)))
        {
            self.heights.clear();
            self.navigation.cancel();
            self.list.cancel_press();
        }
        self.list.rows = rows;
        self.pager.set(self.list.page, self.list.page_count());
        self.list.page = self.pager.page;
    }

    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"body":[self.list.body_rect().x,self.list.body_rect().y,self.list.body_rect().w,self.list.body_rect().h],"page":self.pager.page,"pages":self.pager.pages,"rows":self.list.visible().map(|(i,r)|serde_json::json!({"index":i,"label":self.list.rows[i].label,"status":self.list.rows[i].sub,"enabled":self.list.rows[i].enabled,"selected":self.list.rows[i].mark,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>(),"pagination":self.navigation.capture()})
    }
    pub(super) fn restore_first(&mut self, index: usize) {
        self.restore_first = Some(index);
        self.initial = false;
    }
    pub fn return_to_matches(&mut self) {
        self.sets = false;
        self.list.page = self.matches_page;
        self.navigation.cancel();
    }
    /// A page button pages the list; true when it moved.
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        if self.navigation.editing() {
            return false;
        }
        let Some(page) = self.pager.on_key(key) else { return false };
        self.list.page = page;
        true
    }

    /// Every gesture is the picker's while it shows.
    pub fn on_gesture(
        &mut self,
        g: &Gesture,
        mode: crate::store::PaginationSwipe,
        cx: &mut crate::screens::EventCx,
    ) -> Option<PickerEvent> {
        if self.manage.on_gesture(g) {
            return Some(PickerEvent::Manage);
        }
        if self.back.on_gesture(g) {
            if !self.sets {
                return Some(PickerEvent::Close);
            }
            self.sets = false;
            self.list.page = 0;
            return Some(PickerEvent::Rows);
        }
        if self.set.on_gesture(g) {
            if self.sets {
                self.list.page = self.matches_page;
            } else {
                self.matches_page = self.list.page;
                self.list.page = 0;
            }
            self.sets = !self.sets;
            return Some(PickerEvent::Rows);
        }
        if self.navigation.gesture(g, &mut self.pager, self.list.body_rect(), self.screen, mode, cx) {
            self.list.cancel_press();
        }
        self.list.page = self.pager.page;
        match self.list.on_gesture(g) {
            Some(ListEvent::Tapped(index)) if self.sets => Some(PickerEvent::Set(index)),
            Some(ListEvent::Tapped(index)) => Some(PickerEvent::Match(index)),
            _ => None,
        }
    }

    /// `status` is the switcher's counter, shown above the pager.
    pub fn draw(&mut self, cx: &mut DrawCx, status: &str) {
        let t = cx.theme;
        let width = t.content_width(self.area.w);
        let style = t.reference_text(crate::ui::theme::TypeRole::Body).leading(17. / 13.);
        let heights = self
            .list
            .rows
            .iter()
            .map(|row| {
                let label = cx
                    .text
                    .measure(
                        &row.label,
                        style.weight(if row.mark { crate::gfx::Weight::SemiBold } else { crate::gfx::Weight::Regular }),
                        Some(width as f32),
                    )
                    .1;
                let sub = row.sub.as_ref().map_or(0., |s| {
                    cx.text
                        .measure(
                            s,
                            t.text(crate::ui::theme::TypeRole::Secondary).size(t.px_f32(11.)).leading(15. / 11.),
                            Some(width as f32),
                        )
                        .1
                });
                t.control_target().max((label + sub).ceil() as i32 + t.px(12.))
            })
            .collect::<Vec<_>>();
        if self.heights != heights {
            let first = self.list.first_index();
            self.heights = heights;
            if !self.initial && self.restore_first.is_none() {
                self.restore_first = Some(first);
            }
            self.place(self.area, t);
        }
        self.set.draw_labeled_with_inset(cx, "Active set", &self.set_name, t.px(16.));
        self.list.draw_lookup(cx);
        cx.hline(self.area.y, self.area.x, self.area.right(), t.hairline, crate::ui::theme::DIVIDER);
        if !self.sets {
            cx.hline(
                self.area.y + t.control_target(),
                self.area.x,
                self.area.right(),
                t.hairline,
                crate::ui::theme::DIVIDER,
            );
        }
        if self.pager.pages > 1 {
            let r = self.pager.rect();
            cx.hline(r.y, r.x, r.right(), t.hairline, crate::ui::theme::DIVIDER);
        }
        self.navigation.draw(&self.pager, self.pager.rect(), self.screen, cx);
        self.back.draw(cx);
        let r = self.manage.rect();
        let ink = if self.manage.is_pressed() {
            cx.fill(r, crate::ui::theme::INK_FILL);
            crate::ui::theme::PAPER
        } else {
            crate::ui::theme::INK
        };
        let inner = r.inset_xy(t.px(16.), 0);
        cx.hline(r.y, r.x, r.right(), t.hairline, crate::ui::theme::DIVIDER);
        cx.line(
            &self.manage.label,
            t.text(crate::ui::theme::TypeRole::Value).size(t.px_f32(13.)).gray(ink),
            inner,
            HAlign::Left,
        );
        cx.icon(
            crate::gfx::Icon::ChevronRight,
            Rect::new(inner.right() - t.px(13.), inner.y, t.px(13.), inner.h),
            t.px(13.),
            ink,
        );
        cx.line(status, t.small.gray(INK2), self.status, HAlign::Left);
    }
}
