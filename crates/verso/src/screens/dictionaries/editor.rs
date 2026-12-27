//! The name and folder editor.

use super::*;

impl Editor {
    // Clearing a language assignment is valid. A set always needs a name.
    pub(super) fn valid_input(&self) -> bool {
        matches!(self.field, Field::Languages(_)) || !self.input.value().trim().is_empty()
    }

    fn new(field: Field, value: String, t: &Theme, screen: Rect, layouts: &[KeyboardLayout]) -> Self {
        let t = &shell::theme(t, screen);
        let body = screen.split_top(t.top_bar).1;
        let area = shell::form_column(body.inset_xy(t.px(16.), t.px(if screen.w > screen.h { 8. } else { 16. })), t);
        let mut input =
            TextField::new(if matches!(field, Field::Languages(_)) { "Language codes" } else { "Set name" });
        input.edit(&TextInput::Insert(value));
        input.focused = true;
        input.place(Rect { h: t.target, ..area });
        let mut keyboard = Keyboard::reference(layouts, None);
        keyboard.visible = true;
        keyboard.place(screen, t);
        let actions = Rect::new(area.x, keyboard.rect().y - t.px(50.), area.w, t.target);
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        let mut save = Button::control("Save", ButtonKind::Primary);
        for (button, hit) in [&mut cancel, &mut save].into_iter().zip(actions.columns::<2>(t.px(10.))) {
            button.place_in(hit, t.form_action_height());
        }
        let hint_y = area.y + t.target + t.px(6.);
        Self {
            field,
            input,
            keyboard,
            cancel,
            save,
            hint: Rect::new(area.x, hint_y, area.w, t.target.min(actions.y - hint_y)),
        }
    }
}

impl Dictionaries {
    pub(super) fn start_editor(&mut self, field: Field, value: String, t: &Theme) {
        self.editor = Some(Editor::new(field, value, t, self.screen, &self.store.settings().keyboard_layouts));
        self.layout(t);
    }
    pub(super) fn save_editor(&mut self, cx: &mut EventCx) {
        if self.pending || self.confirm.is_some() {
            return;
        }
        let Some(editor) = &self.editor else { return };
        if !editor.valid_input() {
            cx.contextual_toast("Enter a set name", None);
            return;
        }
        let value = editor.input.value().trim().to_owned();
        let edit = match &editor.field {
            Field::New => {
                let id = format!(
                    "set-{}",
                    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
                );
                Edit::Create { id, name: value }
            }
            Field::Rename(set) => Edit::Rename { set: set.clone(), name: value },
            Field::Languages(set) => Edit::Languages {
                set: set.clone(),
                languages: value
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            },
        };
        // Use the backend's validation before closing the editor.
        let mut preferences = Preferences { sets: self.sets.clone() };
        if let Err(error) = preferences.edit(edit.clone()) {
            cx.contextual_toast(error.to_string(), None);
            return;
        }
        if let Edit::Languages { set, languages } = edit {
            self.assign_languages(set, languages, cx);
            self.awaiting_editor = self.pending;
        } else {
            self.awaiting_editor = true;
            self.edit(edit);
        }
        self.layout(cx.theme);
    }
}
