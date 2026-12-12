//! Existing System & support app behavior route. Reading owns advanced typography;
//! this retained native page owns exit confirmation and conditional Developer access.
use crate::screens::developer::DeveloperScreen;
use crate::screens::{Action, EventCx};
use crate::store::{Settings, Store};

use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{PageId, join, save};

pub(super) fn summary(s: &Settings) -> String {
    join(&[s.confirm_exit.then(|| "exit confirmation".into()), s.developer.then(|| "developer mode".into())])
}

pub(super) struct AdvancedPage {
    store: Store,
}

impl AdvancedPage {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}

impl Page for AdvancedPage {
    fn id(&self) -> PageId {
        PageId::Advanced
    }

    fn sections(&self) -> Vec<Section> {
        let s = self.store.settings();
        let mut sections = vec![Section::new(vec![
            Row::switch("confirm_exit", "Confirm before exiting Verso", s.confirm_exit)
                .note("Ask before closing Verso, and whether to stop SSH if it’s running.")
                .keywords(&["quit", "close", "ssh"]),
        ])];
        if s.developer {
            sections.push(Section::new(vec![Row::link("developer", "Developer").keywords(&["debug"])]));
        }
        sections
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        let store = &self.store;
        match (id, event) {
            ("confirm_exit", RowEvent::Switch(on)) => {
                save(store, cx, "exit confirmation", |s| s.confirm_exit = on);
            }
            ("developer", RowEvent::Tap) => return Action::Push(Box::new(DeveloperScreen::new(cx.theme, cx.screen))),
            _ => {}
        }
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::super::SettingsPage;
    use super::super::screen::tests::{draw, tap};
    use super::*;
    use crate::geom::Rect;
    use crate::ui::theme::Theme;

    #[test]
    fn confirm_exit_saves_from_advanced() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let (t, screen) = (Theme::for_dpi(300), Rect::new(0, 0, 1272, 1696));
        let mut page = SettingsPage::new(&t, screen, store.clone(), AdvancedPage::new(store.clone()));
        draw(&mut page, &t, screen);
        let confirm = page.control("confirm_exit");
        tap(&mut page, &t, screen, confirm);
        assert!(store.settings().confirm_exit);
    }
}
