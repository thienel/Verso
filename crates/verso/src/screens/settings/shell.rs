//! Frozen Settings composition, scoped to the Settings shell and Reading pages.
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, Weight};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{IconButton, TopBar};

pub(in crate::screens) fn theme(base: &Theme, screen: Rect) -> Theme {
    let mut t = base.with_reference(ReferenceViewport::new(screen));
    t.top_bar = t.px(44.);
    t.row = t.px(44.);
    t.row2 = t.px(44.);
    t.body = t.text(TypeRole::Body).size(t.px_f32(13.));
    t.button = t.body;
    t.small = t.text(TypeRole::Secondary).size(t.px_f32(12.));
    t.caption = t.small;
    t.title = t.text(TypeRole::ScreenTitle).size(t.px_f32(20.));
    t.section = t.body.weight(Weight::SemiBold);
    t
}

pub(in crate::screens) struct Header {
    top: TopBar,
    navigation: IconButton,
}
impl Header {
    pub fn new(title: &str, root: bool, screen: Rect, t: &Theme) -> Self {
        let mut top = TopBar::new(title, false);
        top.border = false;
        top.trailing = t.px(44.);
        top.place(screen, t);
        let mut navigation = IconButton::new(if root { Icon::Close } else { Icon::ArrowLeft });
        navigation.place(Rect::new(screen.right() - t.px(50.), screen.y, t.px(44.), t.px(44.)));
        Self { top, navigation }
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        self.top.draw(cx);
        let r = self.top.rect();
        cx.hline(r.bottom(), r.x, r.right(), cx.theme.hairline, crate::ui::theme::DIVIDER);
        self.navigation.draw(cx);
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        self.navigation.on_gesture(g)
    }
    pub fn is_pressed(&self) -> bool {
        self.navigation.is_pressed()
    }
}

pub(in crate::screens) fn heading(label: &str, r: Rect, cx: &mut DrawCx) {
    let t = cx.theme;
    cx.line(label, t.section.gray(0x1f), Rect { y: r.bottom() - t.px(20.), h: t.px(16.), ..r }, HAlign::Left);
}

pub(in crate::screens) fn mark(r: Rect, cx: &mut DrawCx) {
    cx.fill(r, crate::ui::theme::FILL);
}

#[cfg(feature = "desktop")]
pub(in crate::screens) fn rect_json(r: Rect) -> serde_json::Value {
    serde_json::json!({"x":r.x,"y":r.y,"w":r.w,"h":r.h})
}

/// Intrinsic outlined action with a 38px visual inside its independent 44px target.
pub(in crate::screens) fn place_action(
    button: &mut crate::ui::widgets::Button,
    x: i32,
    y: i32,
    t: &Theme,
    text: &mut crate::gfx::TextRenderer,
) -> i32 {
    let width = (text.width(&button.label, t.body.weight(Weight::SemiBold)).ceil() as i32 + t.px(26.)).max(t.px(44.));
    button.place_with_hit(Rect::new(x, y + t.px(3.), width, t.px(38.)), Rect::new(x, y, width, t.px(44.)));
    width
}

/// Shared search presentation only; hosts retain filtering, request and keyboard ownership.
pub(in crate::screens) fn place_search(
    field: &mut crate::ui::widgets::TextField,
    clear: &mut IconButton,
    s: Rect,
    t: &Theme,
) {
    field.place(Rect::new(s.x + t.px(43.), s.y + t.px(44.), s.w - t.px(93.), t.px(44.)));
    clear.place(Rect::new(s.right() - t.px(50.), s.y + t.px(44.), t.px(44.), t.px(44.)));
}
pub(in crate::screens) fn draw_search(
    field: &crate::ui::widgets::TextField,
    clear: &IconButton,
    s: Rect,
    cx: &mut DrawCx,
) {
    let t = cx.theme;
    field.draw_plain(cx);
    if !field.value().is_empty() {
        clear.draw(cx);
    }
    cx.icon(
        Icon::Search,
        Rect::new(s.x + t.px(16.), s.y + t.px(44.), t.px(17.), t.px(44.)),
        t.px(17.),
        crate::ui::theme::INK2,
    );
    cx.hline(s.y + t.px(88.), s.x + t.px(16.), s.right() - t.px(16.), t.hairline, crate::ui::theme::INK2);
}

pub(super) struct Picker {
    pub id: super::model::RowId,
    pub title: String,
    sheet: crate::ui::widgets::Sheet,
    rows: Vec<crate::ui::widgets::Button>,
    selected: Option<usize>,
    note: Option<String>,
    variants: Vec<String>,
    screen: Rect,
    fit_preview: bool,
}
impl Picker {
    pub fn new(row: &super::model::Row, screen: Rect, t: &Theme) -> Self {
        let super::model::Kind::Picker { options, selected } = &row.kind else { unreachable!("picker row") };
        let names: Vec<_> = options.iter().map(|o| o.name).collect();
        let selected = *selected;
        let id = row.id;
        let title = row.label.clone();
        let note = row.note.clone();
        let variants = row.variants.clone();
        let heading = if id == "lookup_position" { 44. } else { 51. };
        let height = t.px(heading + names.len() as f32 * 44. + 12.);
        let sheet = crate::ui::widgets::Sheet::docked(height, screen, ReferenceViewport::new(screen), true)
            .expect("simple Settings picker fits");
        let r = sheet.rect();
        let rows = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let mut b = crate::ui::widgets::Button::control(*name, crate::ui::widgets::ButtonKind::Text);
                b.place(
                    Rect::new(r.x + t.px(16.), r.y + t.px(heading) + i as i32 * t.px(44.), r.w - t.px(32.), t.px(44.)),
                    t,
                );
                b
            })
            .collect();
        Self { id, title, sheet, rows, selected, note, variants, screen, fit_preview: false }
    }
    pub fn with_fit_preview(mut self, fit: bool) -> Self {
        self.fit_preview = fit;
        self
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let row_h = if self.fit_preview { 80. } else { 44. };
        let heading = if self.id == "lookup_position" { 44. } else { 51. };
        let note = self.selected.and_then(|i| self.variants.get(i)).or(self.note.as_ref());
        let width = if self.screen.w > self.screen.h { t.px(288.) } else { self.screen.w };
        let help = note
            .map_or(0, |n| cx.text.measure(n, t.small, Some((width - t.px(32.)) as f32)).1.ceil() as i32 + t.px(12.));
        let height = t.px(heading + self.rows.len() as f32 * row_h + 12.) + help;
        if let Some(sheet) =
            crate::ui::widgets::Sheet::docked(height, self.screen, ReferenceViewport::new(self.screen), true)
            && sheet.rect() != self.sheet.rect()
        {
            self.sheet = sheet;
        }
        let r = self.sheet.rect();
        for (i, b) in self.rows.iter_mut().enumerate() {
            b.place(
                Rect::new(r.x + t.px(16.), r.y + t.px(heading) + i as i32 * t.px(row_h), r.w - t.px(32.), t.px(row_h)),
                t,
            );
        }
        self.sheet.draw(cx);
        cx.line(
            &self.title,
            if self.id == "lookup_position" { t.title.size(t.px_f32(17.)) } else { t.body.weight(Weight::SemiBold) },
            Rect::new(r.x + t.px(16.), r.y + t.px(12.), r.w - t.px(32.), t.px(23.)),
            HAlign::Left,
        );
        for (i, b) in self.rows.iter().enumerate() {
            if self.selected == Some(i) {
                cx.fill(b.rect(), crate::ui::theme::FILL);
            }
            if self.fit_preview {
                let at = b.rect();
                let left = Rect::new(at.x + t.px(8.), at.y + t.px(16.), at.w - t.px(80.), t.px(23.));
                cx.line(
                    &b.label,
                    t.body.weight(if self.selected == Some(i) { Weight::SemiBold } else { Weight::Regular }),
                    left,
                    HAlign::Left,
                );
                cx.line(
                    if i == 0 { "Whole image" } else { "Centered crop" },
                    t.small.gray(crate::ui::theme::INK2),
                    Rect { y: left.bottom(), ..left },
                    HAlign::Left,
                );
                super::sleep::draw_fit_preview(
                    cx,
                    Rect::new(at.right() - t.px(56.), at.y + t.px(10.), t.px(48.), t.px(60.)),
                    i == 1,
                );
                cx.hline(at.bottom(), at.x, at.right(), t.hairline, crate::ui::theme::RULE);
            } else if self.id == "lookup_position" {
                if b.is_pressed() {
                    cx.fill(b.rect(), crate::ui::theme::FILL);
                }
                cx.line(
                    &b.label,
                    t.body.weight(if self.selected == Some(i) { Weight::SemiBold } else { Weight::Regular }),
                    b.rect(),
                    HAlign::Left,
                );
            } else {
                b.draw(cx);
            }
        }
        if let Some(note) = note {
            cx.paragraph(
                note,
                t.small.gray(crate::ui::theme::INK2),
                Rect::new(
                    r.x + t.px(16.),
                    r.y + t.px(heading + self.rows.len() as f32 * row_h + 6.),
                    r.w - t.px(32.),
                    help,
                ),
                HAlign::Left,
            );
        }
    }
    pub fn gesture(&mut self, g: &Gesture) -> Option<Option<usize>> {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return Some(None),
            PanelGesture::Consumed => return None,
            PanelGesture::Content => {}
        }
        for (i, b) in self.rows.iter_mut().enumerate() {
            if b.on_gesture(g) {
                return Some(Some(i));
            }
        }
        None
    }
    #[cfg(feature = "desktop")]
    pub fn capture(&self) -> serde_json::Value {
        serde_json::json!({"title":self.title,"panel":rect_json(self.sheet.rect()),"options":self.rows.iter().map(|b|serde_json::json!({"label":b.label,"rect":rect_json(b.rect())})).collect::<Vec<_>>()})
    }
}
