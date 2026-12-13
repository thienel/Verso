//! A single-line field. Cursor positions always lie on grapheme boundaries.
use std::borrow::Cow;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer, TextStyle, starts_rtl};
use crate::platform::TextInput;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DISABLED_TEXT, INK, INK2, TypeRole};
use crate::ui::widget::{DrawCx, Press, PressEvent};

/// In-memory editing context for a host rebuild, never a persisted setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub value: String,
    pub cursor: usize,
    pub scroll: usize,
    pub selection: Option<(usize, usize)>,
}

#[derive(Default)]
pub struct TextField {
    value: String,
    cursor: usize,
    rect: Rect,
    hit: Rect,
    press: Press,
    pub focused: bool,
    pub disabled: bool,
    reference: bool,
    sensitive: bool,
    search: bool,
    clear_press: Press,
    /// The most characters typing can reach.
    pub limit: Option<usize>,
    /// Shown while empty and unfocused.
    pub placeholder: &'static str,
}

impl TextField {
    pub fn search() -> Self {
        Self { search: true, ..Self::contextual("Search in book") }
    }
    pub fn rect(&self) -> Rect {
        self.rect
    }
    pub fn clear_rect(&self) -> Rect {
        {
            let size = self.rect.h * 40 / 56;
            Rect::new(self.rect.right() - size, self.rect.center().y - size / 2, size, size)
        }
    }
    pub fn contextual(placeholder: &'static str) -> Self {
        Self { reference: true, ..Self::new(placeholder) }
    }
    pub fn state(&self) -> EditState {
        if self.sensitive {
            return EditState::default();
        }
        EditState { value: self.value.clone(), cursor: self.cursor, scroll: 0, selection: None }
    }
    pub fn restore(&mut self, state: &EditState) {
        self.value.clone_from(&state.value);
        self.cursor = snap(&self.value, state.cursor.min(self.value.len()));
        self.press = Press::default();
    }
    /// Obscure explicit credential drafts and exclude them from rebuild state.
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    pub fn new(placeholder: &'static str) -> Self {
        Self { placeholder, ..Self::default() }
    }
    /// Replace the contextual draft without manufacturing key events.
    pub fn set_value(&mut self, value: &str) {
        self.value = value.chars().filter(|c| !c.is_control()).collect();
        self.cursor = self.value.len();
        self.press = Press::default();
    }

    /// Exact integer parsing, independent of a pagination bound or digit cap.
    /// Invalid/overflowing drafts emit no action; the owner chooses error copy
    /// and whether dismissal restores a previous value or keeps the draft.
    pub fn integer(&self, min: u64, max: u64) -> Option<u64> {
        if self.value.is_empty() || !self.value.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        self.value.parse::<u64>().ok().filter(|n| min <= *n && *n <= max)
    }

    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn place(&mut self, rect: Rect) {
        if self.rect != rect || self.hit != rect {
            self.press = Press::default();
        }
        self.rect = rect;
        self.hit = rect;
    }
    /// A contextual field can keep its 34 px outline inside a disjoint 44 px
    /// edit allocation. Layout allocation belongs to the owner, as for Button.
    pub fn place_with_hit(&mut self, visual: Rect, hit: Rect) -> bool {
        if visual.is_empty()
            || hit.x > visual.x
            || hit.y > visual.y
            || hit.right() < visual.right()
            || hit.bottom() < visual.bottom()
        {
            return false;
        }
        if self.rect != visual || self.hit != hit {
            self.press = Press::default();
        }
        self.rect = visual;
        self.hit = hit;
        true
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        if self.disabled {
            self.press = Press::default();
            return false;
        }
        if self.search && !self.value.is_empty() {
            if self.clear_press.on_gesture(g, self.clear_rect()) == Some(PressEvent::Tap) {
                self.set_value("");
                self.focused = true;
                return true;
            }
        } else {
            self.clear_press = Press::default();
        }
        matches!(self.press.on_gesture(g, self.hit), Some(PressEvent::Tap | PressEvent::LongPressEnd))
    }
    /// Returns true only when the text changed (cursor movement is still drawn).
    pub fn edit(&mut self, input: &TextInput) -> bool {
        if self.disabled {
            return false;
        }
        if let (TextInput::Insert(text), Some(limit)) = (input, self.limit) {
            let room = limit.saturating_sub(self.value.chars().count());
            let text = text.chars().filter(|c| !c.is_control()).take(room).collect();
            return edit(&mut self.value, &mut self.cursor, &TextInput::Insert(text));
        }
        edit(&mut self.value, &mut self.cursor, input)
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.draw_style(cx, false);
    }

    /// Text/caret rendering for hosts that own an underlined search allocation.
    pub fn draw_plain(&self, cx: &mut DrawCx) {
        self.draw_style(cx, true);
    }

    fn draw_style(&self, cx: &mut DrawCx, plain: bool) {
        let t = cx.theme;
        let fg = if self.disabled { DISABLED_TEXT } else { INK };
        let style = if plain {
            t.body
        } else if self.search {
            t.text(TypeRole::Body).size(t.px_f32(14.))
        } else if self.reference {
            t.text(TypeRole::Body).size(t.px_f32(15.0))
        } else {
            t.body
        }
        .gray(fg);
        if !plain {
            cx.canvas.stroke_rounded_rect(
                self.rect,
                if self.search || self.reference { 0.0 } else { t.radius },
                if self.search { t.px_f32(if self.focused { 2. } else { 1. }) } else { t.border as f32 },
                if self.search && !self.focused { crate::ui::theme::SECONDARY } else { fg },
            );
        }
        let inner = if plain {
            self.rect
        } else if self.search {
            cx.icon(
                crate::gfx::Icon::ReaderSearch,
                Rect::new(self.rect.x + t.px(12.), self.rect.y, t.px(15.), self.rect.h),
                t.px(15.),
                INK2,
            );
            if !self.value.is_empty() {
                let c = self.clear_rect().center();
                cx.canvas.fill_circle(c.x as f32, c.y as f32, t.px_f32(9.), INK2);
                cx.icon(crate::gfx::Icon::Close, self.clear_rect(), t.px(10.), crate::ui::theme::PAPER);
            }
            Rect::new(
                self.rect.x + t.px(35.),
                self.rect.y,
                self.rect.w - t.px(35.) - if self.value.is_empty() { t.px(12.) } else { t.px(40.) },
                self.rect.h,
            )
        } else {
            self.rect.inset_xy(if self.reference { t.px(10.0) } else { t.mm(2.0) }, 0)
        };
        if self.value.is_empty() && (!self.focused || self.search) {
            cx.line(self.placeholder, style.gray(INK2), inner, HAlign::Left);
            if !self.focused {
                return;
            }
        }
        let obscured;
        let (value, cursor) = if self.sensitive {
            obscured = "•".repeat(self.value.graphemes(true).count());
            (obscured.as_str(), self.value[..self.cursor].graphemes(true).count() * "•".len())
        } else {
            (self.value.as_str(), self.cursor)
        };
        let budget = (inner.w - t.mm(2.0)).max(1) as f32;
        let start = scroll_start(cx.text, value, cursor, style, budget);
        let (shown, lead) = visible(value, start);
        cx.line(&shown, style, inner, HAlign::Left);
        if self.focused && !self.disabled {
            let caret = cx.text.line_caret_x(&shown, cursor - start + lead, style, inner.w as f32);
            let x = inner.x + caret.ceil() as i32;
            cx.fill(
                Rect::new(x.min(inner.right() - t.hairline), inner.y + t.mm(2.0), t.hairline, inner.h - t.mm(4.0)),
                INK,
            );
        }
    }
}

/// Where the field's shown text starts: the earliest grapheme start whose
/// text up to the cursor fits in `budget` (widths only grow going back),
/// found by bisection instead of shaping each. Text that fits whole is
/// measured once.
fn scroll_start(text: &mut TextRenderer, value: &str, cursor: usize, style: TextStyle, budget: f32) -> usize {
    if text.width(&value[..cursor], style) <= budget {
        return 0;
    }
    let starts: Vec<usize> = value[..cursor].grapheme_indices(true).map(|(i, _)| i).collect();
    let first_fit = starts.partition_point(|&i| text.width(&value[i..cursor], style) > budget);
    starts.get(first_fit).copied().unwrap_or(cursor)
}

/// The text shown from `start`, and the byte length of what was put before
/// it. A scrolled field keeps the direction of the whole value, set by its
/// first strong character, even when the visible part starts with a letter of
/// the other direction: a left or right mark in front carries it.
fn visible(value: &str, start: usize) -> (Cow<'_, str>, usize) {
    let tail = &value[start..];
    let rtl = starts_rtl(value);
    if start == 0 || rtl == starts_rtl(tail) {
        return (Cow::Borrowed(tail), 0);
    }
    let mark = if rtl { '\u{200F}' } else { '\u{200E}' };
    (Cow::Owned(format!("{mark}{tail}")), mark.len_utf8())
}

/// The grapheme boundary at or after `at`.
pub(super) fn snap(value: &str, at: usize) -> usize {
    let mut c = GraphemeCursor::new(at, value.len(), true);
    if c.is_boundary(value, 0).unwrap_or(true) {
        return at;
    }
    c.next_boundary(value, 0).ok().flatten().unwrap_or(value.len())
}

/// Applies one edit to `value` at `cursor` (a byte offset kept on grapheme
/// boundaries). Inserted control characters are dropped. Returns true only
/// when the text changed. Shared by the single-line field and the text area.
pub(crate) fn edit(value: &mut String, cursor: &mut usize, input: &TextInput) -> bool {
    // Edits only insert or delete, so the length tells whether one changed it.
    let len = value.len();
    let previous =
        |value: &str, cursor: usize| value[..cursor].grapheme_indices(true).next_back().map_or(0, |(i, _)| i);
    let next = |value: &str, cursor: usize| value[cursor..].graphemes(true).next().map_or(cursor, |g| cursor + g.len());
    match input {
        TextInput::Insert(text) => {
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            value.insert_str(*cursor, &text);
            *cursor += text.len();
            // An inserted combining mark/ZWJ may merge with adjacent text.
            *cursor = snap(value, *cursor);
        }
        TextInput::Backspace => {
            let start = previous(value, *cursor);
            value.replace_range(start..*cursor, "");
            *cursor = start;
        }
        TextInput::Delete => {
            let end = next(value, *cursor);
            value.replace_range(*cursor..end, "");
        }
        TextInput::Left => *cursor = previous(value, *cursor),
        TextInput::Right => *cursor = next(value, *cursor),
        TextInput::Home => *cursor = 0,
        TextInput::End => *cursor = value.len(),
        TextInput::Clear => {
            value.clear();
            *cursor = 0;
        }
        TextInput::Submit | TextInput::Dismiss => {}
    }
    *cursor = snap(value, *cursor);
    value.len() != len
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer};
    use crate::ui::theme::Theme;

    fn drawn_caret_x(f: &mut TextField, text: &mut TextRenderer, t: &Theme) -> i32 {
        let w = (f.rect.right() + 20) as u32;
        let h = (f.rect.bottom() + 20) as u32;
        let mut icons = IconRenderer::default();
        let mut unfocused = Canvas::new(w, h);
        f.focused = false;
        f.draw(&mut DrawCx::new(&mut unfocused, text, &mut icons, t, &mut Vec::new()));
        let mut focused = Canvas::new(w, h);
        f.focused = true;
        f.draw(&mut DrawCx::new(&mut focused, text, &mut icons, t, &mut Vec::new()));

        let mut u_gray = vec![0u8; (w * h) as usize];
        let mut f_gray = vec![0u8; (w * h) as usize];
        unfocused.copy_gray(unfocused.bounds(), &mut u_gray, w as usize, false);
        focused.copy_gray(focused.bounds(), &mut f_gray, w as usize, false);
        let y = (f.rect.y + f.rect.h / 2) as usize;
        (0..w as usize)
            .find(|&x| u_gray[y * w as usize + x] != f_gray[y * w as usize + x])
            .expect("focused TextField should draw a caret") as i32
    }

    #[test]
    fn sensitive_fields_render_only_bullets_and_exclude_rebuild_values() {
        let t = Theme::for_dpi(167);
        let render = |value: &str| {
            let mut f = TextField::new("Key").sensitive();
            f.place(Rect::new(10, 10, 450, 70));
            f.focused = true;
            f.edit(&TextInput::Insert(value.into()));
            assert_eq!(f.state(), EditState::default());
            let mut canvas = Canvas::new(480, 100);
            f.draw(&mut DrawCx::new(
                &mut canvas,
                &mut TextRenderer::new(),
                &mut IconRenderer::default(),
                &t,
                &mut Vec::new(),
            ));
            let mut pixels = vec![0; 480 * 100];
            canvas.copy_gray(canvas.bounds(), &mut pixels, 480, false);
            pixels
        };
        assert_eq!(
            render("synthetic1"),
            render("different2"),
            "different equal-length secrets must never shape their letters"
        );
    }

    #[test]
    fn edits_whole_graphemes_and_inserts_at_cursor() {
        let mut f = TextField::default();
        f.edit(&TextInput::Insert("Яe\u{301}👩‍👩‍👧‍👦Z".into()));
        f.edit(&TextInput::Left);
        f.edit(&TextInput::Backspace);
        assert_eq!(f.value(), "Яe\u{301}Z");
        f.edit(&TextInput::Left);
        f.edit(&TextInput::Delete);
        assert_eq!(f.value(), "ЯZ");
        f.edit(&TextInput::Insert("ё".into()));
        assert_eq!(f.value(), "ЯёZ");
        f.edit(&TextInput::Home);
        assert!(!f.edit(&TextInput::Backspace));
        f.edit(&TextInput::End);
        assert!(!f.edit(&TextInput::Delete));
        f.edit(&TextInput::Clear);
        assert_eq!(f.value(), "");
        f.edit(&TextInput::Insert("e".into()));
        f.edit(&TextInput::Insert("\u{301}".into()));
        f.edit(&TextInput::Backspace);
        assert!(f.value().is_empty());
    }

    #[test]
    fn scroll_start_is_the_bisection_over_every_grapheme() {
        let style = crate::ui::theme::Theme::for_dpi(300).body;
        let mut text = TextRenderer::new();
        let value = "Short then much longer text, Яé 👩‍👩‍👧‍👦 and more words to scroll past";
        for budget in [40.0, 300.0, 5000.0] {
            for (cursor, _) in value.grapheme_indices(true).chain([(value.len(), "")]) {
                let starts: Vec<usize> = value[..cursor].grapheme_indices(true).map(|(i, _)| i).collect();
                let first_fit = starts.partition_point(|&i| text.width(&value[i..cursor], style) > budget);
                let old = starts.get(first_fit).copied().unwrap_or(cursor);
                assert_eq!(scroll_start(&mut text, value, cursor, style, budget), old, "{budget} {cursor}");
            }
        }
    }

    #[test]
    fn rtl_caret_position_and_scroll_start_on_overflow() {
        let t = Theme::for_dpi(300);
        let mut text = TextRenderer::new();

        // Pure RTL fitting inside the field.
        let mut f = TextField::default();
        f.place(Rect::new(10, 10, 420, 70));
        let inner = f.rect.inset_xy(t.mm(2.0), 0);
        f.edit(&TextInput::Insert("ألف باء".into()));
        let x_end = drawn_caret_x(&mut f, &mut text, &t);
        assert!(
            x_end >= inner.x && x_end <= inner.x + 1,
            "RTL logical end should place caret at left edge: {x_end} vs {}",
            inner.x
        );

        f.edit(&TextInput::Home);
        let x_home = drawn_caret_x(&mut f, &mut text, &t);
        assert!(x_home > inner.x + 20, "RTL logical start should sit at right edge: {x_home}");

        for _ in 0..4 {
            f.edit(&TextInput::Right);
        }
        let x_mid = drawn_caret_x(&mut f, &mut text, &t);
        assert!(x_mid > x_end && x_mid < x_home, "mid caret {x_mid} should sit between {x_end} and {x_home}");

        // Mixed RTL/LTR: logical Right moves left in RTL and right in LTR.
        let mut mixed = TextField::default();
        mixed.place(Rect::new(10, 10, 500, 70));
        mixed.edit(&TextInput::Insert("ألف hello باء".into()));
        mixed.edit(&TextInput::Home);
        let rtl_0 = drawn_caret_x(&mut mixed, &mut text, &t);
        mixed.edit(&TextInput::Right);
        let rtl_1 = drawn_caret_x(&mut mixed, &mut text, &t);
        assert!(rtl_1 < rtl_0, "advancing in RTL should move caret left: {rtl_0} -> {rtl_1}");

        // The cursor is now just after the 'h' of "hello" (5 graphemes from the start).
        for _ in 0..4 {
            mixed.edit(&TextInput::Right);
        }
        let ltr_0 = drawn_caret_x(&mut mixed, &mut text, &t);
        mixed.edit(&TextInput::Right);
        mixed.edit(&TextInput::Right);
        let ltr_2 = drawn_caret_x(&mut mixed, &mut text, &t);
        assert!(ltr_2 > ltr_0, "advancing in embedded LTR should move caret right: {ltr_0} -> {ltr_2}");

        // Overflowing RTL: scroll_start keeps cursor visible and caret stays inside inner.
        let mut over = TextField::default();
        over.place(Rect::new(10, 10, 220, 70));
        let inner = over.rect.inset_xy(t.mm(2.0), 0);
        let budget = (inner.w - t.mm(2.0)).max(1) as f32;
        over.edit(&TextInput::Insert("ألف باء تاء ثاء جيم حاء خاء دال".into()));
        assert!(scroll_start(&mut text, over.value(), over.cursor, t.body, budget) > 0);
        let x_over_end = drawn_caret_x(&mut over, &mut text, &t);
        assert!(x_over_end >= inner.x && x_over_end <= inner.x + 1, "overflow end caret {x_over_end} vs {}", inner.x);

        over.edit(&TextInput::Home);
        assert_eq!(scroll_start(&mut text, over.value(), over.cursor, t.body, budget), 0);
        let x_over_home = drawn_caret_x(&mut over, &mut text, &t);
        assert!(x_over_home > inner.x + 20 && x_over_home < inner.right(), "home caret {x_over_home} out of {inner:?}");

        for _ in 0..16 {
            over.edit(&TextInput::Right);
        }
        assert!(scroll_start(&mut text, over.value(), over.cursor, t.body, budget) > 0);
        let x_over_mid = drawn_caret_x(&mut over, &mut text, &t);
        assert!(x_over_mid >= inner.x && x_over_mid < inner.right(), "mid caret {x_over_mid} out of {inner:?}");

        // A left-to-right value keeps its direction once the visible part starts
        // with Arabic: its Latin tail stays at the right.
        let mut ltr = TextField::default();
        ltr.place(Rect::new(10, 10, 220, 70));
        ltr.edit(&TextInput::Insert("Harry Potter ألف باء تاء ثاء جيم حاء خاء abc".into()));
        assert!(scroll_start(&mut text, ltr.value(), ltr.cursor, t.body, budget) > 0);
        let x_tail = drawn_caret_x(&mut ltr, &mut text, &t);
        assert!(x_tail > inner.x + inner.w / 2, "end of an LTR value should sit at the right: {x_tail}");
    }
}

#[cfg(test)]
mod contextual_tests {
    use super::*;
    #[test]
    fn contextual_validation_is_exact_and_disabled_editing_never_emits_a_value() {
        let mut f = TextField::contextual("Value");
        for (value, expected) in [
            ("10000", Some(10000)),
            ("0", None),
            ("", None),
            ("1.5", None),
            ("+1", None),
            ("18446744073709551616", None),
        ] {
            f.set_value(value);
            assert_eq!(f.integer(1, 10000), expected);
        }
        assert!(f.place_with_hit(Rect::new(0, 5, 52, 34), Rect::new(0, 0, 52, 44)));
        let at = crate::geom::Point::new(26, 2);
        f.on_gesture(&Gesture::Down(at));
        assert!(f.on_gesture(&Gesture::Tap(at)), "the edit target extends beyond the visible outline");
        assert_eq!(f.rect, Rect::new(0, 5, 52, 34));
        f.set_value("Яé");
        f.edit(&TextInput::Left);
        let state = f.state();
        f.place(Rect::new(10, 10, 200, 44));
        assert_eq!(f.state(), state, "placing does not move the cursor");
        let mut rebuilt = TextField::contextual("Value");
        rebuilt.restore(&state);
        assert_eq!(rebuilt.state(), state);
        rebuilt.disabled = true;
        assert!(!rebuilt.edit(&TextInput::Clear));
        assert_eq!(rebuilt.state(), state);
    }
}
