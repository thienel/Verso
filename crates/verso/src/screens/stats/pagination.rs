//! Statistics adds its session range, warning typography and capture format
//! to the same synchronous pager used by other lists.
use super::*;

impl Pages {
    pub(super) fn notice_context(&self) -> u64 {
        let owner = self.collection.gesture_owner(self.list);
        crate::ui::widgets::toast::context((
            owner.key,
            owner.revision,
            self.collection.displayed,
            self.collection.expanded,
            self.collection.bounds.available(),
        ))
    }

    pub(super) fn draw_stats(&mut self, screen: Rect, cx: &mut DrawCx) {
        self.draw_with_warning(screen, cx, sans(cx.theme, 11., Weight::Regular).gray(INK2));
    }
    pub(super) fn draw_history(&mut self, screen: Rect, cx: &mut DrawCx, total: usize) {
        if self.page_count() > 1 {
            let t = cx.theme;
            cx.fill(Rect { h: t.hairline, ..self.slot }, LINE);
            let first = self.visible_rows().start;
            let end = self.rows().last().map_or(first, |(i, _)| i + 1);
            cx.line(
                &format!("Sessions {}–{end} of {total}", first + 1),
                sans(t, 10., Weight::Regular).gray(INK2),
                Rect { w: self.slot.w - t.px(120.), ..self.slot },
                HAlign::Left,
            );
        }
        self.draw_stats(screen, cx);
    }
    #[cfg(feature = "desktop")]
    pub(super) fn capture_stats(&self) -> serde_json::Value {
        serde_json::json!({"page":self.collection.displayed,"pages":self.page_count(),"first":self.visible_rows().start,"list":rect_json(self.list),"expanded":self.collection.expanded,"counter":rect_json(self.widget().geometry.counter),"fit_error":self.widget().fit_error,"row_fit_error":self.row_fit_error()})
    }
}
