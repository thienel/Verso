//! A panel for typing one value on a settings page: a heading, the field,
//! Cancel and Save, above the keyboard. The page owns what is typed: it
//! applies each input, checks the value and saves it.
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::platform::TextInput;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, TextField};

/// What a touch on the panel asks the page to do.
pub(super) enum PanelEvent {
    /// A key, Save on the keyboard included (`TextInput::Submit`).
    Input(TextInput),
    Cancel,
    Save,
}

pub(super) struct InputPanel {
    screen: Rect,
    heading: &'static str,
    placeholder: &'static str,
    /// Opens on the symbols layer, whose first row is the digits.
    numbers: bool,
    sensitive: bool,
    outside: Press,
    pub(super) open: bool,
    pub(super) field: TextField,
    field_rect: Rect,
    panel_top: i32,
    pub(super) keyboard: Keyboard,
    pub(super) cancel: Button,
    pub(super) save: Button,
}

impl InputPanel {
    pub(super) fn notice_area(&self, screen: Rect) -> Rect {
        if self.open { Rect { h: (self.panel_top - self.screen.y).max(0), ..screen } } else { screen }
    }

    pub(super) fn new(
        t: &Theme,
        screen: Rect,
        layouts: &[KeyboardLayout],
        heading: &'static str,
        placeholder: &'static str,
    ) -> Self {
        let mut keyboard = Keyboard::new(layouts);
        keyboard.set_submit("Save");
        keyboard.place(screen, t);
        let mut this = Self {
            screen,
            heading,
            placeholder,
            numbers: false,
            sensitive: false,
            outside: Press::default(),
            open: false,
            field: TextField::new(placeholder),
            field_rect: Rect::default(),
            panel_top: 0,
            keyboard,
            cancel: Button::new("Cancel", ButtonKind::Secondary),
            save: Button::new("Save", ButtonKind::Primary),
        };
        this.place(t);
        this
    }

    pub(super) fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self.field = self.field.sensitive();
        self
    }

    /// For a number: the keyboard opens on its digits.
    pub(super) fn numbers(mut self) -> Self {
        self.numbers = true;
        self
    }

    /// The field and buttons, above the keyboard.
    fn place(&mut self, t: &Theme) {
        let kb = self.keyboard.rect();
        let edit_h = (t.mm(14.0) + t.target + t.mm(3.0) + t.button_h + t.margin).min(kb.y);
        let edit_y = (kb.y - edit_h).max(0);
        self.panel_top = edit_y;
        let inner = Rect::new(self.screen.x + t.margin, edit_y + t.mm(14.0), self.screen.w - 2 * t.margin, edit_h);
        self.field_rect = Rect::new(inner.x, inner.y, inner.w, t.target);
        let gap = t.mm(3.0);
        let w = (inner.w - gap) / 2;
        let row_y = inner.y + t.target + t.mm(3.0);
        self.cancel.place(Rect::new(inner.x, row_y, w, t.button_h), t);
        self.save.place(Rect::new(inner.right() - w, row_y, w, t.button_h), t);
    }

    /// Opens with `value` typed, holding at most `limit` characters.
    pub(super) fn open(&mut self, t: &Theme, value: &str, limit: usize) {
        self.open = true;
        self.outside = Press::default();
        self.field = TextField::new(self.placeholder);
        if self.sensitive {
            self.field = std::mem::take(&mut self.field).sensitive();
        }
        self.field.limit = Some(limit);
        self.field.focused = true;
        self.field.place(self.field_rect);
        self.field.edit(&TextInput::Insert(value.into()));
        self.keyboard.set_symbols(self.numbers);
        self.keyboard.place(self.screen, t);
        self.keyboard.visible = true;
        self.save.enabled = true;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.field.focused = false;
        self.keyboard.visible = false;
        if self.sensitive {
            self.field.set_value("");
        }
    }

    pub(super) fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let kb = self.keyboard.rect();
        let top = (self.field_rect.y - t.mm(14.0)).max(0);
        let panel = Rect::new(self.screen.x, top, self.screen.w, kb.y - top);
        cx.fill(panel, PAPER);
        cx.hline(panel.y, panel.x, panel.right(), t.border, INK);
        cx.line(
            self.heading,
            t.heading,
            Rect::new(panel.x + t.margin, panel.y + t.mm(3.0), panel.w - 2 * t.margin, t.mm(9.0)),
            HAlign::Left,
        );
        self.field.draw(cx);
        self.cancel.draw(cx);
        self.save.draw(cx);
        self.keyboard.draw(cx);
    }

    pub(super) fn on_gesture(&mut self, g: &Gesture, t: &Theme) -> Option<PanelEvent> {
        if self.sensitive {
            let top = (self.field_rect.y - t.mm(14.)).max(self.screen.y);
            let outside = Rect::new(self.screen.x, self.screen.y, self.screen.w, top - self.screen.y);
            if self.outside.on_gesture(g, outside) == Some(PressEvent::Tap) {
                return Some(PanelEvent::Cancel);
            }
        }
        // Only touches on the keys: Cancel and Save are outside it.
        if let Some(input) = self.keyboard.on_gesture_inside(g, t) {
            return input.map(PanelEvent::Input);
        }
        if self.field.on_gesture(g) {
            None
        } else if self.cancel.on_gesture(g) {
            Some(PanelEvent::Cancel)
        } else if self.save.on_gesture(g) {
            Some(PanelEvent::Save)
        } else {
            None
        }
    }

    /// The panel's touch targets and keyboard, for `screens/fit_tests.rs`.
    #[cfg(test)]
    pub(super) fn fit_parts(&self, name: &'static str) -> crate::ui::fit::Parts {
        let targets = [self.field_rect, self.cancel.rect(), self.save.rect()];
        crate::ui::fit::Parts::new(name, self.screen, targets).keyboard(self.keyboard.rect())
    }
}
