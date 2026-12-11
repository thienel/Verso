//! The floating bar beside a selected passage. A long-press on Highlight
//! turns its cells into the style picker until a choice or a touch outside.
use super::{
    style_picker::{Picked, StylePicker},
    tabs::too_long,
};
use crate::{
    annotations::Mark,
    geom::Rect,
    gfx::{HAlign, Icon, Weight},
    platform::RefreshMode,
    ui::{
        gesture::Gesture,
        theme::{INK, INK_FILL, INK3, LINE, PAPER, Theme},
        widget::{DrawCx, Press, PressEvent},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionAction {
    Dismiss,
    Dictionary,
    Wikipedia,
    Translate,
    Search,
    Highlight,
    /// Highlight was long-pressed: open the style picker (`pick_style`).
    PickStyle,
    /// Save the highlight with what was picked.
    HighlightAs(Mark),
    Note,
    Extend,
}

/// The bar's cells, left to right; the first is the primary action.
const SELECTION_ACTIONS: [(Icon, &str, SelectionAction); 7] = [
    (Icon::Highlighter, "Highlight", SelectionAction::Highlight),
    (Icon::Pencil, "Note", SelectionAction::Note),
    (Icon::Search, "Search", SelectionAction::Search),
    (Icon::BookOpen, "Dict", SelectionAction::Dictionary),
    (Icon::Globe, "Wiki", SelectionAction::Wikipedia),
    (Icon::Transfer, "Translate", SelectionAction::Translate),
    (Icon::Extend, "Extend", SelectionAction::Extend),
];

const CELLS: usize = SELECTION_ACTIONS.len();

/// The actions for a selected passage: a floating card of seven cells beside
/// the selection, in the pop-up menu's style, leaving the page open.
pub struct SelectionActions {
    rect: Rect,
    reference: bool,
    vertical: bool,
    actions: [(Icon, &'static str, SelectionAction); CELLS],
    cells: [Rect; CELLS],
    /// The passage is too long for Wikipedia: Wiki is gray and ignores taps.
    long: bool,
    pressed: Option<usize>,
    press: Press,
    /// A touch started outside the card.
    outside: bool,
    /// In place of the cells after a long-press on Highlight.
    picker: Option<StylePicker>,
}
impl SelectionActions {
    /// Below `selection` (the passage's bounding box) if there's room,
    /// otherwise above it, leaving room for the handles; a passage that
    /// fills the page gets the bar at the bottom margin.
    pub fn new(t: &Theme, screen: Rect, selection: Rect, text: &str) -> Self {
        let m = t.margin;
        let w = (screen.w - 2 * m).min(t.mm(115.0));
        let h = t.mm(11.5);
        let clearance = t.mm(4.5);
        let x = (selection.center().x - w / 2).clamp(screen.x + m, screen.right() - m - w);
        let (below, above) = (selection.bottom() + clearance, selection.y - clearance - h);
        let y = if below + h <= screen.bottom() - m {
            below
        } else if above >= screen.y + m {
            above
        } else {
            screen.bottom() - m - h
        };
        let rect = Rect::new(x, y, w, h);
        let inner = rect.inset(t.border);
        let cell_w = inner.w / CELLS as i32;
        let cells = std::array::from_fn(|i| {
            let x = inner.x + i as i32 * cell_w;
            // The last cell takes the rounding remainder.
            let w = if i + 1 == CELLS { inner.right() - x } else { cell_w };
            Rect::new(x, inner.y, w, inner.h)
        });
        Self {
            rect,
            reference: false,
            vertical: false,
            actions: SELECTION_ACTIONS,
            cells,
            long: too_long(text),
            pressed: None,
            press: Press::default(),
            outside: false,
            picker: None,
        }
    }
    /// Frozen I4.4 composition; incumbent Lookup bars keep their own layout.
    pub fn reader(t: &Theme, screen: Rect, lines: &[Rect], text: &str) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let mut bar = Self::new(&t, screen, Rect::default(), text);
        bar.reference = true;
        let h = t.px(56.0);
        // Include the independent 44px endpoint targets in collision tests.
        let mut obstacles = lines.to_vec();
        if let Some(first) = lines.first() {
            obstacles.push(Rect::centered(crate::geom::Point::new(first.x, first.y - t.px(4.5)), t.px(44.), t.px(44.)));
        }
        if let Some(last) = lines.last() {
            obstacles.push(Rect::centered(
                crate::geom::Point::new(last.right(), last.bottom() + t.px(4.5)),
                t.px(44.),
                t.px(44.),
            ));
        }
        let free = |r: Rect| obstacles.iter().all(|o| r.intersect(o).is_none());
        let right = Rect::new(screen.right() - t.px(128.), screen.y, t.px(128.), screen.h);
        let left = Rect::new(screen.x, screen.y, t.px(128.), screen.h);
        let bottom = Rect::new(screen.x, screen.bottom() - h, screen.w, h);
        let top = Rect::new(screen.x, screen.y, screen.w, h);
        bar.vertical = screen.w > screen.h && (free(right) || free(left));
        bar.rect = if bar.vertical {
            if free(right) { right } else { left }
        } else if free(bottom) {
            bottom
        } else if free(top) {
            top
        } else {
            let hits = |r: Rect| obstacles.iter().skip(lines.len()).filter(|o| r.intersect(o).is_some()).count();
            if hits(top) < hits(bottom) { top } else { bottom }
        };
        let order = if screen.w > screen.h { [3, 4, 5, 2, 6, 1, 0] } else { [2, 6, 1, 0, 3, 4, 5] };
        bar.actions = order.map(|i| SELECTION_ACTIONS[i]);
        let glyphs = [
            Icon::SelectionHighlight,
            Icon::SelectionNote,
            Icon::SelectionSearch,
            Icon::SelectionDictionary,
            Icon::SelectionWiki,
            Icon::SelectionTranslate,
            Icon::SelectionExtend,
        ];
        for (action, i) in bar.actions.iter_mut().zip(order) {
            action.0 = glyphs[i];
        }
        bar.cells = std::array::from_fn(|i| {
            let r = bar.rect;
            if bar.vertical {
                let y = r.y + r.h * i as i32 / CELLS as i32;
                Rect::new(r.x, y, r.w, r.y + r.h * (i + 1) as i32 / CELLS as i32 - y)
            } else {
                let x = r.x + r.w * i as i32 / CELLS as i32;
                Rect::new(x, r.y, r.x + r.w * (i + 1) as i32 / CELLS as i32 - x, r.h)
            }
        });
        bar
    }
    #[cfg(test)]
    pub(crate) fn rect(&self) -> Rect {
        self.rect
    }
    /// Shows the style picker in the cells' place, `mark` selected; `color`
    /// screens also pick a colour.
    pub fn pick_style(&mut self, t: &Theme, mark: Mark, color: bool) {
        let mut picker = StylePicker::new(mark, color);
        picker.place(t, self.rect.inset_xy(t.border + t.mm(1.2), t.border + t.mm(0.8)));
        self.picker = Some(picker);
    }
    #[cfg(test)]
    pub(crate) fn picker(&self) -> Option<&StylePicker> {
        self.picker.as_ref()
    }
    fn enabled(&self, i: usize) -> bool {
        !self.long || self.actions[i].2 != SelectionAction::Wikipedia
    }
    pub fn capture_state(&self) -> serde_json::Value {
        serde_json::json!({"rect":[self.rect.x,self.rect.y,self.rect.w,self.rect.h],"vertical":self.vertical,"actions":self.actions.iter().zip(self.cells).map(|((_,label,_),r)|serde_json::json!({"label":label,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>()})
    }
    /// The area the bar covers, including its shadow.
    pub fn bounds(&self, t: &Theme) -> Rect {
        if self.reference { self.rect } else { self.rect.union(&self.rect.moved(t.mm(1.0), t.mm(1.0))) }
    }
    /// Where each action is, for tests.
    #[cfg(test)]
    pub(crate) fn cell(&self, action: SelectionAction) -> Rect {
        let i = self.actions.iter().position(|(_, _, a)| *a == action).expect("an action of the bar");
        self.cells[i]
    }
    fn radius(t: &Theme) -> f32 {
        t.mm(2.2) as f32
    }
    /// What shows: the pressed cell, or the style picker.
    pub fn visual_state(&self) -> (Option<usize>, bool) {
        (self.pressed.filter(|_| self.press.is_down()), self.picker.is_some())
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<SelectionAction> {
        if let Some(picker) = &mut self.picker {
            return match picker.on_gesture(g)? {
                Picked::Mark(mark) => Some(SelectionAction::HighlightAs(mark)),
                Picked::Close => {
                    self.picker = None;
                    None
                }
            };
        }
        if let Gesture::Down(p) = *g {
            self.outside = !self.rect.contains(p);
            self.pressed = self.cells.iter().position(|r| r.contains(p)).filter(|&i| self.enabled(i));
        }
        if self.outside {
            // Any touch that starts outside dismisses the selection when it ends.
            return g.ends_touch().then_some(SelectionAction::Dismiss);
        }
        let i = self.pressed?;
        let action = self.actions[i].2;
        let event = match self.press.on_gesture(g, self.cells[i]) {
            // While the finger is still down, like a long-press on a book;
            // the press ends, so lifting it does nothing more.
            Some(PressEvent::LongPress) if action == SelectionAction::Highlight && !self.reference => {
                self.press = Press::default();
                Some(SelectionAction::PickStyle)
            }
            // Elsewhere a long-press is a slow tap.
            Some(PressEvent::Tap | PressEvent::LongPressEnd) => Some(action),
            _ => None,
        };
        if !self.press.is_down() {
            self.pressed = None;
        }
        event
    }
    /// Fills a cell, rounding only the corners that lie in the card's.
    fn fill_cell(cx: &mut DrawCx, i: usize, r: Rect, gray: u8) {
        let t = cx.theme;
        if i != 0 && i + 1 != CELLS {
            cx.fill(r, gray);
            return;
        }
        let radius = Self::radius(t) - t.border as f32;
        cx.canvas.fill_rounded_rect(r, radius, gray);
        let c = (radius.ceil() as i32).min(r.w / 2).min(r.h / 2);
        let x = if i == 0 { r.right() - c } else { r.x };
        cx.fill(Rect::new(x, r.y, c, c), gray);
        cx.fill(Rect::new(x, r.bottom() - c, c, c), gray);
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        if self.reference {
            let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(cx.canvas.bounds()));
            cx.fill(self.rect, PAPER);
            cx.canvas.stroke_rounded_rect(self.rect, 0., t.hairline as f32, LINE);
            for (i, ((glyph, label, _), cell)) in self.actions.iter().zip(self.cells).enumerate() {
                let gray = if self.enabled(i) { INK } else { INK3 };
                if self.pressed == Some(i) && self.press.is_down() {
                    cx.fill(cell, crate::ui::theme::ROW);
                }
                let icon = t.px(18.);
                let (ir, lr) = if self.vertical {
                    (
                        Rect::new(cell.x + t.px(16.), cell.center().y - icon / 2, icon, icon),
                        Rect::new(cell.x + t.px(46.), cell.y, cell.w - t.px(48.), cell.h),
                    )
                } else {
                    (
                        Rect::new(cell.center().x - icon / 2, cell.y + t.px(9.), icon, icon),
                        Rect::new(cell.x, cell.y + t.px(31.), cell.w, t.px(17.)),
                    )
                };
                cx.icon(*glyph, ir, icon, gray);
                cx.line(
                    label,
                    t.text(crate::ui::theme::TypeRole::Label)
                        .size(t.px_f32(if self.vertical { 13. } else { 11. }))
                        .gray(gray),
                    lr,
                    if self.vertical { HAlign::Left } else { HAlign::Center },
                );
            }
            let boundary = self.cells[if matches!(self.actions[0].2, SelectionAction::Dictionary) { 2 } else { 3 }];
            let divider = if self.vertical {
                Rect::new(self.rect.x, boundary.bottom(), self.rect.w, t.hairline)
            } else {
                Rect::new(boundary.right(), self.rect.y, t.hairline, self.rect.h)
            };
            cx.fill(divider, crate::ui::theme::DIVIDER);
            return;
        }
        let t = cx.theme;
        let (r, radius) = (self.rect, Self::radius(t));
        cx.canvas.fill_rounded_rect(r.moved(t.mm(1.0), t.mm(1.0)), radius, cx.shadow_gray());
        cx.canvas.fill_rounded_rect(r, radius, PAPER);
        if let Some(picker) = &self.picker {
            picker.draw(cx);
            cx.canvas.stroke_rounded_rect(r, radius, t.border as f32, INK);
            return;
        }
        let label_style = t.caption.weight(Weight::SemiBold);
        let (icon, gap) = (t.icon_small, t.mm(0.9));
        let label_h = label_style.line_height().ceil() as i32;
        for (i, ((glyph, label, _), cell)) in SELECTION_ACTIONS.iter().zip(self.cells).enumerate() {
            let primary = i == 0;
            let pressed = self.pressed == Some(i) && self.press.is_down();
            // Pressed cells invert, like buttons.
            let fg = if primary != pressed {
                Self::fill_cell(cx, i, cell, INK_FILL);
                PAPER
            } else if self.enabled(i) {
                INK
            } else {
                INK3
            };
            if pressed {
                cx.hint(cell, RefreshMode::Fast);
            }
            if i > 1 {
                cx.fill(Rect::new(cell.x - t.hairline / 2, cell.y, t.hairline, cell.h), LINE);
            }
            let top = cell.y + (cell.h - icon - gap - label_h) / 2;
            cx.icon(*glyph, Rect::new(cell.x, top, cell.w, icon), icon, fg);
            let text = Rect::new(cell.x + t.mm(0.5), top + icon + gap, cell.w - t.mm(1.0), label_h);
            cx.line(label, label_style.gray(fg), text, HAlign::Center);
        }
        cx.canvas.stroke_rounded_rect(r, radius, t.border as f32, INK);
    }
}
