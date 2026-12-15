//! Static full-state processing text. The feature owns admission and completion.
use crate::geom::Rect;
use crate::gfx::TextStyle;
use crate::ui::widget::DrawCx;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
pub struct BusyDots {
    started: Option<Instant>,
}
impl BusyDots {
    pub fn start(now: Instant) -> Self {
        Self { started: Some(now) }
    }
    pub fn ensure_started(&mut self, now: Instant) {
        self.started.get_or_insert(now);
    }
    pub fn stop(&mut self) {
        self.started = None;
    }
    pub fn deadline(&self) -> Option<Instant> {
        None
    }
    pub fn on_tick(&mut self, _now: Instant) -> bool {
        false
    }
    pub fn draw_notice(&self, cx: &mut DrawCx, label: &str, rect: Rect) {
        self.draw_styled(cx, label, cx.theme.heading, rect);
    }
    pub fn draw_styled(&self, cx: &mut DrawCx, label: &str, style: TextStyle, rect: Rect) {
        cx.line(&format!("{label}…"), style, rect, crate::gfx::HAlign::Center);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_wait_has_no_animation_deadline_or_redraw() {
        let now = Instant::now();
        let mut wait = BusyDots::start(now);
        for seconds in [0, 5, 6, 60] {
            assert!(!wait.on_tick(now + std::time::Duration::from_secs(seconds)));
            assert_eq!(wait.deadline(), None);
        }
        wait.stop();
        assert_eq!(wait.deadline(), None);
    }
}
