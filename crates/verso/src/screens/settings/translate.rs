//! Shared translation preferences and explicit, blank sensitive credential drafts.
//! Only the incumbent Store commits provider/key values. No validation request is
//! made here; saved means stored. Drafts never enter navigation or capture state.
use std::sync::mpsc::{self, Receiver};

use crate::geom::Rect;
use crate::gfx::{HAlign, TextRenderer};
use crate::online::translate::{DeepLTier, deepl_tier, parse_deepl_key};
use crate::platform::{TextInput, Waker};
use crate::screens::transfer::TransferScreen;
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store, TranslateProvider};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{INK2, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Sheet};

use super::PageId;
use super::input_panel::{InputPanel, PanelEvent};
use super::model::{Page, Row, RowEvent, RowId, Section};

pub(super) fn translate_summary(settings: &Settings) -> String {
    match settings.translate_provider {
        TranslateProvider::Google => "Google".into(),
        TranslateProvider::DeepL => match settings.deepl_api_key.as_deref() {
            Some(key) => format!("DeepL ({})", deepl_tier(key).label()),
            None => "DeepL (no key)".into(),
        },
    }
}
fn message(deepl: bool, key: Option<DeepLTier>) -> &'static str {
    match (deepl, key.is_some()) {
        (false, false) => "Google Translate needs no API key.",
        (false, true) => "Your DeepL key is kept for switching back. Saved means stored, not verified.",
        (true, true) => "Saved means stored, not verified. Unsupported DeepL languages use Google Translate.",
        (true, false) => "Google Translate is used temporarily until you add a DeepL key.",
    }
}
struct Removal {
    sheet: Sheet,
    cancel: Button,
    remove: Button,
    body: Rect,
    revision: u64,
}
impl Removal {
    fn new(t: &Theme, screen: Rect, revision: u64) -> Self {
        let sheet = Sheet::docked(t.px(220.), screen, crate::ui::layout::ReferenceViewport::new(screen), true)
            .expect("credential confirmation fits");
        let r = sheet.rect().inset_xy(t.px(16.), t.px(12.));
        let gap = t.px(8.);
        let w = (r.w - gap) / 2;
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        let mut remove = Button::control("Remove key", ButtonKind::Primary);
        cancel.place(Rect::new(r.x, r.bottom() - t.px(44.), w, t.px(44.)), t);
        remove.place(Rect::new(r.right() - w, r.bottom() - t.px(44.), w, t.px(44.)), t);
        Self { sheet, cancel, remove, body: Rect { h: r.h - t.px(52.), ..r }, revision }
    }
    fn draw(&self, cx: &mut DrawCx) {
        self.sheet.draw(cx);
        cx.paragraph("Remove the saved DeepL API key? Your selected provider stays unchanged. DeepL without a key temporarily uses Google Translate.", cx.theme.body.gray(INK2), self.body, HAlign::Left);
        self.cancel.draw(cx);
        self.remove.draw(cx);
    }
    fn gesture(&mut self, g: &Gesture) -> Option<bool> {
        if self.sheet.on_gesture(g) || self.cancel.on_gesture(g) {
            return Some(false);
        }
        self.remove.on_gesture(g).then_some(true)
    }
}
struct Pending {
    result: Receiver<Result<(), &'static str>>,
    key: bool,
}
pub(super) struct TranslatePage {
    store: Store,
    waker: Waker,
    panel: InputPanel,
    draft_revision: u64,
    removal: Option<Removal>,
    pending: Option<Pending>,
}
impl TranslatePage {
    pub(super) fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        let panel =
            InputPanel::new(t, screen, &store.settings().keyboard_layouts, "DeepL API key", "Enter key").sensitive();
        Self { store, waker, panel, draft_revision: 0, removal: None, pending: None }
    }
    fn commit(
        &mut self,
        revision: u64,
        key: bool,
        edit: impl FnOnce(&mut Settings) + Send + 'static,
        cx: &mut EventCx,
    ) {
        if self.pending.is_some() {
            return;
        }
        if self.store.live_data_edited() {
            cx.toast("Restart Verso to apply data edits before changing translation settings", None);
            return;
        }
        let store = self.store.clone();
        let waker = self.waker.clone();
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("translation-preferences".into()).spawn(move || {
            let mut current = false;
            let result = store.update_settings(|s| {
                current = store.settings_saves() == revision && !store.live_data_edited();
                if current {
                    edit(s);
                }
            });
            let answer = match result {
                Err(_) => Err("Couldn't save translation settings"),
                Ok(_) if !current => Err("Settings changed. Reopen the key editor and try again."),
                Ok(_) => Ok(()),
            };
            let _ = tx.send(answer);
            waker.wake();
        });
        if spawned.is_err() {
            cx.toast("Couldn't start saving translation settings", None);
            return;
        }
        self.pending = Some(Pending { result: rx, key });
        self.panel.save.enabled = false;
        self.panel.field.disabled = true;
    }
    fn save_key(&mut self, cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        match parse_deepl_key(self.panel.field.value()) {
            Ok(Some(value)) => self.commit(
                self.draft_revision,
                true,
                move |s| {
                    s.deepl_api_key = Some(value);
                    s.translate_provider = TranslateProvider::DeepL;
                },
                cx,
            ),
            Ok(None) => cx.toast("Enter an API key", None),
            Err(msg) => cx.toast(msg, None),
        }
    }
    fn apply_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        match input {
            TextInput::Submit => self.save_key(cx),
            TextInput::Dismiss => self.panel.close(),
            _ => {
                self.panel.field.edit(input);
            }
        }
    }
}
impl Page for TranslatePage {
    fn id(&self) -> PageId {
        PageId::Translate
    }
    #[cfg(feature = "desktop")]
    fn capture_state(&self) -> serde_json::Value {
        let s = self.store.settings();
        serde_json::json!({"provider":s.translate_provider,"has_key":s.deepl_api_key.is_some(),"tier":s.deepl_api_key.as_deref().map(deepl_tier).map(|t|t.as_str()),"editing":self.panel.open,"removing":self.removal.is_some(),"saving":self.pending.is_some()})
    }
    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let deepl = s.translate_provider == TranslateProvider::DeepL;
        let key = s.deepl_api_key.as_deref().map(deepl_tier);
        let can = self.pending.is_none();
        let provider = Row::picker(
            "provider",
            "Provider",
            vec!["Google", "DeepL"],
            TranslateProvider::ALL.iter().position(|p| *p == s.translate_provider),
        )
        .search("Translation provider")
        .keywords(&["deepl", "google"])
        .enabled(can);
        let mut rows = vec![
            provider,
            Row::text("shared", "Shared with Translate in Reader."),
            Row::text("provider_note", message(deepl, key)),
        ];
        if self.pending.is_some() {
            rows.push(Row::text("saving", "Saving translation settings…"));
        }
        let mut sections = vec![Section::new(rows)];
        if deepl || key.is_some() {
            let status = key.map_or_else(|| "Not added".to_owned(), |t| format!("Saved · {}", t.label()));
            let mut rows = vec![Row::custom("key_status", "").current_value(status)];
            if deepl {
                rows.push(
                    Row::button(
                        "deepl_key",
                        if key.is_some() { "Replace key" } else { "Add key" },
                        ButtonKind::Secondary,
                    )
                    .search("DeepL API key")
                    .keywords(&["token", "add", "replace"])
                    .enabled(can),
                );
            }
            if key.is_some() {
                rows.push(Row::button("remove_key", "Remove key", ButtonKind::Secondary).enabled(can));
            }
            if deepl {
                rows.push(
                    Row::button("transfer", "Set key via Wi-Fi transfer", ButtonKind::Secondary)
                        .enabled(can)
                        .keywords(&["paste", "key"]),
                );
            }
            sections.push(Section::labelled("DeepL", rows));
        }
        sections
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        match (id, event) {
            ("provider", RowEvent::Choose(i)) if i < TranslateProvider::ALL.len() => {
                self.commit(
                    self.store.settings_saves(),
                    false,
                    move |s| s.translate_provider = TranslateProvider::ALL[i],
                    cx,
                );
            }
            ("deepl_key", RowEvent::Tap) => {
                self.draft_revision = self.store.settings_saves();
                self.panel.open(cx.theme, "", 256);
            }
            ("remove_key", RowEvent::Tap) => {
                self.removal = Some(Removal::new(cx.theme, cx.screen, self.store.settings_saves()))
            }
            ("transfer", RowEvent::Tap) => {
                return Action::Push(Box::new(TransferScreen::new(
                    cx.theme,
                    cx.screen,
                    self.store.clone(),
                    self.waker.clone(),
                )));
            }
            _ => {}
        }
        Action::None
    }
    fn custom_height(&self, _id: RowId, _w: i32, t: &Theme, _text: &mut TextRenderer) -> i32 {
        t.px(44.)
    }
    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        if id != "key_status" {
            return;
        }
        let s = self.store.settings();
        let value = s
            .deepl_api_key
            .as_deref()
            .map_or_else(|| "Not added".into(), |key| format!("Saved · {}", deepl_tier(key).label()));
        cx.line("API key", cx.theme.body, rect, HAlign::Left);
        cx.line(&value, cx.theme.body.gray(INK2), rect, HAlign::Right);
    }
    fn has_overlay(&self) -> bool {
        self.panel.open || self.removal.is_some()
    }
    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if self.panel.open {
            self.panel.draw(cx);
        }
        if let Some(removal) = &self.removal {
            removal.draw(cx);
        }
    }
    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        if let Some(removal) = &mut self.removal {
            if let Some(confirmed) = removal.gesture(g) {
                let revision = removal.revision;
                self.removal = None;
                if confirmed {
                    self.commit(revision, true, |s| s.deepl_api_key = None, cx);
                }
            }
        } else {
            match self.panel.on_gesture(g, cx.theme) {
                Some(PanelEvent::Input(input)) => self.apply_input(&input, cx),
                Some(PanelEvent::Cancel) => self.panel.close(),
                Some(PanelEvent::Save) => self.save_key(cx),
                None => {}
            }
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.panel.open {
            return false;
        }
        cx.redraw();
        self.apply_input(input, cx);
        true
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        let Some(pending) = self.pending.as_ref() else { return };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Translation writer stopped before acknowledgement"),
        };
        let pending = self.pending.take().expect("pending");
        self.panel.save.enabled = true;
        self.panel.field.disabled = false;
        match result {
            Ok(()) => {
                self.panel.close();
                cx.toast(if pending.key { "DeepL key settings saved" } else { "Translation provider saved" }, None);
            }
            Err(error) => cx.toast(error, None),
        }
        cx.redraw();
    }
    fn on_sleep(&mut self) {
        self.panel.close();
        self.removal = None;
    }
    fn can_auto_turn(&self) -> bool {
        !self.panel.open && self.pending.is_none()
    }
    fn can_leave(&self) -> bool {
        self.pending.is_none()
    }
    fn busy(&self) -> bool {
        self.pending.is_some()
    }
}
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let dir = tempfile::tempdir().unwrap();
    let page = TranslatePage::new(t, screen, Store::at(dir.path().join("data")), Waker::new(|| {}));
    vec![page.panel.fit_parts("Translate key panel")]
}

#[cfg(test)]
mod tests {
    use super::super::screen::SettingsPage;
    use super::super::screen::tests::{settle, with_cx};
    use super::*;
    use crate::screens::Screen;
    fn run(page: &mut TranslatePage, t: &Theme, r: Rect, f: impl FnOnce(&mut TranslatePage, &mut EventCx)) {
        with_cx(t, r, &mut false, |cx| f(page, cx));
    }
    fn finish(page: &mut TranslatePage, t: &Theme, r: Rect) {
        for _ in 0..1000 {
            run(page, t, r, |p, cx| p.on_background(cx));
            if !page.busy() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("writer did not acknowledge");
    }
    #[test]
    fn provider_and_key_transactions_preserve_retention_and_sensitive_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let t = super::super::shell::theme(&Theme::for_dpi(300), Rect::new(0, 0, 1072, 1448));
        let r = Rect::new(0, 0, 1072, 1448);
        let mut p = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
        assert_eq!(store.settings().translate_provider, TranslateProvider::Google);
        assert!(!p.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "deepl_key"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(1), cx);
        });
        finish(&mut p, &t, r);
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-old:fx".into()), cx);
            p.save_key(cx);
        });
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(0), cx);
        });
        finish(&mut p, &t, r);
        assert!(p.sections().iter().flat_map(|s| &s.rows).any(|r| r.id == "remove_key"));
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("provider", RowEvent::Choose(1), cx);
        });
        finish(&mut p, &t, r);
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
        });
        assert!(p.panel.field.value().is_empty());
        run(&mut p, &t, r, |p, cx| p.apply_input(&TextInput::Insert("synthetic-new".into()), cx));
        assert_eq!(p.panel.field.state().value, "");
        #[cfg(feature = "desktop")]
        assert!(!p.capture_state().to_string().contains("synthetic"));
        p.on_sleep();
        assert!(!p.panel.open);
        assert!(p.panel.field.value().is_empty());
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-discard".into()), cx);
            let at = crate::geom::Point::new(1, 1);
            p.overlay_gesture(&Gesture::Down(at), cx);
            p.overlay_gesture(&Gesture::Tap(at), cx);
        });
        assert!(!p.panel.open && p.panel.field.value().is_empty());
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("remove_key", RowEvent::Tap, cx);
        });
        p.removal = None;
        assert!(store.settings().deepl_api_key.is_some());
        run(&mut p, &t, r, |p, cx| p.commit(p.store.settings_saves(), true, |s| s.deepl_api_key = None, cx));
        finish(&mut p, &t, r);
        assert!(store.settings().deepl_api_key.is_none());
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
    }
    #[test]
    fn failed_and_stale_replacement_retain_committed_key_and_provider() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.update_settings(|s| s.deepl_api_key = Some("synthetic-old:fx".into())).unwrap();
        let t = Theme::for_dpi(300);
        let r = Rect::new(0, 0, 1072, 1448);
        let mut p = TranslatePage::new(&t, r, store.clone(), Waker::new(|| {}));
        run(&mut p, &t, r, |p, cx| {
            p.on_row("deepl_key", RowEvent::Tap, cx);
            p.apply_input(&TextInput::Insert("synthetic-new".into()), cx);
        });
        store.update_settings(|s| s.check_updates = false).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        assert_eq!(store.settings().translate_provider, TranslateProvider::Google);
        assert!(p.panel.open);
        p.draft_revision = store.settings_saves();
        std::fs::create_dir(store.root().join("settings.json.tmp")).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(Store::at(store.root()).settings().deepl_api_key.as_deref(), Some("synthetic-old:fx"));
        assert!(p.panel.open);
        assert!(!p.panel.field.value().is_empty());
        std::fs::remove_dir(store.root().join("settings.json.tmp")).unwrap();
        run(&mut p, &t, r, |p, cx| p.save_key(cx));
        finish(&mut p, &t, r);
        assert_eq!(store.settings().deepl_api_key.as_deref(), Some("synthetic-new"));
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        let mut hosted = SettingsPage::new(&t, r, store.clone(), p);
        assert!(!hosted.busy());
        settle(&mut hosted, &t, r);
    }
}
