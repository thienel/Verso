//! Frozen contextual draft diagrams. Values come from the current book; schematic
//! text never requests a live engine preview or becomes a saved reading position.
use super::*;

pub(super) fn draw_preview(
    cx: &mut DrawCx,
    r: Rect,
    l: &PageLayout,
    data: &BarData,
    margin: Option<usize>,
    rtl: bool,
    reading: bool,
) {
    let t = cx.theme;
    let font = if r.w > r.h { if r.w > t.px(180.) { 7. } else { 6.5 } } else { 6. };
    let line_h = t.px(font + 2.);
    let pad = (r.w as f32 * 0.045).round() as i32;
    let prog_h = t.px(6.);
    let top_h =
        if l.top.on { line_h + t.px(4.5) } else { 0 } + if l.progress == ProgressLine::Top { prog_h } else { 0 };
    let bottom_h =
        if l.bottom.on { line_h + t.px(4.5) } else { 0 } + if l.progress == ProgressLine::Bottom { prog_h } else { 0 };
    let text = Rect::new(r.x, r.y + t.px(6.) + top_h, r.w, r.h - t.px(12.) - top_h - bottom_h);
    cx.canvas.fill_rect(r, PAPER);
    let side = if margin.is_some() { t.px(20.) } else { (r.w as f32 * 0.11).round() as i32 };
    if reading {
        let prose = Rect::new(r.x + t.px(24.), text.y, r.w - t.px(48.), text.h);
        cx.paragraph("Call me Ishmael. Some years ago—never mind how long precisely—having little or no money in my purse, and nothing particular to interest me on shore, I thought I would sail about a little and see the watery part of the world.", t.text(TypeRole::Body).family(crate::gfx::Family::Serif).size(t.px_f32(12.)).leading(1.5), prose, HAlign::Left);
    } else {
        for area in [Rect::new(text.x, text.y, side, text.h), Rect::new(text.right() - side, text.y, side, text.h)] {
            cx.canvas.fill_rect(area, if margin == Some(2) { 0xee } else { 0xf7 });
        }
        if matches!(margin, Some(0 | 1)) {
            let h = t.px(12.);
            cx.canvas.fill_rect(
                Rect::new(text.x, if margin == Some(0) { text.y } else { text.bottom() - h }, text.w, h),
                ROW,
            );
        }
        let inset = side + if margin.is_some() { t.px(4.) } else { 0 };
        let fractions: [&[f32]; 5] = [
            &[0.86, 1., 1., 1., 0.76],
            &[0.86, 1., 1., 1., 1., 0.64],
            &[0.86, 1., 1., 1., 0.7],
            &[0.86, 1., 1., 1., 1., 0.58],
            &[0.86, 1., 1., 0.8],
        ];
        let mut y = text.y + t.px(6.);
        for paragraph in fractions {
            for (i, f) in paragraph.iter().enumerate() {
                if y + t.px(2.) > text.bottom() {
                    break;
                }
                let w = text.w - 2 * inset;
                let indent = if i == 0 { w / 10 } else { 0 };
                cx.canvas.fill_rect(
                    Rect::new(text.x + inset + indent, y, ((w - indent) as f32 * f).round() as i32, t.px(2.)),
                    0x55,
                );
                y += t.px(6.);
            }
            y += t.px(4.);
        }
    }
    for (bar, y) in [(&l.top, r.y + t.px(6.)), (&l.bottom, r.bottom() - t.px(6.) - line_h)] {
        if bar.on {
            for (s, cell) in Rect::new(r.x + pad, y, r.w - 2 * pad, line_h).columns(3, t.px(2.)).into_iter().enumerate()
            {
                if let Some(text) = bar.slots[s].and_then(|item| data.text(item)) {
                    cx.line(
                        &format!("{}{}", text.head, text.tail),
                        t.text(TypeRole::Body).size(t.px_f32(font)),
                        cell,
                        [HAlign::Left, HAlign::Center, HAlign::Right][s],
                    );
                }
            }
        }
    }
    if l.progress != ProgressLine::Off {
        let y = if l.progress == ProgressLine::Top { text.y - t.px(3.) } else { text.bottom() + t.px(3.) };
        let line = Rect::new(r.x + pad, y, r.w - 2 * pad, t.px(1.5));
        cx.canvas.fill_rect(line, DIVIDER);
        let filled = line.w * data.progress.min(10000) as i32 / 10000;
        cx.canvas.fill_rect(Rect { x: if rtl { line.right() - filled } else { line.x }, w: filled, ..line }, INK);
        if l.chapter_marks {
            for entry in data.toc {
                if data.pages > 0 {
                    let offset = line.w * entry.page as i32 / data.pages as i32;
                    let x = if rtl { line.right() - offset } else { line.x + offset };
                    cx.canvas.fill_rect(Rect::new(x, y - t.px(2.), t.hairline, t.px(6.)), INK);
                }
            }
        }
    }
    if margin == Some(2) {
        for x in [r.x, r.right() - side] {
            arrows(cx, Rect::new(x, text.center().y - t.px(4.), side, t.px(8.)));
        }
    }
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}
pub(super) fn draw_margin_diagram(cx: &mut DrawCx, r: Rect, margin: usize) {
    let t = cx.theme;
    cx.canvas.fill_rect(r, PAPER);
    let side = t.px(22.);
    let band = t.px(14.);
    let areas = match margin {
        0 => vec![Rect::new(r.x, r.y, r.w, band)],
        1 => vec![Rect::new(r.x, r.bottom() - band, r.w, band)],
        _ => vec![Rect::new(r.x, r.y, side, r.h), Rect::new(r.right() - side, r.y, side, r.h)],
    };
    for a in areas {
        cx.canvas.fill_rect(a, 0xee);
        cx.canvas.stroke_rounded_rect(a, 0., t.hairline as f32, INK);
        arrows(cx, Rect::new(a.x, r.center().y - t.px(4.), a.w, t.px(8.)));
    }
    let text = r.inset_xy(side + t.px(6.), t.px(12.));
    let mut y = text.y + t.px(12.);
    for (i, f) in [0.86, 1., 1., 0.72, 0.86, 1., 0.66].iter().enumerate() {
        let indent = if i == 0 || i == 4 { t.px(6.) } else { 0 };
        cx.canvas.fill_rect(Rect::new(text.x + indent, y, ((text.w - indent) as f32 * f) as i32, t.px(2.)), SECONDARY);
        y += t.px(6.5);
    }
    cx.canvas.stroke_rounded_rect(r, t.px_f32(2.), t.hairline as f32, INK);
}
fn arrows(cx: &mut DrawCx, r: Rect) {
    let t = cx.theme;
    let edge = t.px(3.);
    cx.hline(r.center().y, r.x + edge, r.right() - edge, t.hairline, INK);
    cx.icon(Icon::ArrowLeft, Rect::new(r.x, r.y, t.px(9.), r.h), t.px(9.), INK);
    cx.icon(Icon::ChevronRight, Rect::new(r.right() - t.px(9.), r.y, t.px(9.), r.h), t.px(9.), INK);
}
