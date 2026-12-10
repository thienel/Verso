//! I2.2 reference hosts, not Reader Settings or a panel lifecycle. Frozen
//! coordinates are transformed uniformly; DPI is only a physical diagnostic.
//! Hosts reserve disjoint hit allocations without moving visual rectangles.
//! Native text is measured at its intended size; conflicts are reported, never
//! resolved by a different composition, pagination or font-size reduction.

use crate::geom::Rect;
use crate::gfx::Icon;
use crate::gfx::{Family, HAlign, TextRenderer, TextStyle, Weight};
use crate::screens::{Action, EventCx, Screen};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, PAPER, RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{
    Button, ButtonKind, Grid, List, ListEvent, Row, Segment, Segmented, Step, Stepper, ToggleCell,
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
    theme: Theme,
    viewport: ReferenceViewport,
    panel: Rect,
    adjustment: Rect,
    footer: Rect,
    lines: Vec<Line>,
    preview_lines: Vec<Line>,
    rules: Vec<Rect>,
    toggles: Vec<ToggleCell>,
    selectors: Option<List>,
    selected: Option<usize>,
    choices: Vec<Button>,
    alignment: Option<Segmented>,
    stepper: Stepper,
    navigation: Segmented,
    conflicts: Vec<String>,
    value: i32,
}

impl Specimen {
    fn layout(base: &Theme, bounds: Rect, text: &mut TextRenderer, format: bool, inherited: bool) -> Self {
        let viewport = ReferenceViewport::new(bounds);
        let t = base.with_reference(viewport);
        let r = |x, y, w, h| viewport.rect(x, y, w, h);
        let wide = viewport.logical_width == 480;
        // Includes the frozen ScreenFrame's 1 px perimeter. These are host
        // constraints, not device breakpoints or physical minimum dimensions.
        let panel = if wide { r(191.0, 1.0, 288.0, 358.0) } else { r(1.0, 214.0, 358.0, 265.0) };
        let adjustment = if wide { r(191.0, 297.0, 288.0, 62.0) } else { r(1.0, 379.0, 358.0, 56.0) };
        let footer = if wide { r(191.0, 359.0, 288.0, 0.0) } else { r(1.0, 435.0, 358.0, 44.0) };
        let mut lines: Vec<Line> = Vec::new();
        let mut rules = Vec::new();
        let mut toggles = Vec::new();
        let mut choices = Vec::new();
        let mut selectors = None;
        let mut alignment = None;
        let mut conflicts = Vec::new();
        if wide != format {
            conflicts.push("Only frozen 02B portrait and 10C landscape hosts are in this review.".into());
        }
        if wide {
            rules.push(r(191.0, 1.0, 1.0, 358.0));
            rules.push(r(419.0, 1.0, 1.0, 296.0));
            // FormatControls: (28 + 10 + 44 + 29 + 28 + 10 + 40 + 6 + 40)
            // plus 8 + 44 margins = 287 px, centered in the 296 px content band.
            for (heading, y) in [("Alignment", 5.5), ("Paragraphs", 116.5)] {
                let width = ToggleCell::measured_width("Use book", &t, text);
                let visual = Rect::new(r(407.0, y, 0.0, 28.0).x - width, r(0.0, y, 0.0, 0.0).y, width, t.px(28.0));
                let hit = Rect { y: visual.y, h: t.px(36.0), ..visual };
                let label = Rect::new(
                    r(208.0, y, 0.0, 0.0).x,
                    visual.y,
                    visual.x - r(208.0, y, 0.0, 0.0).x - t.px(8.0),
                    visual.h,
                );
                lines.push((heading.into(), t.text(TypeRole::Value).leading(1.0), label));
                toggles.push(ToggleCell::control_with_hit("Use book", inherited, visual, hit, &t));
            }
            let mut s = Segmented::control(&["Left", "Justify"], 1);
            s.items = vec![
                Segment::IconText(Icon::AlignLeft, "Left".into()),
                Segment::IconText(Icon::AlignJustify, "Justify".into()),
            ];
            if inherited {
                s.disabled = vec![0, 1];
            }
            if !s.place_control(r(208.0, 43.5, 199.0, 44.0), &t, text) {
                conflicts.push("Alignment labels do not fit the frozen 199 px group at the configured UI font.".into());
            }
            alignment = Some(s);
            rules.push(r(208.0, 101.5, 199.0, 1.0));
            rules.push(r(208.0, 248.5, 199.0, 1.0));
            // Grid owns both whole rows; targets expand by 2 px into the 6 px
            // visual gap, without touching the neighbouring header or row.
            let mut grid = Grid::new(2, 1, 2);
            grid.place(r(208.0, 152.5, 199.0, 90.0), 0, t.px(2.0));
            for ((_, hit), (label, icon, selected)) in grid
                .cells()
                .into_iter()
                .zip([("Indent", Icon::ParagraphIndent, true), ("Spaced", Icon::ParagraphSpaced, false)])
            {
                let mut b = Button::choice(label, selected).with_icon(icon);
                b.check = true;
                b.enabled = !inherited;
                let visual = hit.center_box(hit.w, t.px(40.0));
                b.place_with_hit(visual, hit);
                choices.push(b);
            }
            toggles.push(ToggleCell::control("Use book margins", true, r(208.0, 248.5, 199.0, 44.0), &t));
            lines.push((
                "Word spacing (%)".into(),
                t.text(TypeRole::Label).weight(Weight::SemiBold),
                r(208.0, 306.0, 117.0, 40.0),
            ));
        } else {
            rules.push(r(1.0, 214.0, 358.0, 1.0));
            rules.push(r(179.5, 227.0, 1.0, 140.0));
            rules.push(r(17.0, 258.0, 150.5, 1.0));
            lines.push((
                "Font".into(),
                t.text(TypeRole::Label).weight(Weight::Regular).gray(SECONDARY),
                r(17.0, 227.0, 70.0, 32.0),
            ));
            let mut font = Button::control("Literata", ButtonKind::Text).with_icon(Icon::ChevronRight);
            font.place_with_hit(r(94.0, 227.0, 73.5, 32.0), r(17.0, 225.0, 150.5, 36.0));
            choices.push(font);
            for (label, on, y) in [("Hyphenation", true, 263.0), ("Book styles", false, 299.0)] {
                toggles.push(ToggleCell::control_with_hit(
                    label,
                    on,
                    r(17.0, y, 150.5, 32.0),
                    r(17.0, y - 2.0, 150.5, 36.0),
                    &t,
                ));
            }
            let mut list = List::new(
                [("Contrast", "0"), ("Weight", "400"), ("Line spacing", "140%"), ("Font size", "10 pt")]
                    .into_iter()
                    .map(|(label, value)| Row::new(label).value(value))
                    .collect(),
            );
            let area = r(192.5, 225.0, 150.5, 144.0);
            // Native integer row pitches can differ by a pixel; reserve all
            // four slots explicitly in height so rounding never adds a page.
            list.place(Rect { h: 4 * t.px(36.0), ..area }, t.px(36.0), t.px(10.0));
            // Check the widest selected role too: selecting another row must
            // never silently truncate a label that fitted in its regular state.
            for row in &list.rows {
                let label_w = text.width(&row.label, t.text(TypeRole::Label));
                let value_w = row.value.as_ref().map_or(0.0, |value| text.width(value, t.text(TypeRole::Value)));
                let needed = label_w.ceil() as i32 + value_w.ceil() as i32 + t.px(8.0) + 2 * t.px(10.0);
                if needed > area.w {
                    conflicts.push(format!("{} selected: label {:.1} + value {:.1} + gap/padding {} needs {} px; frozen track {} px ({:.1} logical).",
                        row.label, label_w, value_w, t.px(8.0) + 2 * t.px(10.0), needed, area.w, area.w as f32 / viewport.scale));
                }
            }
            selectors = Some(list);
            lines.push(("ADJUSTING".into(), t.text(TypeRole::Section), r(17.0, 392.0, 180.0, 13.0)));
            lines.push((
                "Font size (pt)".into(),
                t.text(TypeRole::Label).weight(Weight::SemiBold),
                r(17.0, 407.0, 180.0, 16.0),
            ));
        }
        let mut stepper = Stepper::control(if format { "100" } else { "10" }, &t);
        let step_area = if wide { r(325.0, 306.0, 140.0, 40.0) } else { r(205.0, 388.0, 140.0, 40.0) };
        // The transformed edge difference can be 1 px smaller than a rounded
        // size. Keep the fixed canonical placement and complete allocations.
        let (sw, sh) = Stepper::control_size(&t);
        stepper.place_control(Rect { w: sw, h: sh, ..step_area }, &t);
        let mut navigation = Segmented::control(&["Text", "Format"], usize::from(format));
        navigation.items = vec![
            Segment::IconText(Icon::TextSize, "Text".into()),
            Segment::IconText(Icon::ReaderFormat, "Format".into()),
        ];
        navigation.place_tabs(if wide { r(419.0, 116.0, 60.0, 128.0) } else { r(92.0, 435.0, 176.0, 44.0) }, wide);
        let (inset, top, width) = if wide { (28.0, 16.0, 422.0) } else { (16.0, 12.0, 326.0) };
        let heading = r(inset + 1.0, top + 1.0, width, 16.0);
        let prose_style = t.text(TypeRole::Body).family(Family::Serif).size(t.px(12.0) as f32).leading(1.48);
        let prose = "Shipmates, this book, containing only four chapters—four yarns—is one of the smallest strands in the mighty cable of the Scriptures. Yet what depths of the soul does Jonah’s deep sea-line sound! What a pregnant lesson to us is this prophet! What a noble thing is that canticle in the fish’s belly!\n\nHow billow-like and boisterously grand! We feel the floods surging over us; we sound with him to the kelpy bottom of the waters; sea-weed and all the slime of the sea is about us!\n\nAnd what was that, shipmates? To preach the Truth to the face of Falsehood! That was it! Woe to him who seeks to pour oil upon the waters when God has brewed them into a gale!";
        let preview = r(inset + 1.0, top + 25.0, width, viewport.logical_height as f32 - top - 32.0);
        let prose_h = text.measure(prose, prose_style, Some(preview.w as f32)).1.ceil() as i32;
        let preview_lines = vec![
            ("Chapter 9 · The Sermon".into(), t.text(TypeRole::Metadata).family(Family::Serif), heading),
            (prose.into(), prose_style, Rect { h: prose_h.min(preview.h), ..preview }),
        ];
        for (label, style, rect) in &lines {
            let (w, h) = text.measure(label, *style, Some(rect.w as f32));
            let line_w = text.width(label, *style);
            if line_w > rect.w as f32 || w > rect.w as f32 || h > rect.h as f32 {
                conflicts.push(format!("{label}: native line width {line_w:.1} px ({:.1} logical), wrapped height {h:.1}; frozen allocation {}×{} px.",
                    line_w / viewport.scale, rect.w, rect.h));
            }
        }
        for toggle in &toggles {
            if ToggleCell::measured_width(toggle.label, &t, text) > toggle.visual_rect().w {
                conflicts.push(format!("{}: label and pill exceed frozen visual row.", toggle.label));
            }
        }
        for b in &choices {
            if b.kind == ButtonKind::Text {
                let w = text.width(&b.label, t.text(TypeRole::Value).family(Family::Serif)).ceil() as i32
                    + t.icon_small
                    + t.px(4.0);
                if w > b.rect().w {
                    conflicts.push(format!("Font action needs {w} px, frozen action has {} px.", b.rect().w));
                }
            }
            if b.kind != ButtonKind::Text && b.measured_width(text, &t) > b.rect().w {
                conflicts.push(format!("{}: icon/label/check slots exceed frozen visual row.", b.label));
            }
        }
        Self {
            theme: t,
            viewport,
            panel,
            adjustment,
            footer,
            lines,
            preview_lines,
            rules,
            toggles,
            selectors,
            selected: Some(3),
            choices,
            alignment,
            stepper,
            navigation,
            conflicts,
            value: if format { 100 } else { 10 },
        }
    }

    fn draw(&self, cx: &mut DrawCx) {
        let mut hints = Vec::new();
        let mut local = DrawCx::new(cx.canvas, cx.text, cx.icons, &self.theme, &mut hints);
        if self.conflicts.is_empty() {
            self.draw_reference(&mut local);
        } else {
            // Review diagnostic, not an alternative product layout. Unsafe
            // controls are not rendered or routed while a conflict is open.
            let area = self.viewport.rect(
                16.0,
                16.0,
                self.viewport.logical_width as f32 - 32.0,
                self.viewport.logical_height as f32 - 32.0,
            );
            local.paragraph(
                &format!("Reference fit conflict\n{}", self.conflicts.join("\n")),
                self.theme.text(TypeRole::Body),
                area,
                HAlign::Left,
            );
        }
        for hint in hints {
            cx.hint(hint.rect, hint.mode);
        }
    }

    fn draw_reference(&self, cx: &mut DrawCx) {
        for (i, (label, style, rect)) in self.preview_lines.iter().enumerate() {
            cx.paragraph(label, *style, *rect, if i == 0 { HAlign::Center } else { HAlign::Left });
        }
        cx.fill(self.panel, PAPER);
        for rule in &self.rules {
            cx.fill(*rule, RULE);
        }
        if self.viewport.logical_width == 480 {
            cx.fill(self.viewport.rect(191.0, 1.0, 1.0, 358.0), INK);
        } else {
            cx.fill(Rect { h: cx.theme.hairline, ..self.panel }, INK);
        }
        for (label, style, rect) in &self.lines {
            cx.line(label, *style, *rect, HAlign::Left);
        }
        for toggle in &self.toggles {
            toggle.draw(cx);
        }
        for b in &self.choices {
            if b.kind == ButtonKind::Text {
                b.draw_with_style(cx, cx.theme.text(TypeRole::Value).family(Family::Serif).leading(1.0));
            } else {
                b.draw(cx);
            }
        }
        if let Some(s) = &self.alignment {
            s.draw(cx);
        }
        if let Some(list) = &self.selectors {
            list.draw_selectors(cx, self.selected);
        }
        let t = cx.theme;
        let r = |x, y, w, h| self.viewport.rect(x, y, w, h);
        if self.viewport.logical_width == 480 {
            cx.fill(Rect { h: t.hairline, ..self.adjustment }, RULE);
        } else {
            cx.fill(
                Rect::new(self.panel.x + t.px(16.0), self.adjustment.y, self.panel.w - 2 * t.px(16.0), t.hairline),
                RULE,
            );
            cx.fill(
                Rect::new(self.panel.x + t.px(16.0), self.footer.y, self.panel.w - 2 * t.px(16.0), t.hairline),
                RULE,
            );
        }
        self.stepper.draw(cx);
        self.navigation.draw_tabs(cx);
        let frame = r(0.0, 0.0, self.viewport.logical_width as f32, self.viewport.logical_height as f32);
        cx.canvas.stroke_rounded_rect(frame, 0.0, t.px_f32(1.0), INK);
    }

    fn gesture(&mut self, g: &Gesture) -> bool {
        if !self.conflicts.is_empty() {
            return false;
        }
        let mut changed = false;
        if let Some(list) = &mut self.selectors {
            let before = list.visual_state();
            if let Some(ListEvent::Tapped(i)) = list.on_gesture(g) {
                self.selected = Some(i);
                changed = true;
            }
            changed |= before != list.visual_state();
        }
        for (i, toggle) in self.toggles.iter_mut().enumerate() {
            if let Some(on) = toggle.on_gesture(g) {
                changed = true;
                if i == 0
                    && let Some(s) = &mut self.alignment
                {
                    s.disabled = if on { vec![0, 1] } else { Vec::new() };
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
        changed
    }
}

impl Screen for Controls {
    fn draw(&mut self, cx: &mut DrawCx) {
        let s = self
            .specimen
            .get_or_insert_with(|| Specimen::layout(cx.theme, self.bounds, cx.text, self.format, self.inherited));
        s.draw(cx);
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
        if let Some(s) = &mut self.specimen
            && s.gesture(&g)
        {
            cx.redraw();
        }
        Action::None
    }
}

#[cfg(test)]
mod tests;
