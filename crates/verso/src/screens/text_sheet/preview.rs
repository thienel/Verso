//! A temporary comparison. Only Use font emits a family name to the calling editor.
use super::*;
use crate::gfx::{TextRenderer, TextStyle, Weight};
use crate::platform::{KeyAction, TextInput};
use crate::screens::navigation::{Header, Navigation};
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{DIVIDER, TypeRole};
use crate::ui::widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, TextField, text_field::EditState};

const SAMPLES: &[(&str, &str)] = &[
    ("English", "At dusk the river turns silver. A narrow footbridge leads to the old library. 0123456789"),
    ("Tiếng Việt", "Buổi chiều, nắng trải trên những mái ngói cũ. Một chiếc lá khẽ rơi xuống mặt hồ."),
    ("Cyrillic", "Тихий вечер. За окном чуть слышно шелестят листья."),
    ("Greek", "Το φως του ήλιου χαϊδεύει τη θάλασσα."),
    ("Arabic", "يمرّ النسيم بين الأشجار، ويغمر ضوء القمر النهر."),
    ("Japanese", "静かな夜、月の光が山と川を照らす。"),
    ("Chinese", "山間的微風吹過，月光灑在河面上。"),
    ("Symbols", "Æ Ø ß Œ ł ğ Ş İ ñ ă ỗ — “…” € £ ¥ № ¼ ½ ¾"),
];
const STYLES: [&str; 3] = ["Bold", "Italic", "Underline"];
type Styles = [bool; STYLES.len()];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Face(usize),
    Language,
    Styles(Styles),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Draft {
    pair: [String; 2],
    sample: usize,
    custom: String,
    size: i32,
    styles: Styles,
    choosing: Option<Choice>,
    first: usize,
    edit: Option<EditState>,
    keyboard: crate::ui::widgets::keyboard::KeyboardState,
}
pub(crate) enum Outcome {
    Back,
    Close,
    Use(String),
}

fn sample_style(base: TextStyle, [bold, italic, underline]: Styles) -> TextStyle {
    TextStyle { italic, underline, weight: if bold { Weight::Bold } else { Weight::Regular }, ..base }
}

fn style_label(styles: Styles) -> String {
    match styles.iter().filter(|&&on| on).count() {
        0 => "Regular".into(),
        1 => STYLES[styles.iter().position(|&on| on).unwrap()].into(),
        n => format!("{n} styles"),
    }
}

struct Card {
    choose: Button,
    use_font: Button,
    sample: Rect,
    note: Rect,
}
fn button(label: &str, kind: ButtonKind, r: Rect, t: &Theme) -> Button {
    let mut b = Button::control(label, kind);
    b.content_padding(t.px(5.));
    b.place_with_hit(r.inset_xy(0, t.px(4.)), r);
    b
}

// Keep the chevron with the label, including when a long family is ellipsized.
fn draw_selector(cx: &mut DrawCx, button: &Button, style: TextStyle, icon: Icon) {
    let t = cx.theme;
    let rect = button.rect();
    let fg = if button.is_pressed() {
        cx.fill(rect, INK_FILL);
        cx.hint(rect, RefreshMode::Fast);
        PAPER
    } else {
        INK
    };
    let size = t.px(12.);
    let gap = t.px(5.);
    let w = (cx.text.width(&button.label, style).ceil() as i32 + 1).min(rect.w - size - gap);
    cx.line(&button.label, style.gray(fg), Rect { w, ..rect }, HAlign::Left);
    cx.icon(icon, Rect { x: rect.x + w + gap, w: size, ..rect }, size, fg);
}

pub(crate) struct Preview {
    screen: Rect,
    theme: Theme,
    header: Header,
    draft: Draft,
    faces: Vec<FontFace>,
    renderer: TextRenderer,
    cards: Vec<Card>,
    preset: Button,
    edit: Button,
    style: Button,
    smaller: Button,
    larger: Button,
    field: TextField,
    keyboard: Keyboard,
    done: Button,
    apply_styles: Button,
    list: List,
    pager: Pager,
}

impl Preview {
    pub(crate) fn new(
        base: &Theme,
        screen: Rect,
        fonts: &[FontFace],
        ty: &Typography,
        layouts: &[KeyboardLayout],
    ) -> Option<Box<Self>> {
        // Embedded publisher fonts have no standalone face in the inventory.
        let faces: Vec<_> = fonts.iter().filter(|f| f.name != "Publisher font").cloned().collect();
        let a = faces.iter().position(|f| f.name == ty.font).unwrap_or(0);
        let pair = [faces.get(a)?.name.clone(), faces[(a + 1) % faces.len()].name.clone()];
        let draft = Draft {
            pair,
            sample: 0,
            custom: String::new(),
            size: (ty.size_pt.round() as i32).clamp(8, 18),
            styles: [false; STYLES.len()],
            first: 0,
            choosing: None,
            edit: None,
            keyboard: Default::default(),
        };
        let t = base.with_reference(ReferenceViewport::new(screen));
        let header = Header::child("Preview & compare", screen, &t);
        let margin = t.margin;
        let width = screen.w - 2 * margin;
        let start = header.rect().bottom() + t.px(5.);
        let row = t.control_target();
        let gap = t.px(10.);
        // Keep the sample controls together. Landscape has room for one
        // toolbar, portrait wraps the style and size onto a second row.
        let wide = screen.w > screen.h;
        let right = screen.right() - margin;
        let size_x = right - t.px(142.);
        let style_x = if wide { size_x - t.px(104.) } else { margin };
        let edit_end = if wide { style_x - gap } else { right };
        let edit_w = t.px(92.);
        let preset = button("English", ButtonKind::Text, Rect::new(margin, start, edit_end - edit_w - margin, row), &t);
        let edit = button("Edit text", ButtonKind::Text, Rect::new(edit_end - edit_w, start, edit_w, row), &t)
            .with_leading_icon(Icon::Pencil);
        let y = if wide { start } else { start + row };
        let style = button("Regular", ButtonKind::Text, Rect::new(style_x, y, size_x - style_x, row), &t);
        let smaller = button("−", ButtonKind::Text, Rect::new(size_x, y, row, row), &t);
        let larger = button("+", ButtonKind::Text, Rect::new(right - row, y, row, row), &t);
        let body = Rect::new(margin, y + row, width, screen.bottom() - y - row - gap);
        let cards = (0..faces.len().min(2))
            .map(|i| {
                let r = if faces.len() == 1 {
                    body
                } else if wide {
                    let w = (body.w - gap * 2) / 2;
                    Rect { x: body.x + (w + gap * 2) * i as i32, w, ..body }
                } else {
                    let h = (body.h - gap) / 2;
                    Rect { y: body.y + (h + gap) * i as i32, h, ..body }
                };
                let use_w = t.px(76.);
                let choose = button("", ButtonKind::Text, Rect { w: r.w - use_w - gap, h: row, ..r }, &t);
                let use_font =
                    button("Use font", ButtonKind::Secondary, Rect::new(r.right() - use_w, r.y, use_w, row), &t);
                let note = Rect { y: r.bottom() - t.px(17.), h: t.px(17.), ..r };
                let sample = Rect { y: r.y + row, h: note.y - r.y - row, ..r };
                Card { choose, use_font, sample, note }
            })
            .collect();
        let mut field = TextField::contextual("Sample text");
        field.limit = Some(240);
        field.focused = true;
        let mut keyboard = Keyboard::reference(layouts, None);
        keyboard.visible = true;
        keyboard.place(screen, &t);
        let actions_y = keyboard.rect().y - row - gap;
        let done = button(
            "Done",
            ButtonKind::Primary,
            Rect::new(screen.right() - margin - t.px(90.), actions_y, t.px(90.), row),
            &t,
        );
        field.place(Rect::new(margin, actions_y - row - gap, width, row));
        let apply_styles = button(
            "Done",
            ButtonKind::Primary,
            Rect::new(right - t.px(98.), screen.bottom() - row - gap, t.px(98.), row),
            &t,
        );
        let mut view = Box::new(Self {
            screen,
            theme: t,
            header,
            draft,
            faces,
            renderer: TextRenderer::new(),
            cards,
            preset,
            edit,
            style,
            smaller,
            larger,
            field,
            keyboard,
            done,
            apply_styles,
            list: List::new(Vec::new()),
            pager: Pager::new(1),
        });
        view.prepare();
        Some(view)
    }

    fn prepare(&mut self) {
        for (slot, card) in self.cards.iter_mut().enumerate() {
            let name = &self.draft.pair[slot];
            let face = self.faces.iter().find(|f| &f.name == name);
            let available = face.is_some_and(|f| f.file.as_ref().is_none_or(|path| path.is_file()));
            card.use_font.enabled = available;
            card.choose.label = format!("{}   {name}", ["A", "B"][slot]);
            if let Some(f) = face.filter(|_| available) {
                card.use_font.enabled = self.renderer.prepare_comparison(name, f.file.as_deref());
            }
        }
    }

    pub(super) fn state(&self) -> Draft {
        let mut state = self.draft.clone();
        state.keyboard = self.keyboard.state();
        if state.choosing.is_some() {
            state.first = self.list.paging().range(self.list.page).start;
        }
        if state.edit.is_some() {
            state.edit = Some(self.field.state());
        }
        state
    }
    pub(super) fn restore(&mut self, draft: &Draft) {
        self.draft = draft.clone();
        self.keyboard.restore(&draft.keyboard);
        self.keyboard.place(self.screen, &self.theme);
        if let Some(state) = &draft.edit {
            self.field.restore(state);
        }
        if let Some(choice) = draft.choosing {
            self.browse(choice, Some(draft.first));
        }
        self.prepare();
    }

    fn browse(&mut self, choice: Choice, anchor: Option<usize>) {
        let t = &self.theme;
        let (title, count, selected, height) = match choice {
            Choice::Face(slot) => {
                let i = self.faces.iter().position(|f| f.name == self.draft.pair[slot]).unwrap_or(0);
                ("Choose font", self.faces.len(), i, 58.)
            }
            Choice::Language => {
                ("Sample language", SAMPLES.len() + usize::from(!self.draft.custom.is_empty()), self.draft.sample, 44.)
            }
            Choice::Styles(_) => ("Sample styles", STYLES.len(), 0, 48.),
        };
        self.header = Header::child(title, self.screen, t);
        self.draft.choosing = Some(choice);
        let top = self.header.rect().bottom() + t.px(5.);
        let mut area =
            Rect::new(self.screen.x + t.margin, top, self.screen.w - 2 * t.margin, self.screen.bottom() - top);
        let row = t.px(height);
        let footer = t.control_target();
        if matches!(choice, Choice::Styles(_)) {
            area.h = self.apply_styles.hit_rect().y - top;
        }
        self.pager = Pager::new(1);
        self.pager.reference = true;
        if count as i32 * row > area.h {
            let (bar, body) = area.split_bottom(footer);
            self.pager.place(bar, t);
            area = body;
        }
        self.list = List::new(vec![Row::new(""); count]);
        self.list.place(area, row, 0);
        self.list.page = self.list.page_of_index(anchor.unwrap_or(selected).min(count - 1));
        self.pager.set(self.list.page, self.list.paging().pages());
    }

    fn dismiss_picker(&mut self) {
        self.draft.choosing = None;
        self.draft.first = 0;
        self.header = Header::child("Preview & compare", self.screen, &self.theme);
    }

    fn pick(&mut self, g: &Gesture, choice: Choice, mode: crate::store::PaginationSwipe) {
        if let Choice::Styles(styles) = choice
            && self.apply_styles.on_gesture(g)
        {
            self.draft.styles = styles;
            self.dismiss_picker();
            return;
        }
        let body = Rect { x: self.screen.x, w: self.screen.w, ..self.list.body_rect() };
        self.pager.on_body_gesture(g, body, mode);
        self.list.page = self.pager.page;
        let Some(ListEvent::Tapped(i)) = self.list.on_gesture(g) else { return };
        match choice {
            Choice::Face(slot) => {
                self.draft.pair[slot] = self.faces[i].name.clone();
                self.prepare();
            }
            Choice::Language => self.draft.sample = i,
            Choice::Styles(mut styles) => {
                styles[i] = !styles[i];
                self.draft.choosing = Some(Choice::Styles(styles));
                return;
            }
        }
        self.dismiss_picker();
    }

    fn sample(&self) -> (&str, &str) {
        SAMPLES.get(self.draft.sample).copied().unwrap_or(("Custom", &self.draft.custom))
    }
    pub(crate) fn input(&mut self, input: &TextInput) {
        if self.draft.edit.is_none() {
            return;
        }
        match input {
            TextInput::Dismiss => self.draft.edit = None,
            TextInput::Submit => {
                let value = self.field.value().trim();
                if !value.is_empty() {
                    self.draft.custom = value.to_owned();
                    self.draft.sample = SAMPLES.len();
                    self.draft.edit = None;
                }
            }
            _ => {
                self.field.edit(input);
            }
        }
    }
    pub(crate) fn key(&mut self, key: KeyAction) {
        if self.draft.choosing.is_some()
            && let Some(page) = self.pager.on_key(key)
        {
            self.list.page = page;
        }
    }
    pub(crate) fn gesture(&mut self, g: &Gesture, mode: crate::store::PaginationSwipe) -> Option<Outcome> {
        match self.header.navigation(g) {
            Some(Navigation::Close) => return Some(Outcome::Close),
            Some(Navigation::Back) => {
                if self.draft.choosing.is_some() {
                    self.dismiss_picker();
                } else if self.draft.edit.take().is_none() {
                    return Some(Outcome::Back);
                }
                return None;
            }
            None => {}
        }
        if self.draft.edit.is_some() {
            if let Some(key) = self.keyboard.on_gesture_inside(g, &self.theme) {
                if let Some(key) = key {
                    self.input(&key);
                }
            } else if self.done.on_gesture(g) {
                self.input(&TextInput::Submit);
            } else {
                self.field.on_gesture(g);
            }
            return None;
        }
        if let Some(choice) = self.draft.choosing {
            self.pick(g, choice, mode);
            return None;
        }
        if self.edit.on_gesture(g) {
            let text = self.sample().1.to_owned();
            self.field.set_value(&text);
            self.draft.edit = Some(self.field.state());
        } else if self.preset.on_gesture(g) {
            self.browse(Choice::Language, None);
        } else if self.smaller.on_gesture(g) {
            self.draft.size = (self.draft.size - 1).max(8);
        } else if self.larger.on_gesture(g) {
            self.draft.size = (self.draft.size + 1).min(18);
        } else if self.style.on_gesture(g) {
            self.browse(Choice::Styles(self.draft.styles), None);
        }
        for i in 0..self.cards.len() {
            if self.cards[i].choose.on_gesture(g) {
                self.browse(Choice::Face(i), None);
                break;
            }
            if self.cards[i].use_font.on_gesture(g) {
                let name = &self.draft.pair[i];
                if self.faces.iter().any(|f| &f.name == name && f.file.as_ref().is_none_or(|p| p.is_file())) {
                    return Some(Outcome::Use(name.clone()));
                }
                self.prepare();
            }
        }
        None
    }

    fn draw_picker_rows(&self, cx: &mut DrawCx, choice: Choice, label: TextStyle, note: TextStyle) {
        let t = cx.theme;
        let sample = self.sample().1;
        for (i, r) in self.list.visible() {
            let selected = match choice {
                Choice::Face(slot) => self.faces[i].name == self.draft.pair[slot],
                Choice::Language => i == self.draft.sample,
                Choice::Styles(styles) => styles[i],
            };
            let inner = r.inset_xy(t.px(9.), 0);
            let pressed = self.list.is_pressed(i);
            let option_ink = |cx: &mut DrawCx, invert: bool| {
                if pressed || invert {
                    cx.fill(r, INK_FILL);
                    PAPER
                } else {
                    INK
                }
            };
            match choice {
                Choice::Face(_) => {
                    let (name, fg) = font_row_ink(cx, r, selected, pressed, note);
                    let f = &self.faces[i];
                    let family = cx.text.book_family(&f.name, f.file.as_deref());
                    cx.line(&f.name, name, Rect { h: t.px(22.), ..inner }, HAlign::Left);
                    cx.line(
                        sample,
                        TextStyle::new(t.px_f32(16.), Weight::Regular, family).gray(fg),
                        Rect { y: r.y + t.px(22.), h: t.px(30.), ..inner },
                        HAlign::Left,
                    );
                }
                Choice::Language => {
                    let fg = option_ink(cx, selected);
                    let name = SAMPLES.get(i).map_or("Custom", |s| s.0);
                    cx.line(name, label.gray(fg), inner, HAlign::Left);
                    if selected {
                        cx.icon(Icon::Check, inner.split_right(t.px(18.)).0, t.px(16.), fg);
                    }
                }
                Choice::Styles(_) => {
                    let fg = option_ink(cx, false);
                    let single = std::array::from_fn(|index| index == i);
                    cx.line(STYLES[i], sample_style(label.gray(fg), single), inner, HAlign::Left);
                    let badge = inner.split_right(t.px(18.)).0.center_box(t.px(16.), t.px(16.));
                    if selected {
                        cx.canvas.fill_rounded_rect(badge, t.px_f32(3.), fg);
                        cx.icon(Icon::Check, badge, t.px(12.), if fg == INK { PAPER } else { INK });
                    } else {
                        cx.canvas.stroke_rounded_rect(badge, t.px_f32(3.), t.hairline as f32, fg);
                    }
                }
            }
            cx.hline(r.bottom() - t.hairline, r.x, r.right(), t.hairline, DIVIDER);
        }
    }

    pub(crate) fn draw(&mut self, cx: &mut DrawCx) {
        let t = &self.theme;
        let cx = &mut cx.with_theme(t);
        cx.fill(self.screen, PAPER);
        self.header.draw(cx);
        let label = t.reference_text(TypeRole::Label);
        let note = t.text(TypeRole::Metadata).size(t.px_f32(10.)).gray(INK2);
        if self.draft.edit.is_some() {
            let r = self.field.rect();
            cx.line("Sample text", label, Rect { y: r.y - t.px(33.), h: t.px(30.), ..r }, HAlign::Left);
            self.field.draw(cx);
            self.done.enabled = !self.field.value().trim().is_empty();
            self.done.draw_with_style(cx, label);
            self.keyboard.draw(cx);
            return;
        }
        if let Some(choice) = self.draft.choosing {
            self.draw_picker_rows(cx, choice, label, note);
            if matches!(choice, Choice::Styles(_)) {
                self.apply_styles.draw_with_style(cx, label);
            }
            self.pager.draw(cx);
            return;
        }
        let (preset, sample) = SAMPLES.get(self.draft.sample).copied().unwrap_or(("Custom", &self.draft.custom));
        self.preset.label = preset.into();
        self.style.label = style_label(self.draft.styles);
        self.smaller.enabled = self.draft.size > 8;
        self.larger.enabled = self.draft.size < 18;
        draw_selector(cx, &self.preset, label, Icon::ChevronRight);
        self.edit.draw_with_style(cx, label.size(t.px_f32(12.)));
        draw_selector(cx, &self.style, label, Icon::ChevronRight);
        for b in [&self.smaller, &self.larger] {
            b.draw_with_style(cx, label.size(t.px_f32(19.)));
        }
        let style = self.style.hit_rect();
        if style.y == self.preset.hit_rect().y {
            cx.fill(Rect::new(style.x - t.px(10.), style.y + t.px(12.), t.hairline, t.px(20.)), DIVIDER);
        } else {
            cx.hline(style.y, style.x, self.larger.hit_rect().right(), t.hairline, DIVIDER);
        }
        cx.fill(Rect::new(style.right(), style.y + t.px(12.), t.hairline, t.px(20.)), DIVIDER);
        let left = self.smaller.hit_rect();
        cx.line(
            &format!("{} pt", self.draft.size),
            label,
            Rect { x: left.right(), w: self.larger.hit_rect().x - left.right(), ..left },
            HAlign::Center,
        );
        for card in &mut self.cards {
            let r = card.choose.hit_rect();
            cx.hline(r.y, r.x, card.sample.right(), t.hairline, DIVIDER);
            draw_selector(cx, &card.choose, label.weight(Weight::SemiBold), Icon::ChevronDown);
            card.use_font.draw_with_style(cx, label);
        }
        // Reserve the same space for both samples when one font needs a
        // second line of explanation. Keep the baselines aligned in landscape.
        let mut previews = Vec::with_capacity(self.cards.len());
        let mut extra = 0;
        for (i, card) in self.cards.iter().enumerate() {
            let name = &self.draft.pair[i];
            let Some(f) = self.faces.iter().find(|f| &f.name == name).filter(|_| card.use_font.enabled) else {
                cx.line("Font unavailable", note, card.sample, HAlign::Left);
                continue;
            };
            let family = self.renderer.book_family(name, f.file.as_deref());
            let base = TextStyle::new(t.pt(self.draft.size as f32), Weight::Regular, family).leading(1.35);
            let style = sample_style(base, self.draft.styles);
            let warning = self.renderer.preview_warning(sample, style, card.sample.w);
            if let Some(message) = &warning {
                let (_, height) = cx.text.measure(message, note, Some(card.note.w as f32));
                extra = extra.max(height.ceil() as i32 + t.px(4.) - card.note.h);
            }
            previews.push((card, style, warning));
        }
        for (card, style, warning) in previews {
            let area = Rect { h: card.sample.h - extra, ..card.sample };
            if let Some(message) = warning {
                let footer = Rect { y: area.bottom(), h: card.note.h + extra, ..card.note };
                cx.paragraph(&message, note, footer, HAlign::Left);
            }
            self.renderer.draw(cx.canvas, sample, style, area, HAlign::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(w: i32, h: i32, dpi: u32) -> Box<Preview> {
        let faces = ["Publisher font", "Literata", "Inter"].map(|name| FontFace { name: name.into(), file: None });
        Preview::new(&Theme::for_dpi(dpi), Rect::new(0, 0, w, h), &faces, &Typography::default(), &[]).unwrap()
    }

    fn tap(p: &mut Preview, r: Rect) -> Option<Outcome> {
        p.gesture(&Gesture::Down(r.center()), Default::default());
        p.gesture(&Gesture::Tap(r.center()), Default::default())
    }

    #[test]
    fn combined_styles_share_one_sample_and_count_only_active_effects() {
        let base = TextStyle::new(20., Weight::Regular, crate::gfx::Family::Serif);
        for (mask, label) in ["Regular", "Bold", "Italic", "2 styles", "Underline", "2 styles", "2 styles", "3 styles"]
            .into_iter()
            .enumerate()
        {
            let styles = std::array::from_fn(|i| mask & (1 << i) != 0);
            assert_eq!(style_label(styles), label);
            let sample = sample_style(base, styles);
            assert_eq!(sample.weight == Weight::Bold, styles[0]);
            assert_eq!(sample.italic, styles[1]);
            assert_eq!(sample.underline, styles[2]);
        }
    }

    #[test]
    fn sample_and_style_are_local_only_and_use_returns_just_one_family() {
        let mut p = view(600, 800, 167);
        assert_eq!(p.draft.pair, ["Literata", "Inter"]);
        let language = p.preset.hit_rect();
        tap(&mut p, language);
        let vietnamese = p.list.row_rect(1);
        tap(&mut p, vietnamese);
        assert_eq!(p.sample().0, "Tiếng Việt");
        let style = p.style.hit_rect();
        tap(&mut p, style);
        let bold = p.list.row_rect(0);
        tap(&mut p, bold);
        let italic = p.list.row_rect(1);
        tap(&mut p, italic);
        let done = p.apply_styles.hit_rect();
        tap(&mut p, done);
        for r in [p.larger.hit_rect(), p.edit.hit_rect()] {
            assert!(tap(&mut p, r).is_none());
        }
        assert_eq!((p.draft.styles, p.draft.size), ([true, true, false], 11));
        assert!(p.keyboard.visible && p.draft.edit.is_some());
        p.input(&TextInput::Clear);
        p.input(&TextInput::Insert("Mùa hè".into()));
        let mut wide = view(800, 600, 167);
        wide.restore(&p.state());
        let done = wide.done.hit_rect();
        tap(&mut wide, done);
        assert_eq!(wide.sample(), ("Custom", "Mùa hè"));
        let edit = wide.edit.hit_rect();
        tap(&mut wide, edit);
        wide.input(&TextInput::Clear);
        wide.input(&TextInput::Dismiss);
        assert_eq!(wide.sample().1, "Mùa hè");
        let choose = wide.cards[0].choose.hit_rect();
        tap(&mut wide, choose);
        let row = wide.list.row_rect(1);
        tap(&mut wide, row);
        assert_eq!(wide.draft.pair, ["Inter", "Inter"]);
        let apply = wide.cards[0].use_font.hit_rect();
        assert!(matches!(tap(&mut wide,apply),Some(Outcome::Use(name)) if name=="Inter"));
        let dir = tempfile::tempdir().unwrap();
        wide.faces[1].file = Some(dir.path().join("removed.ttf"));
        assert!(tap(&mut wide, apply).is_none());
        assert!(!wide.cards[0].use_font.enabled);
    }
    #[test]
    fn chosen_face_keeps_a_light_sample_until_pressed() {
        use crate::gfx::{Canvas, IconRenderer};

        let mut p = view(600, 800, 167);
        let button = p.cards[0].choose.hit_rect();
        tap(&mut p, button);
        let i = p.faces.iter().position(|f| f.name == p.draft.pair[0]).unwrap();
        let row = p.list.row_rect(i);
        let mut canvas = Canvas::new(600, 800);
        let (mut text, mut icons, theme) = (TextRenderer::new(), IconRenderer::default(), p.theme.clone());
        let mut draw = |p: &mut Preview| {
            p.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &theme, &mut vec![]));
            let pixel = |x| canvas.gray_data()[(row.center().y * 600 + x) as usize];
            (pixel(row.x), pixel(row.right() - 1))
        };
        let (mark, paper) = draw(&mut p);
        assert_eq!(mark, INK);
        assert!(paper > INK2);
        p.gesture(&Gesture::Down(row.center()), Default::default());
        assert_eq!(draw(&mut p), (INK, INK_FILL));
    }

    #[test]
    fn picker_swipes_return_from_empty_space_and_styles_commit_only_on_done() {
        let mut p = view(800, 600, 167);
        let language = p.preset.hit_rect();
        tap(&mut p, language);
        assert_eq!(p.pager.pages, 2);
        let body = p.list.body_rect();
        let from = Point::new(body.center().x, body.bottom() - 4);
        for (dir, page) in
            [(Direction::Up, 1), (Direction::Right, 0), (Direction::Left, 1), (Direction::Down, 0), (Direction::Up, 1)]
        {
            p.gesture(&Gesture::Down(from), Default::default());
            p.gesture(&Gesture::Swipe { dir, from, to: body.center() }, Default::default());
            assert_eq!(p.list.page, page);
            assert_eq!(p.list.body_rect(), body);
        }
        let (index, symbols) = p.list.visible().last().unwrap();
        assert_eq!(index, SAMPLES.len() - 1);
        tap(&mut p, symbols);
        assert_eq!(p.sample().0, "Symbols");
        let style = p.style.hit_rect();
        tap(&mut p, style);
        let bold = p.list.row_rect(0);
        let done = p.apply_styles.hit_rect();
        tap(&mut p, bold);
        tap(&mut p, done);
        assert_eq!(p.draft.styles, [true, false, false]);
        tap(&mut p, style);
        tap(&mut p, bold);
        let mut portrait = view(600, 800, 167);
        portrait.restore(&p.state());
        let back = Rect::new(0, 0, 60, 60);
        tap(&mut portrait, back);
        assert_eq!(portrait.draft.choosing, None);
        assert_eq!(portrait.draft.styles, [true, false, false]);
        tap(&mut p, done);
        assert_eq!(p.draft.choosing, None);
        assert_eq!(p.draft.styles, [false; 3]);
        assert_eq!(p.sample().0, "Symbols");
    }

    #[test]
    fn comparison_controls_and_keyboard_fit_both_orientations() {
        for (w, h, dpi) in [(600, 800, 167), (1072, 1448, 300), (1236, 1648, 300), (1860, 2480, 300)] {
            for (w, h) in [(w, h), (h, w)] {
                let p = view(w, h, dpi);
                let min = (7. * dpi as f32 / 25.4).ceil() as i32;
                let mut hits: Vec<Rect> = Vec::new();
                for b in [&p.preset, &p.edit, &p.style, &p.smaller, &p.larger, &p.done]
                    .into_iter()
                    .chain(p.cards.iter().flat_map(|c| [&c.choose, &c.use_font]))
                {
                    let r = b.hit_rect();
                    if !std::ptr::eq(b, &p.done) {
                        assert!(hits.iter().all(|hit| hit.intersect(&r).is_none()));
                        hits.push(r);
                    }
                    assert!(p.screen.contains_rect(&r) && r.w >= min && r.h >= min, "{w}x{h} {r:?}");
                }
                assert!(p.field.rect().y - p.theme.px(33.) >= p.header.rect().bottom(), "{w}x{h}");
                assert!(p.done.hit_rect().bottom() <= p.keyboard.rect().y);
                for c in &p.cards {
                    assert!(c.sample.h >= p.theme.pt(18.) as i32 * 2 && p.screen.contains_rect(&c.note));
                }
            }
        }
    }
}
