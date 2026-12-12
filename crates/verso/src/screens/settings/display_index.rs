//! Settings shell routes to the existing display owners; detail adoption is I4.8.B.
use super::model::{Page, Row, RowEvent, RowId, Section};
use super::{Env, PageId};
use crate::screens::{Action, EventCx};
pub(super) struct DisplayIndex {
    env: Env,
}
impl DisplayIndex {
    pub fn new(env: Env) -> Self {
        Self { env }
    }
}
impl Page for DisplayIndex {
    fn id(&self) -> PageId {
        PageId::Display
    }
    fn sections(&self) -> Vec<Section> {
        let store = &self.env.store;
        vec![
            Section::labelled(
                "Interface",
                vec![
                    super::interface::link(store, "ui_font", PageId::InterfaceFont),
                    Row::link("keyboard", "Keyboard layouts").opens(PageId::KeyboardLayouts),
                    Row::link("top_drawer", "Top Drawer").opens(PageId::TopDrawer),
                ],
            ),
            Section::labelled(
                "Screen & sleep",
                vec![
                    Row::link("dark_mode", "Dark mode").value(PageId::DarkMode.summary(store)).opens(PageId::DarkMode),
                    Row::link("orientation", "Orientation").opens(PageId::ScreenControls),
                    Row::link("flash", "Screen refresh").opens(PageId::ScreenControls),
                    Row::link("sleep", "Sleep screen").opens(PageId::SleepScreen),
                ],
            ),
        ]
    }
    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if event != RowEvent::Tap {
            return Action::None;
        }
        let page = match id {
            "ui_font" => PageId::InterfaceFont,
            "keyboard" => PageId::KeyboardLayouts,
            "top_drawer" => PageId::TopDrawer,
            "dark_mode" => PageId::DarkMode,
            "orientation" | "flash" => PageId::ScreenControls,
            "sleep" => PageId::SleepScreen,
            _ => return Action::None,
        };
        Action::Push(page.open_marked(
            cx.theme,
            cx.screen,
            &self.env,
            matches!(id, "orientation" | "flash").then_some(id),
        ))
    }
}
