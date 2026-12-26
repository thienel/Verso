//! Shared navigation for full-screen tools. Back belongs to the parent, Close to the entry screen.
use super::Action;
use crate::geom::Rect;
use crate::gfx::Icon;
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{IconButton, TopBar};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Navigation {
    Back,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    SearchableRoot,
    Child,
    NativeChild,
}

pub(super) struct Header {
    top: TopBar,
    close: IconButton,
    kind: Kind,
}
impl Header {
    /// The root owns search handling. Keep its slot and the title reservation together.
    pub fn searchable_root(title: &str, screen: Rect, t: &Theme) -> (Self, IconButton) {
        let header = Self::new(title, Kind::SearchableRoot, screen, t);
        let mut search = IconButton::new(Icon::Search);
        let x = screen.right() - header.top.trailing;
        let close = header.close.rect();
        search.place(Rect { x, w: close.w.min(close.x - x), ..close });
        (header, search)
    }
    pub fn child(title: &str, screen: Rect, t: &Theme) -> Self {
        Self::new(title, Kind::Child, screen, t)
    }
    fn new(title: &str, kind: Kind, screen: Rect, t: &Theme) -> Self {
        let mut top = TopBar::new(title, kind != Kind::SearchableRoot);
        top.border = false;
        let mut close = IconButton::new(Icon::Close);
        if kind == Kind::NativeChild {
            top.place(screen.split_right(t.target).1, t);
            close.place(Rect::new(screen.right() - t.target, screen.y, t.target, t.top_bar));
        } else {
            let target = t.control_target();
            let trailing = |slots: f32| t.px(6. + slots * Theme::REFERENCE_TARGET);
            top.trailing = trailing(if kind == Kind::SearchableRoot { 2. } else { 1. });
            top.place(screen, t);
            close.place(Rect::new(screen.right() - trailing(1.), screen.y, target, target));
        }
        Self { top, close, kind }
    }
    pub fn show_battery(mut self, show: bool) -> Self {
        self.top.show_battery = show;
        self
    }
    /// Keep the battery and native row metrics on older Settings pages.
    pub fn with_battery(title: &str, screen: Rect, t: &Theme) -> Self {
        Self::native(title, screen, t, true)
    }
    pub fn native(title: &str, screen: Rect, t: &Theme, battery: bool) -> Self {
        Self::new(title, Kind::NativeChild, screen, t).show_battery(battery)
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.top.draw_fitted(cx, cx.theme.px_f32(16.));
        let r = self.top.rect();
        if self.kind == Kind::NativeChild {
            cx.hline(r.bottom(), r.x, self.close.rect().right(), cx.theme.border, crate::ui::theme::INK);
        } else {
            cx.hline(r.bottom(), r.x, r.right(), cx.theme.hairline, crate::ui::theme::DIVIDER);
        }
        self.close.draw(cx);
    }
    pub fn navigation(&mut self, g: &Gesture) -> Option<Navigation> {
        if self.top.on_gesture(g) {
            Some(Navigation::Back)
        } else if self.close.on_gesture(g) {
            Some(Navigation::Close)
        } else {
            None
        }
    }
    /// Stack-backed destinations. In-place tools consume navigation() directly.
    pub fn on_gesture(&mut self, g: &Gesture) -> Option<Action> {
        self.navigation(g).map(|nav| match nav {
            Navigation::Close if self.kind != Kind::SearchableRoot => Action::CloseSettings,
            _ => Action::Pop,
        })
    }
    pub fn rect(&self) -> Rect {
        self.top.rect()
    }
    pub fn is_pressed(&self) -> bool {
        self.top.is_pressed() || self.close.is_pressed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::settings::shell;
    use crate::ui::fit::{check_targets, touch_screens};

    #[test]
    fn settings_header_keeps_search_and_close_clear_of_title_and_content() {
        for (w, h, dpi) in touch_screens() {
            let screen = Rect::new(13, 17, w, h);
            let t = shell::theme(&Theme::for_dpi(dpi), screen);
            let (mut root, search) = Header::searchable_root("Settings", screen, &t);
            let child = Header::child("Reading", screen, &t);
            let close = root.close.rect();
            let content = shell::content(screen, &t);
            check_targets(&t, root.rect(), &[search.rect(), close]);
            assert_eq!(root.rect().right() - root.top.trailing, search.rect().x);
            assert_eq!(child.rect().right() - child.top.trailing, close.x);
            assert_eq!(child.close.rect(), close);
            assert_eq!(content.y, root.rect().bottom());
            assert_eq!(content.bottom(), screen.bottom());
            assert_eq!(content.x - screen.x, t.margin);
            assert!((screen.right() - content.right() - t.margin).abs() <= 1);

            root.on_gesture(&Gesture::Down(close.center()));
            assert!(matches!(root.on_gesture(&Gesture::Tap(close.center())), Some(Action::Pop)));
        }
    }
}
