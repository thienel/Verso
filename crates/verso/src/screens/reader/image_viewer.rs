//! The image viewer: a book picture full screen, opened by holding it on a
//! page. A bar along the bottom zooms in steps (−, the zoom, +), turns the
//! picture a quarter, trims or restores its blank margins (only when it has
//! some) and closes. A tap elsewhere hides or shows the bar. A drag pans a
//! zoomed picture once the finger lifts, so the panel redraws it once, in
//! grays, rather than in black and white under the finger.
//!
//! Refreshes: a new view (open, zoom, turn, trim) and closing are `Clean`,
//! as pictures on pages are; a pan and the bar are `Ui`.
mod picture;

use crate::document::ViewerImage;
use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon};
use crate::platform::RefreshMode;
use crate::screens::EventCx;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DIVIDER, FILL, INK, PAPER, RULE, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::IconButton;
use picture::{Picture, ZOOMS};

pub(super) struct ImageViewer {
    picture: Picture,
    screen: Rect,
    /// The bar (and the position box when zoomed) are shown.
    chrome: bool,
    bar: Rect,
    fit: IconButton,
    zoom_out: IconButton,
    zoom_in: IconButton,
    rotate: IconButton,
    trim: Option<IconButton>,
    close: IconButton,
    label: Rect,
    /// Where the touch on the picture started, for a tap or a pan.
    drag: Option<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    picture: picture::Resume,
    chrome: bool,
}
impl ImageViewer {
    /// `image` on `screen`, trimmed when that helps, with the
    /// bar shown.
    pub fn new(image: ViewerImage, screen: Rect, t: &Theme) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let wide = screen.w > screen.h;
        let bar = if wide {
            Rect::new(screen.right() - t.px(76.), screen.y, t.px(76.), screen.h)
        } else {
            Rect::new(screen.x, screen.bottom() - t.px(56.), screen.w, t.px(56.))
        };
        let area = if wide { Rect { w: screen.w - bar.w, ..screen } } else { Rect { h: screen.h - bar.h, ..screen } };
        let picture = Picture::new(image, area);
        let size = t.px(44.);
        let slot = |i: i32| {
            if wide {
                Rect::new(
                    bar.center().x - size / 2,
                    bar.y + size + (bar.h - size - 6 * size) / 2 + i * size,
                    size,
                    size,
                )
            } else {
                Rect::new(bar.center().x - t.px(142.) + i * t.px(48.), bar.center().y - size / 2, size, size)
            }
        };
        let button = |icon, r| {
            let mut b = IconButton::control(icon);
            b.place(r);
            b
        };
        let fit = button(Icon::ViewerFit, slot(0));
        let zoom_out = button(Icon::ZoomOut, slot(if wide { 3 } else { 1 }));
        let label = slot(2);
        let zoom_in = button(Icon::ZoomIn, slot(if wide { 1 } else { 3 }));
        let rotate = button(Icon::ViewerRotate, slot(4));
        let mut trim = button(Icon::Crop, slot(5));
        trim.enabled = picture.can_trim();
        let trim = Some(trim);
        let close = button(
            Icon::Close,
            Rect::new(if wide { bar.center().x - size / 2 } else { screen.right() - t.px(46.) }, screen.y, size, size),
        );
        let mut viewer =
            Self { picture, screen, chrome: true, bar, fit, zoom_out, zoom_in, rotate, trim, close, label, drag: None };
        viewer.enable();
        viewer
    }

    pub fn resume(&self) -> Resume {
        Resume { picture: self.picture.resume(), chrome: self.chrome }
    }
    pub fn restore(r: &Resume, screen: Rect, t: &Theme) -> Self {
        let mut v = Self::new(
            ViewerImage { width: 1, height: 1, pixels: crate::document::ViewerPixels::Gray8(vec![255]) },
            screen,
            t,
        );
        let area = if screen.w > screen.h {
            Rect { w: screen.w - v.bar.w, ..screen }
        } else {
            Rect { h: screen.h - v.bar.h, ..screen }
        };
        v.picture = Picture::restore(&r.picture, area);
        v.chrome = r.chrome;
        if let Some(trim) = &mut v.trim {
            trim.enabled = v.picture.can_trim();
        }
        v.enable();
        v
    }
    /// − and + stop at the ends of the zoom steps.
    fn enable(&mut self) {
        let zoom = self.picture.zoom();
        self.zoom_out.enabled = zoom > 0;
        self.zoom_in.enabled = zoom + 1 < ZOOMS.len();
    }

    fn buttons(&mut self) -> impl Iterator<Item = &mut IconButton> {
        [&mut self.fit, &mut self.zoom_out, &mut self.zoom_in, &mut self.rotate, &mut self.close]
            .into_iter()
            .chain(self.trim.as_mut())
    }

    fn pressed(&mut self) -> Vec<bool> {
        self.buttons().map(|b| b.is_pressed()).collect()
    }

    /// Handles a touch; true when the viewer closes.
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> bool {
        if let Gesture::Down(p) = *g {
            self.drag = (!self.chrome || (!self.bar.contains(p) && !self.close.rect().contains(p))).then_some(p);
        }
        if self.chrome {
            let before = self.pressed();
            let tapped = |b: &mut IconButton| b.on_gesture(g);
            let (out, zin, rotate, close) = (
                tapped(&mut self.zoom_out),
                tapped(&mut self.zoom_in),
                tapped(&mut self.rotate),
                tapped(&mut self.close),
            );
            let trim = self.trim.as_mut().is_some_and(tapped);
            let fit = tapped(&mut self.fit);
            if close {
                cx.refresh(self.screen, RefreshMode::Clean);
                return true;
            }
            let changed = match () {
                _ if fit => self.picture.fit(),
                _ if out || zin => self.picture.step_zoom(zin),
                _ if rotate => {
                    self.picture.rotate();
                    true
                }
                _ if trim => {
                    let before = self.picture.trimmed();
                    self.picture.toggle_trim();
                    let changed = before != self.picture.trimmed();
                    if changed {
                        cx.toast(
                            if self.picture.trimmed() { "White margins trimmed" } else { "Original margins restored" },
                            None,
                        );
                        if let Some(notice) = cx.toast.as_mut() {
                            notice.in_image_viewport();
                        }
                    }
                    changed
                }
                _ => false,
            };
            if changed {
                self.enable();
                cx.refresh(self.screen, RefreshMode::Clean);
            } else if self.pressed() != before {
                cx.redraw(); // pressed feedback
            }
        }
        let Some(start) = self.drag else { return false };
        match *g {
            Gesture::Tap(_) => {
                self.drag = None;
                self.chrome = !self.chrome;
                cx.redraw();
            }
            Gesture::Swipe { to: p, .. } | Gesture::Cancel(p) | Gesture::End(p) => {
                self.drag = None;
                let before = self.picture.view();
                self.picture.pan(p.x - start.x, p.y - start.y);
                if self.picture.view() != before {
                    cx.refresh(self.picture.view().dest, RefreshMode::Ui);
                }
            }
            _ => {}
        }
        false
    }

    pub fn capture_state(&self) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        serde_json::json!({"trim_action":if self.picture.trimmed() {"Restore"} else {"Trim"},"viewport":if self.screen.w>self.screen.h {[self.screen.w-self.bar.w,self.screen.h]} else {[self.screen.w,self.screen.h-self.bar.h]},"zoom":ZOOMS[self.picture.zoom()],"rotated":self.picture.rotated(),"trimmed":self.picture.trimmed(),"chrome":self.chrome,"crop":rect(self.picture.view().crop),"dest":rect(self.picture.view().dest),"fit":rect(self.fit.rect()),"in":rect(self.zoom_in.rect()),"out":rect(self.zoom_out.rect()),"rotate":rect(self.rotate.rect()),"trim":self.trim.as_ref().map(|b|rect(b.rect())),"close":rect(self.close.rect())})
    }
    #[cfg(test)]
    pub fn close_rect(&self) -> Rect {
        self.close.rect()
    }

    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.picture.draw(cx.canvas);
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        cx.fill(self.bar, PAPER);
        if !self.chrome {
            return;
        }

        if self.screen.w > self.screen.h {
            cx.fill(Rect { w: t.hairline, ..self.bar }, DIVIDER);
            cx.fill(Rect::new(self.bar.x, self.bar.y + t.px(44.), self.bar.w, t.hairline), RULE);
        } else {
            cx.fill(Rect { h: t.hairline, ..self.bar }, DIVIDER);
        }
        if self.picture.zoom() == 0 && !self.fit.is_pressed() {
            cx.canvas.fill_rounded_rect(self.fit.rect(), t.radius, FILL);
        }
        if let Some(trim) = &self.trim
            && self.picture.trimmed()
            && !trim.is_pressed()
        {
            // On: the margins are cut.
            cx.canvas.fill_rounded_rect(trim.rect(), t.radius, FILL);
        }
        for b in [&mut self.fit, &mut self.zoom_out, &mut self.zoom_in, &mut self.rotate, &mut self.close] {
            b.draw(cx);
        }
        if let Some(trim) = &self.trim {
            let r = trim.rect();
            let icon = t.px(18.);
            cx.icon(
                if self.picture.trimmed() { Icon::ViewerRestore } else { Icon::ViewerTrim },
                r.center_box(icon, icon),
                icon,
                if trim.enabled { INK } else { crate::ui::theme::DISABLED_TEXT },
            );
        }
        let zoom = ZOOMS[self.picture.zoom()];
        let label = if zoom == 1.0 { "Fit".to_owned() } else { format!("{zoom}×") };
        cx.line(
            &label,
            t.text(crate::ui::theme::TypeRole::Value).size(t.px_f32(14.)).gray(INK),
            self.label,
            HAlign::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::ViewerPixels;
    use crate::platform::Update;

    const SCREEN: Rect = Rect::new(0, 0, 600, 800);

    /// A gray picture with wide blank margins around a black square.
    fn viewer(t: &Theme) -> ImageViewer {
        let mut p = vec![255u8; 400 * 300];
        for y in 100..200 {
            p[y * 400 + 100..y * 400 + 300].fill(0);
        }
        ImageViewer::new(ViewerImage { width: 400, height: 300, pixels: ViewerPixels::Gray8(p) }, SCREEN, t)
    }

    /// Plays `gestures` and returns whether one closed the viewer, the
    /// forced refreshes and whether a redraw was asked for.
    fn play(v: &mut ImageViewer, t: &Theme, gestures: &[Gesture]) -> (bool, Vec<Update>, bool) {
        let (mut forced, mut redraw, mut closed) = (vec![], false, false);
        let mut cx = EventCx {
            theme: t,
            screen: SCREEN,
            now: std::time::Instant::now(),
            battery: None,
            dark: false,
            toast: &mut None,
            forced: &mut forced,
            needs_redraw: &mut redraw,
            swipe: &mut None,
        };
        for g in gestures {
            closed |= v.on_gesture(g, &mut cx);
        }
        (closed, forced, redraw)
    }

    fn tap(p: Point) -> [Gesture; 2] {
        [Gesture::Down(p), Gesture::Tap(p)]
    }

    #[test]
    fn a_tap_on_the_picture_toggles_the_bar_and_buttons_act() {
        let t = Theme::for_dpi(167);
        let mut v = viewer(&t);
        assert!(v.chrome && v.picture.trimmed() && v.trim.is_some());
        // Off the bar: the bar goes, with no forced refresh, and comes back.
        assert_eq!(play(&mut v, &t, &tap(Point::new(300, 300))), (false, vec![], true));
        assert!(!v.chrome);
        // Where the bar was, a hidden bar's buttons don't act.
        let zoom_in = v.zoom_in.rect().center();
        play(&mut v, &t, &tap(zoom_in));
        assert!(v.chrome);
        assert_eq!(v.picture.zoom(), 0);
        // Its buttons change the view with a clean refresh; the bar stays.
        let clean = vec![Update { rect: SCREEN, mode: RefreshMode::Clean }];
        assert_eq!(play(&mut v, &t, &tap(zoom_in)), (false, clean.clone(), true));
        assert_eq!((v.picture.zoom(), v.zoom_out.enabled, v.chrome), (1, true, true));
        let (rotate, trim, close) = (v.rotate.rect(), v.trim.as_ref().unwrap().rect(), v.close.rect());
        play(&mut v, &t, &tap(rotate.center()));
        play(&mut v, &t, &tap(trim.center()));
        assert!(v.picture.rotated() && !v.picture.trimmed());
        assert_eq!(play(&mut v, &t, &tap(close.center())), (true, clean, true));
    }

    #[test]
    fn explicit_margin_changes_replace_the_shared_notice_and_keep_stable_slots() {
        let t = Theme::for_dpi(300);
        for screen in [Rect::new(0, 0, 360, 480), Rect::new(0, 0, 480, 360)] {
            let mut v = ImageViewer::restore(&viewer(&t).resume(), screen, &t);
            let slot = v.trim.as_ref().unwrap().rect();
            let label = v.label;
            assert_eq!((slot.w, slot.h), (44, 44));
            if screen.w > screen.h {
                assert!(v.zoom_in.rect().y < label.y && label.y < v.zoom_out.rect().y);
                assert_eq!(slot.center().x, v.fit.rect().center().x);
            } else {
                assert!(v.zoom_out.rect().x < label.x && label.x < v.zoom_in.rect().x);
            }
            let mut toast = None;
            let mut forced = vec![];
            let mut redraw = false;
            let mut swipe = None;
            let mut cx = EventCx {
                theme: &t,
                screen,
                now: std::time::Instant::now(),
                battery: None,
                dark: false,
                toast: &mut toast,
                forced: &mut forced,
                needs_redraw: &mut redraw,
                swipe: &mut swipe,
            };
            assert!(cx.toast.is_none(), "automatic trim has no notice");
            let mut plain = ImageViewer::new(
                ViewerImage { width: 100, height: 100, pixels: ViewerPixels::Gray8(vec![120; 10_000]) },
                screen,
                &t,
            );
            for g in tap(plain.trim.as_ref().unwrap().rect().center()) {
                plain.on_gesture(&g, &mut cx);
            }
            assert!(cx.toast.is_none(), "unavailable trim has no success notice");
            for message in ["Original margins restored", "White margins trimmed"] {
                for g in tap(slot.center()) {
                    v.on_gesture(&g, &mut cx);
                }
                assert_eq!(cx.toast.as_ref().unwrap().text, message);
                assert_eq!(v.trim.as_ref().unwrap().rect(), slot);
                assert_eq!(v.label, label);
            }
            let message = cx.toast.as_ref().unwrap().text.clone();
            for g in tap(v.fit.rect().center()) {
                v.on_gesture(&g, &mut cx);
            }
            assert_eq!(cx.toast.as_ref().unwrap().text, message, "Fit does not replace feedback");
        }
    }

    #[test]
    fn a_drag_pans_a_zoomed_picture_once_on_lift() {
        let t = Theme::for_dpi(167);
        let mut v = viewer(&t);
        let (from, to) = (Point::new(300, 300), Point::new(400, 300));
        let drag = [
            Gesture::Down(from),
            Gesture::Move(Point::new(350, 300)),
            Gesture::Swipe { dir: crate::ui::gesture::Direction::Right, from, to },
        ];
        // At Fit there is nothing to pan.
        assert_eq!(play(&mut v, &t, &drag), (false, vec![], false));
        v.picture.step_zoom(true);
        v.picture.step_zoom(true);
        let before = v.picture.view();
        // Moving alone changes nothing; the lift pans with a Ui refresh.
        play(&mut v, &t, &drag[..2]);
        assert_eq!(v.picture.view(), before);
        let (closed, forced, _) = play(&mut v, &t, &drag[2..]);
        let after = v.picture.view();
        assert!(!closed && after.crop.x < before.crop.x, "{before:?} → {after:?}");
        assert_eq!(forced, vec![Update { rect: after.dest, mode: RefreshMode::Ui }]);
        // A held drag pans when it lifts too.
        play(&mut v, &t, &[Gesture::Down(to), Gesture::LongPress(to), Gesture::Move(from), Gesture::End(from)]);
        assert_eq!(v.picture.view(), before);
        assert!(v.chrome, "a drag isn't a tap");
    }
}

#[cfg(test)]
mod rotation_tests {
    use super::*;
    #[test]
    fn orientation_rebuild_preserves_zoom_rotation_trim_and_hidden_chrome() {
        let t = Theme::for_dpi(167);
        let image =
            ViewerImage { width: 400, height: 300, pixels: crate::document::ViewerPixels::Gray8(vec![120; 400 * 300]) };
        let mut v = ImageViewer::new(image, Rect::new(0, 0, 600, 800), &t);
        v.picture.step_zoom(true);
        v.picture.step_zoom(true);
        v.picture.rotate();
        v.chrome = false;
        let resume = v.resume();
        let wide = ImageViewer::restore(&resume, Rect::new(0, 0, 800, 600), &t);
        assert_eq!(wide.picture.zoom(), 2);
        assert!(wide.picture.rotated());
        assert!(!wide.chrome);
        let view = wide.picture.view();
        assert!(view.dest.right() <= wide.bar.x);
        assert_eq!(wide.picture.trimmed(), v.picture.trimmed());
    }
}
