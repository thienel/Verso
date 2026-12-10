//! Desktop-only I2.3 review hosts. Frozen 50A/B note composition, folder-name
//! editor and 24B recovery exercise shared widgets without implementing those
//! features. Fixture state never touches documents, settings or services.
//! Shell-only Page layout/Bar content hosts demonstrate parent-owned drafts;
//! they deliberately do not implement either feature. Retry completion is
//! injected by tests, never guessed by a timer or represented as a real save.

use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, TextRenderer};
use crate::platform::TextInput;
use crate::screens::{Action, EventCx, RelayoutState, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK2, INK3, PAPER, ROW, RULE, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::feedback::Feedback;
use crate::ui::widgets::keyboard::KeyboardState;
use crate::ui::widgets::sheet::PanelGesture;
use crate::ui::widgets::text_field::EditState;
use crate::ui::widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, Sheet, TextArea, TextField};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Note,
    Folder,
    Recovery,
    Shell,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    kind: Kind,
    existing_note: bool,
    edit: EditState,
    keyboard: bool,
    keyboard_state: KeyboardState,
    child: bool,
    selected: bool,
    pending: bool,
    closed: bool,
}

#[derive(Default, Clone, Copy)]
enum TouchOwner {
    #[default]
    None,
    Keyboard,
    KeyboardDismiss,
    Panel,
}

pub struct Panels {
    bounds: Rect,
    state: Resume,
    area: TextArea,
    field: TextField,
    keyboard: Keyboard,
    shell: Option<Sheet>,
    buttons: Vec<Button>,
    field_rect: Rect,
    conflict: Option<String>,
    placed: bool,
    recovery: Option<[Rect; 3]>,
    touch: TouchOwner,
}

impl Panels {
    pub fn new(bounds: Rect, kind: Kind) -> Self {
        let existing_note = kind == Kind::Note && bounds.w > bounds.h;
        let value = if existing_note {
            "Father Mapple frames the voyage as a descent.\nReread alongside the Jonah chapters before the Pequod sails."
        } else if kind == Kind::Note {
            "Father Mapple frames the voyage as a descent."
        } else {
            "Reading"
        };
        Self::resume(
            bounds,
            Resume {
                kind,
                existing_note,
                edit: EditState { value: value.into(), cursor: value.len(), scroll: 0 },
                keyboard: matches!(kind, Kind::Note | Kind::Folder),
                keyboard_state: KeyboardState::default(),
                child: false,
                selected: false,
                pending: false,
                closed: false,
            },
        )
    }

    pub fn resume(bounds: Rect, state: Resume) -> Self {
        let mut area = TextArea::new("Note", 4000);
        area.restore(&state.edit);
        let mut field = TextField::contextual("Folder name");
        field.restore(&state.edit);
        let mut keyboard = Keyboard::reference(
            &[KeyboardLayout::En, KeyboardLayout::Ru, KeyboardLayout::Da],
            if state.kind == Kind::Folder { None } else { Some("Save") },
        );
        keyboard.restore(&state.keyboard_state);
        keyboard.visible = state.keyboard;
        Self {
            bounds,
            state,
            area,
            field,
            keyboard,
            shell: None,
            buttons: Vec::new(),
            field_rect: Rect::default(),
            conflict: None,
            recovery: None,
            placed: false,
            touch: TouchOwner::None,
        }
    }

    fn snapshot(&self) -> Resume {
        let mut state = self.state.clone();
        state.keyboard_state = self.keyboard.state();
        state.edit = if state.kind == Kind::Note { self.area.state() } else { self.field.state() };
        state
    }

    fn layout(&mut self, base: &Theme, text: &mut TextRenderer) {
        let v = ReferenceViewport::new(self.bounds);
        let t = base.with_reference(v);
        let wide = v.logical_width == 480;
        self.keyboard.visible = self.state.keyboard;
        self.keyboard.place(self.bounds, &t);
        let bottom = if self.state.keyboard { self.keyboard.rect().y } else { self.bounds.bottom() };
        self.buttons.clear();
        self.conflict = if self.state.keyboard { self.keyboard.fit_conflict(text, &t) } else { None };
        let mut action = |label: &str, primary: bool, rect: Rect, text: &mut TextRenderer| {
            let mut b = Button::control(label, if primary { ButtonKind::Primary } else { ButtonKind::Secondary });
            b.place_with_hit(rect.center_box(rect.w, t.px(40.0)), rect);
            if text.width(label, t.text(TypeRole::Label)) > (rect.w - t.px(24.0)) as f32 {
                self.conflict = Some(format!("Action does not fit: {label}"));
            }
            self.buttons.push(b);
        };
        self.shell = match self.state.kind {
            Kind::Note => {
                let footer = if wide && self.state.keyboard { 48.0 } else { 52.0 };
                let top = if !wide || !self.state.keyboard { 127.0 } else { 52.0 };
                self.field_rect = Rect::new(
                    self.bounds.x + t.px(16.0),
                    self.bounds.y + t.px(top),
                    self.bounds.w - t.px(32.0),
                    bottom - self.bounds.y - t.px(top + footer),
                );
                self.area.place(self.field_rect);
                self.area.focused = self.state.keyboard;
                action(
                    "Save",
                    true,
                    Rect::new(
                        self.bounds.right() - t.px(120.0),
                        bottom - t.px((footer + 44.0) / 2.0),
                        t.px(104.0),
                        t.px(44.0),
                    ),
                    text,
                );
                self.buttons[0].enabled = !self.area.value().trim().is_empty();
                // Existing native multiline submit behavior stays Save. The
                // proposed newline Return is outside this foundation batch.
                Sheet::fullscreen(
                    if self.state.existing_note { "Edit note" } else { "Add note" },
                    false,
                    self.bounds,
                    &t,
                    text,
                )
            }
            Kind::Folder => {
                let height = t.px(182.0) + if self.state.keyboard { self.keyboard.rect().h } else { 0 };
                let panel = Rect::new(self.bounds.x, self.bounds.bottom() - height, self.bounds.w, height);
                self.field_rect =
                    Rect::new(panel.x + t.px(16.0), panel.y + t.px(60.0), panel.w - t.px(32.0), t.px(44.0));
                self.field.place(self.field_rect);
                self.field.focused = self.state.keyboard;
                let row = panel.y + t.px(132.0);
                action("Cancel", false, Rect::new(panel.right() - t.px(232.0), row, t.px(104.0), t.px(44.0)), text);
                action("Create", true, Rect::new(panel.right() - t.px(120.0), row, t.px(104.0), t.px(44.0)), text);
                self.buttons[1].enabled = !self.field.value().trim().is_empty();
                Sheet::contextual(panel, self.bounds, true)
            }
            Kind::Recovery => {
                let width = if wide { t.px(288.0) } else { self.bounds.w };
                let (heading, body) = recovery_copy(wide);
                let title_style = t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(19.0));
                let heading_h = text.measure(heading, title_style, Some((width - t.px(58.0)) as f32)).1.ceil() as i32;
                let body_h = text
                    .measure(body, t.text(TypeRole::Body).leading(1.45), Some((width - t.px(32.0)) as f32))
                    .1
                    .ceil() as i32;
                let context_h = t.px(if wide { 72.0 } else { 36.0 });
                let height = t.px(16.0 + 8.0 + 12.0 + 16.0 + 60.0) + heading_h + body_h + context_h;
                let sheet = Sheet::docked(height, self.bounds, v, false);
                if let Some(s) = &sheet {
                    let panel = s.rect();
                    let heading =
                        Rect::new(panel.x + t.px(42.0), panel.y + t.px(16.0), panel.w - t.px(58.0), heading_h);
                    let body =
                        Rect::new(panel.x + t.px(16.0), heading.bottom() + t.px(8.0), panel.w - t.px(32.0), body_h);
                    let context = Rect::new(body.x, body.bottom() + t.px(12.0), body.w, context_h);
                    self.recovery = Some([heading, body, context]);
                    let row = panel.bottom() - t.px(52.0);
                    let w = (panel.w - t.px(40.0)) / 2;
                    action(
                        if wide { "Stay in book" } else { "Keep reading" },
                        false,
                        Rect::new(panel.x + t.px(16.0), row, w, t.px(44.0)),
                        text,
                    );
                    action("Retry saving", true, Rect::new(panel.right() - t.px(16.0) - w, row, w, t.px(44.0)), text);
                    for b in &mut self.buttons {
                        b.enabled = !self.state.pending;
                    }
                }
                sheet
            }
            Kind::Shell => {
                action(
                    if self.state.child { "Nothing" } else { "Bar content" },
                    false,
                    v.rect(16.0, 60.0, 160.0, 44.0),
                    text,
                );
                Sheet::fullscreen(
                    if self.state.child { "Bar content" } else { "Page layout" },
                    self.state.child,
                    self.bounds,
                    &t,
                    text,
                )
            }
        };
        if self.shell.is_none() || self.field_rect.h < 0 {
            self.conflict = Some("Canonical panel does not fit this viewport.".into());
        }
        self.placed = true;
    }

    fn dismiss(&mut self) {
        if self.state.child {
            self.state.child = false;
        } else {
            self.state.closed = true;
        }
        self.placed = false;
    }

    fn input(&mut self, input: TextInput) {
        match input {
            TextInput::Dismiss => {
                self.state.keyboard = false; // keep contextual editor draft
                self.placed = false;
            }
            TextInput::Submit if self.state.kind == Kind::Note && !self.area.value().trim().is_empty() => {
                self.dismiss()
            }
            TextInput::Submit => {} // folder actions remain on the panel
            _ if self.state.kind == Kind::Note => {
                self.area.edit(&input);
            }
            _ => {
                self.field.edit(&input);
                self.placed = false;
            }
        }
    }

    fn gesture(&mut self, g: &Gesture, base: &Theme) {
        if self.state.closed || self.conflict.is_some() {
            return;
        }
        let t = base.with_reference(ReferenceViewport::new(self.bounds));
        if let Gesture::Down(p) = *g {
            self.touch = if self.state.keyboard && self.keyboard.rect().contains(p) {
                TouchOwner::Keyboard
            } else if self.state.keyboard
                && (self.shell.as_ref().is_some_and(|s| !s.rect().contains(p))
                    || (self.state.kind == Kind::Note
                        && p.y >= self.bounds.y + t.px(44.0)
                        && !self.buttons.iter().any(|b| b.rect().contains(p))))
            {
                TouchOwner::KeyboardDismiss
            } else {
                TouchOwner::Panel
            };
        }
        let owner = std::mem::take(&mut self.touch);
        if !g.ends_touch() {
            self.touch = owner;
        }
        match owner {
            TouchOwner::None => return,
            TouchOwner::Keyboard => {
                if let Some(input) = self.keyboard.on_gesture(g, &t) {
                    self.input(input);
                }
                return;
            }
            TouchOwner::KeyboardDismiss => {
                if matches!(g, Gesture::Tap(_)) {
                    self.input(TextInput::Dismiss);
                }
                return;
            }
            TouchOwner::Panel => {}
        }
        let Some(shell) = &mut self.shell else {
            return;
        };
        match shell.route(g) {
            PanelGesture::Dismiss => {
                // Explicit header navigation keeps its semantic action. Only
                // eligible outside/non-action taps dismiss the keyboard first.
                self.dismiss();
                return;
            }
            PanelGesture::Consumed => return,
            PanelGesture::Content => {}
        }
        let chosen = self
            .buttons
            .iter_mut()
            .enumerate()
            .fold(None, |chosen, (i, b)| if b.on_gesture(g) { Some(i) } else { chosen });
        if let Some(i) = chosen {
            match self.state.kind {
                Kind::Recovery if i == 1 => {
                    self.state.pending = true;
                    self.placed = false;
                }
                Kind::Shell => {
                    if self.state.child {
                        self.state.selected = !self.state.selected;
                    } else {
                        self.state.child = true;
                    }
                    self.placed = false;
                }
                _ => self.dismiss(),
            }
            return;
        }
        if (self.state.kind == Kind::Folder && self.field.on_gesture(g))
            || (self.state.kind == Kind::Note && self.area.on_gesture(g))
        {
            self.state.keyboard = true;
            self.placed = false;
        }
    }
}

impl Screen for Panels {
    fn fills_canvas(&self) -> bool {
        true
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.panels = Some(self.snapshot());
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        if !self.placed {
            self.layout(cx.theme, cx.text);
        }
        let t = cx.theme.with_reference(ReferenceViewport::new(self.bounds));
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &t, &mut hints);
        self.draw_reference(&mut local);
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        self.gesture(&g, cx.theme);
        cx.redraw();
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.state.keyboard || self.state.closed {
            return false;
        }
        self.input(input.clone());
        cx.redraw();
        true
    }
}

impl Panels {
    fn draw_reference(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        cx.fill(self.bounds, PAPER);
        // Stable exposed fixture, independent of keyboard/panel geometry.
        cx.paragraph(
            "The Sermon\n\nYet what depths of the soul does Jonah’s deep sea-line sound!",
            t.text(TypeRole::Body).family(Family::Serif).size(t.px_f32(15.0)),
            self.bounds.inset(t.px(24.0)),
            HAlign::Left,
        );
        if self.state.closed {
            return;
        }
        if let Some(error) = &self.conflict {
            // Desktop diagnostic, never a product fallback or resized layout.
            cx.paragraph(error, t.text(TypeRole::Body), self.bounds.inset(t.px(16.0)), HAlign::Left);
            return;
        }
        let Some(shell) = &self.shell else {
            return;
        };
        shell.draw(cx);
        let panel = shell.rect();
        let line = |cx: &mut DrawCx, label: &str, role, rect| cx.line(label, t.text(role), rect, HAlign::Left);
        match self.state.kind {
            Kind::Note => {
                if self.bounds.w <= self.bounds.h || !self.state.keyboard {
                    line(
                        cx,
                        "Chapter 9 · The Sermon · p. 553",
                        TypeRole::Metadata,
                        Rect::new(panel.x + t.px(16.0), panel.y + t.px(56.0), panel.w - t.px(32.0), t.px(15.0)),
                    );
                    cx.fill(Rect::new(panel.x + t.px(16.0), panel.y + t.px(75.0), t.px(1.5), t.px(36.0)), INK3);
                    cx.paragraph(
                        "“Yet what depths of the soul does Jonah’s deep sea-line sound!”",
                        t.text(TypeRole::Body).family(Family::Serif).size(t.px_f32(12.0)).gray(INK2),
                        Rect::new(panel.x + t.px(28.0), panel.y + t.px(75.0), panel.w - t.px(44.0), t.px(36.0)),
                        HAlign::Left,
                    );
                }
                self.area.draw_editor(cx);
                let bottom = if self.state.keyboard { self.keyboard.rect().y } else { panel.bottom() };
                line(
                    cx,
                    &format!("{} / 4,000", self.area.value().chars().count()),
                    TypeRole::Metadata,
                    Rect::new(panel.x + t.px(16.0), bottom - t.px(48.0), t.px(120.0), t.px(44.0)),
                );
            }
            Kind::Folder => {
                cx.line(
                    "New folder",
                    t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(19.0)),
                    Rect::new(panel.x + t.px(16.0), panel.y + t.px(13.0), panel.w - t.px(32.0), t.px(23.0)),
                    HAlign::Left,
                );
                line(
                    cx,
                    "Folder name",
                    TypeRole::Metadata,
                    Rect::new(self.field_rect.x, self.field_rect.y - t.px(18.0), self.field_rect.w, t.px(15.0)),
                );
                self.field.draw(cx);
                line(
                    cx,
                    "/mnt/us/documents",
                    TypeRole::Metadata,
                    Rect::new(self.field_rect.x, self.field_rect.bottom() + t.px(7.0), self.field_rect.w, t.px(22.0)),
                );
            }
            Kind::Recovery => {
                let wide = self.bounds.w > self.bounds.h;
                let [heading, body, context] = self.recovery.expect("placed recovery");
                let (title, detail) = recovery_copy(wide);
                cx.icon(
                    Icon::PanelAlert,
                    Rect::new(panel.x + t.px(16.0), panel.y + t.px(17.0), t.px(18.0), t.px(18.0)),
                    t.px(18.0),
                    INK,
                );
                for (label, style, rect) in [
                    (title, t.text(TypeRole::Heading).family(Family::Serif).size(t.px_f32(19.0)), heading),
                    (
                        if self.state.pending { "Retrying save…" } else { detail },
                        t.text(TypeRole::Body).leading(1.45),
                        body,
                    ),
                ] {
                    if let Some(f) = Feedback::measured(label, style, rect, cx.text) {
                        f.draw(cx);
                    } else {
                        self.conflict = Some(format!("Feedback does not fit: {label}"));
                    }
                }
                cx.canvas.fill_rounded_rect(context, t.px_f32(3.0), ROW);
                cx.canvas.stroke_rounded_rect(context, t.px_f32(3.0), t.hairline as f32, RULE);
                let facts = if wide {
                    vec![("Reading position", "Not saved"), ("Notes", "2 not saved")]
                } else {
                    vec![("Not saved", "Chapter 9 · 68%")]
                };
                for (i, (label, value)) in facts.iter().enumerate() {
                    let row = Rect::new(
                        context.x + t.px(12.0),
                        context.y + t.px(36.0 * i as f32),
                        context.w - t.px(24.0),
                        t.px(36.0),
                    );
                    cx.line(label, t.text(TypeRole::Secondary), row, HAlign::Left);
                    cx.line(value, t.text(TypeRole::Label), row, HAlign::Right);
                }
                cx.fill(Rect::new(panel.x, panel.bottom() - t.px(60.0), panel.w, t.hairline), RULE);
            }
            Kind::Shell => {}
        }
        for b in &self.buttons {
            b.draw(cx);
        }
        if self.state.keyboard {
            self.keyboard.draw(cx);
        }
    }
}

fn recovery_copy(wide: bool) -> (&'static str, &'static str) {
    if wide {
        (
            "Couldn't save before closing",
            "Your reading position and new notes could not be saved, so the book stays open to keep them.",
        )
    } else {
        (
            "Couldn't save reading progress",
            "Your latest reading position could not be saved. The device storage is full.",
        )
    }
}

#[cfg(test)]
mod tests;
