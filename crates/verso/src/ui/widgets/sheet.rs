//! A panel that comes up from the bottom of the screen (or comes down from
//! the top, or, in landscape, stands at one side) with a title and a close
//! button. What's on it belongs to the screen that opened it; the screen
//! passes touches to the sheet first while it's open. A headerless panel
//! keeps only the shell (border, corners, tap-outside closing) for screens
//! that draw their own header, like Lookup.

use crate::geom::{Point, Rect};
use crate::gfx::{Family, TextRenderer, Weight};
use crate::gfx::{HAlign, Icon};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, PAPER, RULE, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::button::{Button, ButtonKind, IconButton};

/// Navigation is a property of the shell, never of its feature state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelHeader {
    None,
    Root,
    Child,
}

/// Route one gesture to exactly one owner. `Dismiss` is an intent: the host
/// decides whether it returns to a parent, cancels a draft or finalizes live work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelGesture {
    Content,
    Consumed,
    Dismiss,
}

pub struct Sheet {
    pub title: String,
    /// The visible panel.
    rect: Rect,
    screen: Rect,
    /// None for a headerless panel.
    close: Option<IconButton>,
    back: Option<Button>,
    /// A touch started outside the sheet.
    outside: bool,
    reference: Option<PanelHeader>,
    dismissible: bool,
    navigation_touch: bool,
    active: bool,
}

impl Sheet {
    /// A feature-owned retained report acknowledges through its own labelled control.
    pub fn explicit_acknowledgement(mut self) -> Self {
        self.close = None;
        self.dismissible = false;
        self
    }

    /// A sheet `height` pixels tall at the bottom of `screen`.
    pub fn open(title: impl Into<String>, height: i32, screen: Rect, theme: &Theme) -> Self {
        Self::at(title, screen.split_bottom(height).0, screen, theme)
    }

    /// A sheet `height` pixels tall at the top of `screen`, flush with its
    /// top, left and right edges: like a bottom sheet turned over, its border
    /// shows only along the free bottom edge. For content that must leave
    /// something in the lower half visible.
    pub fn top(title: impl Into<String>, height: i32, screen: Rect, theme: &Theme) -> Self {
        Self::at(title, screen.split_top(height).0, screen, theme)
    }

    /// A full-height panel `width` pixels wide at the left or right edge of
    /// `screen`, for landscape, where a bottom sheet would be too short.
    pub fn side(title: impl Into<String>, width: i32, right: bool, screen: Rect, theme: &Theme) -> Self {
        let rect = if right { screen.split_right(width).0 } else { screen.split_left(width).0 };
        Self::at(title, rect, screen, theme)
    }

    /// Only the shell at `rect`: no title row and no ×. The screen draws its
    /// own header inside `content()` and closes it itself; the sheet still
    /// closes on a tap outside it.
    pub fn panel(rect: Rect, screen: Rect) -> Self {
        Self {
            title: String::new(),
            rect,
            screen,
            close: None,
            back: None,
            outside: false,
            reference: None,
            dismissible: true,
            navigation_touch: false,
            active: false,
        }
    }

    /// Explicit canonical contextual placement (for example the full-width
    /// folder editor above a landscape keyboard). Never coerces a failed fit.
    pub fn contextual(rect: Rect, screen: Rect, dismissible: bool) -> Option<Self> {
        if rect.is_empty()
            || rect.x < screen.x
            || rect.y < screen.y
            || rect.right() > screen.right()
            || rect.bottom() > screen.bottom()
        {
            return None;
        }
        let mut sheet = Self::panel(rect, screen);
        sheet.reference = Some(PanelHeader::None);
        sheet.dismissible = dismissible;
        Some(sheet)
    }

    fn at(title: impl Into<String>, rect: Rect, screen: Rect, theme: &Theme) -> Self {
        let mut close = IconButton::new(Icon::Close);
        close.place_at(Point::new(rect.right() - theme.margin - theme.mm(2.0), rect.y + theme.mm(6.5)), theme);
        Self {
            title: title.into(),
            rect,
            screen,
            close: Some(close),
            back: None,
            outside: false,
            reference: None,
            dismissible: true,
            navigation_touch: false,
            active: false,
        }
    }

    /// Frozen docked shell: portrait height is measured by the owner; landscape
    /// keeps the canonical 288 px right host. No generic navigation controls.
    /// Refuse overflow rather than shrinking content or changing composition.
    pub fn docked(height: i32, screen: Rect, viewport: ReferenceViewport, dismissible: bool) -> Option<Self> {
        if height <= 0 || height > screen.h {
            return None;
        }
        let rect = if viewport.logical_width == 480 {
            screen.split_right(viewport.rect(0.0, 0.0, 288.0, 0.0).w).0
        } else {
            screen.split_bottom(height).0
        };
        let mut sheet = Self::panel(rect, screen);
        sheet.reference = Some(PanelHeader::None);
        sheet.dismissible = dismissible;
        Some(sheet)
    }

    /// Fullscreen tools have exactly one top-right navigation action. A child
    /// emits the same return intent while the host retains the parent's state.
    pub fn fullscreen(
        title: impl Into<String>,
        child: bool,
        screen: Rect,
        theme: &Theme,
        text: &mut TextRenderer,
    ) -> Option<Self> {
        let mut sheet = Self::panel(screen, screen);
        sheet.title = title.into();
        sheet.reference = Some(if child { PanelHeader::Child } else { PanelHeader::Root });
        if child {
            let mut back = Button::control("Back", ButtonKind::Text).with_leading_icon(Icon::ArrowLeft);
            let width = text.width("Back", theme.text(TypeRole::Body)).ceil() as i32 + theme.px(44.0);
            let hit = Rect::new(screen.right() - theme.px(8.0) - width, screen.y, width, theme.px(44.0));
            back.place_with_hit(hit, hit);
            sheet.back = Some(back);
        } else {
            let mut close = IconButton::control(Icon::Close);
            close.size = Some(theme.px(16.0));
            close.place(Rect::new(screen.right() - theme.px(46.0), screen.y, theme.px(44.0), theme.px(44.0)));
            sheet.close = Some(close);
        }
        let title = sheet.title_rect(theme)?;
        if text.width(&sheet.title, Self::header_style(theme)) > title.w as f32 {
            return None;
        }
        Some(sheet)
    }

    /// Approved compact landscape header for fullscreen Page Layout children.
    pub fn compact_header(mut self, theme: &Theme) -> Self {
        if let Some(close) = &mut self.close {
            close.place(Rect { h: theme.px(36.), ..close.rect() });
        }
        if let Some(back) = &mut self.back {
            let r = Rect { h: theme.px(36.), ..back.rect() };
            back.place_with_hit(r, r);
        }
        self
    }

    fn header_style(theme: &Theme) -> crate::gfx::TextStyle {
        theme
            .text(TypeRole::Heading)
            .family(Family::Serif)
            .weight(Weight::SemiBold)
            .size(theme.px_f32(20.0))
            .tracking(-0.015)
    }

    /// Owners route keyboard first, then this shell, then content only for
    /// `Content`. Outside gestures stay owned until lift, including Cancel.
    /// A tap must start and end outside; swipes and cancellation never dismiss.
    pub fn route(&mut self, g: &Gesture) -> PanelGesture {
        if let Gesture::Down(p) = *g {
            self.active = true;
            self.outside = !self.rect.contains(p);
            self.navigation_touch = self.close.as_ref().is_some_and(|c| c.rect().contains(p))
                || self.back.as_ref().is_some_and(|b| b.rect().contains(p));
        }
        if !self.active {
            return PanelGesture::Consumed;
        }
        let result = if self.outside {
            if self.dismissible && matches!(g, Gesture::Tap(p) if !self.rect.contains(*p)) {
                PanelGesture::Dismiss
            } else {
                PanelGesture::Consumed
            }
        } else if self.navigation_touch {
            if self.close.as_mut().is_some_and(|c| c.on_gesture(g))
                || self.back.as_mut().is_some_and(|b| b.on_gesture(g))
            {
                PanelGesture::Dismiss
            } else {
                PanelGesture::Consumed
            }
        } else {
            PanelGesture::Content
        };
        if g.ends_touch() {
            self.active = false;
        }
        result
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn is_pressed(&self) -> bool {
        self.close.as_ref().is_some_and(IconButton::is_pressed) || self.back.as_ref().is_some_and(Button::is_pressed)
    }

    /// Where the sheet's contents go: below the title row, if there is one.
    pub fn content(&self, theme: &Theme) -> Rect {
        let header = if self.close.is_some() || self.back.is_some() {
            if self.reference.is_some() { theme.px(44.0) } else { theme.mm(13.0) }
        } else {
            0
        };
        self.rect.split_top(header).1.inset_xy(theme.margin, 0)
    }

    /// The title's one line, left of the ×; None for a headerless panel.
    pub fn title_rect(&self, theme: &Theme) -> Option<Rect> {
        let nav = self.close.as_ref().map(IconButton::rect).or_else(|| self.back.as_ref().map(Button::rect))?;
        Some(Rect::new(
            self.rect.x + theme.margin,
            self.rect.y,
            nav.x - self.rect.x - theme.margin - if self.reference.is_some() { theme.px(12.0) } else { 0 },
            if self.reference.is_some() { nav.h } else { theme.mm(13.0) },
        ))
    }

    /// True when the sheet should close: × tapped, or a tap outside the sheet.
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        if self.reference.is_some() {
            return self.route(g) == PanelGesture::Dismiss;
        }
        if !self.dismissible {
            return false;
        }
        if let Gesture::Down(p) = *g {
            self.outside = !self.rect.contains(p);
        }
        if self.outside {
            return matches!(g, Gesture::Tap(_));
        }
        self.close.as_mut().is_some_and(|close| close.on_gesture(g))
    }

    /// Structural free-edge pixels belong to the shell. Call after children on
    /// every scene draw, including frames resulting in a partial display update.
    /// Drawing last also protects the edge from pressed row backgrounds.
    pub fn draw_border(&self, cx: &mut DrawCx) {
        if self.reference.is_some() {
            if self.rect.y > self.screen.y {
                cx.fill(Rect { h: cx.theme.hairline, ..self.rect }, INK);
            } else if self.rect.x > self.screen.x {
                cx.fill(Rect { w: cx.theme.hairline, ..self.rect }, INK);
            }
        }
    }

    /// Internal rules stop inside the structural border, even at intersections.
    pub fn divider(&self, cx: &mut DrawCx, rect: Rect, gray: u8) {
        let mut interior = self.rect;
        if self.reference.is_some() {
            if interior.y > self.screen.y {
                interior.y += cx.theme.hairline;
                interior.h -= cx.theme.hairline;
            } else if interior.x > self.screen.x {
                interior.x += cx.theme.hairline;
                interior.w -= cx.theme.hairline;
            }
        }
        if let Some(rect) = rect.intersect(&interior) {
            cx.fill(rect, gray);
        }
    }

    pub fn draw(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        if self.reference.is_some() {
            cx.fill(self.rect, PAPER);
            if self.rect.y > self.screen.y {
                cx.fill(Rect { h: t.hairline, ..self.rect }, INK);
            } else if self.rect.x > self.screen.x {
                cx.fill(Rect { w: t.hairline, ..self.rect }, INK);
            }
            if let Some(title) = self.title_rect(t) {
                cx.line(
                    &self.title,
                    Self::header_style(t).size(t.px_f32(if title.h == t.px(36.) { 18. } else { 20. })),
                    title,
                    HAlign::Left,
                );
                if let Some(close) = &self.close {
                    close.draw(cx);
                }
                if let Some(back) = &self.back {
                    back.draw_with_role(cx, TypeRole::Body);
                }
                self.divider(cx, Rect::new(self.rect.x, title.bottom() - t.hairline, self.rect.w, t.hairline), RULE);
                self.draw_border(cx);
            }
            return;
        }
        // Extend past the screen edges the panel touches, so only its free
        // corners are rounded (the top ones, for a bottom sheet).
        let r = self.rect;
        let extra = t.radius_sheet as i32 * 2;
        let grow = |touches: bool| if touches { extra } else { 0 };
        let (left, top) = (grow(r.x <= self.screen.x), grow(r.y <= self.screen.y));
        let (right, bottom) = (grow(r.right() >= self.screen.right()), grow(r.bottom() >= self.screen.bottom()));
        let panel = Rect::new(r.x - left, r.y - top, r.w + left + right, r.h + top + bottom);
        cx.canvas.fill_rounded_rect(panel, t.radius_sheet, PAPER);
        cx.canvas.stroke_rounded_rect(panel, t.radius_sheet, t.border as f32, INK);
        if let (Some(close), Some(title)) = (&self.close, self.title_rect(t)) {
            cx.line(&self.title, t.heading, title, HAlign::Left);
            close.draw(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};

    const SCREEN: Rect = Rect::new(0, 0, 1272, 1696);

    fn draw(sheet: &Sheet, theme: &Theme) -> Canvas {
        let (mut canvas, mut text, mut icons) = (Canvas::new(1272, 1696), TextRenderer::new(), IconRenderer::default());
        canvas.fill(0x80);
        sheet.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, theme, &mut Vec::new()));
        canvas
    }

    #[test]
    fn closes_on_x_or_tap_above() {
        let theme = Theme::for_dpi(300);
        let mut s = Sheet::open("Text", 800, SCREEN, &theme);
        assert_eq!(s.rect(), Rect::new(0, 896, 1272, 800));
        let above = Point::new(600, 300);
        s.on_gesture(&Gesture::Down(above));
        assert!(s.on_gesture(&Gesture::Tap(above)));
        let x = s.close.as_ref().unwrap().rect().center();
        s.on_gesture(&Gesture::Down(x));
        assert!(s.on_gesture(&Gesture::Tap(x)));
        let inside = Point::new(600, 1400);
        s.on_gesture(&Gesture::Down(inside));
        assert!(!s.on_gesture(&Gesture::Tap(inside)));
        assert!(s.content(&theme).y > s.rect().y);
    }

    #[test]
    fn top_sheet_is_flush_with_the_top_and_borders_only_its_bottom_edge() {
        let theme = Theme::for_dpi(300);
        let mut s = Sheet::top("Dictionary", 780, SCREEN, &theme);
        assert_eq!(s.rect(), Rect::new(0, 0, 1272, 780));
        let x = s.close.as_ref().unwrap().rect();
        assert!(s.rect().contains(x.center()) && x.y < theme.mm(13.0));
        s.on_gesture(&Gesture::Down(x.center()));
        assert!(s.on_gesture(&Gesture::Tap(x.center())));
        let below = Point::new(600, 1200);
        s.on_gesture(&Gesture::Down(below));
        assert!(s.on_gesture(&Gesture::Tap(below)));
        let inside = Point::new(600, 500);
        s.on_gesture(&Gesture::Down(inside));
        assert!(!s.on_gesture(&Gesture::Tap(inside)));
        let content = s.content(&theme);
        assert_eq!((content.y, content.bottom()), (theme.mm(13.0), 780));

        let canvas = draw(&s, &theme);
        let at = |x: i32, y: i32| canvas.gray_data()[(y * 1272 + x) as usize];
        // The border and corners at the screen edges run off the screen, so
        // only the free bottom edge has a border, right across.
        assert_eq!((at(0, 0), at(636, 0), at(1271, 0)), (PAPER, PAPER, PAPER));
        assert_eq!((at(0, 400), at(1271, 400)), (PAPER, PAPER));
        assert_eq!((at(0, 778), at(636, 778), at(1271, 778)), (INK, INK, INK));
        assert_eq!(at(636, 780), 0x80, "nothing drawn below the sheet");
    }

    #[test]
    fn headerless_panel_keeps_the_shell_and_tap_outside_closing() {
        let theme = Theme::for_dpi(300);
        let rect = Rect::new(0, 916, 1272, 780);
        let mut s = Sheet::panel(rect, SCREEN);
        assert_eq!(s.rect(), rect);
        assert_eq!(s.content(&theme), rect.inset_xy(theme.margin, 0));
        let outside = Point::new(600, 300);
        s.on_gesture(&Gesture::Down(outside));
        assert!(s.on_gesture(&Gesture::Tap(outside)));
        // No ×: touches anywhere inside, even its usual place, stay with the screen.
        for p in [Point::new(1272 - theme.margin - theme.mm(2.0), 916 + theme.mm(6.5)), Point::new(600, 1400)] {
            s.on_gesture(&Gesture::Down(p));
            assert!(!s.on_gesture(&Gesture::Tap(p)));
        }
        let canvas = draw(&s, &theme);
        let at = |x: i32, y: i32| canvas.gray_data()[(y * 1272 + x) as usize];
        assert_eq!(at(636, 915), 0x80, "nothing drawn above the panel");
        assert_eq!((at(0, 917), at(636, 917), at(1271, 917)), (INK, INK, INK), "top border");
        assert_eq!((at(0, 1300), at(636, 1695)), (PAPER, PAPER), "no border at the screen edges");
        // Nothing but paper inside: no title and no × are drawn.
        let inner = rect.inset(theme.border + 2);
        let inner = Rect::new(inner.x + theme.mm(3.0), inner.y, inner.w - 2 * theme.mm(3.0), theme.mm(13.0));
        for y in inner.y..inner.bottom() {
            for x in inner.x..inner.right() {
                assert_eq!(at(x, y), PAPER);
            }
        }
    }
}

#[cfg(test)]
mod panel_contract_tests {
    use super::*;
    #[test]
    fn adopted_shells_have_one_navigation_action_and_consume_outside_sequences() {
        let screen = Rect::new(0, 0, 600, 800);
        let v = ReferenceViewport::new(screen);
        let t = Theme::for_dpi(167).with_reference(v);
        let mut text = TextRenderer::new();
        for child in [false, true] {
            let mut s = Sheet::fullscreen("Page layout", child, screen, &t, &mut text).unwrap();
            assert_eq!(s.close.is_some(), !child);
            assert_eq!(s.back.is_some(), child);
            let rect = s.close.as_ref().map(IconButton::rect).or_else(|| s.back.as_ref().map(Button::rect)).unwrap();
            assert!(rect.x > screen.center().x && rect.y == screen.y);
            assert_eq!(s.route(&Gesture::Down(rect.center())), PanelGesture::Consumed);
            assert_eq!(s.route(&Gesture::Tap(rect.center())), PanelGesture::Dismiss);
            assert_eq!(
                s.route(&Gesture::Tap(rect.center())),
                PanelGesture::Consumed,
                "orphan lifts never reach a restored parent"
            );
        }
        assert!(
            Sheet::fullscreen(
                "A title that cannot possibly fit the allocated header at its frozen size",
                true,
                screen,
                &t,
                &mut text
            )
            .is_none()
        );
        assert!(Sheet::docked(screen.h + 1, screen, v, true).is_none());
        for dismissible in [true, false] {
            let mut s = Sheet::docked(300, screen, v, dismissible).unwrap();
            assert!(s.close.is_none() && s.back.is_none());
            let outside = Point::new(10, 10);
            s.route(&Gesture::Down(outside));
            assert_eq!(s.route(&Gesture::Cancel(outside)), PanelGesture::Consumed);
            s.route(&Gesture::Down(outside));
            assert_eq!(
                s.route(&Gesture::Swipe {
                    dir: crate::ui::gesture::Direction::Down,
                    from: outside,
                    to: screen.center()
                }),
                PanelGesture::Consumed
            );
            s.route(&Gesture::Down(outside));
            assert_eq!(
                s.route(&Gesture::Tap(outside)),
                if dismissible { PanelGesture::Dismiss } else { PanelGesture::Consumed }
            );
        }
    }
}

#[cfg(test)]
mod border_contract_tests {
    use super::*;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use crate::platform::RefreshMode;
    use crate::ui::damage::FrameDiff;

    #[test]
    fn free_edges_survive_dividers_pressed_children_and_partial_presentation() {
        for (w, h) in [(600, 800), (800, 600), (1236, 1648), (1648, 1236)] {
            let screen = Rect::new(0, 0, w, h);
            let t = Theme::for_dpi(300).with_reference(ReferenceViewport::new(screen));
            let panel = if w > h { screen.split_right(t.px(216.0)).0 } else { screen.split_bottom(t.px(192.75)).0 };
            let shell = Sheet::contextual(panel, screen, true).unwrap();
            let mut canvas = Canvas::new(w as u32, h as u32);
            let mut text = TextRenderer::new();
            let mut icons = IconRenderer::default();
            let edge = if w > h { Rect { w: t.hairline, ..panel } } else { Rect { h: t.hairline, ..panel } };
            let row = Rect::new(panel.x, panel.y + panel.h / 2, panel.w, t.px(40.0));
            let mut diff = FrameDiff::new(&canvas);
            let mut panel_pixels = vec![PAPER; (w * h) as usize];
            for pressed in [false, true, false] {
                diff.sync_baseline(&canvas);
                let mut hints = Vec::new();
                {
                    let mut cx = DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut hints);
                    cx.fill(screen, PAPER);
                    shell.draw(&mut cx);
                    if pressed {
                        cx.fill(row, crate::ui::theme::INK_FILL);
                        cx.hint(row, RefreshMode::Fast);
                    }
                    shell.divider(&mut cx, Rect { h: t.hairline, ..row }, RULE);
                    shell.draw_border(&mut cx);
                }
                let updates = diff.present(&mut canvas, &[], &hints, RefreshMode::Ui, &[]);
                assert!(!updates.is_empty());
                if pressed {
                    assert!(updates.iter().all(|u| u.rect != screen), "press must use partial presentation");
                }
                for u in updates {
                    for y in u.rect.y..u.rect.bottom() {
                        for x in u.rect.x..u.rect.right() {
                            let i = (y * w + x) as usize;
                            panel_pixels[i] = canvas.gray_data()[i];
                        }
                    }
                }
                for y in edge.y..edge.bottom() {
                    for x in edge.x..edge.right() {
                        let i = (y * w + x) as usize;
                        for dark in [false, true] {
                            let flip = if dark { 255 } else { 0 };
                            assert_eq!(panel_pixels[i] ^ flip, INK ^ flip, "{w}x{h} at {x},{y}");
                        }
                    }
                }
                assert_eq!(panel_pixels, canvas.gray_data(), "partial updates reconstruct the full frame");
            }
        }
    }
}
