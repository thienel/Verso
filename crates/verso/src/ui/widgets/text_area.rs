//! A multi-line box that wraps its text, for notes. Editing shares the
//! single-line field's grapheme-safe logic, and the box scrolls to keep the
//! cursor in view. Adopted multiline editing accepts newline and selected-range
//! replacement; legacy edit callers retain their single-line input filtering.
use unicode_segmentation::UnicodeSegmentation;

use super::text_field;
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::platform::TextInput;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, INK2};
use crate::ui::widget::{DrawCx, Press, PressEvent};

#[derive(Default)]
pub struct TextArea {
    value: String,
    cursor: usize,
    selection: Option<(usize, usize)>,
    rect: Rect,
    press: Press,
    /// The first wrapped line shown.
    scroll: usize,
    pub focused: bool,
    /// Shown while empty and unfocused.
    pub placeholder: &'static str,
    /// The most characters the text may hold; longer inserts are cut short.
    pub limit: usize,
}

impl TextArea {
    pub fn new(placeholder: &'static str, limit: usize) -> Self {
        Self { placeholder, limit, ..Self::default() }
    }
    pub fn state(&self) -> text_field::EditState {
        text_field::EditState {
            value: self.value.clone(),
            cursor: self.cursor,
            scroll: self.scroll,
            selection: self.selection,
        }
    }
    pub fn restore(&mut self, state: &text_field::EditState) {
        self.set_value(&state.value);
        self.cursor = text_field::snap(&self.value, state.cursor.min(self.value.len()));
        self.scroll = state.scroll;
        self.selection = state.selection;
        self.press = Press::default();
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    /// Replaces the text (cut to the limit) and puts the cursor at its end.
    pub fn set_value(&mut self, text: &str) {
        self.value.clear();
        self.cursor = 0;
        self.scroll = 0;
        self.selection = None;
        let mut count = 0;
        for g in text.graphemes(true) {
            count += g.chars().count();
            if count > self.limit {
                break;
            }
            self.value.push_str(g);
        }
        self.cursor = self.value.len();
    }
    /// True when no more characters fit.
    pub fn full(&self) -> bool {
        self.value.chars().count() >= self.limit
    }
    pub fn place(&mut self, rect: Rect) {
        if self.rect != rect {
            self.press = Press::default();
        }
        self.rect = rect;
    }
    pub fn rect(&self) -> Rect {
        self.rect
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        matches!(self.press.on_gesture(g, self.rect), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }
    /// Returns true only when the text changed.
    pub fn edit(&mut self, input: &TextInput) -> bool {
        if let TextInput::Insert(text) = input {
            let room = self.limit.saturating_sub(self.value.chars().count());
            let mut taken = String::new();
            let mut count = 0;
            for g in text.graphemes(true) {
                count += g.chars().filter(|c| !c.is_control()).count();
                if count > room {
                    break;
                }
                taken.push_str(g);
            }
            return text_field::edit(&mut self.value, &mut self.cursor, &TextInput::Insert(taken));
        }
        text_field::edit(&mut self.value, &mut self.cursor, input)
    }
    /// Set an existing host selection; offsets must be grapheme boundaries.
    pub fn select(&mut self, start: usize, end: usize) -> bool {
        let boundary = |n| n == self.value.len() || self.value.grapheme_indices(true).any(|(i, _)| i == n);
        if start > end || !boundary(start) || !boundary(end) {
            return false;
        }
        self.cursor = end;
        self.selection = (start != end).then_some((start, end));
        true
    }

    /// Multiline context only: preserve hard breaks, replace a selected range
    /// atomically, and count newlines toward the existing scalar limit.
    pub fn edit_multiline(&mut self, input: &TextInput) -> bool {
        if let TextInput::Insert(insert) = input {
            let (start, end) = self.selection.unwrap_or((self.cursor, self.cursor));
            let room = self.limit.saturating_sub(self.value.chars().count() - self.value[start..end].chars().count());
            let mut taken = String::new();
            for g in insert.graphemes(true) {
                let clean: String = g.chars().filter(|c| *c == '\n' || !c.is_control()).collect();
                if taken.chars().count() + clean.chars().count() > room {
                    break;
                }
                taken.push_str(&clean);
            }
            if taken.is_empty() {
                return false;
            }
            self.value.replace_range(start..end, &taken);
            self.cursor = text_field::snap(&self.value, start + taken.len());
            self.selection = None;
            return true;
        }
        if let Some((start, end)) = self.selection.take() {
            match input {
                TextInput::Backspace | TextInput::Delete => {
                    self.value.replace_range(start..end, "");
                    self.cursor = start;
                    return true;
                }
                TextInput::Left => {
                    self.cursor = start;
                    return false;
                }
                TextInput::Right => {
                    self.cursor = end;
                    return false;
                }
                TextInput::Submit | TextInput::Dismiss => {
                    self.selection = Some((start, end));
                    return false;
                }
                _ => {}
            }
        }
        self.edit(input)
    }

    /// Lookup's focused wrapping field; the owning panel draws its outline.
    pub fn draw_lookup_editor(&mut self, cx: &mut DrawCx) {
        let rect = self.rect;
        let t = cx.theme;
        self.rect = rect.inset_xy(t.px(12.), t.px(8.));
        self.draw_with_style(
            cx,
            t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(16.)).leading(22. / 16.),
            false,
        );
        self.rect = rect;
    }
    pub fn draw_editor(&mut self, cx: &mut DrawCx) {
        self.draw_with_style(
            cx,
            cx.theme.text(crate::ui::theme::TypeRole::Body).size(cx.theme.px_f32(14.0)).leading(22.0 / 14.0),
            false,
        );
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.draw_with_style(cx, cx.theme.body, true);
    }

    fn draw_with_style(&mut self, cx: &mut DrawCx, style: crate::gfx::TextStyle, border: bool) {
        let t = cx.theme;
        if border {
            cx.canvas.stroke_rounded_rect(self.rect, t.radius, t.border as f32, INK);
        }
        let inner = if border { self.rect.inset(t.mm(2.0)) } else { self.rect };
        let line_h = style.line_height() as i32;
        if self.value.is_empty() && !self.focused {
            cx.line(self.placeholder, style.gray(INK2), Rect { h: line_h, ..inner }, HAlign::Left);
            return;
        }
        // Leave room at the right edge for the cursor.
        let width = inner.w - t.mm(1.0);
        let starts = cx.text.line_starts(&self.value, style, width);
        let line = starts.partition_point(|&s| s <= self.cursor).saturating_sub(1);
        let visible = (inner.h / line_h).max(1) as usize;
        if line < self.scroll {
            self.scroll = line;
        } else if line >= self.scroll + visible {
            self.scroll = line + 1 - visible;
        }
        self.scroll = self.scroll.min(starts.len() - 1);
        let rows = self.scroll..starts.len().min(self.scroll + visible);
        cx.text.draw_wrapped(cx.canvas, &self.value, style, width, rows, inner);
        if self.focused {
            let x = inner.x + cx.text.wrapped_caret_x(&self.value, style, width, line, self.cursor).ceil() as i32;
            let y = inner.y + (line - self.scroll) as i32 * line_h;
            cx.fill(Rect::new(x.min(inner.right() - t.hairline), y + line_h / 8, t.hairline, line_h - line_h / 4), INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer, shown_start};
    use crate::ui::theme::Theme;
    #[test]
    fn edits_graphemes_respects_the_limit_and_wraps_long_text() {
        let mut a = TextArea::new("Note", 10);
        a.edit(&TextInput::Insert("Яe\u{301}Z".into()));
        a.edit(&TextInput::Left);
        a.edit(&TextInput::Backspace);
        assert_eq!(a.value(), "ЯZ");
        a.edit(&TextInput::Insert("0123456789abc".into()));
        assert_eq!(a.value().chars().count(), 10, "inserts are cut at the limit");
        assert!(a.full());
        assert!(!a.edit(&TextInput::Insert("x".into())));
        a.set_value("line one\nline two");
        assert_eq!(a.value(), "line one\nl", "set_value keeps breaks and cuts at the limit");

        let t = Theme::for_dpi(300);
        let mut text = TextRenderer::new();
        let long = "Calm reading notes wrap across several lines. ".repeat(40);
        let starts = text.line_starts(&long, t.body, 600);
        assert!(starts.len() > 10);
        assert!(starts.windows(2).all(|w| w[0] < w[1]) && starts.iter().all(|&s| long.is_char_boundary(s)));
        assert_eq!(text.line_starts("", t.body, 600), vec![0]);
        assert_eq!(text.line_starts("a\n\nb", t.body, 600).len(), 3);

        let mut a = TextArea::new("Note", 4000);
        a.edit(&TextInput::Insert(long.clone()));
        a.focused = true;
        a.place(Rect::new(0, 0, 700, 400));
        let mut canvas = Canvas::new(700, 400);
        let mut icons = IconRenderer::default();
        a.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        assert!(a.scroll > 0, "the cursor at the end scrolls the box");
        a.edit(&TextInput::Home);
        a.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut Vec::new()));
        assert_eq!(a.scroll, 0);
    }

    /// The draw as it was: each row shaped and drawn on its own.
    fn draw_rows_alone(a: &TextArea, cx: &mut DrawCx) {
        let t = cx.theme;
        cx.canvas.stroke_rounded_rect(a.rect, t.radius, t.border as f32, INK);
        let inner = a.rect.inset(t.mm(2.0));
        let (style, line_h) = (t.body, t.body.line_height() as i32);
        let starts = cx.text.line_starts(&a.value, style, inner.w - t.mm(1.0));
        let line = starts.partition_point(|&s| s <= a.cursor).saturating_sub(1);
        let visible = (inner.h / line_h).max(1) as usize;
        for k in a.scroll..starts.len().min(a.scroll + visible) {
            let end = starts.get(k + 1).copied().unwrap_or(a.value.len());
            let start = shown_start(&a.value, &starts, k).min(end);
            let y = inner.y + (k - a.scroll) as i32 * line_h;
            cx.line(a.value[start..end].trim_end(), style, Rect::new(inner.x, y, inner.w, line_h), HAlign::Left);
        }
        let start = shown_start(&a.value, &starts, line).min(a.cursor);
        let x = inner.x + cx.text.width(&a.value[start..a.cursor], style).ceil() as i32;
        let y = inner.y + (line - a.scroll) as i32 * line_h;
        cx.fill(Rect::new(x.min(inner.right() - t.hairline), y + line_h / 8, t.hairline, line_h - line_h / 4), INK);
    }

    #[test]
    fn rows_from_one_layout_and_the_cursor_x_are_unchanged() {
        let t = Theme::for_dpi(300);
        let mut text = TextRenderer::new();
        let mut icons = IconRenderer::default();
        let note = "To Tomorrow AV office, \"Lyrics\" — Ёлка gjpqy ÅÉ fi.\nA hard break,\n\nthen   spaces   wrapped. "
            .repeat(6);
        let mut a = TextArea::new("Note", 4000);
        a.set_value(&note);
        a.focused = true;
        a.place(Rect::new(10, 20, 700, 420));
        let mut checked = 0;
        loop {
            let mut drawn = Canvas::new(720, 460);
            a.draw(&mut DrawCx::new(&mut drawn, &mut text, &mut icons, &t, &mut Vec::new()));
            let mut alone = Canvas::new(720, 460);
            draw_rows_alone(&a, &mut DrawCx::new(&mut alone, &mut text, &mut icons, &t, &mut Vec::new()));
            assert!(drawn.raw() == alone.raw(), "cursor at {} (scroll {})", a.cursor, a.scroll);
            checked += 1;
            if a.cursor == 0 {
                break;
            }
            for _ in 0..7 {
                a.edit(&TextInput::Left);
            }
        }
        assert!(checked > 50 && a.scroll == 0, "the cursor walked back to the top");
    }

    fn drawn_caret_pos(a: &mut TextArea, text: &mut TextRenderer, t: &Theme) -> (i32, i32) {
        let w = (a.rect.right() + 20) as u32;
        let h = (a.rect.bottom() + 20) as u32;
        let mut icons = IconRenderer::default();
        let mut unfocused = Canvas::new(w, h);
        a.focused = false;
        a.draw(&mut DrawCx::new(&mut unfocused, text, &mut icons, t, &mut Vec::new()));
        let mut focused = Canvas::new(w, h);
        a.focused = true;
        a.draw(&mut DrawCx::new(&mut focused, text, &mut icons, t, &mut Vec::new()));

        let mut u_gray = vec![0u8; (w * h) as usize];
        let mut f_gray = vec![0u8; (w * h) as usize];
        unfocused.copy_gray(unfocused.bounds(), &mut u_gray, w as usize, false);
        focused.copy_gray(focused.bounds(), &mut f_gray, w as usize, false);
        for y in 0..h as usize {
            for x in 0..w as usize {
                if u_gray[y * w as usize + x] != f_gray[y * w as usize + x] {
                    return (x as i32, y as i32);
                }
            }
        }
        panic!("focused TextArea should draw a caret");
    }

    #[test]
    fn wrapped_rtl_caret_placement() {
        let t = Theme::for_dpi(300);
        let mut text = TextRenderer::new();
        let line_h = t.body.line_height() as i32;

        let mut a = TextArea::new("Note", 500);
        a.place(Rect::new(10, 10, 240, line_h * 2 + t.mm(4.0) + 10));
        let inner = a.rect.inset(t.mm(2.0));
        let width = inner.w - t.mm(1.0);
        let value = "ألف باء تاء ثاء جيم حاء خاء دال";
        a.set_value(value);
        let starts = text.line_starts(value, t.body, width);
        assert!(starts.len() >= 3, "expected at least 3 wrapped RTL rows: {starts:?}");

        // End of wrapped RTL text: scrolled to bottom, caret at left edge.
        let (x_end, y_end) = drawn_caret_pos(&mut a, &mut text, &t);
        assert!(a.scroll > 0, "cursor at end should scroll wrapped RTL TextArea");
        assert!(x_end >= inner.x && x_end <= inner.x + 1, "RTL end caret {x_end} vs {}", inner.x);
        assert!(y_end >= inner.y + line_h, "caret should sit on second visible row: {y_end}");

        // Home: row 0, caret at right edge of row 0.
        a.edit(&TextInput::Home);
        let (x_home, y_home) = drawn_caret_pos(&mut a, &mut text, &t);
        assert_eq!(a.scroll, 0);
        assert!(x_home > inner.x + 20, "row 0 start should be on right: {x_home}");
        assert!(y_home < inner.y + line_h, "row 0 caret y: {y_home}");

        // Advancing within row 0 moves caret left on row 0.
        a.edit(&TextInput::Right);
        let (x_r1, y_r1) = drawn_caret_pos(&mut a, &mut text, &t);
        assert!(x_r1 < x_home, "advancing in row 0 should move caret left: {x_home} -> {x_r1}");
        assert_eq!(y_r1, y_home);

        // Moving to the start of row 1 jumps down one line and back to the right edge.
        a.cursor = starts[1];
        let (x_row1, y_row1) = drawn_caret_pos(&mut a, &mut text, &t);
        assert_eq!(y_row1, y_home + line_h);
        assert!(x_row1 > inner.x + 20, "row 1 start should sit on right edge: {x_row1}");

        // Mixed RTL/LTR wrapped row: embedded LTR moves caret right.
        let mut mixed = TextArea::new("Note", 500);
        mixed.place(Rect::new(10, 10, 260, 300));
        let m_inner = mixed.rect.inset(t.mm(2.0));
        let m_val = "كتاب عنوانه: Hello world! نهاية";
        mixed.set_value(m_val);
        let (mx_end, _) = drawn_caret_pos(&mut mixed, &mut text, &t);
        assert!(mx_end >= m_inner.x && mx_end <= m_inner.x + 1, "mixed end caret {mx_end} vs {}", m_inner.x);
        mixed.cursor = m_val.find("Hello").unwrap();
        let (mx_h, my_h) = drawn_caret_pos(&mut mixed, &mut text, &t);
        mixed.cursor += 4; // after "Hell"
        let (mx_o, my_o) = drawn_caret_pos(&mut mixed, &mut text, &t);
        assert_eq!(my_h, my_o);
        assert!(mx_o > mx_h, "advancing in wrapped embedded LTR should move caret right: {mx_h} -> {mx_o}");
    }
}

#[cfg(test)]
mod multiline_tests {
    use super::*;
    #[test]
    fn return_replaces_selection_preserves_context_and_never_submits() {
        let mut a = TextArea::new("Note", 10);
        a.set_value("AéBC");
        a.edit_multiline(&TextInput::Left);
        assert!(a.edit_multiline(&TextInput::Insert("\n".into())));
        assert_eq!(a.value(), "AéB\nC");
        assert!(a.select(1, 5));
        a.edit_multiline(&TextInput::Insert("\n".into()));
        assert_eq!(a.value(), "A\n\nC");
        let state = a.state();
        assert!(!a.edit_multiline(&TextInput::Submit));
        let mut rebuilt = TextArea::new("Note", 10);
        rebuilt.restore(&state);
        assert_eq!(rebuilt.state(), state);
        assert!(rebuilt.select(1, 3));
        let state = rebuilt.state();
        rebuilt.restore(&state);
        rebuilt.edit_multiline(&TextInput::Backspace);
        assert_eq!(rebuilt.value(), "AC");
        let mut legacy = TextArea::new("Legacy", 10);
        legacy.edit(&TextInput::Insert("A\nB".into()));
        assert_eq!(legacy.value(), "AB");
    }
}
