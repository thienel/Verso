//! Bottom keyboard overlay; its owner consumes every touch while it is open.
//! It types in the layouts enabled in Settings → Display → Interface → Keyboard layouts
//! (`Settings::keyboard_layouts`); the Globe key cycles them and is left
//! out, its slot going to Space, when only one is enabled.
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextStyle, Weight};
use crate::platform::{RefreshMode, TextInput};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{FILL, INK, INK_FILL, INK3, LINE, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};

/// A layout the keyboard can type in, saved by its language code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyboardLayout {
    En,
    De,
    Da,
    No,
    Sv,
    Ru,
    Uk,
    Ar,
    He,
}

impl KeyboardLayout {
    /// Every layout, in the order the Globe key cycles them.
    pub const ALL: [KeyboardLayout; 9] =
        [Self::En, Self::De, Self::Da, Self::No, Self::Sv, Self::Ru, Self::Uk, Self::Ar, Self::He];

    /// Its name on the Space key and in Settings.
    pub fn name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::De => "Deutsch",
            Self::Da => "Dansk",
            Self::No => "Norsk",
            Self::Sv => "Svenska / Suomi",
            Self::Ru => "Русский",
            Self::Uk => "Українська",
            Self::Ar => "العربية",
            Self::He => "עברית",
        }
    }

    /// Half-units across, the three letter rows, the second row's offset
    /// and the width of Shift and Backspace beside the third.
    fn rows(self) -> (i32, &'static str, &'static str, i32, &'static str, i32) {
        match self {
            Self::Ru => (24, "йцукенгшщзхъ", "фывапролджэё", 0, "ячсмитьбю", 3),
            // Ґ sits right of Є, where ISO keyboards have it.
            Self::Uk => (24, "йцукенгшщзхї", "фівапролджєґ", 0, "ячсмитьбю", 3),
            Self::Ar => (24, "ضصثقفغعهخحجد", "شسيبلاتنمكطذ", 0, "ئءؤرىةوزظ", 3),
            Self::He => (24, "קראטוןםפ", "שדגכעיחלךף", 2, "זסבהנמצתץ", 3),
            Self::De => (22, "qwertzuiopü", "asdfghjklöä", 0, "yxcvbnmß", 3),
            Self::Da => (22, "qwertyuiopå", "asdfghjklæø", 0, "zxcvbnm", 4),
            Self::No => (22, "qwertyuiopå", "asdfghjkløæ", 0, "zxcvbnm", 4),
            Self::Sv => (22, "qwertyuiopå", "asdfghjklöä", 0, "zxcvbnm", 4),
            Self::En => (20, "qwertyuiop", "asdfghjkl", 1, "zxcvbnm", 3),
        }
    }
}

/// `layouts` without repeats, in `KeyboardLayout::ALL`'s order; English
/// when none is left.
pub fn fix_keyboard_layouts(layouts: impl IntoIterator<Item = KeyboardLayout>) -> Vec<KeyboardLayout> {
    let mut fixed: Vec<_> = layouts.into_iter().collect();
    fixed.sort();
    fixed.dedup();
    if fixed.is_empty() {
        fixed.push(KeyboardLayout::En);
    }
    fixed
}

/// Maximum interval between two Shift taps to engage Caps Lock.
const SHIFT_DOUBLE_TAP: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shift {
    #[default]
    Off,
    /// Capitalises the next letter, then turns off.
    Once,
    /// Stays on until Shift is tapped again (or layout changes).
    Locked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyAction {
    /// Types the letter, or its capital while Shift is on.
    Letter(char),
    /// Types the character as it is: digits, punctuation, Space.
    Char(char),
    Input(TextInput),
    Backspace,
    Language,
    Shift,
    Symbols,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyStyle {
    Letter,
    Space,
    Function,
    Active,
    Primary,
}

#[derive(Clone, Copy, Debug)]
enum KeyFace {
    Text(&'static str),
    /// A character key's character (`Key::char`); a letter shows its
    /// capital while Shift is on.
    Char,
    Icon(Icon),
}

/// The character Shift gives `ch`: a one-character capital (so ß stays ß
/// rather than turning into "SS"), or an Arabic hamza/tashkeel alternate.
fn shifted(ch: char) -> char {
    match ch {
        'ا' => 'أ',
        'غ' => 'إ',
        'ى' => 'آ',
        'ض' => '\u{064E}', // fatha
        'ص' => '\u{064B}', // fathatan
        'ث' => '\u{064F}', // damma
        'ق' => '\u{064C}', // dammatan
        'ش' => '\u{0650}', // kasra
        'س' => '\u{064D}', // kasratan
        'ذ' => '\u{0651}', // shadda
        'ء' => '\u{0652}', // sukun
        _ => {
            let mut upper = ch.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(capital), None) => capital,
                _ => ch,
            }
        }
    }
}

struct Key {
    face: KeyFace,
    style: KeyStyle,
    rect: Rect,
    hit: Rect,
    press: Press,
    action: KeyAction,
}

impl Key {
    fn new(face: KeyFace, style: KeyStyle, action: KeyAction, rect: Rect, gap: i32) -> Self {
        Self { face, style, rect, hit: rect.inset(-gap / 2), press: Press::default(), action }
    }

    /// The character a character key shows and types.
    fn char(&self, shift: Shift) -> Option<char> {
        match self.action {
            KeyAction::Letter(ch) if shift != Shift::Off => Some(shifted(ch)),
            KeyAction::Letter(ch) | KeyAction::Char(ch) => Some(ch),
            _ => None,
        }
    }

    fn draw(&self, cx: &mut DrawCx, shift: Shift, reference: bool, numeric: bool) {
        let t = cx.theme;
        let (r, radius, border) = (self.rect, t.radius, t.border as f32);
        if reference {
            cx.canvas.fill_rounded_rect(r, radius, PAPER);
        }
        let key_border = if reference { crate::ui::theme::RULE } else { INK };
        let pressed = self.press.is_down();
        // Shift shows its state; letters show their case at draw time, so
        // Shift taps don't lay the keys out again.
        let (style, caps_bar) = match self.action {
            KeyAction::Shift if shift != Shift::Off => (KeyStyle::Active, shift == Shift::Locked),
            _ => (self.style, false),
        };
        let dark = matches!(style, KeyStyle::Active | KeyStyle::Primary);
        let fg = if pressed {
            cx.hint(r, RefreshMode::Fast);
            if dark {
                cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                INK
            } else {
                cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                PAPER
            }
        } else {
            match style {
                KeyStyle::Letter => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                    INK
                }
                KeyStyle::Space => {
                    cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                    INK3
                }
                KeyStyle::Function => {
                    cx.canvas.fill_rounded_rect(r, radius, if reference { PAPER } else { FILL });
                    cx.canvas.stroke_rounded_rect(r, radius, border, key_border);
                    INK
                }
                KeyStyle::Active | KeyStyle::Primary => {
                    cx.canvas.fill_rounded_rect(r, radius, INK_FILL);
                    PAPER
                }
            }
        };
        let mut buf = [0; 4];
        let label = match self.face {
            KeyFace::Icon(icon) => {
                let size = if reference {
                    t.px(match icon {
                        Icon::KeyboardBackspace | Icon::KeyboardEnter => 18.0,
                        Icon::KeyboardLeft | Icon::KeyboardRight => 14.0,
                        Icon::Globe => 15.0,
                        _ => 16.0,
                    })
                } else {
                    t.pt(10.5) as i32
                };
                cx.icon(icon, r, size, fg);
                if reference && caps_bar {
                    cx.fill(Rect::new(r.center().x - t.px(4.0), r.bottom() - t.px(6.0), t.px(8.0), t.hairline), fg);
                }
                return;
            }
            KeyFace::Text(label) => label,
            KeyFace::Char => self.char(shift).unwrap_or_default().encode_utf8(&mut buf),
        };
        let text = if reference {
            Keyboard::reference_style(style, numeric, t).gray(fg)
        } else {
            match style {
                KeyStyle::Letter => TextStyle::new(t.pt(10.5), Weight::Regular, Family::Sans).gray(fg),
                KeyStyle::Function | KeyStyle::Active => {
                    TextStyle::new(t.pt(9.5), Weight::Regular, Family::Sans).gray(fg)
                }
                KeyStyle::Primary => t.button.gray(fg),
                KeyStyle::Space => t.small.gray(fg),
            }
        };
        if caps_bar {
            let bar_h = t.border + 1;
            let text_rect = Rect::new(r.x, r.y - bar_h, r.w, r.h);
            cx.line(label, text, text_rect.inset_xy(t.mm(0.8), 0), HAlign::Center);
            let bar_w = (text.size * 0.8).round() as i32;
            let bar_y = r.center().y + (text.size * 0.52).round() as i32;
            cx.canvas.fill_rect(Rect::new(r.center().x - bar_w / 2, bar_y, bar_w, bar_h), fg);
        } else {
            cx.line(label, text, r.inset_xy(if reference { t.px(1.0) } else { t.mm(0.8) }, 0), HAlign::Center);
        }
    }
}

/// Editing mode across a host-owned relayout; transient presses are excluded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyboardState {
    language: usize,
    shift: Shift,
    symbols: bool,
}

#[derive(Default)]
pub struct Keyboard {
    pub visible: bool,
    /// The enabled layouts; empty types in English.
    layouts: Vec<KeyboardLayout>,
    /// The current layout's index in `layouts`.
    language: usize,
    shift: Shift,
    shift_at: Option<Instant>,
    symbols: bool,
    rect: Rect,
    screen: Rect,
    keys: Vec<Key>,
    outside: bool,
    /// The submit key's label; empty means "Search".
    submit: &'static str,
    reference: bool,
    numeric: bool,
    active: bool,
    omit_submit: bool,
    contextual_action: Option<TextInput>,
}

impl Keyboard {
    /// A keyboard typing in `layouts` (`Settings::keyboard_layouts`),
    /// starting with the first.
    pub fn new(layouts: &[KeyboardLayout]) -> Self {
        Self { layouts: fix_keyboard_layouts(layouts.iter().copied()), ..Self::default() }
    }

    /// Adopted text keyboard; existing language/editing behavior is retained.
    pub fn reference(layouts: &[KeyboardLayout], submit: Option<&'static str>) -> Self {
        Self {
            reference: true,
            omit_submit: submit.is_none(),
            submit: submit.unwrap_or_default(),
            ..Self::new(layouts)
        }
    }

    /// Host-defined action in the frozen terminal-key slot. Multiline Return
    /// is editing input, not Submit; None keeps persistent panel actions alone.
    pub fn reference_action(layouts: &[KeyboardLayout], action: Option<(&'static str, TextInput)>) -> Self {
        let mut keyboard = Self::reference(layouts, action.as_ref().map(|(label, _)| *label));
        keyboard.contextual_action = action.map(|(_, input)| input);
        keyboard
    }

    /// Contextual digits, Backspace and Enter only. Range and submission belong
    /// to the field's owner; this does not navigate or implement pagination.
    pub fn numeric() -> Self {
        Self { reference: true, numeric: true, ..Self::default() }
    }

    pub fn state(&self) -> KeyboardState {
        KeyboardState { language: self.language, shift: self.shift, symbols: self.symbols }
    }

    /// Call before place; restoring never manufactures a key or a submit.
    pub fn restore(&mut self, state: &KeyboardState) {
        self.language = state.language.min(self.layouts.len().saturating_sub(1));
        self.shift = state.shift;
        self.symbols = state.symbols;
        self.shift_at = None;
        self.active = false;
    }

    /// The layouts it types in, as `new` fixed them.
    pub fn layouts(&self) -> &[KeyboardLayout] {
        &self.layouts
    }

    fn layout(&self) -> KeyboardLayout {
        self.layouts.get(self.language).copied().unwrap_or(KeyboardLayout::En)
    }

    /// The Globe key shows with more than one layout to cycle.
    fn has_globe(&self) -> bool {
        self.layouts.len() > 1
    }

    /// Starts on the symbols layer, whose first row is the digits, or on
    /// letters; call before `place`.
    pub fn set_symbols(&mut self, on: bool) {
        self.symbols = on;
        self.shift = Shift::Off;
        self.shift_at = None;
    }

    /// Names the submit key (for example "Save"); call before `place`.
    pub fn set_submit(&mut self, label: &'static str) {
        self.submit = label;
    }

    pub fn place(&mut self, screen: Rect, t: &Theme) {
        self.screen = screen;
        self.keys.clear();
        self.outside = true;
        self.active = false; // relayout cancels presses; orphan lifts cannot type
        let wide = screen.w > screen.h;
        let key_h = if self.reference {
            t.px(if self.numeric {
                42.0
            } else if wide {
                32.0
            } else {
                40.0
            })
        } else {
            t.target
        };
        let pad = if self.reference {
            t.px(if self.numeric {
                8.0
            } else if wide {
                5.0
            } else {
                6.0
            })
        } else {
            t.mm(1.5)
        };
        let gap = if self.reference { t.px(if wide && !self.numeric { 5.0 } else { 6.0 }) } else { t.mm(0.65).max(1) };
        let h = if self.reference {
            t.px(if self.numeric {
                202.0
            } else if wide {
                153.0
            } else {
                190.0
            })
        } else {
            4 * key_h + 5 * gap
        };
        self.rect = Rect::new(screen.x, screen.bottom() - h, screen.w, h);
        let x0 = screen.x + pad;
        let w_span = screen.w - 2 * pad + gap;

        let mut y = self.rect.y + if self.reference { pad } else { gap };
        if self.numeric {
            for (i, ch) in "123456789⌫0↵".chars().enumerate() {
                let (face, style, action) = match ch {
                    '⌫' => (KeyFace::Icon(Icon::KeyboardBackspace), KeyStyle::Function, KeyAction::Backspace),
                    '↵' => {
                        (KeyFace::Icon(Icon::KeyboardEnter), KeyStyle::Primary, KeyAction::Input(TextInput::Submit))
                    }
                    _ => (KeyFace::Char, KeyStyle::Letter, KeyAction::Char(ch)),
                };
                let col = i as i32 % 3;
                self.add_key(
                    col,
                    col + 1,
                    3,
                    y + i as i32 / 3 * (key_h + gap),
                    x0,
                    w_span,
                    key_h,
                    gap,
                    face,
                    style,
                    action,
                );
            }
            return;
        }
        if self.reference {
            self.place_reference_text(x0, y, screen.w - 2 * pad, key_h, gap);
            return;
        }
        if self.symbols {
            self.add_chars("1234567890", 0, 20, y, x0, w_span, key_h, gap, false);
            y += key_h + gap;
            self.add_chars("-_'\".,:;!?", 0, 20, y, x0, w_span, key_h, gap, false);
            y += key_h + gap;
            self.add_chars("()/&+@#%=", 0, 20, y, x0, w_span, key_h, gap, false);
            self.add_key(
                18,
                20,
                20,
                y,
                x0,
                w_span,
                key_h,
                gap,
                KeyFace::Text("⌫"),
                KeyStyle::Function,
                KeyAction::Backspace,
            );
            y += key_h + gap;
        } else {
            let (total_half, row1, row2, row2_offset, row3, side_span) = self.layout().rows();
            let row1_offset = (total_half - row1.chars().count() as i32 * 2) / 2;
            self.add_chars(row1, row1_offset, total_half, y, x0, w_span, key_h, gap, true);
            y += key_h + gap;
            self.add_chars(row2, row2_offset, total_half, y, x0, w_span, key_h, gap, true);
            y += key_h + gap;
            self.add_key(
                0,
                side_span,
                total_half,
                y,
                x0,
                w_span,
                key_h,
                gap,
                KeyFace::Text("⇧"),
                KeyStyle::Function,
                KeyAction::Shift,
            );
            self.add_chars(row3, side_span, total_half, y, x0, w_span, key_h, gap, true);
            self.add_key(
                total_half - side_span,
                total_half,
                total_half,
                y,
                x0,
                w_span,
                key_h,
                gap,
                KeyFace::Text("⌫"),
                KeyStyle::Function,
                KeyAction::Backspace,
            );
            y += key_h + gap;
        }

        // Shared bottom row, always 10 units (20 half-units) wide:
        // 123/ABC (1.5) · Globe (1) · Space (4) · ← (1) · → (1) · Search/Save (1.5)
        // Without Globe, Space takes its slot (5).
        let sym_label = if self.symbols { "ABC" } else { "123" };
        let lang_label = self.layout().name();
        let submit_label = if self.submit.is_empty() { "Search" } else { self.submit };
        let mut bottom = vec![(0, 3, KeyFace::Text(sym_label), KeyStyle::Function, KeyAction::Symbols)];
        if self.has_globe() {
            bottom.push((3, 5, KeyFace::Icon(Icon::Globe), KeyStyle::Function, KeyAction::Language));
        }
        let space_start = if self.has_globe() { 5 } else { 3 };
        let space_end = if self.omit_submit { 16 } else { 13 };
        bottom.extend([
            (space_start, space_end, KeyFace::Text(lang_label), KeyStyle::Space, KeyAction::Char(' ')),
            (space_end, space_end + 2, KeyFace::Text("←"), KeyStyle::Function, KeyAction::Input(TextInput::Left)),
            (space_end + 2, space_end + 4, KeyFace::Text("→"), KeyStyle::Function, KeyAction::Input(TextInput::Right)),
        ]);
        if !self.omit_submit {
            bottom.push((17, 20, KeyFace::Text(submit_label), KeyStyle::Primary, KeyAction::Input(TextInput::Submit)));
        }
        for (u0, u1, face, style, action) in bottom {
            self.add_key(u0, u1, 20, y, x0, w_span, key_h, gap, face, style, action);
        }
    }

    /// Frozen TextKeyboard flex geometry. Language/edit intent still uses the
    /// same Key/Press path as native callers. Other enabled native layouts
    /// retain their rows, using their existing side-key proportion.
    fn place_reference_text(&mut self, x: i32, mut y: i32, width: i32, height: i32, gap: i32) {
        let (total, row1, row2, offset, row3, side) = self.layout().rows();
        let rows = if self.symbols { ["1234567890", "-_\'\".,:;!?", "()/&+@#%="] } else { [row1, row2, row3] };
        for (index, row) in rows.into_iter().enumerate() {
            let inset = if index == 1 && !self.symbols { (width * offset / total).max(0) } else { 0 };
            let side_fraction = match self.layout() {
                KeyboardLayout::En => 0.13,
                KeyboardLayout::Da => 0.18,
                KeyboardLayout::Ru => 0.125,
                _ => side as f32 / total as f32,
            };
            let side_w = (width as f32 * side_fraction).round() as i32;
            let leading = if index == 2 && !self.symbols { side_w + gap } else { 0 };
            let trailing = if index == 2 {
                (if self.symbols { (width as f32 * 0.1).round() as i32 } else { side_w }) + gap
            } else {
                0
            };
            let letters = Rect::new(x + inset + leading, y, width - 2 * inset - leading - trailing, height);
            let count = row.chars().count();
            for (i, ch) in row.chars().enumerate() {
                self.keys.push(Key::new(
                    KeyFace::Char,
                    KeyStyle::Letter,
                    if self.symbols { KeyAction::Char(ch) } else { KeyAction::Letter(ch) },
                    letters.column(count, gap, i),
                    gap,
                ));
            }
            if index == 2 {
                if !self.symbols {
                    self.keys.push(Key::new(
                        KeyFace::Icon(Icon::KeyboardShift),
                        KeyStyle::Function,
                        KeyAction::Shift,
                        Rect::new(x, y, side_w, height),
                        gap,
                    ));
                }
                self.keys.push(Key::new(
                    KeyFace::Icon(Icon::KeyboardBackspace),
                    KeyStyle::Function,
                    KeyAction::Backspace,
                    Rect::new(letters.right() + gap, y, trailing - gap, height),
                    gap,
                ));
            }
            y += height + gap;
        }
        let frac = |p: f32| (width as f32 * p).round() as i32;
        let mut bottom = vec![(
            frac(0.15),
            KeyFace::Text(if self.symbols { "ABC" } else { "123" }),
            KeyStyle::Function,
            KeyAction::Symbols,
        )];
        if self.has_globe() {
            bottom.push((frac(0.09), KeyFace::Icon(Icon::Globe), KeyStyle::Function, KeyAction::Language));
        }
        let submit_w = if self.omit_submit { 0 } else { frac(0.19) + gap };
        let space_w =
            width - bottom.iter().map(|(w, _, _, _)| w + gap).sum::<i32>() - 2 * (frac(0.09) + gap) - submit_w;
        bottom.extend([
            (space_w, KeyFace::Text(self.layout().name()), KeyStyle::Space, KeyAction::Char(' ')),
            (frac(0.09), KeyFace::Icon(Icon::KeyboardLeft), KeyStyle::Function, KeyAction::Input(TextInput::Left)),
            (frac(0.09), KeyFace::Icon(Icon::KeyboardRight), KeyStyle::Function, KeyAction::Input(TextInput::Right)),
        ]);
        if !self.omit_submit {
            bottom.push((
                frac(0.19),
                KeyFace::Text(if self.submit.is_empty() { "Search" } else { self.submit }),
                if matches!(&self.contextual_action, Some(TextInput::Insert(s)) if s == "\n") {
                    KeyStyle::Function
                } else {
                    KeyStyle::Primary
                },
                KeyAction::Input(self.contextual_action.clone().unwrap_or(TextInput::Submit)),
            ));
        }
        let mut left = x;
        for (w, face, style, action) in bottom {
            self.keys.push(Key::new(face, style, action, Rect::new(left, y, w, height), gap));
            left += w + gap;
        }
    }

    fn reference_style(style: KeyStyle, numeric: bool, t: &Theme) -> TextStyle {
        let size = if numeric {
            18.0
        } else {
            match style {
                KeyStyle::Letter => 16.0,
                KeyStyle::Space => 12.0,
                _ => 13.0,
            }
        };
        t.text(crate::ui::theme::TypeRole::Body).size(t.px_f32(size)).weight(if numeric {
            Weight::Medium
        } else if matches!(style, KeyStyle::Primary) {
            Weight::SemiBold
        } else {
            Weight::Regular
        })
    }

    /// Adopted hosts report a real key-label conflict, never clip/shrink it.
    pub fn fit_conflict(&self, text: &mut crate::gfx::TextRenderer, t: &Theme) -> Option<String> {
        if !self.reference {
            return None;
        }
        for key in &self.keys {
            let label = match key.face {
                KeyFace::Text(label) => label.to_owned(),
                KeyFace::Char => key.char(self.shift).unwrap_or_default().to_string(),
                KeyFace::Icon(_) => continue,
            };
            let needed = text.width(&label, Self::reference_style(key.style, self.numeric, t));
            if needed > (key.rect.w - t.px(2.0)) as f32 {
                return Some(format!("Keyboard label does not fit: {label}"));
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn add_chars(
        &mut self,
        chars: &str,
        u_start: i32,
        total_half: i32,
        y: i32,
        x0: i32,
        w_span: i32,
        key_h: i32,
        gap: i32,
        is_letter: bool,
    ) {
        for (i, ch) in chars.chars().enumerate() {
            let action = if is_letter { KeyAction::Letter(ch) } else { KeyAction::Char(ch) };
            let u0 = u_start + i as i32 * 2;
            self.add_key(u0, u0 + 2, total_half, y, x0, w_span, key_h, gap, KeyFace::Char, KeyStyle::Letter, action);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_key(
        &mut self,
        u0: i32,
        u1: i32,
        total_half: i32,
        y: i32,
        x0: i32,
        w_span: i32,
        key_h: i32,
        gap: i32,
        face: KeyFace,
        style: KeyStyle,
        action: KeyAction,
    ) {
        let left = x0 + (u0 * w_span + total_half / 2) / total_half;
        let right = x0 + (u1 * w_span + total_half / 2) / total_half - gap;
        self.keys.push(Key::new(face, style, action, Rect::new(left, y, right - left, key_h), gap));
    }

    /// The area the keyboard covers (when visible).
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Snapshot of visible state that gestures can change without returning text input.
    pub fn visual_state(&self) -> (bool, usize, bool, u8, Option<usize>) {
        let shift = match self.shift {
            Shift::Off => 0,
            Shift::Once => 1,
            Shift::Locked => 2,
        };
        let pressed = self.keys.iter().position(|k| k.press.is_down());
        (self.visible, self.language, self.symbols, shift, pressed)
    }

    pub fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<TextInput> {
        self.on_gesture_at(g, t, Instant::now())
    }

    /// Handles a gesture only when the touch started inside the keyboard,
    /// leaving outside touches for the owner's own buttons (e.g. Cancel/Save).
    /// Returns `Some(input)` when the keyboard consumed the gesture, or `None`
    /// when the owner should route it to its own controls. A `Cancel` clears
    /// any pressed key and still returns `None` so the owner can cancel its
    /// controls too.
    pub fn on_gesture_inside(&mut self, g: &Gesture, t: &Theme) -> Option<Option<TextInput>> {
        if let Gesture::Down(p) = g {
            self.outside = !self.rect.contains(*p);
        }
        if self.outside {
            return None;
        }
        let input = self.on_gesture(g, t);
        if matches!(g, Gesture::Cancel(_)) {
            return None;
        }
        Some(input)
    }

    /// Like `on_gesture`, with an explicit timestamp so Shift double-taps can be tested.
    pub fn on_gesture_at(&mut self, g: &Gesture, t: &Theme, now: Instant) -> Option<TextInput> {
        if let Gesture::Down(p) = g {
            self.outside = !self.rect.contains(*p);
            self.active = true;
        }
        if !self.active {
            return None;
        }
        if g.ends_touch() {
            self.active = false;
        }
        if self.outside {
            // Adopted trays share the panel rule: both ends must be outside.
            return matches!(g, Gesture::Tap(p) if !self.reference || !self.rect.contains(*p))
                .then_some(TextInput::Dismiss);
        }
        let mut fired = None;
        for key in &mut self.keys {
            if let Some(ev) = key.press.on_gesture(g, key.hit) {
                fired = Some((ev, key.action.clone(), key.char(self.shift)));
            }
        }
        let (ev, action, ch) = fired?;
        match action {
            KeyAction::Backspace => match ev {
                PressEvent::Tap => {
                    self.shift_at = None;
                    Some(TextInput::Backspace)
                }
                PressEvent::LongPress => {
                    self.shift_at = None;
                    Some(TextInput::Clear)
                }
                PressEvent::LongPressEnd => None,
            },
            _ if matches!(ev, PressEvent::LongPress) => None,
            KeyAction::Letter(_) | KeyAction::Char(_) => {
                self.shift_at = None;
                if self.shift == Shift::Once && matches!(action, KeyAction::Letter(_)) {
                    self.shift = Shift::Off;
                }
                ch.map(|ch| TextInput::Insert(ch.into()))
            }
            KeyAction::Input(input) => {
                self.shift_at = None;
                Some(input)
            }
            KeyAction::Language => {
                self.language = (self.language + 1) % self.layouts.len().max(1);
                self.symbols = false;
                self.shift = Shift::Off;
                self.shift_at = None;
                self.place(self.screen, t);
                None
            }
            KeyAction::Shift => {
                match self.shift {
                    Shift::Off => {
                        self.shift = Shift::Once;
                        self.shift_at = Some(now);
                    }
                    Shift::Once => {
                        if self.shift_at.is_some_and(|at| now.saturating_duration_since(at) <= SHIFT_DOUBLE_TAP) {
                            self.shift = Shift::Locked;
                        } else {
                            self.shift = Shift::Off;
                        }
                        self.shift_at = None;
                    }
                    Shift::Locked => {
                        self.shift = Shift::Off;
                        self.shift_at = None;
                    }
                }
                None
            }
            KeyAction::Symbols => {
                self.symbols = !self.symbols;
                self.shift = Shift::Off;
                self.shift_at = None;
                self.place(self.screen, t);
                None
            }
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        if !self.visible {
            return;
        }
        cx.fill(self.rect, if self.reference { crate::ui::theme::ROW } else { PAPER });
        cx.hline(self.rect.y, self.rect.x, self.rect.right(), cx.theme.hairline, LINE);
        for key in &self.keys {
            key.draw(cx, self.shift, self.reference, self.numeric);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::geom::Point;

    fn key_center(k: &Keyboard, pred: impl Fn(&Key) -> bool) -> Point {
        k.keys.iter().find(|key| pred(key)).expect("key present").rect.center()
    }

    fn tap_at(k: &mut Keyboard, p: Point, t: &Theme, now: Instant) -> Option<TextInput> {
        assert!(k.on_gesture_at(&Gesture::Down(p), t, now).is_none());
        k.on_gesture_at(&Gesture::Tap(p), t, now)
    }

    /// The label a key shows now.
    fn shown(k: &Keyboard, key: &Key) -> Option<String> {
        match key.face {
            KeyFace::Text(s) => Some(s.into()),
            KeyFace::Char => key.char(k.shift).map(String::from),
            KeyFace::Icon(_) => None,
        }
    }

    fn tap_label(k: &mut Keyboard, label: &str, t: &Theme, now: Instant) -> Option<TextInput> {
        let p = key_center(k, |key| shown(k, key).as_deref() == Some(label));
        tap_at(k, p, t, now)
    }

    fn tap_globe(k: &mut Keyboard, t: &Theme, now: Instant) -> Option<TextInput> {
        let p = key_center(k, |key| matches!(key.face, KeyFace::Icon(Icon::Globe)));
        tap_at(k, p, t, now)
    }

    #[test]
    fn touch_entry_switches_layout_edits_and_submits() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        use KeyboardLayout::{Da, En, Ru};
        let mut k = Keyboard::new(&[Ru, En, Da]);
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        assert_eq!(tap_label(&mut k, "q", &t, t0), Some(TextInput::Insert("q".into())));
        // Globe goes in `ALL`'s order, whatever order they were given in: Danish.
        assert_eq!(tap_globe(&mut k, &t, t0), None);
        assert_eq!(tap_label(&mut k, "ø", &t, t0), Some(TextInput::Insert("ø".into())));
        assert_eq!(tap_label(&mut k, "Dansk", &t, t0), Some(TextInput::Insert(" ".into())));

        // Then Russian.
        assert_eq!(tap_globe(&mut k, &t, t0), None);
        assert_eq!(tap_label(&mut k, "ё", &t, t0), Some(TextInput::Insert("ё".into())));
        assert_eq!(tap_label(&mut k, "ъ", &t, t0), Some(TextInput::Insert("ъ".into())));
        // Space shows current language and inserts a space.
        assert_eq!(tap_label(&mut k, "Русский", &t, t0), Some(TextInput::Insert(" ".into())));

        // Shift once: capitalises one letter, then returns to lowercase.
        assert_eq!(tap_label(&mut k, "⇧", &t, t0), None);
        assert_eq!(k.shift, Shift::Once);
        assert_eq!(tap_label(&mut k, "Г", &t, t0), Some(TextInput::Insert("Г".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "г", &t, t0), Some(TextInput::Insert("г".into())));

        // Backspace tap vs long-press clear.
        assert_eq!(tap_label(&mut k, "⌫", &t, t0), Some(TextInput::Backspace));
        let bs = key_center(&k, |key| matches!(key.action, KeyAction::Backspace));
        assert!(k.on_gesture_at(&Gesture::Down(bs), &t, t0).is_none());
        assert_eq!(k.on_gesture_at(&Gesture::LongPress(bs), &t, t0), Some(TextInput::Clear));
        assert_eq!(k.on_gesture_at(&Gesture::End(bs), &t, t0), None);

        // Submit label and custom submit label.
        assert_eq!(tap_label(&mut k, "Search", &t, t0), Some(TextInput::Submit));
        k.set_submit("Save");
        k.place(k.screen, &t);
        assert_eq!(tap_label(&mut k, "Save", &t, t0), Some(TextInput::Submit));

        // Tap outside dismisses.
        let p = Point::new(500, 100);
        k.on_gesture_at(&Gesture::Down(p), &t, t0);
        assert_eq!(k.on_gesture_at(&Gesture::Tap(p), &t, t0), Some(TextInput::Dismiss));
    }

    #[test]
    fn shift_once_caps_lock_and_resets() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let mut k = Keyboard::new(&KeyboardLayout::ALL);
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        // Slow second tap (> 400 ms) turns Shift off instead of locking.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(500));
        assert_eq!(k.shift, Shift::Off);

        // Double tap within 400 ms engages Caps Lock and stays on across letters.
        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(200));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(tap_label(&mut k, "A", &t, t0 + Duration::from_millis(300)), Some(TextInput::Insert("A".into())));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(tap_label(&mut k, "B", &t, t0 + Duration::from_millis(400)), Some(TextInput::Insert("B".into())));
        assert_eq!(k.shift, Shift::Locked);

        // Tapping Shift while locked turns it off.
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(500));
        assert_eq!(k.shift, Shift::Off);

        // Switching language or symbols turns Shift off.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.shift, Shift::Off);

        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(100));
        assert_eq!(k.shift, Shift::Locked);
        tap_label(&mut k, "123", &t, t0 + Duration::from_millis(200));
        assert_eq!(k.shift, Shift::Off);
        assert!(k.symbols);
        assert_eq!(tap_label(&mut k, "⌫", &t, t0 + Duration::from_millis(300)), Some(TextInput::Backspace));
    }

    #[test]
    fn shift_gives_one_character_capitals_only() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let mut k = Keyboard::new(&[KeyboardLayout::De]);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        tap_label(&mut k, "⇧", &t, t0);
        let labels = |k: &Keyboard| k.keys.iter().filter_map(|key| shown(k, key)).collect::<Vec<_>>();
        assert!(labels(&k).contains(&"Ü".to_owned()));
        // ß has no one-character capital ("SS"), so it stays ß, and still
        // uses up the one shifted letter.
        assert_eq!(tap_label(&mut k, "ß", &t, t0), Some(TextInput::Insert("ß".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "ü", &t, t0), Some(TextInput::Insert("ü".into())));
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(tap_label(&mut k, "Ü", &t, t0), Some(TextInput::Insert("Ü".into())));
        assert!(labels(&k).contains(&"ü".to_owned()), "lowercase again after one letter");
    }

    #[test]
    fn only_enabled_layouts_cycle_and_one_hides_the_globe() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        let has_globe = |k: &Keyboard| k.keys.iter().any(|key| key.action == KeyAction::Language);
        let mut k = Keyboard::new(&crate::store::Settings::default().keyboard_layouts);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        assert!(!has_globe(&k), "English alone by default");
        assert_eq!(tap_label(&mut k, "English", &t, t0), Some(TextInput::Insert(" ".into())));

        let mut k = Keyboard::new(&[KeyboardLayout::Da, KeyboardLayout::En]);
        k.place(Rect::new(0, 0, 1272, 1696), &t);
        assert!(has_globe(&k));
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(k.layout());
            tap_globe(&mut k, &t, t0);
        }
        use KeyboardLayout::{Da, En};
        assert_eq!(seen, [En, Da, En, Da]);
    }

    #[test]
    fn layouts_have_usable_nonoverlapping_keys_and_their_whole_alphabet() {
        let latin = || ('a'..='z').collect::<String>();
        let alphabet = |layout| match layout {
            KeyboardLayout::En => latin(),
            KeyboardLayout::De => latin() + "äöüß",
            KeyboardLayout::Da | KeyboardLayout::No => latin() + "æøå",
            KeyboardLayout::Sv => latin() + "åäö",
            KeyboardLayout::Ru => ('а'..='я').chain(['ё']).collect(),
            KeyboardLayout::Uk => "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя".into(),
            KeyboardLayout::Ar => "ابتثجحخدذرزسشصضطظعغفقكلمنهويءئؤىة".into(),
            KeyboardLayout::He => ('א'..='ת').collect(),
        };
        let alone = KeyboardLayout::ALL.map(|l| [l]);
        let sets: Vec<&[KeyboardLayout]> =
            std::iter::once(&KeyboardLayout::ALL[..]).chain(alone.iter().map(|l| &l[..])).collect();
        for (w, h, dpi) in [(1272, 1696, 300), (600, 800, 167), (1696, 1272, 300), (800, 600, 167)] {
            let t = Theme::for_dpi(dpi);
            for (layouts, language, symbols) in
                sets.iter().flat_map(|&set| (0..set.len()).map(move |i| (set, i, false)).chain([(set, 0, true)]))
            {
                let mut k = Keyboard::new(layouts);
                k.language = language;
                k.symbols = symbols;
                k.place(Rect::new(0, 0, w, h), &t);
                let language = k.layout();
                let globe = k.keys.iter().any(|key| key.action == KeyAction::Language);
                assert_eq!(globe, layouts.len() > 1, "{layouts:?}");
                // The bottom row still spans the keyboard, Space filling Globe's slot.
                let bottom: Vec<_> = k.keys.iter().filter(|key| key.rect.y == k.keys.last().unwrap().rect.y).collect();
                let span = bottom.last().unwrap().rect.right() - bottom[0].rect.x;
                let gaps = t.mm(0.65).max(1) * (bottom.len() as i32 - 1);
                let widths: i32 = bottom.iter().map(|key| key.rect.w).sum();
                assert!((span - gaps - widths).abs() <= 1, "{w}x{h} {layouts:?}: bottom row has a hole");
                assert!(k.rect.y > t.top_bar + 2 * t.target + t.mm(10.0), "{w}x{h} {language:?} sym={symbols}");
                let rows: BTreeSet<i32> = k.keys.iter().map(|key| key.rect.y).collect();
                assert_eq!(rows.len(), 4, "{w}x{h} {language:?} sym={symbols} should have 4 rows");
                for (i, key) in k.keys.iter().enumerate() {
                    assert_eq!(key.rect.h, t.target, "{w}x{h}: 9 mm key height");
                    assert!(key.rect.w >= t.mm(6.5), "{w}x{h} {language:?}: width {} < 6.5 mm", key.rect.w);
                    assert!(!matches!(key.face, KeyFace::Text("Clear" | "Hide")), "Clear and Hide are removed");
                    for other in &k.keys[i + 1..] {
                        assert!(key.rect.intersect(&other.rect).is_none());
                        assert!(key.hit.intersect(&other.hit).is_none());
                    }
                }
                if !symbols {
                    for ch in alphabet(language).chars() {
                        let has = |key: &Key| key.action == KeyAction::Letter(ch);
                        assert!(k.keys.iter().any(has), "{language:?} lacks {ch}");
                    }
                }
            }
        }
    }

    #[test]
    fn on_gesture_inside_clears_press_on_drag_and_cancel() {
        let t = Theme::for_dpi(300);
        let mut k = Keyboard::default();
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        let q = key_center(&k, |key| key.action == KeyAction::Letter('q'));
        let outside = Point::new(500, 100);

        // Press a key, then drag outside the keyboard rect: the press clears and is consumed.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(q), &t), Some(None));
        assert!(k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::Move(outside), &t), Some(None));
        assert!(!k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::End(outside), &t), Some(None));

        // Cancel (e.g. sleep or USB) clears any held key and returns None so the owner cancels too.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(q), &t), Some(None));
        assert!(k.keys.iter().any(|key| key.press.is_down()));
        assert_eq!(k.on_gesture_inside(&Gesture::Cancel(Point::default()), &t), None);
        assert!(!k.keys.iter().any(|key| key.press.is_down()));

        // A touch starting outside is left to the owner even if dragged onto the keyboard.
        assert_eq!(k.on_gesture_inside(&Gesture::Down(outside), &t), None);
        assert_eq!(k.on_gesture_inside(&Gesture::Move(q), &t), None);
        assert_eq!(k.on_gesture_inside(&Gesture::End(q), &t), None);
        assert!(!k.keys.iter().any(|key| key.press.is_down()));
    }

    #[test]
    fn arabic_and_hebrew_typing_shifted_alternates_and_globe_cycling() {
        let t = Theme::for_dpi(300);
        let t0 = Instant::now();
        use KeyboardLayout::{Ar, En, He};

        assert_eq!(fix_keyboard_layouts([He, Ar, En, Ar]), [En, Ar, He]);

        let mut k = Keyboard::new(&[He, En, Ar]);
        k.place(Rect::new(0, 0, 1272, 1696), &t);

        // Starts in English, then Globe cycles En -> Ar -> He -> En.
        assert_eq!(k.layout(), En);
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.layout(), Ar);
        assert_eq!(tap_label(&mut k, "العربية", &t, t0), Some(TextInput::Insert(" ".into())));
        assert_eq!(tap_label(&mut k, "ش", &t, t0), Some(TextInput::Insert("ش".into())));
        assert_eq!(tap_label(&mut k, "ا", &t, t0), Some(TextInput::Insert("ا".into())));

        // Shift once gives Arabic hamza/tashkeel alternates, then resets.
        tap_label(&mut k, "⇧", &t, t0);
        assert_eq!(k.shift, Shift::Once);
        assert_eq!(tap_label(&mut k, "أ", &t, t0), Some(TextInput::Insert("أ".into())));
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "ا", &t, t0), Some(TextInput::Insert("ا".into())));

        // Shift locked lets multiple tashkeel/hamza alternates be typed.
        tap_label(&mut k, "⇧", &t, t0);
        tap_label(&mut k, "⇧", &t, t0 + Duration::from_millis(100));
        assert_eq!(k.shift, Shift::Locked);
        assert_eq!(
            tap_label(&mut k, "\u{064E}", &t, t0 + Duration::from_millis(200)),
            Some(TextInput::Insert("\u{064E}".into()))
        );
        assert_eq!(tap_label(&mut k, "إ", &t, t0 + Duration::from_millis(300)), Some(TextInput::Insert("إ".into())));
        assert_eq!(tap_label(&mut k, "آ", &t, t0 + Duration::from_millis(400)), Some(TextInput::Insert("آ".into())));
        assert_eq!(k.shift, Shift::Locked);

        // Globe cycles to Hebrew and resets Shift.
        tap_globe(&mut k, &t, t0 + Duration::from_millis(500));
        assert_eq!(k.layout(), He);
        assert_eq!(k.shift, Shift::Off);
        assert_eq!(tap_label(&mut k, "עברית", &t, t0), Some(TextInput::Insert(" ".into())));
        assert_eq!(tap_label(&mut k, "ש", &t, t0), Some(TextInput::Insert("ש".into())));
        assert_eq!(tap_label(&mut k, "ם", &t, t0), Some(TextInput::Insert("ם".into())));

        // Globe wraps back to English.
        tap_globe(&mut k, &t, t0);
        assert_eq!(k.layout(), En);
    }
}

#[cfg(test)]
mod panel_input_tests {
    use super::*;
    use crate::geom::Point;
    use crate::ui::layout::ReferenceViewport;
    #[test]
    fn adopted_keyboards_fit_dense_grids_and_relayout_cancels_key_ownership() {
        for (w, h, dpi) in [
            (600, 800, 167),
            (800, 600, 167),
            (1236, 1648, 300),
            (1648, 1236, 300),
            (1860, 2480, 300),
            (2480, 1860, 300),
        ] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(dpi).with_reference(ReferenceViewport::new(screen));
            for mut k in [Keyboard::numeric(), Keyboard::reference(&[KeyboardLayout::En], None)] {
                k.visible = true;
                k.place(screen, &t);
                assert!(k.rect.y >= 0);
                if k.numeric {
                    assert_eq!(k.rect.h, t.px(202.0));
                } else {
                    assert!(!k.keys.iter().any(|key| matches!(key.action, KeyAction::Input(TextInput::Submit))));
                }
                for (i, key) in k.keys.iter().enumerate() {
                    assert!(key.hit.x >= 0 && key.hit.right() <= w && key.hit.bottom() <= h);
                    for other in &k.keys[i + 1..] {
                        assert!(key.hit.intersect(&other.hit).is_none());
                    }
                }
                let p = k.keys[0].rect.center();
                k.on_gesture(&Gesture::Down(p), &t);
                k.place(screen, &t);
                assert!(k.on_gesture(&Gesture::Tap(p), &t).is_none(), "relayout can't type from an orphan lift");
                let state = k.state();
                k.restore(&state);
                k.place(screen, &t);
                assert_eq!(k.state(), state);
                let outside = Point::new(10, 10);
                k.on_gesture(&Gesture::Down(outside), &t);
                assert_eq!(k.on_gesture(&Gesture::Tap(outside), &t), Some(TextInput::Dismiss));
                k.on_gesture(&Gesture::Down(p), &t);
                assert_eq!(
                    k.on_gesture(&Gesture::Tap(p), &t),
                    Some(TextInput::Insert(if k.numeric { "1" } else { "q" }.into()))
                );
            }
        }
    }
}

#[cfg(test)]
mod contextual_action_tests {
    use super::*;
    #[test]
    fn return_is_editing_input_and_folder_has_no_terminal_action() {
        let t =
            Theme::for_dpi(167).with_reference(crate::ui::layout::ReferenceViewport::new(Rect::new(0, 0, 600, 800)));
        let mut k = Keyboard::reference_action(&[KeyboardLayout::En], Some(("Return", TextInput::Insert("\n".into()))));
        k.place(Rect::new(0, 0, 600, 800), &t);
        let key = k.keys.iter().find(|key| matches!(key.face, KeyFace::Text("Return"))).unwrap();
        assert!(matches!(key.style, KeyStyle::Function));
        let p = key.rect.center();
        k.on_gesture(&Gesture::Down(p), &t);
        assert_eq!(k.on_gesture(&Gesture::Tap(p), &t), Some(TextInput::Insert("\n".into())));
        let mut folder = Keyboard::reference_action(&[KeyboardLayout::En], None);
        folder.place(Rect::new(0, 0, 600, 800), &t);
        assert!(!folder.keys.iter().any(|k| matches!(k.action, KeyAction::Input(TextInput::Submit))));
    }
}
