//! Desktop-only I2.1 specimens. Uses the real Theme, text renderer, widgets
//! and App presentation path; never appears in product navigation. Content
//! wraps at measured widths, with bounded physical columns on large panels.

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, TextStyle};
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{
    DISABLED_BORDER, DISABLED_TEXT, DIVIDER, INK, INK_FILL, LABEL, PAPER, ROW, RULE, SECONDARY, Space, Theme, TypeRole,
};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, IconButton};

pub struct Typography {
    bounds: Rect,
}

impl Typography {
    pub fn new(bounds: Rect) -> Self {
        Self { bounds }
    }
}

struct Specimen {
    lines: Vec<(String, TextStyle, Rect)>,
    buttons: Vec<Button>,
    icon: Rect,
    shades: Rect,
}

impl Specimen {
    fn layout(t: &Theme, bounds: Rect, text: &mut TextRenderer) -> Self {
        let gap = t.space(Space::Related);
        let wide = bounds.w > bounds.h;
        let width = (bounds.w - 2 * t.margin).min(t.mm(if wide { 150.0 } else { 110.0 }));
        let x = bounds.center().x - width / 2;
        let mut y = t.margin;
        let mut lines = vec![("Typography".into(), t.text(TypeRole::ScreenTitle), Rect::new(x, y, width, t.mm(9.0)))];
        y += t.mm(9.0);
        // Small panels omit only the redundant fixture dimensions, keeping
        // every typography role and the same physical type/target sizes.
        if bounds.h >= t.mm(130.0) || wide {
            lines.push((
                format!("{} × {} · {} dpi · 9 mm targets", bounds.w, bounds.h, t.dpi as u32),
                t.text(TypeRole::Metadata),
                Rect::new(x, y, width, t.mm(5.0)),
            ));
            y += t.mm(5.0);
        }
        y += t.space(Space::Section);
        let column_w = if wide { (width - 2 * gap) / 2 } else { width };
        let mut ty = y;
        for (label, role) in [
            ("Reading settings", TypeRole::Heading),
            ("Hyphenation · Book styles", TypeRole::Label),
            ("10 pt · 140% · 0123456789", TypeRole::Value),
            ("Secondary information", TypeRole::Secondary),
            ("Tiếng Việt · café · e\u{301} · ɐ", TypeRole::Metadata),
            ("Remove from Continue reading", TypeRole::Body),
            ("Moby-Dick", TypeRole::BookTitle),
        ] {
            let style = t.text(role);
            let (_, height) = text.measure(label, style, Some(column_w as f32));
            let height = height.ceil() as i32;
            lines.push((label.into(), style, Rect::new(x, ty, column_w, height)));
            ty += height + t.space(Space::Label) / 2;
        }
        let mut cy = if wide { y } else { ty + t.space(Space::Group) };
        let right_x = if wide { x + column_w + 2 * gap } else { x };
        lines.push(("NATIVE CONTROLS".into(), t.text(TypeRole::Section), Rect::new(right_x, cy, column_w, t.mm(5.0))));
        cy += t.mm(6.0);
        let buttons = ["Continue reading", "Choose interface font", "Unavailable"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let mut button = Button::new(label, if i == 0 { ButtonKind::Primary } else { ButtonKind::Secondary });
                button.enabled = i != 2;
                // An 8 mm visual inside a separately reserved 9 mm row.
                button.place(Rect::new(right_x, cy + (t.target - t.mm(8.0)) / 2, column_w, t.mm(8.0)), t);
                cy += t.target + gap;
                button
            })
            .collect();
        let icon = Rect::new(right_x, cy, t.target, t.target);
        lines.push((
            "5 mm icon / 9 mm target".into(),
            t.text(TypeRole::Metadata),
            Rect::new(right_x + t.target + gap, cy, column_w - t.target - gap, t.target),
        ));
        cy += t.target + gap;
        Self { lines, buttons, icon, shades: Rect::new(right_x, cy, column_w, t.mm(4.0)) }
    }
}

impl Screen for Typography {
    fn draw(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let specimen = Specimen::layout(t, self.bounds, cx.text);
        for (label, style, rect) in &specimen.lines {
            cx.paragraph(label, *style, *rect, HAlign::Left);
        }
        for button in &specimen.buttons {
            button.draw_with_role(cx, TypeRole::Label);
        }
        let mut icon = IconButton::new(Icon::ArrowLeft);
        icon.place(specimen.icon);
        icon.draw(cx);
        let grays = [INK, INK_FILL, LABEL, SECONDARY, DISABLED_TEXT, DISABLED_BORDER, DIVIDER, RULE, ROW, PAPER];
        let r = specimen.shades;
        for (i, gray) in grays.into_iter().enumerate() {
            let x = r.x + i as i32 * r.w / grays.len() as i32;
            let end = r.x + (i as i32 + 1) * r.w / grays.len() as i32;
            cx.fill(Rect::new(x, r.y, end - x, r.h), gray);
        }
    }

    fn on_gesture(&mut self, _g: Gesture, _cx: &mut EventCx) -> Action {
        Action::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::fit::{Parts, check};

    #[test]
    fn specimens_fit_measured_text_and_separate_targets_with_default_and_custom_fonts() {
        let mut text = TextRenderer::new();
        for custom in [false, true] {
            if custom {
                let path =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Literata-Regular.ttf");
                assert!(text.set_ui_font(Some(("Literata", &path))));
            }
            for (w, h, dpi) in crate::ui::fit::FOUNDATION_SCREENS {
                let t = Theme::for_dpi(dpi);
                let screen = Rect::new(0, 0, w, h);
                let specimen = Specimen::layout(&t, screen, &mut text);
                let mut parts = Parts::new(
                    "typography",
                    screen,
                    specimen.buttons.iter().map(Button::hit_rect).chain([specimen.icon]),
                );
                for (label, style, rect) in &specimen.lines {
                    let (width, height) = text.measure(label, *style, Some(rect.w as f32));
                    eprintln!(
                        "{w}x{h}@{dpi} custom={custom} {label:?}: size={} width={width:.2} height={height:.2} area={rect:?}",
                        style.size
                    );
                    assert!(width.ceil() as i32 <= rect.w, "{label}: {width} > {}", rect.w);
                    parts = parts.body(*rect, height.ceil() as i32);
                }
                let errors = check(&t, screen, &parts);
                assert!(errors.is_empty(), "{errors:?}");
                assert!(screen.inset(t.margin).contains_rect(&specimen.shades), "{w}x{h}: swatches clipped");
                for button in &specimen.buttons {
                    assert!(button.hit_rect().h > button.rect().h);
                    let (style, pad) = crate::ui::widgets::button::fit_label(
                        &mut text,
                        &button.label,
                        t.text(TypeRole::Label),
                        button.rect().w,
                        &t,
                    );
                    assert!(text.width(&button.label, style).ceil() as i32 <= button.rect().w - 2 * pad);
                }
            }
        }
    }
}
