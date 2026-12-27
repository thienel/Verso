//! Measured document outline. Contents owns disclosure and collection pages;
//! Reader owns document destinations, Return and presented-position writes.
mod rows;
use crate::document::{PageNumbering, Position, TocEntry};
use crate::store::PaginationSwipe;
use crate::ui::widgets::pager::gesture::{Outcome, PaginationGesture};
use std::time::Instant;

use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::platform::TextInput;
use crate::store::HiddenSection;
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK2, LINE, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::pager::collection::{Bounds, Collection, Navigation, Ticket};
use crate::ui::widgets::pager::universal::{Intent, Placement, UniversalPagination};
use crate::ui::widgets::{IconButton, ListEvent, MenuEvent, PopupMenu, Row, ToggleCell};

/// Nesting deeper than this draws at this depth: deep tables would push
/// titles off the screen.
const MAX_INDENT_DEPTH: usize = 3;

pub enum ContentsEvent {
    Close,
    Retry,
    PaginationError(String),
    Position(Position),
    HideNotes(bool),
    /// Leave this entry out of progress (true) or count it in again (false).
    LeaveOut(HiddenSection, bool),
}
/// In-memory collection/editor context across rotation or UI-font rebuild.
/// Membership uses document positions, never their mutable page labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    members: Vec<(String, usize)>,
    open: Vec<bool>,
    folds: usize,
    navigation: Collection,
    draft: Option<crate::ui::widgets::text_field::EditState>,
}
pub struct Contents {
    screen: Rect,
    hide_notes: Option<ToggleCell>,
    divider: Rect,
    list: rows::Rows,
    close: IconButton,
    measured: bool,
    reveal_current: bool,
    references_pending: bool,
    failed: bool,
    retry: crate::ui::widgets::Button,
    pager: UniversalPagination,
    swipe: PaginationGesture,
    pub pagination_swipe: PaginationSwipe,
    navigation: Collection,
    pagination_theme: Theme,
    bar: Rect,
    entries: Vec<TocEntry>,
    /// Per entry: formatted page label (`None` before the first book-page marker).
    labels: Vec<Option<String>>,
    /// Per entry: its parent entry, and whether entries sit under it.
    parent: Vec<Option<usize>>,
    has_children: Vec<bool>,
    /// Per entry with children: shown unfolded.
    open: Vec<bool>,
    /// The entries shown, in order: one per list row.
    shown: Vec<usize>,
    /// The entry holding the current page.
    current: Option<usize>,
    /// "p. 12 / 340", "Reading Book p. 12–13", "p. iv", or empty while opening,
    /// before the first marker, or while pages are stale.
    position: String,
    /// True while the book hasn't finished opening (`pages == 0`).
    loading: bool,
    /// True while the book thread still works out the contents' pages (a
    /// huge book, just opened or laid out again).
    pending: bool,
    /// Bumped by each fold or unfold, so the reader sees a visual change.
    folds: usize,
    /// Per entry: left out of progress. None where entries can't be left
    /// out (PDF), which also means no long-press menu.
    left_out: Option<Vec<bool>>,
    /// The long-press menu and the entry it is for.
    popup: Option<(usize, PopupMenu)>,
}
impl Contents {
    pub(in crate::screens) fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            self.navigation.displayed,
            self.navigation.expanded,
            self.shown.len(),
            self.entries.len(),
            self.references_pending,
            self.loading,
            self.current,
        ))
    }

    /// `current` is the reader's page and `pages` the book's count (0 while
    /// it is still opening, when an empty table shows "Loading contents…").
    /// `left_out` is per entry, or None where entries can't be left out.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        t: &Theme,
        screen: Rect,
        toc: &[TocEntry],
        numbering: PageNumbering<'_>,
        current: usize,
        pages: usize,
        pages_stale: bool,
        hide_notes: Option<bool>,
        left_out: Option<Vec<bool>>,
    ) -> Self {
        let reference = t.with_reference(ReferenceViewport::new(screen));
        let t = &reference;
        let mut close = IconButton::control(crate::gfx::Icon::Close);
        close.place(Rect::new(screen.right() - t.px(46.), screen.y, t.control_target(), t.control_target()));
        let pager = UniversalPagination::default();
        let pagination_theme = t.with_reference(ReferenceViewport::new(screen));
        // The position on the left, the pager on the right.
        // A little inside the screen margin, to leave the titles room.
        let pad = t.px(16.);
        // Reserve the frozen collapsed allocation before measuring whole rows.
        // Expansion overlays these rows and never recomputes their capacity.
        let footer_h = pagination_theme.control_target();
        let bar = Rect::new(pad, screen.bottom() - footer_h, screen.w - 2 * pad, footer_h);

        let mut list = rows::Rows::new(Vec::new());
        list.slot = t.px(18.);
        let (hide_cell, divider, list_top) = match hide_notes {
            Some(on) => {
                let row = Rect::new(pad, t.top_bar + t.mm(1.0), screen.w - 2 * pad, t.row);
                let cell = ToggleCell::new("Leave notes out of progress", on, row, t);
                let div = Rect::new(pad, row.bottom(), screen.w - 2 * pad, t.border);
                (Some(cell), div, div.bottom() + t.mm(1.0))
            }
            None => (None, Rect::default(), t.control_target()),
        };
        let area = Rect::new(0, list_top, screen.w, bar.y - list_top);
        list.place(area, t.row, pad);
        let per = (area.h / t.row).max(1) as usize;

        let (parent, has_children) = tree(toc);
        let mut open = vec![false; toc.len()];
        let current_entry = (!pages_stale && pages > 0)
            .then(|| toc.iter().rposition(|e| !e.position.0.is_empty() && e.page <= current))
            .flatten();
        let mut ancestor = current_entry.and_then(|i| parent[i]);
        while let Some(a) = ancestor {
            open[a] = true;
            ancestor = parent[a];
        }

        let labels = toc
            .iter()
            .map(|e| (!pages_stale && !e.position.0.is_empty()).then(|| numbering.point_label(e.page)).flatten())
            .collect();
        let position = format_position(numbering, current, pages, pages_stale);
        let mut contents = Self {
            screen,
            hide_notes: hide_cell,
            divider,
            list,
            close,
            measured: false,
            reveal_current: true,
            references_pending: pages_stale,
            failed: false,
            retry: crate::ui::widgets::Button::control("Try again", crate::ui::widgets::ButtonKind::Secondary),
            pager,
            swipe: PaginationGesture::default(),
            pagination_swipe: PaginationSwipe::Both,
            navigation: Collection::new(1, per, Bounds::Known(1), 1),
            pagination_theme,
            bar,
            entries: toc.to_vec(),
            labels,
            parent,
            has_children,
            open,
            shown: Vec::new(),
            current: current_entry,
            position,
            loading: pages == 0,
            pending: false,
            folds: 0,
            left_out,
            popup: None,
        };
        contents.rebuild();
        let marked = contents.marked().and_then(|m| contents.shown.iter().position(|&i| i == m));
        contents.list.page = contents.list.paging().page_of(marked.unwrap_or(0));
        contents.sync_pagination();
        contents
    }

    /// Shows "Loading contents…" while the table is empty and its pages are
    /// still being worked out.
    pub fn set_failed(&mut self) {
        self.failed = true;
        self.pending = false;
        self.loading = false;
    }
    pub fn set_pending(&mut self, pending: bool) {
        self.pending = pending;
    }

    /// Rebuilds the entry labels and position label for updated page-number
    /// settings, keeping the current fold state and list page.
    pub fn refresh_labels(&mut self, numbering: PageNumbering<'_>, current: usize, pages: usize, pages_stale: bool) {
        if !pages_stale && pages > 0 {
            let unresolved = self.current.is_none();
            self.current = self.entries.iter().rposition(|e| !e.position.0.is_empty() && e.page <= current);
            if unresolved && self.folds == 0 {
                let mut ancestor = self.current.and_then(|i| self.parent[i]);
                while let Some(i) = ancestor {
                    self.open[i] = true;
                    ancestor = self.parent[i];
                }
                self.reveal_current = true;
            }
        }
        self.labels = self
            .entries
            .iter()
            .map(|e| (!pages_stale && !e.position.0.is_empty()).then(|| numbering.point_label(e.page)).flatten())
            .collect();
        self.position = format_position(numbering, current, pages, pages_stale);
        self.loading = pages == 0;
        self.references_pending = pages_stale;
        self.rebuild();
    }

    pub fn set_hide_notes(&mut self, on: bool) {
        if let Some(cell) = &mut self.hide_notes {
            cell.toggle.on = on;
        }
    }

    /// Marks the entries `section` names as left out of progress or not.
    pub fn set_left_out(&mut self, section: &HiddenSection, on: bool) {
        let Some(left_out) = &mut self.left_out else { return };
        for (flag, e) in left_out.iter_mut().zip(&self.entries) {
            if e.position.0 == section.position && e.level == section.level {
                *flag = on;
            }
        }
        self.rebuild();
    }

    #[cfg(test)]
    pub fn has_popup(&self) -> bool {
        self.popup.is_some()
    }

    /// The long-press menu's items and where they are.
    #[cfg(test)]
    pub fn popup_items(&self, t: &Theme) -> Vec<(String, Rect)> {
        let Some((_, menu)) = &self.popup else { return Vec::new() };
        menu.items.iter().map(|(_, label)| label.clone()).zip(menu.item_rects(t)).collect()
    }

    /// Where the entry titled `title` is in the list, if it shows on this page.
    #[cfg(test)]
    pub fn entry_rect(&self, title: &str) -> Option<Rect> {
        let row = self.shown.iter().position(|&i| self.entries[i].title == title)?;
        let range = self.list.paging().range(self.list.page);
        range.contains(&row).then(|| self.list.row_rect(row - range.start))
    }

    /// Whether the entry titled `title` shows as left out.
    #[cfg(test)]
    pub fn dimmed(&self, title: &str) -> bool {
        let row = self.shown.iter().position(|&i| self.entries[i].title == title);
        row.is_some_and(|row| self.list.rows[row].dim)
    }

    #[cfg(test)]
    pub fn has_hide_notes(&self) -> bool {
        self.hide_notes.is_some()
    }

    #[cfg(test)]
    pub fn hide_notes_rect(&self) -> Option<Rect> {
        self.hide_notes.as_ref().map(|c| c.cell)
    }

    #[cfg(test)]
    pub fn labels(&self) -> &[Option<String>] {
        &self.labels
    }
    #[cfg(test)]
    pub fn position(&self) -> &str {
        &self.position
    }

    #[cfg(test)]
    pub fn row_values(&self) -> Vec<Option<&str>> {
        self.list.rows.iter().map(|r| r.value.as_deref()).collect()
    }

    /// The entry the mark goes on: the current one, or the folded section
    /// that hides it.
    fn marked(&self) -> Option<usize> {
        let mut m = self.current?;
        while !self.is_shown(m) {
            m = self.parent[m]?;
        }
        Some(m)
    }

    fn is_shown(&self, i: usize) -> bool {
        let mut p = self.parent[i];
        while let Some(a) = p {
            if !self.open[a] {
                return false;
            }
            p = self.parent[a];
        }
        true
    }

    fn depth(&self, i: usize) -> usize {
        std::iter::successors(self.parent[i], |&a| self.parent[a]).count()
    }

    /// Recomputes the shown entries and their rows, keeping the page.
    fn rebuild(&mut self) {
        let step = self.list.slot;
        self.shown = (0..self.entries.len()).filter(|&i| self.is_shown(i)).collect();
        let nested = self.has_children.iter().any(|&c| c);
        let marked = self.marked();
        let rows = self
            .shown
            .iter()
            .map(|&i| {
                let e = &self.entries[i];
                let depth = self.depth(i);
                let indent = depth.min(MAX_INDENT_DEPTH) as i32 * step;
                let mut row = Row::new(e.title.clone());
                if let Some(label) = &self.labels[i] {
                    row = row.value(label.clone());
                }
                row = if self.has_children[i] {
                    row.disclosure(self.open[i]).indent(indent)
                } else {
                    // Leaves line up with their siblings' titles, past the triangles.
                    row.indent(indent)
                };
                if nested && depth == 0 {
                    row = row.bold();
                }
                if Some(i) == marked {
                    row = row.mark();
                    if self.current != Some(i) {
                        row = row.sub(format!("Now reading · {}", self.entries[self.current.unwrap()].title));
                    }
                }
                if self.left_out.as_ref().is_some_and(|l| l[i]) {
                    row = row.dim();
                }
                row
            })
            .collect();
        self.list.depths = self.shown.iter().map(|&i| self.depth(i)).collect();
        self.list.destinations = self.shown.iter().map(|&i| !self.entries[i].position.0.is_empty()).collect();
        self.list.rows = rows;
        self.list.prepare(&self.pagination_theme);
        self.measured = false;
        self.list.page = self.list.paging().clamp(self.list.page);
        // A fold changes membership; keep the visible page but reset Return.
        self.navigation.reconfigure(
            1,
            self.folds as u64,
            self.list.paging().range(0).len(),
            Bounds::Known(self.list.paging().pages()),
        );
        self.sync_pagination();
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        if !self.measured {
            let anchor = if self.reveal_current {
                self.marked().and_then(|m| self.shown.iter().position(|&i| i == m)).unwrap_or(0)
            } else {
                self.list.paging().range(self.list.page).start
            };
            self.list.measure(cx.text, &self.pagination_theme);
            self.navigation.reconfigure(
                1,
                self.folds as u64,
                self.list.paging().range(0).len(),
                Bounds::Known(self.list.paging().pages()),
            );
            self.list.page = self.list.paging().page_of(anchor);
            self.reveal_current = false;
            self.measured = true;
            self.sync_pagination();
        }
        let theme = self.pagination_theme.clone();
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &theme, &mut hints);
        self.draw_content(&mut local);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn draw_content(&mut self, cx: &mut DrawCx) {
        cx.canvas.fill(crate::ui::theme::PAPER);
        cx.line(
            "Contents",
            self.pagination_theme.text(crate::ui::theme::TypeRole::ScreenTitle),
            Rect::new(
                self.pagination_theme.px(16.),
                0,
                self.screen.w - self.pagination_theme.px(64.),
                self.pagination_theme.control_target(),
            ),
            HAlign::Left,
        );
        self.close.draw(cx);
        cx.hline(
            self.pagination_theme.control_target() - self.pagination_theme.hairline,
            self.screen.x,
            self.screen.right(),
            self.pagination_theme.hairline,
            crate::ui::theme::RULE,
        );
        if let Some(cell) = &self.hide_notes {
            cell.draw(cx);
            cx.fill(self.divider, LINE);
        }
        self.list.draw(cx);

        let t = cx.theme;
        let bar = self.bar;
        cx.hline(bar.y, self.screen.x, self.screen.right(), t.hairline, crate::ui::theme::DIVIDER);
        let pad = cx.canvas.width() as i32 - bar.right();
        let owner = Rect::new(bar.right() - bar.w * 3 / 5, bar.y, bar.w * 3 / 5, bar.h);
        let placement = Placement { owner, parent: self.screen, screen: self.screen, centered: false };
        self.pager.place(placement, &self.navigation, &self.pagination_theme, cx.text);
        if self.navigation.expanded && self.pager.geometry.bar.is_empty() {
            self.navigation.collapse();
            self.pager.cancel_edit();
            self.pager.place(placement, &self.navigation, &self.pagination_theme, cx.text);
        }
        let trailing = if self.pager.geometry.collapsed.is_empty() {
            bar.right()
        } else {
            self.pager.geometry.collapsed.x.max(bar.x)
        };
        let status_area = Rect::new(pad, bar.y, trailing - pad, bar.h);
        if self.references_pending {
            crate::ui::widgets::feedback::processing(
                cx,
                if self.current.is_none() { "Locating current chapter…" } else { "Updating page numbers…" },
                status_area,
                false,
            );
        } else {
            cx.line(&self.position, t.text(crate::ui::theme::TypeRole::Metadata).gray(INK2), status_area, HAlign::Left);
        }
        if self.failed || self.entries.is_empty() {
            let empty_y = if self.hide_notes.is_some() { self.divider.bottom() + t.mm(1.0) } else { t.top_bar };
            cx.line(
                if self.failed {
                    "Couldn’t load contents"
                } else if self.loading || self.pending {
                    "Loading contents…"
                } else {
                    "No contents in this book"
                },
                t.body,
                Rect::new(t.margin, empty_y, cx.canvas.width() as i32 - 2 * t.margin, t.row),
                HAlign::Left,
            );
        }
        if self.failed || self.entries.is_empty() && !self.loading && !self.pending {
            let detail = if self.failed {
                "The table of contents couldn’t be read. Your reading position is unchanged."
            } else {
                "The book doesn’t define a table of contents. Your reading position is unchanged."
            };
            cx.text.draw(
                cx.canvas,
                detail,
                t.text(crate::ui::theme::TypeRole::Body),
                Rect::new(t.margin, t.px(100.), self.screen.w - 2 * t.margin, t.px(72.)),
                HAlign::Left,
            );
            if self.failed {
                let r = Rect::new(t.margin, t.px(184.), t.px(110.), t.control_target());
                self.retry.place_with_hit(r, r);
                self.retry.draw(cx);
            }
        }
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &self.pagination_theme, &mut hints);
        self.pager.draw(&mut local, &self.navigation);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
        if let Some((_, menu)) = &self.popup {
            menu.draw(cx);
        }
    }
    #[cfg(feature = "desktop")]
    pub fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"page":self.list.page,"pages":self.list.paging().pages(),"current":self.current,"visible":self.list.visible().iter().map(|(row,r)|serde_json::json!({"title":self.entries[self.shown[*row]].title,"position":self.entries[self.shown[*row]].position.0,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>()})
    }
    #[cfg(test)]
    pub fn shows_loading(&self) -> bool {
        self.entries.is_empty() && (self.loading || self.pending)
    }
    #[allow(clippy::type_complexity)]
    pub fn visual_state(
        &self,
    ) -> (
        bool,
        Option<bool>,
        (Collection, crate::ui::widgets::pager::universal::VisualState),
        (usize, Option<usize>, bool),
        usize,
        Option<(usize, Option<usize>)>,
    ) {
        (
            self.close.is_pressed(),
            self.hide_notes.as_ref().map(|c| c.toggle.on),
            (self.navigation.clone(), self.pager.visual_state()),
            self.list.visual_state(),
            self.folds,
            self.popup.as_ref().map(|(i, menu)| (*i, menu.is_pressed())),
        )
    }

    pub fn resume_state(&self) -> Resume {
        Resume {
            members: self.entries.iter().map(|e| (e.position.0.clone(), e.level)).collect(),
            open: self.open.clone(),
            folds: self.folds,
            navigation: self.navigation.clone(),
            draft: self.pager.draft(),
        }
    }
    pub fn restore(&mut self, state: &Resume) {
        if self.entries.iter().map(|e| (&e.position.0, e.level)).ne(state.members.iter().map(|(p, l)| (p, *l))) {
            return;
        }
        self.reveal_current = false;
        self.open.clone_from(&state.open);
        self.folds = state.folds;
        self.rebuild();
        self.navigation = state.navigation.clone();
        self.navigation.reconfigure(
            1,
            self.folds as u64,
            self.list.paging().range(0).len(),
            Bounds::Known(self.list.paging().pages()),
        );
        self.list.page = self.navigation.displayed - 1;
        self.pager.restore_draft(&state.draft, &self.navigation, self.screen, &self.pagination_theme);
        // The in-memory collection can fulfill the retained desired page now.
        if self.navigation.deadline().is_none() {
            let ticket = self
                .navigation
                .pending
                .or_else(|| self.navigation.navigate(Navigation::Page(self.navigation.requested)));
            self.complete_page(ticket);
        }
    }

    fn sync_pagination(&mut self) {
        let ticket = self.navigation.navigate(Navigation::Page(self.list.page + 1));
        self.complete_page(ticket);
    }
    fn complete_page(&mut self, ticket: Option<Ticket>) -> bool {
        let Some(ticket) = ticket else { return false };
        // Contents already owns the complete in-memory rows. No document worker
        // request or reading-position write belongs to collection navigation.
        if !self.navigation.accept(ticket) {
            return false;
        }
        self.list.page = self.navigation.displayed - 1;
        true
    }
    fn pagination_intent(&mut self, intent: Intent, now: Instant) -> Option<ContentsEvent> {
        match intent {
            Intent::Open => self.navigation.open(),
            Intent::Collapse => self.navigation.collapse(),
            Intent::Navigate(action) => {
                self.reveal_current = false;
                let ticket = self.navigation.navigate(action);
                self.complete_page(ticket);
            }
            Intent::Slide(page) => {
                self.reveal_current = false;
                self.navigation.slide(page, now);
            }
            Intent::Invalid(message) => return Some(ContentsEvent::PaginationError(message)),
            Intent::Consumed => {}
        }
        None
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.navigation.deadline()
    }
    pub fn on_tick(&mut self, now: Instant) -> bool {
        let ticket = self.navigation.on_tick(now);
        self.complete_page(ticket)
    }
    pub fn input(&mut self, input: &TextInput) -> (bool, Option<ContentsEvent>) {
        let Some(intent) = self.pager.input(input, &self.navigation) else { return (false, None) };
        (true, self.pagination_intent(intent, Instant::now()))
    }

    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        if self.popup.is_some() {
            return false;
        }
        if self.pager.editing() {
            return false;
        }
        let action = if key.step() < 0 { Navigation::Previous } else { Navigation::Next };
        let ticket = self.navigation.navigate(action);
        self.complete_page(ticket)
    }

    pub fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<ContentsEvent> {
        if let Some((i, menu)) = &mut self.popup {
            self.swipe.cancel();
            let i = *i;
            // The long press that opened the menu ends on the row.
            if g.ends_touch() {
                self.list.on_gesture(g);
            }
            match menu.on_gesture(g, t) {
                Some(MenuEvent::Chosen(_)) => {
                    self.popup = None;
                    let hide = !self.left_out.as_ref().is_some_and(|l| l[i]);
                    let e = &self.entries[i];
                    let section = HiddenSection { position: e.position.0.clone(), level: e.level };
                    return Some(ContentsEvent::LeaveOut(section, hide));
                }
                Some(MenuEvent::Dismissed) => self.popup = None,
                Some(MenuEvent::Switched(_)) | None => {}
            }
            return None;
        }
        if let Some(intent) = self.pager.on_gesture(g, &self.navigation, self.screen, &self.pagination_theme) {
            self.swipe.cancel();
            return self.pagination_intent(intent, Instant::now());
        }
        if self.close.on_gesture(g) {
            return Some(ContentsEvent::Close);
        }
        if self.failed && self.retry.on_gesture(g) {
            self.failed = false;
            self.pending = true;
            return Some(ContentsEvent::Retry);
        }
        if let Some(cell) = &mut self.hide_notes
            && let Some(on) = cell.on_gesture(g)
        {
            return Some(ContentsEvent::HideNotes(on));
        }
        match self.swipe.on_gesture(
            g,
            self.navigation.gesture_owner(if self.failed { Rect::default() } else { self.list.body_rect() }),
            self.pagination_swipe,
        ) {
            Outcome::Navigate(n) => {
                self.list.on_gesture(&Gesture::Cancel(g.pos()));
                let ticket = self.navigation.navigate(n.into());
                self.complete_page(ticket);
                return None;
            }
            Outcome::Consumed => {
                self.list.on_gesture(&Gesture::Cancel(g.pos()));
                return None;
            }
            Outcome::Ignored => {}
        }
        match self.list.on_gesture(g) {
            Some(ListEvent::Tapped(row)) => {
                let i = self.shown[row];
                let trailing = matches!(g, Gesture::Tap(p) if p.x >= self.screen.right()-self.pagination_theme.px(64.));
                if self.has_children[i] && (!trailing || self.entries[i].position.0.is_empty()) {
                    self.open[i] = !self.open[i];
                    self.folds += 1;
                    self.rebuild();
                } else if !self.entries[i].position.0.is_empty() {
                    return Some(ContentsEvent::Position(self.entries[i].position.clone()));
                }
            }
            Some(ListEvent::LongPressed(row)) => {
                if let (Some(left_out), Gesture::LongPress(p)) = (&self.left_out, g) {
                    let i = self.shown[row];
                    let label = if left_out[i] { "Count in progress" } else { "Leave out of progress" };
                    self.popup = Some((i, PopupMenu::open(vec![(None, label.into())], *p, self.screen, t)));
                }
            }
            Some(ListEvent::Lead(row)) => {
                // Only rows after the tapped one move, so it stays on this page.
                let i = self.shown[row];
                self.open[i] = !self.open[i];
                self.folds += 1;
                self.rebuild();
            }
            _ => {}
        }
        None
    }
}

/// Formats the canonical Reading footer using the supplied page-number mode,
/// or empty when pages are stale or no label applies.
fn format_position(numbering: PageNumbering<'_>, current: usize, pages: usize, pages_stale: bool) -> String {
    if pages_stale {
        return String::new();
    }
    let label = if numbering.mode == crate::page_layout::PageNumbers::Book && pages > 0 {
        numbering.reference_label(current)
    } else {
        numbering
            .position_label(current, pages)
            .map_or_else(String::new, |label| format!("p. {}", label.replace(" / ", " of ")))
    };
    if label.is_empty() { label } else { format!("Reading {label}") }
}

/// Each entry's parent (the nearest earlier entry with a lower level) and
/// whether any entry has it as parent. Levels may skip (1 → 3).
fn tree(toc: &[TocEntry]) -> (Vec<Option<usize>>, Vec<bool>) {
    let mut parent = vec![None; toc.len()];
    let mut has_children = vec![false; toc.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (i, e) in toc.iter().enumerate() {
        while stack.last().is_some_and(|&s| toc[s].level >= e.level) {
            stack.pop();
        }
        if let Some(&p) = stack.last() {
            parent[i] = Some(p);
            has_children[p] = true;
        }
        stack.push(i);
    }
    (parent, has_children)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{PageMap, PageMapEntry};
    use crate::geom::Point;
    use crate::page_layout::PageNumbers;

    fn entry(title: &str, level: usize, page: usize) -> TocEntry {
        TocEntry { title: title.into(), level, page, position: Position(title.into()), y: None }
    }

    fn tap(c: &mut Contents, p: Point) -> Option<ContentsEvent> {
        c.on_gesture(&Gesture::Down(p), &Theme::for_dpi(300));
        c.on_gesture(&Gesture::Tap(p), &Theme::for_dpi(300))
    }

    fn titles(c: &Contents) -> Vec<&str> {
        c.shown.iter().map(|&i| c.entries[i].title.as_str()).collect()
    }

    #[test]
    fn long_tables_fold_to_the_current_entry_and_sections_toggle_in_place() {
        let theme = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1072, 1448);
        // A lone root wrapping 20 parts of 3 chapters each; levels skip 2 → 4.
        let mut toc = vec![entry("Book", 1, 0)];
        for p in 0..20 {
            toc.push(entry(&format!("Part {p}"), 2, p * 10));
            for c in 0..3 {
                toc.push(entry(&format!("Part {p} ch {c}"), 4, p * 10 + c * 3 + 1));
            }
        }
        let empty = PageMap::default();
        let screen_num =
            PageNumbering { map: &empty, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
        let mut c = Contents::new(&theme, screen, &toc, screen_num, 54, 200, false, None, None);
        assert_eq!(c.position, "Reading p. 55 of 200");
        // The root opens by itself, and only the current part shows its chapters.
        let mut expected = vec!["Book".to_string()];
        for p in 0..20 {
            expected.push(format!("Part {p}"));
            if p == 5 {
                expected.extend((0..3).map(|ch| format!("Part 5 ch {ch}")));
            }
        }
        assert_eq!(titles(&c), expected);
        let row = c.shown.iter().position(|&i| c.entries[i].title == "Part 5 ch 1").unwrap();
        assert!(c.list.rows[row].mark);
        let per = c.list.paging().range(0).len();
        assert_eq!(c.list.page, row / per, "opens on the current entry's page");
        assert!(c.list.rows[0].bold && !c.list.rows[1].bold, "only the top level is bold");
        let step = c.list.slot;
        assert_eq!((c.list.rows[1].indent, c.list.rows[row].indent), (step, 2 * step), "one slot per level, past ▸");

        // Folding Part 5 keeps it on this page and moves the mark onto it.
        let part5 = c.shown.iter().position(|&i| c.entries[i].title == "Part 5").unwrap();
        let page = part5 / per;
        let pages = c.list.paging().pages();
        c.list.page = page;
        c.navigation.reconfigure(1, c.folds as u64, per, Bounds::Known(pages));
        c.sync_pagination();
        let y = c.list.row_rect(part5 % per).center().y;
        assert!(tap(&mut c, Point::new(5, y)).is_none());
        assert_eq!(c.shown.len(), 21);
        assert_eq!(c.list.page, page);
        assert!(c.list.rows[part5].mark);
        // Unfolding another part; its title still jumps there.
        let part6 = part5 + 1;
        let y = c.list.row_rect(part6 % per).center().y;
        tap(&mut c, Point::new(5, y));
        assert_eq!(titles(&c)[part6 + 1], "Part 6 ch 0");
        let jump = tap(&mut c, Point::new(screen.w - 30, y));
        assert!(matches!(jump, Some(ContentsEvent::Position(Position(p))) if p == "Part 6"));

        // Every new session collapses sections outside the current ancestor path.
        let c = Contents::new(&theme, screen, &toc[..5], screen_num, 0, 200, false, None, None);
        assert_eq!(c.shown.len(), 2);

        // Book pages: entries use the first label on their screen page (blank before
        // the first marker); the header uses the bar's range + total form, and is
        // hidden while pages are stale while rows keep their labels.
        let map = PageMap {
            entries: vec![
                PageMapEntry { page: 2, label: "iv".into() },
                PageMapEntry { page: 7, label: "12".into() },
                PageMapEntry { page: 7, label: "13".into() },
                PageMapEntry { page: 20, label: "340".into() },
            ],
        };
        let short_toc = vec![entry("Cover", 1, 0), entry("Preface", 1, 2), entry("Chapter 1", 1, 7)];
        let book_num =
            PageNumbering { map: &map, mode: PageNumbers::Book, hidden: crate::reader::hidden::Hidden::none() };
        let c = Contents::new(&theme, screen, &short_toc, book_num, 7, 25, false, None, None);
        assert_eq!(c.position(), "Reading Book p. 12–13");
        assert_eq!(c.row_values(), vec![Some("Screen p. 1"), Some("iv"), Some("12–13")]);
        let front = Contents::new(&theme, screen, &short_toc, book_num, 0, 25, false, None, None);
        assert_eq!(front.position(), "Reading Screen p. 1");
        assert!(!front.loading);
        let roman = Contents::new(&theme, screen, &short_toc, book_num, 2, 25, false, None, None);
        assert_eq!(roman.position(), "Reading Book p. iv");
        // While pages are stale, the header is hidden in both modes; rows keep theirs.
        let stale_book = Contents::new(&theme, screen, &short_toc, book_num, 7, 25, true, None, None);
        assert_eq!(stale_book.position(), "");
        assert_eq!(stale_book.row_values(), vec![None, None, None]);
        let stale_screen = Contents::new(
            &theme,
            screen,
            &short_toc,
            PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() },
            7,
            25,
            true,
            None,
            None,
        );
        assert_eq!(stale_screen.position(), "");
        assert_eq!(stale_screen.row_values(), vec![None, None, None]);
    }
}

#[cfg(test)]
mod pagination_tests {
    use super::*;
    use crate::document::PageMap;
    use crate::geom::Point;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::page_layout::PageNumbers;
    use std::time::Duration;
    fn contents(w: i32, h: i32, dpi: u32) -> Contents {
        let toc: Vec<_> = (0..120)
            .map(|i| TocEntry {
                title: format!("Chapter {i}"),
                level: 1,
                page: i,
                position: Position(i.to_string()),
                y: None,
            })
            .collect();
        Contents::new(
            &Theme::for_dpi(dpi),
            Rect::new(0, 0, w, h),
            &toc,
            PageNumbering {
                map: &PageMap::default(),
                mode: PageNumbers::Screen,
                hidden: crate::reader::hidden::Hidden::none(),
            },
            0,
            120,
            false,
            None,
            None,
        )
    }
    fn draw(c: &mut Contents) {
        let mut canvas = Canvas::new(c.screen.w as u32, c.screen.h as u32);
        let mut text = TextRenderer::new();
        let mut icons = IconRenderer::default();
        let mut hints = Vec::new();
        c.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &Theme::for_dpi(300), &mut hints));
    }
    fn tap(c: &mut Contents, point: Point) {
        c.on_gesture(&Gesture::Down(point), &Theme::for_dpi(300));
        c.on_gesture(&Gesture::Tap(point), &Theme::for_dpi(300));
    }
    #[test]
    fn wrapped_outline_rows_publish_the_measured_collection_bounds() {
        let mut c = contents(1236, 1648, 300);
        for e in &mut c.entries {
            e.title = "A long chapter title about the harbour and the ships beyond the distant horizon ".repeat(3);
        }
        c.rebuild();
        draw(&mut c);
        assert_eq!(c.navigation.bounds, Bounds::Known(c.list.paging().pages()));
        assert!(c.list.paging().pages() > 20);
        let last = c.list.visible().last().unwrap().1;
        assert!(last.bottom() <= c.bar.y, "no partial outline row under the footer");
    }
    #[test]
    fn real_collection_arrows_entry_debounce_return_and_boundaries() {
        let mut c = contents(1236, 1648, 300);
        draw(&mut c);
        let next = c.pager.geometry.next.center();
        tap(&mut c, next);
        assert_eq!(c.list.page, 1);
        draw(&mut c);
        let counter = c.pager.geometry.counter.center();
        tap(&mut c, counter);
        assert!(c.navigation.expanded);
        draw(&mut c);
        let field = c.pager.geometry.field_hit.center();
        tap(&mut c, field);
        assert!(c.pager.editing());
        c.pager.field.set_value("4");
        assert!(c.input(&TextInput::Submit).0);
        assert_eq!(c.list.page, 3);
        let now = Instant::now();
        c.pagination_intent(Intent::Slide(5), now);
        assert_eq!(c.list.page, 3);
        assert!(!c.on_tick(now + Duration::from_millis(249)));
        assert!(c.on_tick(now + Duration::from_millis(250)));
        assert_eq!(c.list.page, 4);
        c.pagination_intent(Intent::Navigate(Navigation::Return), now);
        assert_eq!(c.list.page, 1);
        assert!(!c.navigation.return_enabled());
        c.pagination_intent(Intent::Navigate(Navigation::Last), now);
        let last = c.list.page;
        c.pagination_intent(Intent::Navigate(Navigation::Next), now);
        assert_eq!(c.list.page, last);
        c.pagination_intent(Intent::Navigate(Navigation::First), now);
        assert_eq!(c.list.page, 0);
        c.pagination_intent(Intent::Navigate(Navigation::Previous), now);
        assert_eq!(c.list.page, 0);
    }
    #[test]
    fn pagination_dismissal_requires_both_ends_outside_and_consumes_each_layer() {
        for (w, h, dpi) in [(600, 800, 167), (1236, 1648, 300), (2480, 1860, 300)] {
            let mut c = contents(w, h, dpi);
            c.navigation.open();
            draw(&mut c);
            let before = c.navigation.clone();
            let inside = Point::new(w / 2, c.pager.geometry.bar.y);
            let outside = Point::new(inside.x, inside.y - 1);
            assert!(c.on_gesture(&Gesture::Down(outside), &Theme::for_dpi(dpi)).is_none());
            assert!(c.on_gesture(&Gesture::Tap(inside), &Theme::for_dpi(dpi)).is_none());
            assert_eq!(c.navigation, before, "crossing into the bar cannot collapse or activate it");

            let field = c.pager.geometry.field_hit.center();
            tap(&mut c, field);
            c.pager.field.set_value("2");
            draw(&mut c);
            let inside = Point::new(w / 2, c.pager.geometry.bar.bottom());
            let outside = Point::new(inside.x, inside.y - 1);
            tap(&mut c, outside);
            assert!(!c.pager.editing() && c.navigation.expanded);
            // Reopen and cross the keyboard boundary within tap slop.
            draw(&mut c);
            let field = c.pager.geometry.field_hit.center();
            tap(&mut c, field);
            c.pager.field.set_value("2");
            draw(&mut c);
            c.on_gesture(&Gesture::Down(outside), &Theme::for_dpi(dpi));
            c.on_gesture(&Gesture::Tap(inside), &Theme::for_dpi(dpi));
            assert!(c.pager.editing(), "crossing into the keyboard cannot dismiss or type");
            assert_eq!(c.pager.field.value(), "2");
            let row = c.entry_rect("Chapter 0").unwrap().center();
            tap(&mut c, row);
            assert!(!c.pager.editing() && c.navigation.expanded);
            draw(&mut c);
            tap(&mut c, row);
            assert!(!c.navigation.expanded);
            assert_eq!((c.list.page, c.position.as_str()), (0, "Reading p. 1 of 120"));
            draw(&mut c);
            assert!(c.on_gesture(&Gesture::Down(row), &Theme::for_dpi(dpi)).is_none());
            assert!(matches!(c.on_gesture(&Gesture::Tap(row), &Theme::for_dpi(dpi)), Some(ContentsEvent::Position(_))));
        }
    }
    #[test]
    fn rotation_restores_collection_projection_origin_and_unconfirmed_draft() {
        let mut initial = contents(1236, 1648, 300);
        initial.pagination_intent(Intent::Navigate(Navigation::Page(4)), Instant::now());
        initial.navigation.open();
        initial.pagination_intent(Intent::Navigate(Navigation::Page(7)), Instant::now());
        draw(&mut initial);
        let field = initial.pager.geometry.field_hit.center();
        tap(&mut initial, field);
        initial.pager.field.set_value("2");
        let state = initial.resume_state();
        for (w, h, dpi) in [
            (600, 800, 167),
            (800, 600, 167),
            (1236, 1648, 300),
            (1648, 1236, 300),
            (1860, 2480, 300),
            (2480, 1860, 300),
        ] {
            let mut c = contents(w, h, dpi);
            c.restore(&state);
            draw(&mut c);
            let per = c.list.paging().range(0).len();
            let old_per = initial.list.paging().range(0).len();
            assert_eq!(c.navigation.displayed, ((7 - 1) * old_per / per + 1).min(c.list.paging().pages()));
            assert_eq!(c.navigation.origin, Some(((4 - 1) * old_per / per + 1).min(c.list.paging().pages())));
            assert_eq!(c.pager.field.value(), "2");
            assert!(c.pager.editing());
            assert_eq!(c.position, "Reading p. 1 of 120");
            assert!(c.pager.fit_error.is_none(), "{w}×{h}: {:?}", c.pager.fit_error);
            let range = c.list.paging().range(c.list.page);
            let last = c.list.row_rect(range.len() - 1);
            assert!(last.bottom() <= c.bar.y, "row target must stay above the reserved footer");
            assert!(c.pager.geometry.collapsed.y >= c.bar.y, "collapsed targets must fit their allocation");
            // A cancelled draft changes neither the collection nor its origin.
            assert!(c.input(&TextInput::Dismiss).0);
            assert!(c.navigation.expanded);
        }
    }
}
