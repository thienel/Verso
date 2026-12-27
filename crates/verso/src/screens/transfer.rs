//! Wi-Fi transfer: where to open the web
//! app, its code, and what has arrived. The server runs only while this
//! screen is open: Done, sleep, an exit (for USB too) or 10 minutes without
//! a request stop it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Icon, Weight};
use crate::library::worker::{CoverPause, Worker as LibraryWorker};
use crate::platform::Waker;
use crate::screens::dictionaries::confirm::Confirmation;
use crate::screens::paged_list::Pages;
use crate::screens::{Action, EventCx, Screen};
use crate::store::Store;
use crate::transfer::{Activity, Device, Failure, Phase, Session, Snapshot, Stop};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK2, LINE, PAPER, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind};
use verso_update::launcher::{self, EXIT_RESTART};

/// Measured allocations, shared by rendering and focused geometry evidence.
#[derive(Clone, Copy)]
struct FailureGroup {
    icon: Rect,
    heading: Rect,
    note: Rect,
    action: Rect,
    bounds: Rect,
}
fn failure_group(
    t: &Theme,
    text: &mut crate::gfx::TextRenderer,
    area: Rect,
    heading: &str,
    note: &str,
    action: bool,
) -> FailureGroup {
    let width = (area.w - t.px(32.)).min(t.px(320.));
    let heading_h =
        text.measure(heading, t.heading.family(Family::Serif).size(t.px_f32(21.)), Some(width as f32)).1.ceil() as i32;
    let note_h = text.measure(note, t.body.size(t.px_f32(12.)).gray(INK2), Some(width as f32)).1.ceil() as i32;
    let height = t.px(28. + 16. + 12.) + heading_h + note_h + if action { t.px(24. + 40.) } else { 0 };
    let bounds = area.center_box(width, height);
    let icon = Rect::new(area.x + area.w / 2 - t.px(14.), bounds.y, t.px(28.), t.px(28.));
    let heading = Rect::new(bounds.x, icon.bottom() + t.px(16.), width, heading_h);
    let note = Rect::new(bounds.x, heading.bottom() + t.px(12.), width, note_h);
    let action = Rect::new(
        area.x + area.w / 2 - t.px(64.),
        note.bottom() + t.px(24.),
        t.px(128.),
        if action { t.px(40.) } else { 0 },
    );
    FailureGroup { icon, heading, note, action, bounds }
}
fn activity_row_height(t: &Theme, text: &mut crate::gfx::TextRenderer, landscape: bool) -> i32 {
    if !landscape {
        return t.px(58.);
    }
    let name = text.measure("Ag", t.body.size(t.px_f32(10.)).weight(Weight::SemiBold), None).1.ceil() as i32;
    let status = text.measure("Ag", t.small.size(t.px_f32(9.)), None).1.ceil() as i32;
    (t.px(7. + 3. + 7.) + name + status).max(t.px(46.))
}

pub struct TransferScreen {
    screen: Rect,
    pages: Pages,
    session: Session,
    /// Pauses library cover work while this screen is open; released on Done/Drop.
    cover_pause: Option<CoverPause>,
    /// Rescanned after Done when the Files tab changed a library folder.
    library: LibraryWorker,
    snapshot: Snapshot,
    revision: u64,
    /// A phase forced for a simulator capture: nothing runs.
    forced: bool,
    store: Store,
    /// Where to open the page, the QR code and the code; the left column in
    /// landscape.
    info: Rect,
    /// What arrived; below in portrait, the right column in landscape.
    list: Rect,
    done: Button,
    /// Try again, or Start again after a stop.
    again: Button,
    /// Shown when Done is tapped while an upload is still being received.
    confirm_stop: Option<ConfirmStop>,
    /// Shown on Done after Verso's live data was edited (developer mode).
    restart_sheet: Option<RestartSheet>,
    /// The launcher can start Verso again (protocol 2). Otherwise the
    /// Restart sheet offers Exit, and the person opens Verso again.
    can_restart: bool,
    /// Done was tapped: "Stopping…" is on screen, then the session closes.
    closing: bool,
    close_deadline: Option<Instant>,
    /// Restart (or Exit) was chosen on the Restart sheet: closing leaves
    /// Verso without saving.
    restarting: bool,
    /// The Restart sheet was shown since Done was tapped.
    restart_offered: bool,
    /// The name this session advertises, from `Settings::hostname`.
    asked_hostname: String,
    /// The QR code and the link it holds.
    qr: Option<(String, qrcode::QrCode)>,
}

/// Confirmation sheet shown when tapping Done during an active upload.
const STOP_MESSAGE: &str = "A file is still being received. Stopping now will cancel it.";

struct ConfirmStop {
    decision: Confirmation<()>,
}
impl std::ops::Deref for ConfirmStop {
    type Target = Confirmation<()>;
    fn deref(&self) -> &Self::Target {
        &self.decision
    }
}
impl ConfirmStop {
    fn new(t: &Theme, screen: Rect) -> Self {
        let mut decision = Confirmation::new(t, screen, (), "Stop Wi-Fi transfer?", STOP_MESSAGE.into());
        decision.cancel.label = "Keep waiting".into();
        decision.delete.label = "Stop".into();
        Self { decision }
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        self.decision.draw(cx);
    }
    fn on_gesture(&mut self, g: &Gesture) -> Option<bool> {
        self.decision.on_gesture(g)
    }
}

/// "Restart Verso to apply changes": Done after a developer wrote into
/// Verso's live data, which Verso holds in memory and saves over on exit.
struct RestartSheet {
    decision: Confirmation<()>,
}
impl std::ops::Deref for RestartSheet {
    type Target = Confirmation<()>;
    fn deref(&self) -> &Self::Target {
        &self.decision
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestartChoice {
    /// The sheet was closed: back to the screen, still serving.
    Dismiss,
    Later,
    Restart,
}

impl RestartSheet {
    fn new(t: &Theme, screen: Rect, can_restart: bool) -> Self {
        let message = if can_restart {
            "You changed Verso’s data over Wi-Fi. Verso reads it when it starts, and until then it may save over your changes. Restart now to apply them."
        } else {
            "You changed Verso’s data over Wi-Fi. Exit Verso and open it again to apply your changes; until then it may save over them. Exit doesn’t save."
        };
        let mut decision = Confirmation::new(t, screen, (), "Restart Verso to apply changes", message.into());
        decision.cancel.label = "Later".into();
        decision.delete.label = if can_restart { "Restart" } else { "Exit" }.into();
        Self { decision }
    }

    fn draw(&mut self, cx: &mut DrawCx) {
        self.decision.draw(cx);
    }
    fn on_gesture(&mut self, g: &Gesture) -> Option<RestartChoice> {
        // Outside returns to serving; Later is a distinct explicit choice.
        if self.decision.delete.on_gesture(g) {
            return Some(RestartChoice::Restart);
        }
        if self.decision.cancel.on_gesture(g) {
            return Some(RestartChoice::Later);
        }
        self.decision.on_gesture(g).map(|_| RestartChoice::Dismiss)
    }
}

impl TransferScreen {
    pub fn new(t: &Theme, screen: Rect, store: Store, waker: Waker) -> Self {
        let device = Device::current(&store);
        Self::with_device(t, screen, store, device, waker)
    }

    pub(crate) fn with_device(t: &Theme, screen: Rect, store: Store, device: Device, waker: Waker) -> Self {
        let v = ReferenceViewport::new(screen);
        let theme = crate::screens::settings::shell::theme(t, screen);
        let t = &theme;
        let (info, list) = if screen.w > screen.h {
            (v.rect(14., 70., 231., 260.), v.rect(272., 60., 196., 270.))
        } else {
            (v.rect(16., 70., 328., 216.), v.rect(16., 286., 328., 150.))
        };
        let mut done = Button::control("Done", ButtonKind::Text);
        done.place(v.rect(v.logical_width as f32 - 76., 2., 60., 44.), t);
        let mut again = Button::control("Try again", ButtonKind::Primary);
        again.place(v.rect(v.logical_width as f32 / 2. - 64., v.logical_height as f32 / 2. + 48., 128., 40.), t);
        let settings = store.settings();
        let forced = device.forced.is_some();
        if device.edited {
            store.note_live_data_edit();
        }
        let library = store.library_worker(waker.clone());
        let cover_pause = Some(library.pause_covers());
        let session = Session::start(
            Arc::new(device),
            store.clone(),
            library.clone(),
            waker,
            settings.hostname.clone(),
            settings.developer,
        );
        let snapshot = session.snapshot();
        let revision = session.revision();
        let mut this = Self {
            screen,
            pages: Pages::new(0x77),
            session,
            cover_pause,
            library,
            snapshot,
            revision,
            forced,
            store,
            info,
            list,
            done,
            again,
            confirm_stop: None,
            restart_sheet: None,
            can_restart: launcher::protocol() >= 2,
            closing: false,
            close_deadline: None,
            restarting: false,
            restart_offered: false,
            asked_hostname: settings.hostname,
            qr: None,
        };
        this.sync();
        this
    }

    /// Stops the session, resumes cover work, and rescans what the web app
    /// changed: the library after Files tab changes in a library folder, the
    /// dictionary catalog after dictionary changes. Without a library rescan,
    /// sleep pictures are still looked at: their folder is outside the
    /// library, and a pass that finds nothing new is cheap. Not when restarting:
    /// the rescans would save, and the next start scans anyway.
    fn finish(&mut self) {
        self.session.close();
        self.cover_pause = None;
        if self.restarting {
            return;
        }
        if self.session.library_changed() {
            log::info!("Wi-Fi transfer: library files changed, rescanning");
            self.library.rescan();
        } else {
            self.library.prepare_sleep_pictures();
        }
        if self.session.dictionaries_changed()
            && let Some(service) = self.store.dictionary_service.get()
        {
            service.rescan();
        }
    }

    fn begin_closing(&mut self) {
        self.closing = true;
        self.close_deadline = Some(Instant::now() + Duration::from_secs(10));
        self.session.stop(Stop::Done);
        self.session.retry_cleanup();
        self.done.label = if self.restarting { "Restarting…" } else { "Stopping…" }.into();
        self.done.enabled = false;
    }

    /// Done, once no upload is in the way: closes, or first asks to restart
    /// when Verso's live data was edited.
    fn leave(&mut self, cx: &mut EventCx) {
        if self.store.live_data_edited() {
            self.restart_offered = true;
            self.restart_sheet = Some(RestartSheet::new(cx.theme, self.screen, self.can_restart));
        } else {
            self.begin_closing();
        }
    }

    /// Reads the session again; true if anything visible changed.
    fn refresh(&mut self) -> bool {
        let revision = self.session.revision();
        if revision == self.revision {
            return false;
        }
        self.revision = revision;
        self.snapshot = self.session.snapshot();
        self.sync();
        self.remember_hostname();
        true
    }

    fn sync(&mut self) {
        if self.snapshot.activity.is_empty() {
            self.pages = Pages::new(0x77);
        }
        self.again.label = match self.snapshot.phase {
            Phase::Stopped(_) => "Start again",
            _ => "Try again",
        }
        .into();
        let url = self.snapshot.qr_url();
        if self.qr.as_ref().map(|(u, _)| u) != url.as_ref() {
            self.qr = url.and_then(|url| {
                let code = qrcode::QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::M).ok()?;
                Some((url, code))
            });
        }
    }

    /// Keeps the name the responder won (`verso-2` after a conflict), as
    /// the SSH row does, so the Kindle keeps its name next time.
    fn remember_hostname(&self) {
        if self.store.live_data_edited() {
            return; // It would save over a hand-edited settings.json.
        }
        // Only over the name this session asked for: asked while
        // settings.json couldn't be read, that was the default, and the
        // saved name is someone's own.
        if self.store.settings().hostname != self.asked_hostname {
            return;
        }
        self.store.remember_hostname(self.snapshot.hostname.as_deref());
    }

    fn has_again(&self) -> bool {
        matches!(self.snapshot.phase, Phase::NoNetwork | Phase::Stopped(_) | Phase::Failed(_))
    }

    /// The heading and note shown instead of the address, if not ready.
    fn message(&self) -> Option<(&'static str, String)> {
        let device = crate::platform::device_name();
        let saved = || format!("Verso uses the networks saved in {device} settings.");
        Some(match self.snapshot.phase {
            Phase::Ready => return None,
            Phase::Stopping(_) => ("Stopping Wi-Fi transfer…", "Waiting for session cleanup.".into()),
            Phase::Failed(Failure::Shutdown) => (
                "Transfer cleanup failed",
                "The service stop could not be confirmed. Wi-Fi shutdown was aborted.".into(),
            ),
            Phase::Starting => ("Turning on Wi-Fi…", saved()),
            Phase::Waiting => ("Waiting for Wi-Fi to connect…", saved()),
            Phase::NoNetwork => {
                ("Wi-Fi hasn’t connected", format!("Check the network in {device} settings, then try again."))
            }
            Phase::Stopped(Stop::Idle) => {
                ("Wi-Fi transfer stopped", "It stops after 10 minutes without activity, to save battery.".into())
            }
            Phase::Stopped(Stop::Done) => ("Wi-Fi transfer stopped", "Session cleanup completed.".into()),
            Phase::Stopped(Stop::RadioOff) => {
                ("Wi-Fi transfer stopped", "Stopped for Wi-Fi shutdown. Start again to request a new session.".into())
            }
            Phase::Stopped(Stop::Slept) => ("Wi-Fi transfer stopped", format!("It stops while the {device} sleeps.")),
            Phase::Failed(Failure::Wifi) => {
                ("Couldn’t turn on Wi-Fi", format!("Try again, or turn Wi-Fi on in {device} settings."))
            }
            Phase::Failed(Failure::PortInUse) => {
                ("Port 80 is in use", format!("Another program on the {device} is using it."))
            }
            Phase::Failed(Failure::Server) => {
                ("Couldn’t start Wi-Fi transfer", "Try again. verso.log has the details.".into())
            }
        })
    }

    fn draw_ready(&self, cx: &mut DrawCx) {
        let t = cx.theme;
        let b = self.info;
        let landscape = self.screen.w > self.screen.h;
        let style =
            |size, strong| t.body.size(t.px_f32(size)).weight(if strong { Weight::SemiBold } else { Weight::Regular });
        cx.line(
            "On your phone or computer, open",
            style(if landscape { 10. } else { 12. }, false).gray(INK2),
            Rect::new(b.x, b.y, b.w, t.px(18.)),
            HAlign::Center,
        );
        let (first, second) = match (self.snapshot.name_url(), self.snapshot.ip_url()) {
            (Some(name), ip) => (name, ip.map(|ip| format!("or {ip}"))),
            (None, Some(ip)) => (ip, None),
            _ => return,
        };
        cx.line(
            &first,
            style(if landscape { 12. } else { 17. }, true),
            Rect::new(b.x, b.y + t.px(25.), b.w, t.px(24.)),
            HAlign::Center,
        );
        if let Some(ip) = second {
            cx.line(&ip, style(12., false).gray(INK2), Rect::new(b.x, b.y + t.px(52.), b.w, t.px(18.)), HAlign::Center);
        }
        let side = t.px(if landscape { 76. } else { 100. });
        let y = b.y + t.px(if landscape { 83. } else { 91. });
        let x = if landscape { b.x + (b.w - side) / 2 } else { b.x + t.px(23.) };
        if let Some((_, qr)) = &self.qr {
            draw_qr(cx, Rect::new(x, y, side, side), qr);
        }
        let c = if landscape {
            Rect::new(b.x, y + side + t.px(8.), b.w, t.px(90.))
        } else {
            Rect::new(x + side + t.px(23.), y, b.w - side - t.px(46.), side)
        };
        let align = if landscape { HAlign::Center } else { HAlign::Left };
        cx.line("Pairing code", style(11., false).gray(INK2), Rect::new(c.x, c.y, c.w, t.px(16.)), align);
        cx.line(
            &self.snapshot.code,
            style(24., true).tracking(0.02),
            Rect::new(c.x, c.y + t.px(19.), c.w, t.px(32.)),
            align,
        );
        cx.paragraph(
            "Use the same Wi-Fi network.\nThe QR code includes the code.",
            style(if landscape { 9. } else { 10. }, false).gray(INK2),
            Rect::new(c.x, c.y + t.px(58.), c.w, t.px(35.)),
            align,
        );
    }
    fn draw_message(&mut self, cx: &mut DrawCx, heading: &str, note: &str) {
        let t = cx.theme;
        let area = if self.snapshot.activity.is_empty() { self.screen.split_top(t.px(48.)).1 } else { self.info };
        let group = failure_group(t, cx.text, area, heading, note, self.has_again());
        debug_assert!(area.contains_rect(&group.bounds), "Transfer failure content exceeds its allocation");
        cx.icon(Icon::PanelAlert, group.icon, t.px(28.), INK);
        cx.paragraph(heading, t.heading.family(Family::Serif).size(t.px_f32(21.)), group.heading, HAlign::Center);
        cx.paragraph(note, t.body.size(t.px_f32(12.)).gray(INK2), group.note, HAlign::Center);
        if self.has_again() {
            self.again.place(group.action, t);
            self.again.draw(cx);
        }
    }
    fn inactivity_footer(&self) -> bool {
        !self.closing
            && matches!(self.snapshot.phase, Phase::Ready | Phase::Waiting | Phase::NoNetwork)
            && self.session.idle_deadline().is_some()
    }
    fn draw_activity(&mut self, cx: &mut DrawCx) {
        let t = cx.theme;
        let landscape = self.screen.w > self.screen.h;
        // The lower-right allocation is free: the session footnote belongs to the left column.
        let l =
            if landscape { Rect { h: self.screen.bottom() - t.px(12.) - self.list.y, ..self.list } } else { self.list };
        let header = t.px(if landscape { 28. } else { 39. });
        if self.screen.w > self.screen.h {
            cx.fill(Rect::new(l.x - t.px(13.), l.y, t.hairline, l.h), LINE);
        } else {
            cx.hline(l.y, l.x, l.right(), t.hairline, LINE);
        }
        cx.line(
            "Activity",
            t.body.size(t.px_f32(13.)).weight(Weight::SemiBold),
            Rect::new(l.x, l.y, l.w / 2, header),
            HAlign::Left,
        );
        cx.line(
            "This session",
            t.small.size(t.px_f32(10.)).gray(INK2),
            Rect::new(l.x + l.w / 2, l.y, l.w / 2, header),
            HAlign::Right,
        );
        if self.snapshot.activity.is_empty() {
            cx.paragraph(
                "Books and dictionaries you send\nwill appear here.",
                t.body.size(t.px_f32(12.)).gray(INK2),
                Rect::new(l.x, l.y + t.px(47.), l.w, t.px(60.)),
                HAlign::Left,
            );
            return;
        }
        let area = Rect::new(l.x, l.y + header, l.w, l.h - header);
        let row_h = activity_row_height(t, cx.text, landscape);
        let capacity = ((area.h - t.control_target()) / row_h).max(1) as usize;
        self.pages.count_keep_page(area, self.snapshot.activity.len().div_ceil(capacity), self.revision, t);
        let start = (self.pages.collection.displayed - 1) * capacity;
        for (i, activity) in self.snapshot.activity.iter().skip(start).take(capacity).enumerate() {
            let row = Rect::new(area.x, area.y + i as i32 * row_h, area.w, row_h);
            let (name, status) = match activity {
                Activity::Receiving { name } => (name.clone(), "Receiving…".into()),
                Activity::Received { name, folder } => (name.clone(), format!("Received · {folder}")),
                Activity::Dictionary { name } => (name.clone(), "Installed".into()),
                Activity::Deleted { name } => (name.clone(), "Deleted".into()),
                Activity::Setting { label } => (label.clone(), "Saved".into()),
            };
            cx.icon(
                if matches!(activity, Activity::Receiving { .. }) { Icon::BookOpen } else { Icon::Check },
                Rect::new(row.x, row.y + t.px(10.), t.px(16.), t.px(16.)),
                t.px(15.),
                INK,
            );
            cx.line(
                &name,
                t.body.size(t.px_f32(10.)).weight(Weight::SemiBold),
                Rect::new(row.x + t.px(23.), row.y + t.px(7.), row.w - t.px(23.), t.px(20.)),
                HAlign::Left,
            );
            let status_y = if landscape {
                row.y
                    + t.px(10.)
                    + cx.text.measure("Ag", t.body.size(t.px_f32(10.)).weight(Weight::SemiBold), None).1.ceil() as i32
            } else {
                row.y + t.px(29.)
            };
            cx.line(
                &status,
                t.small.size(t.px_f32(9.)).gray(INK2),
                Rect::new(row.x + t.px(23.), status_y, row.w - t.px(23.), t.px(18.)),
                HAlign::Left,
            );
            cx.hline(row.bottom(), row.x, row.right(), t.hairline, LINE);
        }
        self.pages.draw(self.screen, cx);
    }
}

/// The QR code's modules, as large as fit in `rect`, on whole pixels.
/// Dark mode draws a tight 4-module white (canvas `INK`) quiet-zone plate
/// around dark (`PAPER`) modules so phones scan it on a black page.
fn draw_qr(cx: &mut DrawCx, rect: Rect, qr: &qrcode::QrCode) {
    let n = qr.width() as i32;
    let dark_mode = cx.canvas.is_dark();
    let pad = if dark_mode { 8 } else { 2 };
    let module = (rect.w.min(rect.h) / (n + pad)).max(1);
    let x0 = rect.x + (rect.w - module * n) / 2;
    let y0 = rect.y + (rect.h - module * n) / 2;
    let module_gray = if dark_mode {
        if let Some(plate) =
            Rect::new(x0 - 4 * module, y0 - 4 * module, (n + 8) * module, (n + 8) * module).intersect(&rect)
        {
            cx.fill(plate, INK);
        }
        PAPER
    } else {
        INK
    };
    let colors = qr.to_colors();
    for y in 0..n {
        let mut x = 0;
        while x < n {
            let dark = |x: i32| colors[(y * n + x) as usize] == qrcode::Color::Dark;
            if !dark(x) {
                x += 1;
                continue;
            }
            let start = x;
            while x < n && dark(x) {
                x += 1;
            }
            cx.fill(Rect::new(x0 + start * module, y0 + y * module, (x - start) * module, module), module_gray);
        }
    }
}

impl Screen for TransferScreen {
    fn owns_transfer(&self) -> bool {
        true
    }
    fn draw(&mut self, original: &mut DrawCx) {
        let theme = crate::screens::settings::shell::theme(original.theme, self.screen);
        let mut hints = Vec::new();
        let mut local = DrawCx::new(original.canvas, original.text, original.icons, &theme, &mut hints);
        let cx = &mut local;
        let v = ReferenceViewport::new(self.screen);
        cx.line(
            "Wi-Fi transfer",
            cx.theme.heading.family(Family::Serif).size(cx.theme.px_f32(19.)),
            v.rect(16., 0., v.logical_width as f32 - 90., 48.),
            HAlign::Left,
        );
        cx.hline(v.rect(0., 48., 1., 1.).y, self.screen.x, self.screen.right(), cx.theme.hairline, LINE);
        match self.message() {
            None => self.draw_ready(cx),
            Some((heading, note)) => self.draw_message(cx, heading, &note),
        }
        if self.snapshot.phase == Phase::Ready || !self.snapshot.activity.is_empty() {
            self.draw_activity(cx);
        }
        if self.inactivity_footer() {
            cx.line(
                "Transfer stops after 10 minutes without activity.",
                cx.theme.small.size(cx.theme.px_f32(10.)).gray(INK2),
                v.rect(
                    16.,
                    v.logical_height as f32 - 32.,
                    if self.screen.w > self.screen.h { 231. } else { v.logical_width as f32 - 32. },
                    26.,
                ),
                HAlign::Left,
            );
        }
        self.done.draw(cx);
        if let Some(sheet) = &mut self.confirm_stop {
            sheet.draw(cx);
        }
        if let Some(sheet) = &mut self.restart_sheet {
            sheet.draw(cx);
        }
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }

    fn on_gesture(&mut self, g: Gesture, original: &mut EventCx) -> Action {
        let theme = crate::screens::settings::shell::theme(original.theme, self.screen);
        let mut local = EventCx {
            theme: &theme,
            screen: original.screen,
            now: original.now,
            battery: original.battery,
            toast: original.toast,
            forced: original.forced,
            needs_redraw: original.needs_redraw,
            swipe: original.swipe,
            dark: original.dark,
        };
        let cx = &mut local;
        if self.closing {
            return Action::None;
        }
        cx.redraw();
        if let Some(sheet) = &mut self.restart_sheet {
            if sheet.decision.gesture_active() {
                sheet.decision.gesture(&g, cx, self.store.settings().pagination_swipe);
                return Action::None;
            }
            match sheet.on_gesture(&g) {
                Some(RestartChoice::Dismiss) => self.restart_sheet = None,
                Some(RestartChoice::Later) => {
                    self.restart_sheet = None;
                    cx.toast("Verso may save over your changes until it starts again.", None);
                    self.begin_closing();
                }
                Some(RestartChoice::Restart) => {
                    self.restart_sheet = None;
                    self.restarting = true;
                    self.begin_closing();
                }
                None => {
                    sheet.decision.gesture(&g, cx, self.store.settings().pagination_swipe);
                }
            }
            return Action::None;
        }
        if let Some(sheet) = &mut self.confirm_stop {
            if sheet.decision.gesture_active() {
                sheet.decision.gesture(&g, cx, self.store.settings().pagination_swipe);
                return Action::None;
            }
            match sheet.on_gesture(&g) {
                Some(true) => {
                    self.confirm_stop = None;
                    self.leave(cx);
                }
                Some(false) => self.confirm_stop = None,
                None => {
                    sheet.decision.gesture(&g, cx, self.store.settings().pagination_swipe);
                }
            }
            return Action::None;
        }
        if self.pages.active() {
            self.pages.gesture(&g, self.screen, self.store.settings().pagination_swipe, cx);
            return Action::None;
        }
        if self.done.on_gesture(&g) {
            if self.session.receiving() {
                self.confirm_stop = Some(ConfirmStop::new(cx.theme, self.screen));
            } else {
                self.leave(cx);
            }
            return Action::None;
        }
        if self.has_again() && self.again.on_gesture(&g) {
            match self.snapshot.phase {
                Phase::NoNetwork => self.session.retry(),
                _ => {
                    if !self.session.restart() {
                        cx.toast("Transfer cleanup must finish before a new session", None);
                    }
                }
            }
            self.refresh();
        }
        let theme = crate::screens::settings::shell::theme(cx.theme, self.screen);
        let mut local = EventCx {
            theme: &theme,
            screen: cx.screen,
            now: cx.now,
            battery: cx.battery,
            toast: cx.toast,
            forced: cx.forced,
            needs_redraw: cx.needs_redraw,
            swipe: cx.swipe,
            dark: cx.dark,
        };
        self.pages.gesture(&g, self.screen, self.store.settings().pagination_swipe, &mut local);
        Action::None
    }

    fn on_key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) -> Action {
        if !self.closing {
            if let Some(s) = &mut self.confirm_stop {
                s.decision.key(key, cx);
            } else if let Some(s) = &mut self.restart_sheet {
                s.decision.key(key, cx);
            } else {
                self.pages.key(key);
                cx.redraw();
            }
        }
        Action::None
    }
    fn on_text_input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if self.closing {
            return true;
        }
        if let Some(sheet) = &mut self.confirm_stop {
            if sheet.decision.input(input, cx) {
                self.confirm_stop = None;
            }
        } else if let Some(sheet) = &mut self.restart_sheet {
            if sheet.decision.input(input, cx) {
                self.restart_sheet = None;
            }
        } else {
            self.pages.text(input, cx);
        }
        true
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        self.session.set_battery(cx.battery);
        if self.refresh() {
            cx.redraw();
        }
    }

    /// The idle stop, IDLE after the last request.
    fn deadline(&self) -> Option<Instant> {
        [
            if self.closing { self.close_deadline } else { self.session.idle_deadline() },
            self.pages.deadline(),
            self.confirm_stop.as_ref().and_then(|s| s.decision.deadline()),
            self.restart_sheet.as_ref().and_then(|s| s.decision.deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.closing && self.close_deadline.is_some_and(|due| cx.now >= due) && !self.session.quiescent() {
            self.exit_refused();
            cx.toast("Transfer cleanup not acknowledged. Retry Done after it stops.", None);
            cx.redraw();
        }
        if self.session.idle_deadline().is_some_and(|due| cx.now >= due) {
            self.confirm_stop = None;
            self.restart_sheet = None;
            self.session.stop(Stop::Idle);
            self.refresh();
            cx.redraw();
        }
        if let Some(s) = &mut self.confirm_stop {
            s.decision.tick(cx);
        }
        if let Some(s) = &mut self.restart_sheet {
            s.decision.tick(cx);
        }
        if self.pages.tick(cx.now) {
            cx.redraw();
        }
        Action::None
    }

    fn on_sleep(&mut self) {
        self.confirm_stop = None;
        self.restart_sheet = None;
        self.session.stop(Stop::Slept);
        self.refresh();
    }

    fn on_wake(&mut self, _now: Instant) {
        self.refresh();
    }

    /// Exiting (also to connect USB) stops the server and puts Wi-Fi back.
    fn on_quit(&mut self) -> anyhow::Result<()> {
        anyhow::ensure!(self.session.close(), "Wi-Fi transfer cleanup not acknowledged");
        self.finish();
        Ok(())
    }

    /// Scripted screenshots wait for the start.
    fn busy(&self) -> bool {
        matches!(self.snapshot.phase, Phase::Starting | Phase::Stopping(_)) && !self.forced
    }

    fn has_pending_work(&self) -> bool {
        self.closing && self.session.quiescent()
    }

    /// The server is already stopped; the screen shows that and offers Done again.
    fn exit_refused(&mut self) {
        self.closing = false;
        self.close_deadline = None;
        self.restarting = false;
        self.done.label = "Done".into();
        self.done.enabled = true;
    }

    /// "Stopping…" is on screen: stop, then leave. Restart stops the server,
    /// closes the port and puts Wi-Fi back like Done, then leaves Verso
    /// with nothing more saved (`Store::freeze`), so it reads the edits when
    /// the launcher starts it again.
    fn run_pending_work(&mut self, cx: &mut EventCx) -> Action {
        // A Files tab delete notes its live-data edit only once it ends,
        // which can be as the session closes, after Done looked.
        if !self.session.quiescent() {
            return Action::None;
        }
        if !self.session.close() {
            self.exit_refused();
            self.refresh();
            cx.toast("Wi-Fi transfer cleanup failed. Retry Done to stop the remaining dependency.", None);
            cx.redraw();
            return Action::None;
        }
        if !self.restarting && !self.restart_offered && self.store.live_data_edited() {
            self.exit_refused();
            self.restart_offered = true;
            self.restart_sheet = Some(RestartSheet::new(cx.theme, self.screen, self.can_restart));
            self.refresh();
            cx.redraw();
            return Action::None;
        }
        self.finish();
        if !self.restarting {
            return Action::Pop;
        }
        self.store.freeze();
        let code = if self.can_restart { EXIT_RESTART } else { 0 };
        log::info!("Wi-Fi transfer: leaving to apply edits to Verso's data (exit code {code})");
        Action::ExitWith(code)
    }
}

/// The stop and restart sheets, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    let theme = crate::screens::settings::shell::theme(t, screen);
    let mut stop = ConfirmStop::new(&theme, screen);
    let mut result = vec![stop.decision.fit_parts(&theme, text, "ConfirmStop")];
    for can_restart in [true, false] {
        let mut sheet = RestartSheet::new(&theme, screen, can_restart);
        result.push(sheet.decision.fit_parts(&theme, text, "RestartSheet"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::gfx::Canvas;
    use crate::transfer::fake::{Net, device as fake_device, free_port};
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::sync::Mutex;
    use std::time::Duration;

    fn tap(screen: &mut TransferScreen, point: Point, cx: &mut EventCx) -> Action {
        screen.on_gesture(Gesture::Down(point), cx);
        screen.on_gesture(Gesture::Tap(point), cx)
    }

    fn pending(screen: &mut TransferScreen, cx: &mut EventCx) -> Action {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !screen.session.quiescent() {
            assert!(Instant::now() < deadline, "actual asynchronous cleanup acknowledgement");
            std::thread::yield_now();
        }
        screen.run_pending_work(cx)
    }

    #[test]
    fn done_during_upload_asks_then_cancels_and_deletes_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let books_dir = dir.path().join("books");
        std::fs::create_dir_all(&books_dir).unwrap();
        let store = Store::at(dir.path().join("data"));
        store.save_library_folders(vec![books_dir.clone()]).unwrap();
        let net = Arc::new(Mutex::new(Net { wifi: true, address: Some(Ipv4Addr::LOCALHOST), ..Net::default() }));
        let port = free_port();
        let mut dev = fake_device(&net, dir.path().join("markers"));
        dev.listen = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let theme = Theme::for_dpi(300);
        let bounds = Rect::new(0, 0, 1272, 1696);
        let mut screen = TransferScreen::with_device(&theme, bounds, store, dev, Waker::new(|| {}));

        let started = Instant::now();
        while screen.session.snapshot().phase != Phase::Ready {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        screen.refresh();
        assert!(screen.inactivity_footer(), "real serving session has an idle deadline");
        for phase in [
            Phase::Starting,
            Phase::Failed(Failure::Server),
            Phase::Failed(Failure::Shutdown),
            Phase::Stopping(Stop::Done),
            Phase::Stopped(Stop::Idle),
        ] {
            screen.snapshot.phase = phase;
            assert!(!screen.inactivity_footer(), "no active countdown claim in {phase:?}");
        }
        screen.snapshot.phase = Phase::Ready;
        let code = screen.session.snapshot().code;

        // Sign in and start an upload that stalls mid-body.
        let mut login = TcpStream::connect(("127.0.0.1", port)).unwrap();
        login.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = format!("{{\"code\":\"{code}\"}}");
        let req = format!(
            "POST /api/login HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Verso-Request: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        login.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        login.read_to_string(&mut resp).unwrap();
        let cookie = resp.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap();

        let encoded_folder: String = books_dir
            .to_str()
            .unwrap()
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let mut upload = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let head = format!(
            "PUT /api/books?folder={encoded_folder}&name=Stalled.epub HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {cookie}\r\nX-Verso-Request: 1\r\nContent-Length: 500000\r\n\r\n"
        );
        upload.write_all(head.as_bytes()).unwrap();
        let mut chunk = Vec::from(*b"PK\x03\x04");
        chunk.extend(vec![0u8; 70_000]);
        upload.write_all(&chunk).unwrap();

        let part = books_dir.join(".verso-upload.part");
        let started = Instant::now();
        while !part.exists() || !screen.session.receiving() {
            assert!(started.elapsed() < Duration::from_secs(5), "upload didn't enter receiving state");
            std::thread::sleep(Duration::from_millis(10));
        }

        let mut toast = None;
        let mut forced = Vec::new();
        let mut needs_redraw = false;
        let mut cx = EventCx {
            theme: &theme,
            screen: bounds,
            now: Instant::now(),
            battery: None,
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
            dark: false,
        };

        // Tapping Done during an upload opens the confirmation sheet instead of closing.
        let done_pt = screen.done.rect().center();
        tap(&mut screen, done_pt, &mut cx);
        assert!(screen.confirm_stop.is_some());
        assert!(!screen.closing);
        assert!(part.exists());

        // Keep waiting dismisses the sheet and leaves the upload running.
        assert!(!screen.inactivity_footer(), "in-flight request suspends the idle deadline");
        let keep_pt = screen.confirm_stop.as_ref().unwrap().cancel.rect().center();
        tap(&mut screen, keep_pt, &mut cx);
        assert!(screen.confirm_stop.is_none());
        assert!(!screen.closing);
        assert!(screen.session.receiving());

        // Done → Stop cancels the upload, deletes its part file, and pops.
        tap(&mut screen, done_pt, &mut cx);
        let stop_pt = screen.confirm_stop.as_ref().unwrap().delete.rect().center();
        tap(&mut screen, stop_pt, &mut cx);
        assert!(screen.closing);
        assert!(matches!(pending(&mut screen, &mut cx), Action::Pop));
        assert!(!part.exists(), "confirmed stop deletes the part file");
        assert!(!books_dir.join("Stalled.epub").exists());
        assert!(!screen.session.receiving());
    }

    /// A screen whose session shows a phase without serving, over its own
    /// data folder.
    fn idle_screen(edited: bool, can_restart: bool) -> (tempfile::TempDir, Store, TransferScreen) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        let net = Arc::new(Mutex::new(Net { wifi: true, address: Some(Ipv4Addr::LOCALHOST), ..Net::default() }));
        let mut dev = fake_device(&net, dir.path().join("markers"));
        dev.forced = Some(Phase::Stopped(Stop::Idle));
        dev.edited = edited;
        let theme = Theme::for_dpi(300);
        let mut screen =
            TransferScreen::with_device(&theme, Rect::new(0, 0, 1272, 1696), store.clone(), dev, Waker::new(|| {}));
        screen.can_restart = can_restart;
        (dir, store, screen)
    }

    #[test]
    fn done_prepares_sleep_pictures_without_a_library_change() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data")).with_panel((30, 40));
        store.update_settings(|s| s.sleep_show = crate::store::SleepShow::Pictures).unwrap();
        let net = Arc::new(Mutex::new(Net { wifi: true, address: Some(Ipv4Addr::LOCALHOST), ..Net::default() }));
        let mut device = fake_device(&net, dir.path().join("markers"));
        device.forced = Some(Phase::Stopped(Stop::Idle));
        let bounds = Rect::new(0, 0, 1272, 1696);
        let theme = Theme::for_dpi(300);
        std::fs::create_dir_all(store.sleep_dir()).unwrap();
        let add = |name| image::GrayImage::new(10, 10).save(store.sleep_dir().join(name)).unwrap();
        add("a.png");
        let mut screen = TransferScreen::with_device(&theme, bounds, store.clone(), device, Waker::new(|| {}));
        let ready = |screen: &TransferScreen, count| {
            let started = Instant::now();
            while screen.library.sleep_pictures().ready.len() != count {
                assert!(started.elapsed() < Duration::from_secs(10), "{count} pictures never ready");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // Let the first pass finish, so only Done can find the next picture.
        screen.cover_pause = None;
        ready(&screen, 1);
        add("b.png");
        screen.finish();
        assert!(!screen.session.library_changed());
        ready(&screen, 2);
    }

    #[test]
    fn done_after_live_data_edits_offers_restart_and_leaves_without_saving() {
        let theme = Theme::for_dpi(300);
        let bounds = Rect::new(0, 0, 1272, 1696);
        let mut toast = None;
        let mut forced = Vec::new();
        let mut needs_redraw = false;
        let mut cx = EventCx {
            theme: &theme,
            screen: bounds,
            now: Instant::now(),
            battery: None,
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
            dark: false,
        };

        // Without edits, Done just closes.
        let (_dir, _store, mut plain) = idle_screen(false, true);
        let done = plain.done.rect().center();
        tap(&mut plain, done, &mut cx);
        assert!(plain.restart_sheet.is_none() && plain.closing);
        assert!(matches!(pending(&mut plain, &mut cx), Action::Pop));

        // With edits: the sheet; closing it goes back to the screen.
        let (dir, store, mut screen) = idle_screen(true, true);
        assert!(store.live_data_edited());
        tap(&mut screen, done, &mut cx);
        let sheet = screen.restart_sheet.as_ref().expect("the Restart sheet");
        assert_eq!(sheet.delete.label, "Restart");
        tap(&mut screen, Point::new(bounds.w / 2, 40), &mut cx);
        assert!(screen.restart_sheet.is_none() && !screen.closing, "dismissed");

        // Restart: nothing more is saved, and the launcher starts Verso again.
        tap(&mut screen, done, &mut cx);
        let restart = screen.restart_sheet.as_ref().unwrap().delete.rect().center();
        tap(&mut screen, restart, &mut cx);
        assert!(screen.closing && screen.restarting);
        assert_eq!(screen.done.label, "Restarting…");
        assert!(matches!(pending(&mut screen, &mut cx), Action::ExitWith(EXIT_RESTART)));
        let settings = dir.path().join("data/settings.json");
        std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
        std::fs::write(&settings, "{\"developer\":true}").unwrap();
        store.save_settings(&store.settings()).unwrap();
        store.save_book("abc", &crate::store::BookState::default()).unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{\"developer\":true}", "the edit stays");
        assert!(!dir.path().join("data/books/abc.json").exists());
        screen.on_quit().unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{\"developer\":true}");

        // An edit noted only as the session closes (a Files delete ending)
        // still gets the sheet, and Restart still leaves without saving.
        let (_dir, store, mut late) = idle_screen(false, true);
        tap(&mut late, done, &mut cx);
        assert!(late.closing && late.restart_sheet.is_none());
        store.note_live_data_edit();
        assert!(matches!(pending(&mut late, &mut cx), Action::None));
        assert!(!late.closing);
        let restart = late.restart_sheet.as_ref().expect("the Restart sheet").delete.rect().center();
        tap(&mut late, restart, &mut cx);
        assert!(matches!(pending(&mut late, &mut cx), Action::ExitWith(EXIT_RESTART)));

        // Under an older launcher: Exit, with code 0.
        let (_dir, _store, mut old) = idle_screen(true, false);
        tap(&mut old, done, &mut cx);
        assert_eq!(old.restart_sheet.as_ref().unwrap().delete.label, "Exit");
        let exit = old.restart_sheet.as_ref().unwrap().delete.rect().center();
        tap(&mut old, exit, &mut cx);
        assert!(matches!(pending(&mut old, &mut cx), Action::ExitWith(0)));

        // Later: closes as usual, with a warning, and saves still happen.
        let (dir, store, mut later) = idle_screen(true, true);
        tap(&mut later, done, &mut cx);
        let button = later.restart_sheet.as_ref().unwrap().cancel.rect().center();
        tap(&mut later, button, &mut cx);
        assert!(later.closing && !later.restarting);
        assert!(matches!(pending(&mut later, &mut cx), Action::Pop));
        assert!(cx.toast.is_some(), "Later warns");
        store.save_settings(&store.settings()).unwrap();
        assert!(dir.path().join("data/settings.json").exists());
    }

    #[test]
    fn a_won_name_is_kept_only_over_the_name_asked_for() {
        let (_dir, store, mut screen) = idle_screen(false, true);
        assert_eq!(screen.asked_hostname, "verso-redesign");
        screen.snapshot.hostname = Some("verso-redesign-2".into());
        // settings.json was unreadable when the screen opened, so it asked
        // for the default; the saved name is the reader's own.
        store.update_settings(|s| s.hostname = "reader".into()).unwrap();
        screen.remember_hostname();
        assert_eq!(store.settings().hostname, "reader");
        // A conflict rename of the name asked for is kept.
        store.update_settings(|s| s.hostname = "verso-redesign".into()).unwrap();
        screen.remember_hostname();
        assert_eq!(store.settings().hostname, "verso-redesign-2");
    }

    #[test]
    fn done_rescans_the_library_after_files_tab_changes() {
        let dir = tempfile::tempdir().unwrap();
        // The fake device roots the Files tab in its marker folder.
        let files_root = dir.path().join("markers");
        let books_dir = files_root.join("verso-redesign/books");
        std::fs::create_dir_all(&books_dir).unwrap();
        let store = Store::at(dir.path().join("data"));
        store.save_library_folders(vec![books_dir.clone()]).unwrap();
        let net = Arc::new(Mutex::new(Net { wifi: true, address: Some(Ipv4Addr::LOCALHOST), ..Net::default() }));
        let port = free_port();
        let mut dev = fake_device(&net, files_root.clone());
        dev.listen = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let theme = Theme::for_dpi(300);
        let bounds = Rect::new(0, 0, 1272, 1696);
        let mut screen = TransferScreen::with_device(&theme, bounds, store, dev, Waker::new(|| {}));
        let started = Instant::now();
        while screen.session.snapshot().phase != Phase::Ready {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        // Let the opening scan of the empty library finish.
        let started = Instant::now();
        while screen.library.take_status().is_none_or(|s| s.working) {
            assert!(started.elapsed() < Duration::from_secs(10), "initial scan timed out");
            std::thread::sleep(Duration::from_millis(10));
        }

        let send = |head: String, body: &[u8]| {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let head = format!(
                "{head}Host: 127.0.0.1:{port}\r\nX-Verso-Request: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(body).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        };
        let code = screen.session.snapshot().code;
        let login = send("POST /api/login HTTP/1.1\r\n".into(), format!("{{\"code\":\"{code}\"}}").as_bytes());
        let cookie = login.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap();
        let book = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library3.epub"))
            .unwrap();
        let put =
            send(format!("PUT /api/files?path=verso-redesign/books/New.epub HTTP/1.1\r\nCookie: {cookie}\r\n"), &book);
        assert!(put.starts_with("HTTP/1.1 201"), "{put}");
        assert!(screen.session.library_changed());
        assert!(screen.library.current().books.is_empty(), "the Files tab doesn't touch the index itself");

        screen.begin_closing();
        let mut toast = None;
        let mut forced = Vec::new();
        let mut needs_redraw = false;
        let mut cx = EventCx {
            theme: &theme,
            screen: bounds,
            now: Instant::now(),
            battery: None,
            toast: &mut toast,
            forced: &mut forced,
            needs_redraw: &mut needs_redraw,
            swipe: &mut None,
            dark: false,
        };
        assert!(matches!(pending(&mut screen, &mut cx), Action::Pop));
        let started = Instant::now();
        while !screen.library.current().books.iter().any(|b| b.path == books_dir.join("New.epub")) {
            assert!(started.elapsed() < Duration::from_secs(10), "Done didn't rescan the library");
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    #[test]
    fn reference_transfer_evidence_and_activity_navigation() {
        let base = Theme::for_dpi(300);
        for (w, h) in [(360, 480), (480, 360)] {
            let (_dir, _store, mut screen) = idle_screen(false, true);
            screen.screen = Rect::new(0, 0, w, h);
            let v = ReferenceViewport::new(screen.screen);
            let theme = crate::screens::settings::shell::theme(&base, screen.screen);
            screen.info = if w > h { v.rect(14., 70., 231., 260.) } else { v.rect(16., 70., 328., 216.) };
            screen.list = if w > h { v.rect(272., 60., 196., 270.) } else { v.rect(16., 286., 328., 150.) };
            screen.done.place(v.rect(w as f32 - 76., 2., 60., 44.), &theme);
            screen.snapshot.phase = Phase::Ready;
            screen.snapshot.address = Some(Ipv4Addr::new(192, 0, 2, 24));
            screen.snapshot.hostname = Some("verso-redesign".into());
            screen.snapshot.port = 80;
            screen.snapshot.code = "4827".into();
            screen.sync();
            for state in ["ready", "receiving", "failure", "stop", "restart"] {
                screen.confirm_stop = None;
                screen.restart_sheet = None;
                screen.snapshot.phase = if state == "failure" { Phase::NoNetwork } else { Phase::Ready };
                screen.snapshot.activity = if state == "ready" || state == "failure" {
                    vec![]
                } else {
                    (0..50)
                        .map(|i| {
                            if i == 0 {
                                Activity::Receiving { name: "The Waves.epub".into() }
                            } else {
                                Activity::Received { name: format!("Book {i}.epub"), folder: "Books".into() }
                            }
                        })
                        .collect()
                };
                if state == "stop" {
                    screen.confirm_stop = Some(ConfirmStop::new(&theme, screen.screen));
                }
                if state == "restart" {
                    screen.restart_sheet = Some(RestartSheet::new(&theme, screen.screen, true));
                }
                let mut canvas = Canvas::new(w as u32, h as u32);
                canvas.fill(PAPER);
                let mut text = crate::gfx::TextRenderer::new();
                let mut icons = crate::gfx::IconRenderer::default();
                screen.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
                assert!(screen.screen.contains_rect(&screen.done.hit_rect()));
                if state == "receiving" {
                    assert!(screen.pages.collection.bounds.total().unwrap() > 1);
                    screen.pages.key(crate::platform::KeyAction::PageNext);
                    assert_eq!(screen.pages.collection.displayed, 2);
                    screen.pages.show_page_index(0);
                }
                if let Ok(out) = std::env::var("I410B1_EVIDENCE") {
                    crate::gfx::save_gray_png(
                        &std::path::Path::new(&out).join(format!("{state}-{w}.png")),
                        w as u32,
                        h as u32,
                        canvas.gray_data(),
                    )
                    .unwrap();
                }
            }
        }
    }

    #[test]
    fn r01_measured_geometry_fonts_incoming_events_and_footer() {
        let base = Theme::for_dpi(300);
        let mut receipts = vec![];
        for serif in [false, true] {
            for (w, h) in [(360, 480), (480, 360), (1648, 1236)] {
                let (_dir, _store, mut view) = idle_screen(false, true);
                view.screen = Rect::new(0, 0, w, h);
                let v = ReferenceViewport::new(view.screen);
                let t = crate::screens::settings::shell::theme(&base, view.screen);
                view.info = if w > h { v.rect(14., 70., 231., 260.) } else { v.rect(16., 70., 328., 216.) };
                view.list = if w > h { v.rect(272., 60., 196., 270.) } else { v.rect(16., 286., 328., 150.) };
                view.done.place(v.rect(v.logical_width as f32 - 76., 2., 60., 44.), &t);
                view.snapshot.phase = Phase::Ready;
                view.snapshot.hostname = Some("verso-redesign".into());
                view.snapshot.address = Some(Ipv4Addr::new(192, 0, 2, 24));
                view.snapshot.code = "4827".into();
                view.snapshot.port = 80;
                view.sync();
                let mut text = crate::gfx::TextRenderer::new();
                if serif {
                    assert!(
                        text.set_ui_font(Some((
                            "Literata",
                            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                                .join("../../assets/fonts/Literata-Regular.ttf")
                        )))
                    );
                }
                let mut icons = crate::gfx::IconRenderer::default();
                let row = activity_row_height(&t, &mut text, w > h);
                for phase in [
                    Phase::Starting,
                    Phase::Waiting,
                    Phase::NoNetwork,
                    Phase::Failed(Failure::Wifi),
                    Phase::Failed(Failure::PortInUse),
                    Phase::Failed(Failure::Server),
                    Phase::Failed(Failure::Shutdown),
                    Phase::Stopped(Stop::RadioOff),
                ] {
                    view.snapshot.phase = phase;
                    let (title, note) = view.message().unwrap();
                    for area in [view.info, view.screen.split_top(t.px(48.)).1] {
                        let group = failure_group(&t, &mut text, area, title, &note, view.has_again());
                        assert!(area.contains_rect(&group.bounds), "actual cause {title} must fit {w}x{h}");
                    }
                }

                for failure in [false, true] {
                    view.snapshot.phase = if failure { Phase::NoNetwork } else { Phase::Ready };
                    view.snapshot.activity = if failure {
                        vec![]
                    } else {
                        (0..50)
                            .map(|i| {
                                if i == 0 {
                                    Activity::Receiving { name: "The Waves.epub".into() }
                                } else {
                                    Activity::Received { name: format!("Book {i}.epub"), folder: "Books".into() }
                                }
                            })
                            .collect()
                    };
                    let mut canvas = Canvas::new(w as u32, h as u32);
                    canvas.fill(PAPER);
                    view.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
                    let rect = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
                    let mut item = serde_json::json!({"font":if serif {"Literata"} else {"Inter"},"viewport":[w,h],"failure":failure,"footer":view.inactivity_footer()});
                    // Forced fixture has no server/deadline even when its snapshot says Ready.
                    assert!(!view.inactivity_footer());
                    if !failure {
                        let capacity = (view.pages.list.h / row) as usize;
                        if w > h {
                            assert_eq!(capacity, 4);
                            assert_eq!(view.pages.list.bottom() + t.px(44.), view.screen.bottom() - t.px(12.));
                        } else {
                            assert_eq!(row, t.px(58.));
                            assert_eq!(view.pages.list.y, view.list.y + t.px(39.));
                        }
                        item["row_height"] = row.into();
                        item["capacity"] = capacity.into();
                        item["pagination"] = view.pages.capture();
                        view.pages.key(crate::platform::KeyAction::PageNext);
                        view.snapshot.activity.insert(0, Activity::Receiving { name: "Incoming.epub".into() });
                        view.snapshot.activity.truncate(50);
                        view.revision += 1;
                        view.draw(&mut DrawCx::new(
                            &mut Canvas::new(w as u32, h as u32),
                            &mut text,
                            &mut icons,
                            &base,
                            &mut vec![],
                        ));
                        assert_eq!(
                            view.pages.collection.displayed, 2,
                            "preserve B1 page-number policy during incoming events"
                        );
                        assert!(
                            matches!(&view.snapshot.activity[0],Activity::Receiving{name} if name=="Incoming.epub")
                        );
                        view.pages.show_page_index(0);
                    } else {
                        let (heading, note) = view.message().unwrap();
                        let area = view.screen.split_top(t.px(48.)).1;
                        for note in [note,"The saved network could not be reached. Check the connection in Kindle settings, confirm that the computer uses the same Wi-Fi network, then return here and try again.".into()] {
                            let g=failure_group(&t,&mut text,area,heading,&note,true);
                            assert!(area.contains_rect(&g.bounds));
                            assert!((g.bounds.y*2+g.bounds.h-(area.y*2+area.h)).abs()<=1);
                            assert_eq!(g.heading.y-g.icon.bottom(),t.px(16.));assert_eq!(g.note.y-g.heading.bottom(),t.px(12.));assert_eq!(g.action.y-g.note.bottom(),t.px(24.));
                            if note.len()<120 {item["group"]=serde_json::json!({"bounds":rect(g.bounds),"icon":rect(g.icon),"heading":rect(g.heading),"description":rect(g.note),"action":rect(g.action)});}
                        }
                    }
                    if let Ok(out) = std::env::var("I410B1R01_EVIDENCE")
                        && w < 1000
                    {
                        crate::gfx::save_gray_png(
                            &std::path::Path::new(&out)
                                .join(format!("{}-{w}-{serif}.png", if failure { "failure" } else { "activity" })),
                            w as u32,
                            h as u32,
                            canvas.gray_data(),
                        )
                        .unwrap();
                    }
                    receipts.push(item);
                }
            }
        }
        if let Ok(out) = std::env::var("I410B1R01_EVIDENCE") {
            std::fs::write(
                std::path::Path::new(&out).join("geometry.json"),
                serde_json::to_vec_pretty(&receipts).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn dark_qr_draws_a_tight_four_module_quiet_zone_plate() {
        let qr =
            qrcode::QrCode::with_error_correction_level(b"http://10.0.0.2/?code=4827", qrcode::EcLevel::M).unwrap();
        let n = qr.width() as i32;
        let rect = Rect::new(40, 40, 340, 340);
        let theme = Theme::for_dpi(300);
        let (mut text, mut icons, mut hints) =
            (crate::gfx::TextRenderer::new(), crate::gfx::IconRenderer::default(), vec![]);

        let mut light = Canvas::new(420, 420);
        light.fill(PAPER);
        draw_qr(&mut DrawCx::new(&mut light, &mut text, &mut icons, &theme, &mut hints), rect, &qr);
        // Light mode draws no plate: quiet zone outside modules remains PAPER.
        assert_eq!(light.gray_data()[40 * 420 + 40], PAPER);

        let mut dark = Canvas::new(420, 420);
        dark.set_dark(true);
        dark.fill(PAPER);
        draw_qr(&mut DrawCx::new(&mut dark, &mut text, &mut icons, &theme, &mut hints), rect, &qr);

        let module = (rect.w.min(rect.h) / (n + 8)).max(1);
        let x0 = rect.x + (rect.w - module * n) / 2;
        let y0 = rect.y + (rect.h - module * n) / 2;
        let plate = Rect::new(x0 - 4 * module, y0 - 4 * module, (n + 8) * module, (n + 8) * module);
        let mut out = vec![0u8; 420 * 420];
        dark.copy_gray(dark.bounds(), &mut out, 420, true);
        let at = |x: i32, y: i32| out[y as usize * 420 + x as usize];
        // Outside plate is black background; inside 4-module border is white; (0, 0) finder corner is black.
        assert_eq!(at(plate.x - 1, plate.y), 0, "plate is tight to (n+8)*module");
        assert_eq!(at(plate.x, plate.y), 255, "quiet-zone corner is white on dark panel");
        assert_eq!(at(x0 - 1, y0 - 1), 255, "quiet-zone inner margin is white");
        assert_eq!(at(x0, y0), 0, "finder top-left dark module is black on dark panel");
    }
}
