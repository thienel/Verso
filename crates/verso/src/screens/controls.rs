//! Desktop-only I2.2 hosts built from the shared native widgets. These are
//! review specimens, not Reader Settings or a panel lifecycle. Content uses
//! measured whole groups; adjustment geometry is reserved before capacity.
//! Local gestures exercise widget ownership without writing preferences.

use crate::geom::Rect;
use crate::gfx::{HAlign, Icon, TextRenderer, TextStyle};
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::layout::{adjustment_zones, bounded_panel, group_pages};
use crate::ui::theme::{DIVIDER, PAPER, RULE, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{
    Button, ButtonKind, Grid, IconButton, List, ListEvent, Row, Segment, Segmented, Slider, Step, Stepper, ToggleCell,
};

type Line = (String, TextStyle, Rect);

pub struct Controls {
    bounds: Rect,
    format: bool,
    inherited: bool,
    specimen: Option<Specimen>,
}

impl Controls {
    pub fn new(bounds: Rect, format: bool, inherited: bool) -> Self {
        Self { bounds, format, inherited, specimen: None }
    }
}

struct Specimen {
    panel: Rect,
    adjustment: Rect,
    footer: Rect,
    lines: Vec<Line>,
    group_lines: Vec<Line>,
    preview_lines: Vec<Line>,
    rules: Vec<Rect>,
    toggles: Vec<ToggleCell>,
    selectors: Option<List>,
    selected: Option<usize>,
    choices: Vec<Button>,
    alignment: Option<Segmented>,
    stepper: Stepper,
    navigation: Segmented,
    slider: Slider,
    reset: Button,
    preview_icon: IconButton,
    next: IconButton,
    previous: IconButton,
    groups: Vec<std::ops::Range<usize>>,
    group: usize,
    value: i32,
}

impl Specimen {
    fn layout(t: &Theme, bounds: Rect, text: &mut TextRenderer, format: bool, inherited: bool) -> Self {
        let wide = bounds.w > bounds.h;
        let gap = t.mm(3.0);
        let target = t.control_target();
        let adjust_label = if format { "Word spacing (%)" } else { "Font size (pt)" };
        let (step_width, _) = Stepper::control_size(t);
        let header_width = text.width("Paragraphs", t.text(TypeRole::Value)).ceil() as i32
            + ToggleCell::measured_width("Use book", t, text)
            + gap
            + 2 * t.margin
            + t.mm(17.5);
        let required_width =
            text.width(adjust_label, t.text(TypeRole::Label)).ceil() as i32 + step_width + gap + 2 * t.margin;
        let panel = if wide {
            bounded_panel(bounds, t.mm(83.8).max(required_width).max(header_width).min(t.mm(110.0)), true)
        } else {
            bounded_panel(bounds, t.mm(110.0), false)
        };
        let footer_h = if wide { 0 } else { target };
        let adjust_h = t.mm(if wide { 18.0 } else { 16.3 });
        // Width follows measured label + complete stepper. Reflow the label
        // above it if needed, keeping the stepper at the trailing edge.
        let label = if format { "Word spacing (%)" } else { "Font size (pt)" };
        let label_w = text.width(label, t.text(TypeRole::Label)).ceil() as i32;
        let (step_w, step_h) = Stepper::control_size(t);
        let stacked_adjust = label_w + step_w + gap > panel.w - 2 * t.margin;
        let adjust_h = if stacked_adjust { step_h + t.mm(10.0) } else { adjust_h };
        let (all_content, adjustment, footer) = adjustment_zones(panel, adjust_h, footer_h).unwrap();
        let content_w = all_content.w - if wide { t.mm(17.5) } else { 0 };
        let inner_w = content_w - 2 * t.margin;
        let row_h = target;
        let mut selectors = List::new(
            [("Contrast", "0"), ("Weight", "400"), ("Line spacing", "140%"), ("Font size", "10 pt")]
                .into_iter()
                .map(|(label, value)| Row::new(label).value(value))
                .collect(),
        );
        let selector_w = selectors.selector_width(t, text);
        let toggle_w = ["Hyphenation", "Book styles"]
            .into_iter()
            .map(|label| ToggleCell::measured_width(label, t, text))
            .max()
            .unwrap();
        let split = !wide && !format && selector_w + toggle_w + 2 * gap + t.hairline <= inner_w;
        let body_h = if format {
            t.mm(84.0)
        } else if split {
            4 * row_h + 2 * gap
        } else {
            8 * row_h + 3 * gap
        };
        let group_heights = [3 * row_h, 4 * row_h];
        let page_groups = !format && !split && body_h > all_content.h - t.mm(20.0);
        let body_h = if page_groups { 4 * row_h + 2 * gap + target } else { body_h };
        // A specimen may cover more of the page to preserve whole targets.
        let used_h = body_h.min(all_content.h - 2 * gap);
        let content = if wide {
            Rect { w: content_w, ..all_content }
        } else {
            Rect::new(panel.x, all_content.bottom() - used_h, content_w, used_h)
        };
        let panel = if wide { panel } else { Rect { y: content.y, h: panel.bottom() - content.y, ..panel } };
        let inner = content.inset_xy(t.margin, gap);
        let mut lines = Vec::new();
        let mut rules = Vec::new();
        if wide {
            rules.push(Rect::new(panel.x, panel.y, t.hairline, panel.h));
            rules.push(Rect::new(content.right(), content.y, t.hairline, content.h));
        }
        let mut group_lines = Vec::new();
        let mut toggles = Vec::new();
        let mut choices = Vec::new();
        let mut alignment = None;
        let groups = if page_groups {
            group_pages(&group_heights, inner.h - target, gap).unwrap()
        } else {
            std::iter::once(0..2).collect()
        };
        if format {
            let h = target;
            let y = inner.y + (inner.h - (6 * h + t.mm(2.0))).max(0) / 2;
            for (heading, yy) in [("Alignment", y), ("Paragraphs", y + 2 * h + t.mm(1.0))] {
                let use_w = ToggleCell::measured_width("Use book", t, text);
                let cell = Rect::new(inner.right() - use_w, yy, use_w, h);
                lines.push((
                    heading.into(),
                    t.text(TypeRole::Value),
                    Rect::new(inner.x, yy, cell.x - inner.x - gap, h),
                ));
                toggles.push(ToggleCell::control("Use book", inherited, cell, t));
            }
            let mut s = Segmented::control(&["Left", "Justify"], 1);
            s.items = vec![
                Segment::IconText(Icon::AlignLeft, "Left".into()),
                Segment::IconText(Icon::AlignJustify, "Justify".into()),
            ];
            if inherited {
                s.disabled = vec![0, 1];
            }
            assert!(s.place_control(Rect::new(inner.x, y + h, inner.w, h), t, text));
            alignment = Some(s);
            rules.push(Rect::new(inner.x, y + 2 * h + t.mm(0.5), inner.w, t.hairline));
            rules.push(Rect::new(inner.x, y + 5 * h + t.mm(1.5), inner.w, t.hairline));
            let mut grid = Grid::new(2, 1, 2);
            let mut options = [
                Button::choice("Indent", true).with_icon(Icon::ParagraphIndent),
                Button::choice("Spaced", false).with_icon(Icon::ParagraphSpaced),
            ];
            for b in &mut options {
                b.check = true;
                b.enabled = !inherited;
            }
            let min_w = options.iter().map(|b| b.measured_width(text, t)).max().unwrap();
            assert!(grid.place_measured(
                Rect::new(inner.x, y + 3 * h + t.mm(1.0), inner.w, 2 * h + t.mm(0.6)),
                min_w,
                h,
                gap,
                t.mm(0.6)
            ));
            assert_eq!(grid.cells().len(), options.len(), "a complete paragraph group must fit");
            // Landscape keeps paragraph options full-width, with stable checks.
            for ((_, r), mut b) in grid.cells().into_iter().zip(options) {
                b.place(r.center_box(r.w, t.control_height()), t);
                choices.push(b);
            }
            toggles.push(ToggleCell::control(
                "Use book margins",
                true,
                Rect::new(inner.x, y + 5 * h + t.mm(2.0), inner.w, h),
                t,
            ));
        } else {
            let left_w = if split { toggle_w.max((inner.w - 2 * gap - t.hairline) / 2) } else { inner.w };
            let left = Rect { w: left_w, ..inner };
            if split {
                rules.push(Rect::new(left.right() + gap, inner.y, t.hairline, 4 * row_h));
            }
            rules.push(Rect::new(left.x, left.y + row_h - t.hairline, left.w, t.hairline));
            group_lines.push(("Font".into(), t.text(TypeRole::Secondary), Rect { h: row_h, ..left }));
            let mut font = Button::control("Literata", ButtonKind::Text).with_icon(Icon::ChevronRight);
            let fw = font.measured_width(text, t).max(target).max(
                text.width("Literata", t.text(TypeRole::Value).family(crate::gfx::Family::Serif)).ceil() as i32
                    + t.icon_small
                    + gap,
            );
            if let Some((_, _, r)) = group_lines.last_mut() {
                r.w -= fw + gap;
            }
            // Font is a separate action; the passive label reserves its width.
            font.place(
                Rect::new(left.right() - fw, left.y + (row_h - t.control_height()) / 2, fw, t.control_height()),
                t,
            );
            choices.push(font);
            for (i, (label, on)) in [("Hyphenation", true), ("Book styles", false)].into_iter().enumerate() {
                toggles.push(ToggleCell::control(
                    label,
                    on,
                    Rect::new(left.x, left.y + (i as i32 + 1) * row_h, left.w, row_h),
                    t,
                ));
            }
            let list_rect = if split {
                Rect::new(
                    left.right() + 2 * gap + t.hairline,
                    inner.y,
                    inner.right() - left.right() - 2 * gap - t.hairline,
                    4 * row_h,
                )
            } else if page_groups {
                Rect::new(inner.x, inner.y, inner.w, 4 * row_h)
            } else {
                Rect::new(inner.x, left.y + 3 * row_h + gap, inner.w, inner.h - 3 * row_h - gap)
            };
            assert!(list_rect.w >= selector_w);
            let list_h = (list_rect.h / row_h).min(4) * row_h;
            assert!(selectors.place_measured(Rect { h: list_h, ..list_rect }, row_h, t.mm(3.0)));
            // Group capacity is reserved independently of later selection/pager state.
        }
        let mut stepper = Stepper::control(if format { "100" } else { "10" }, t);
        // Contextual Use book switches do not disable independent word spacing.
        let adjust_inner = adjustment.inset_xy(t.margin, 0);
        let step_area = Rect::new(
            adjust_inner.right() - step_w,
            adjustment.bottom() - step_h - t.mm(if wide { 3.5 } else { 2.3 }),
            step_w,
            step_h,
        );
        assert!(stepper.place_control(step_area, t));
        let label_rect = if stacked_adjust {
            Rect::new(adjust_inner.x, adjustment.y, adjust_inner.w, t.mm(8.0))
        } else {
            Rect::new(adjust_inner.x, step_area.y, step_area.x - adjust_inner.x - gap, step_area.h)
        };
        if format {
            lines.push((label.into(), t.text(TypeRole::Label), label_rect));
        } else {
            lines.push(("ADJUSTING".into(), t.text(TypeRole::Section), Rect { h: t.mm(5.0), ..label_rect }));
            lines.push((
                label.into(),
                t.text(TypeRole::Label),
                Rect { y: label_rect.y + t.mm(5.0), h: label_rect.h - t.mm(5.0), ..label_rect },
            ));
        }
        let mut navigation = Segmented::control(&["Text", "Format"], usize::from(format));
        navigation.items = vec![
            Segment::IconText(Icon::TextSize, "Text".into()),
            Segment::IconText(Icon::AlignJustify, "Format".into()),
        ];
        // Navigation is a fixed fixture state; no product destinations are opened.
        let nav_w = navigation.measured_width(t, text).max(t.mm(51.0));
        if !wide {
            navigation.place_tabs(footer.center_box(nav_w, target), false);
        } else {
            navigation.place_tabs(
                Rect::new(content.right(), bounds.center().y - t.mm(18.6), t.mm(17.5), 2 * t.mm(18.6)),
                true,
            );
        }
        let preview = if wide {
            Rect::new(bounds.x + t.margin, t.margin, panel.x - bounds.x - 2 * t.margin, bounds.h - 2 * t.margin)
        } else {
            Rect::new(panel.x + t.margin, t.margin, panel.w - 2 * t.margin, panel.y - 2 * t.margin)
        };
        let passage = "Shipmates, this book, containing only four chapters—four yarns—is one of the smallest strands in the mighty cable of the Scriptures. Yet what depths of the soul does Jonah’s deep sea-line sound! What a pregnant lesson to us is this prophet!";
        let full_preview = bounds.inset(t.margin);
        let prose = format!(
            "{passage}\n\nHow billow-like and boisterously grand! We feel the floods surging over us; we sound with him to the kelpy bottom of the waters; sea-weed and all the slime of the sea is about us!"
        );
        let prose_style = t.text(TypeRole::Body).family(crate::gfx::Family::Serif);
        let prose_h = text.measure(&prose, prose_style, Some(full_preview.w as f32)).1.ceil() as i32;
        let preview_lines = vec![
            (
                "Chapter 9 · The Sermon".into(),
                t.text(TypeRole::Metadata).family(crate::gfx::Family::Serif),
                Rect { h: t.mm(7.0), ..full_preview },
            ),
            (
                prose,
                prose_style,
                Rect::new(
                    full_preview.x,
                    full_preview.y + t.mm(8.0),
                    full_preview.w,
                    prose_h.min(full_preview.h - t.mm(8.0)),
                ),
            ),
        ];
        // A small real preview toolbar provides slider/action evidence, not a gallery.
        let toolbar = Rect::new(preview.x, preview.bottom() - target, preview.w, target);
        let show_toolbar = !wide && preview.h >= target + t.mm(20.0);
        let mut reset = Button::control("Reset", ButtonKind::Secondary);
        let reset_w = reset.measured_width(text, t).max(target);
        reset.place(
            Rect::new(
                toolbar.right() - reset_w,
                toolbar.y + (target - t.control_height()) / 2,
                reset_w,
                t.control_height(),
            ),
            t,
        );
        let mut preview_icon = IconButton::control(Icon::Sun);
        preview_icon.place(Rect::new(toolbar.x, toolbar.y, target, target));
        let mut slider = Slider::control(0.0, 100.0, 1.0, 68.0);
        slider.place(
            if show_toolbar {
                Rect::new(toolbar.x + target + gap, toolbar.y, toolbar.w - target - reset_w - 3 * gap, target)
            } else {
                Rect::default()
            },
            t,
        );
        let mut next = IconButton::control(Icon::ChevronRight);
        let mut previous = IconButton::control(Icon::ChevronLeft);
        // Only used for measured group overflow; outside the content/adjustment areas.
        next.place(Rect::new(panel.right() - t.margin - target, content.bottom() - gap - target, target, target));
        previous.place(Rect::new(panel.x + t.margin, content.bottom() - gap - target, target, target));
        previous.enabled = false;
        Self {
            panel,
            adjustment,
            footer,
            lines,
            group_lines,
            preview_lines,
            rules,
            toggles,
            selectors: (!format).then_some(selectors),
            selected: Some(3),
            choices,
            alignment,
            stepper,
            navigation,
            slider,
            reset,
            preview_icon,
            next,
            previous,
            groups,
            group: 0,
            value: if format { 100 } else { 10 },
        }
    }

    fn draw(&self, cx: &mut DrawCx) {
        for (i, (label, style, r)) in self.preview_lines.iter().enumerate() {
            cx.paragraph(label, *style, *r, if i == 0 { HAlign::Center } else { HAlign::Left });
        }
        if self.slider.rect().w >= cx.theme.control_target() {
            let toolbar = Rect::new(
                self.preview_icon.rect().x,
                self.slider.rect().y - cx.theme.mm(3.0),
                self.reset.rect().right() - self.preview_icon.rect().x,
                self.slider.rect().h + 2 * cx.theme.mm(3.0),
            );
            cx.fill(toolbar, PAPER);
        }
        cx.fill(self.panel, PAPER);
        cx.fill(Rect { h: cx.theme.hairline, ..self.panel }, DIVIDER);
        if self.groups[self.group].contains(&0) {
            for r in &self.rules {
                cx.fill(*r, RULE);
            }
        }
        for (label, style, rect) in &self.lines {
            // Preview prose is deliberately clipped by the overlay, as in the
            // reference; control text is measured independently in fit checks.
            if rect.h > 0 {
                cx.paragraph(label, *style, *rect, HAlign::Left);
            }
        }
        if self.groups[self.group].contains(&0) {
            for (label, style, rect) in &self.group_lines {
                cx.line(label, *style, *rect, HAlign::Left);
            }
            for toggle in &self.toggles {
                toggle.draw(cx);
            }
            for button in &self.choices {
                if button.kind == ButtonKind::Text {
                    button.draw_with_style(cx, cx.theme.text(TypeRole::Value).family(crate::gfx::Family::Serif));
                } else {
                    button.draw(cx);
                }
            }
        }
        if let Some(s) = &self.alignment {
            s.draw(cx);
        }
        if self.groups[self.group].contains(&1)
            && let Some(list) = &self.selectors
        {
            list.draw_selectors(cx, self.selected);
        }
        if self.groups.len() > 1 {
            self.previous.draw(cx);
            self.next.draw(cx);
            let a = self.previous.rect();
            let b = self.next.rect();
            cx.line(
                &format!("{} / {}", self.group + 1, self.groups.len()),
                cx.theme.text(TypeRole::Metadata),
                Rect::new(a.right(), a.y, b.x - a.right(), a.h),
                HAlign::Center,
            );
        }
        let t = cx.theme;
        cx.fill(
            Rect::new(self.adjustment.x + t.margin, self.adjustment.y, self.adjustment.w - 2 * t.margin, t.hairline),
            RULE,
        );
        self.stepper.draw(cx);
        if !self.footer.is_empty() {
            cx.fill(
                Rect::new(self.footer.x + t.margin, self.footer.y, self.footer.w - 2 * t.margin, t.hairline),
                DIVIDER,
            );
        }
        self.navigation.draw_tabs(cx);
        if self.slider.rect().w >= t.control_target() {
            self.slider.draw(cx);
            self.reset.draw(cx);
            self.preview_icon.draw(cx);
        }
    }

    fn gesture(&mut self, g: &Gesture) -> bool {
        let mut changed = false;
        if self.groups[self.group].contains(&1)
            && let Some(list) = &mut self.selectors
        {
            let before = list.visual_state();
            if let Some(ListEvent::Tapped(i)) = list.on_gesture(g) {
                self.selected = Some(i);
                changed = true;
            }
            changed |= before != list.visual_state();
        }
        if self.groups[self.group].contains(&0) {
            for (i, toggle) in self.toggles.iter_mut().enumerate() {
                if let Some(on) = toggle.on_gesture(g) {
                    changed = true;
                    if i == 0
                        && let Some(alignment) = &mut self.alignment
                    {
                        alignment.disabled = if on { vec![0, 1] } else { Vec::new() };
                    }
                    if i == 1 && self.alignment.is_some() {
                        for choice in &mut self.choices {
                            choice.enabled = !on;
                        }
                    }
                }
            }
            for choice in &mut self.choices {
                let pressed = choice.is_pressed();
                if choice.on_gesture(g) && choice.kind != ButtonKind::Text {
                    choice.selected = !choice.selected;
                    changed = true;
                }
                changed |= pressed != choice.is_pressed();
            }
        }
        if self.groups.len() > 1 {
            let pressed = (self.previous.is_pressed(), self.next.is_pressed());
            if self.previous.on_gesture(g) {
                self.group -= 1;
                changed = true;
            }
            if self.next.on_gesture(g) {
                self.group += 1;
                changed = true;
            }
            changed |= pressed != (self.previous.is_pressed(), self.next.is_pressed());
            self.previous.enabled = self.group > 0;
            self.next.enabled = self.group + 1 < self.groups.len();
        }
        if let Some(s) = &mut self.alignment {
            let before = s.visual_state();
            s.on_gesture(g);
            changed |= before != s.visual_state();
        }
        let pressed = self.stepper.pressed();
        if let Some(step) = self.stepper.on_gesture(g) {
            self.value += if step == Step::Less { -1 } else { 1 };
            self.stepper.value = self.value.to_string();
            changed = true;
        }
        changed |= pressed != self.stepper.pressed();
        if self.slider.rect().w >= self.preview_icon.rect().w {
            let before =
                (self.slider.value, self.slider.is_dragging(), self.preview_icon.is_pressed(), self.reset.is_pressed());
            self.slider.on_gesture(g);
            self.preview_icon.on_gesture(g);
            if self.reset.on_gesture(g) {
                self.slider.value = 68.0;
            }
            changed |= before
                != (
                    self.slider.value,
                    self.slider.is_dragging(),
                    self.preview_icon.is_pressed(),
                    self.reset.is_pressed(),
                );
        }
        changed
    }
}

impl Screen for Controls {
    fn draw(&mut self, cx: &mut DrawCx) {
        let specimen = self
            .specimen
            .get_or_insert_with(|| Specimen::layout(cx.theme, self.bounds, cx.text, self.format, self.inherited));
        specimen.draw(cx);
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.specimen.as_ref().and_then(|s| s.stepper.deadline())
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if let Some(s) = &mut self.specimen
            && let Some(step) = s.stepper.on_tick(cx.now)
        {
            s.value += if step == Step::Less { -1 } else { 1 };
            s.stepper.value = s.value.to_string();
            cx.redraw();
        }
        Action::None
    }
    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        if let Some(specimen) = &mut self.specimen
            && specimen.gesture(&g)
        {
            cx.redraw();
        }
        Action::None
    }
}

#[cfg(test)]
mod tests;
