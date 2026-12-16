//! The update screens: the sheet that offers an
//! update (Home's notice and Settings open it), the screen that downloads
//! it and restarts Verso to install it, the question before going back to
//! the previous version, the sheet that says why the launcher went back,
//! and "What's new" after an update.
use std::sync::Arc;

use verso_update::Version;
use verso_update::check::Offer;
use verso_update::launcher::{EXIT_GO_BACK, EXIT_INSTALL, Reason, Rollback};

use crate::geom::Rect;
use crate::gfx::{Family, HAlign, Weight};
use crate::platform::Waker;
use crate::screens::dictionaries::confirm::Confirmation;
use crate::screens::paged_text::PagedText;
use crate::screens::settings::shell;
use crate::screens::{Action, EventCx, Screen, release_notes};
use crate::ui::gesture::Gesture;
use crate::ui::layout::ReferenceViewport;
use crate::ui::theme::{INK, INK2, LINE, Theme};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind, Sheet, TopBar};
use crate::update::download::{DownloadError, Step};
use crate::update::whats_new::{self, WhatsNew};
use crate::update::{self, DownloadState, Job, Status, Updates};

/// Styled release notes keep the incumbent paginator; the accepted shared
/// collection owns collapsed/expanded navigation. No duplicate note parser.
struct NotePages {
    text: PagedText,
    pages: crate::screens::settings::pagination::Pages,
    area: Rect,
    screen: Rect,
    configured: Option<(Rect, usize)>,
}
impl std::ops::Deref for NotePages {
    type Target = PagedText;
    fn deref(&self) -> &PagedText {
        &self.text
    }
}
impl std::ops::DerefMut for NotePages {
    fn deref_mut(&mut self) -> &mut PagedText {
        &mut self.text
    }
}
impl NotePages {
    fn new(notes: &str, screen: Rect, t: &Theme) -> Self {
        Self {
            text: release_notes::paged(notes, Rect::default(), t),
            pages: crate::screens::settings::pagination::Pages::new(0x554e4f54),
            area: Rect::default(),
            screen,
            configured: None,
        }
    }
    fn place(&mut self, area: Rect, t: &Theme) {
        self.area = area;
        self.text.place(area, t);
    }
    fn lay_out(&mut self, text: &mut crate::gfx::TextRenderer) {
        self.text.lay_out(text);
    }
    fn draw(&mut self, cx: &mut DrawCx) {
        self.text.lay_out(cx.text);
        if self.configured != Some((self.area, self.text.pager.pages)) {
            self.pages.count_keep_page(self.area, self.text.pager.pages, 0, cx.theme);
            self.configured = Some((self.area, self.text.pager.pages));
        }
        self.text.pager.page = self.pages.collection.displayed - 1;
        self.text.draw_content(cx);
        self.pages.draw(self.screen, cx);
    }
    fn gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) {
        let theme = shell::theme(cx.theme, self.screen);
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
        self.pages.gesture(g, self.screen, mode, &mut local);
        local.redraw();
        self.text.pager.page = self.pages.collection.displayed - 1;
    }
    fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        let before = self.pages.collection.displayed;
        self.pages.key(key);
        self.text.pager.page = self.pages.collection.displayed - 1;
        self.pages.collection.displayed != before
    }
}

/// A sheet at the bottom in portrait, or at the right in landscape, where a
/// bottom sheet tall enough for its text would cover nearly everything.
pub(crate) fn sheet(title: impl Into<String>, height: i32, screen: Rect, t: &Theme) -> Sheet {
    if screen.w > screen.h {
        Sheet::side(title, screen.w * 11 / 20, true, screen, t)
    } else {
        Sheet::open(title, height.min(screen.h - t.top_bar), screen, t)
    }
}

/// \`2026-12-01\` → \`1 December 2026\`; anything else as it is.
pub fn release_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<usize>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(year), Some(month @ 1..=12), Some(day @ 1..=31)) => format!("{day} {} {year}", MONTHS[month - 1]),
        _ => date.to_owned(),
    }
}

pub(crate) fn install_blocked(remove: bool) -> Option<&'static str> {
    if !verso_update::identity::NETWORK_UPDATES {
        Some("Update and module changes are disabled in this development build.")
    } else if !update::can_install() {
        Some(if remove {
            "Start Verso normally to remove downloads."
        } else {
            "Start Verso normally to install updates."
        })
    } else {
        None
    }
}

/// What the person chose on the offer sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfferEvent {
    Close,
    Update,
    Later,
    Skip,
}

/// "Verso 0.3.0": the download size and date, what's new, and Update /
/// Later / Skip this version. The notes (`release_notes`) fill the room
/// between the date and the buttons; longer ones turn in pages with a pager
/// above the buttons, or by swiping. Portrait gets a bottom sheet of a fixed
/// height, or the tallest one for notes that need pages; landscape a side
/// sheet.
pub struct OfferSheet {
    sheet: Sheet,
    screen: Rect,
    pub offer: Offer,
    meta: Rect,
    notes: NotePages,
    /// Why Update is off: Verso wasn't started by a launcher that installs.
    blocked: Option<&'static str>,
    update: Button,
    later: Button,
    skip: Button,
}

impl OfferSheet {
    pub fn new(t: &Theme, screen: Rect, offer: Offer) -> Self {
        let t = &shell::theme(t, screen);
        let blocked = install_blocked(false);

        let mut update = Button::control("Update", ButtonKind::Primary);
        update.enabled = blocked.is_none();
        let mut this = Self {
            sheet: Sheet::docked(t.px(430.).min(screen.h), screen, ReferenceViewport::new(screen), true)
                .expect("offer fits"),
            screen,
            notes: NotePages::new(&offer.notes, screen, t),
            offer,
            meta: Rect::default(),
            blocked,
            update,
            later: Button::control("Later", ButtonKind::Secondary),
            skip: Button::control("Skip this version", ButtonKind::Secondary),
        };
        this.place(t);
        this
    }

    /// Lays the sheet out at its size: the buttons along its bottom, the
    /// notes above them.
    fn place(&mut self, t: &Theme) {
        let r = self.sheet.rect();
        let c = r.inset_xy(t.px(16.), 0);
        let bottom = r.bottom() - t.px(52.);
        let w = (c.w - t.px(8.)) / 2;
        for (button, hit) in [
            (&mut self.later, Rect::new(c.x, bottom, w, t.px(44.))),
            (&mut self.skip, Rect::new(c.right() - w, bottom, w, t.px(44.))),
            (&mut self.update, Rect::new(c.x, bottom - t.px(48.), c.w, t.px(44.))),
        ] {
            button.place_with_hit(hit.center_box(hit.w, t.px(40.)), hit);
        }
        self.meta = Rect::new(c.x, r.y + t.px(82.), c.w, t.px(32.));
        let notes_top = r.y + t.px(136.);
        let notes_bottom = self.update.hit_rect().y - t.px(if self.blocked.is_some() { 42. } else { 8. });
        self.notes.pager.reference = true;
        self.notes.place(Rect::new(c.x, notes_top, c.w, (notes_bottom - notes_top).max(1)), t);
    }

    /// Lays the notes out. Notes that need pages get the tallest bottom
    /// sheet, for fewer of them; one page, a sheet just tall enough.
    fn lay_out(&mut self, text: &mut crate::gfx::TextRenderer, t: &Theme) {
        if self.notes.laid_out() {
            return;
        }
        self.notes.lay_out(text);
        if let Some(height) = fitted_height(&self.sheet, &self.notes, self.screen) {
            self.sheet =
                Sheet::docked(height.min(self.screen.h), self.screen, ReferenceViewport::new(self.screen), true)
                    .expect("offer fits");
            self.place(t);
            self.notes.lay_out(text);
        }
    }

    /// One line, or two split at the dot where one doesn't fit (800x600).
    fn meta_line(&self, text: &mut crate::gfx::TextRenderer, t: &Theme) -> String {
        let (size, date) = (update::file_size(self.offer.download), release_date(&self.offer.released));
        let line = format!("{size} download · released {date}");
        if text.width(&line, t.small) <= self.meta.w as f32 {
            line
        } else {
            format!("{size} download\nReleased {date}")
        }
    }

    /// Where Update is off, the line that says why, above it.
    fn blocked_rect(&self, t: &Theme) -> Rect {
        let r = self.sheet.rect();
        Rect::new(r.x + t.px(16.), self.update.hit_rect().y - t.px(38.), r.w - 2 * t.px(16.), t.px(32.))
    }

    pub fn draw(&mut self, original: &mut DrawCx) {
        let theme = shell::theme(original.theme, self.screen);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &theme, &mut hints);
        self.lay_out(cx.text, &theme);
        self.sheet.draw(&mut cx);
        let t = &theme;
        let r = self.sheet.rect();
        let width = r.w - 2 * t.px(16.);
        cx.line(
            "Update available",
            t.small.size(t.px_f32(11.)).gray(INK2),
            Rect::new(r.x + t.px(16.), r.y + t.px(18.), width, t.px(16.)),
            HAlign::Left,
        );
        cx.line(
            &format!("Verso {}", self.offer.version),
            t.title.family(Family::Serif).size(t.px_f32(26.)).weight(Weight::SemiBold),
            Rect::new(r.x + t.px(16.), r.y + t.px(40.), width, t.px(34.)),
            HAlign::Left,
        );
        let meta = self.meta_line(cx.text, t);
        cx.paragraph(&meta, t.small.size(t.px_f32(11.)).gray(INK2), self.meta, HAlign::Left);
        let notes = self.notes.body();
        cx.line("What’s new", t.section, Rect::new(notes.x, r.y + t.px(114.), notes.w, t.px(18.)), HAlign::Left);
        self.notes.draw(&mut cx);
        if let Some(why) = self.blocked {
            cx.paragraph(why, t.small.size(t.px_f32(11.)).gray(INK2), self.blocked_rect(t), HAlign::Left);
        }
        self.update.draw(&mut cx);
        self.later.draw(&mut cx);
        self.skip.draw(&mut cx);
        self.sheet.draw_border(&mut cx);
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }

    pub fn visual_state(&self) -> ([bool; 4], (usize, usize, bool, bool, bool)) {
        let buttons =
            [self.sheet.is_pressed(), self.update.is_pressed(), self.later.is_pressed(), self.skip.is_pressed()];
        (buttons, self.notes.visual_state())
    }

    pub fn on_gesture(
        &mut self,
        g: &Gesture,
        cx: &mut EventCx,
        mode: crate::store::PaginationSwipe,
    ) -> Option<OfferEvent> {
        if self.notes.pages.active() {
            self.notes.gesture(g, cx, mode);
            return None;
        }
        if self.sheet.on_gesture(g) {
            Some(OfferEvent::Close)
        } else if self.update.on_gesture(g) {
            Some(OfferEvent::Update)
        } else if self.later.on_gesture(g) {
            Some(OfferEvent::Later)
        } else if self.skip.on_gesture(g) {
            Some(OfferEvent::Skip)
        } else {
            self.notes.gesture(g, cx, mode);
            None
        }
    }

    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.notes.pages.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        if self.notes.pages.tick(cx.now) {
            cx.redraw();
        }
    }
    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        if *input == crate::platform::TextInput::Dismiss && !self.notes.pages.active() {
            return true;
        }
        self.notes.pages.text(input, cx);
        false
    }
    #[cfg(test)]
    pub(in crate::screens) fn test_notes(&self) -> (serde_json::Value, Rect) {
        (self.notes.pages.capture(), self.notes.pages.editor_rect())
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        self.notes.on_key(key)
    }

    /// Carries out Later or Skip.
    pub fn apply(&self, event: &OfferEvent, updates: &Updates) {
        match event {
            OfferEvent::Later | OfferEvent::Close => updates.postpone(),
            OfferEvent::Skip => updates.skip(&self.offer.version),
            OfferEvent::Update => {}
        }
    }
}

/// The bottom sheet's height once its notes are laid out, when it should
/// change: the whole screen for notes in pages, or less for one page so the
/// refreshed area stays tight. None in landscape (a full-height side sheet)
/// or when the height is already right.
fn fitted_height(sheet: &Sheet, notes: &PagedText, screen: Rect) -> Option<i32> {
    if screen.w > screen.h {
        return None;
    }
    let height = match notes.one_page_height() {
        Some(needed) => sheet.rect().h - (notes.body().h - needed).max(0),
        None if notes.pager.pages > 1 => screen.h,
        None => return None,
    };
    (height != sheet.rect().h).then_some(height)
}

/// Downloads the update (or stages a module install or removal), then
/// shows "Updating…" and exits for the launcher to install it. Cancel stops
/// the download; a failure says why and offers to try again where that helps.
pub struct UpdateScreen {
    top: TopBar,
    screen: Rect,
    updates: Arc<Updates>,
    waker: Waker,
    job: Job,
    status: Status,
    /// The download was started (it waits while a check runs).
    started: bool,
    operation: u64,
    battery: Option<crate::platform::Battery>,
    cancel: Button,
    retry: Button,
    close: Button,
    body: Rect,
    /// Exit for the launcher, or close, once this frame is on screen.
    finish: Option<Action>,
    /// The install exit was refused (a save failed): Try again asks once more.
    refused: bool,
}

impl UpdateScreen {
    pub fn new(t: &Theme, screen: Rect, updates: Arc<Updates>, waker: Waker, job: Job, cx: &EventCx) -> Self {
        let mut theme = shell::theme(t, screen);
        theme.top_bar = theme.px(48.);
        let t = &theme;
        let mut top = TopBar::new(if matches!(job, Job::Update(_)) { "Updating Verso" } else { "Downloads" }, false);
        top.serif = false;
        top.place(Rect { h: t.px(48.), ..screen }, t);
        let body = Rect::new(screen.x + t.px(24.), screen.y + t.px(76.), screen.w - t.px(48.), screen.h - t.px(144.));
        let hit = Rect::new(screen.x + t.px(16.), screen.bottom() - t.px(52.), screen.w - t.px(32.), t.px(44.));
        let mut cancel = Button::control("Cancel", ButtonKind::Secondary);
        cancel.place_with_hit(hit.center_box(hit.w, t.px(40.)), hit);
        let mut close = Button::control("Close", ButtonKind::Secondary);
        close.place_with_hit(hit.center_box(hit.w, t.px(40.)), hit);
        let mut retry = Button::control("Try again", ButtonKind::Primary);
        let retry_hit = Rect { y: hit.y - t.px(48.), ..hit };
        retry.place_with_hit(retry_hit.center_box(hit.w, t.px(40.)), retry_hit);
        let status = updates.status();
        let mut this = Self {
            top,
            screen,
            updates,
            waker,
            job,
            status,
            started: false,
            operation: 0,
            battery: cx.battery,
            cancel,
            retry,
            close,
            body,
            finish: None,
            refused: false,
        };
        this.start();
        this
    }

    /// Starts (or restarts) the download; waits if a check is running.
    fn start(&mut self) {
        self.started = self.updates.start(self.job.clone(), self.battery, &self.waker);
        self.status = self.updates.status();
        self.operation = self.status.operation;
        if !self.updates.available() {
            self.started = true;
            self.status.download = Some(DownloadState::Failed(DownloadError::Unavailable));
        }
        self.sync_buttons();
    }

    fn failure(&self) -> Option<&DownloadError> {
        match &self.status.download {
            Some(DownloadState::Failed(e)) if self.started => Some(e),
            _ => None,
        }
    }

    fn working(&self) -> bool {
        !self.started || matches!(self.status.download, Some(DownloadState::Working(_)))
    }

    /// The heading, the line under it and how far along (0–1000), if known.
    fn progress(&self) -> (String, String, Option<u64>) {
        let heading = match &self.job {
            Job::Update(version) => format!("Verso {version}"),
            Job::InstallModule(id) => format!("Installing {}", self.module_name(id)),
            Job::RemoveModule(id) => format!("Removing {}", self.module_name(id)),
        };
        if !self.started {
            return (heading, "Waiting for the update check to finish…".into(), None);
        }
        if self.status.cancelling {
            return (heading, "Cancelling…".into(), None);
        }
        if self.refused {
            return ("Couldn't restart".into(), "Reading state couldn’t be saved. Validated files remain staged. Retry requests a restart; installation is unconfirmed.".into(), None);
        }
        match &self.status.download {
            Some(DownloadState::Working(Step::Preparing)) | None => (heading, "Getting ready…".into(), None),
            Some(DownloadState::Working(Step::Downloading { done, total })) => {
                (heading, "Downloading…".into(), (*total > 0).then(|| done.saturating_mul(1000) / total))
            }
            Some(DownloadState::Working(Step::Unpacking { .. } | Step::Finishing)) => {
                (heading, "Verifying and staging the downloaded files…".into(), None)
            }
            Some(DownloadState::Ready(_)) => {
                let heading = if matches!(self.job, Job::Update(_)) { "Updating…" } else { "Restarting…" };
                (
                    heading.into(),
                    "Validated files are staged. Restart requested; installation is not yet confirmed.".into(),
                    None,
                )
            }
            Some(DownloadState::Failed(e)) => (e.title().into(), e.plain(), None),
        }
    }

    /// A module's description from the last check, else its id.
    fn module_name<'a>(&'a self, id: &'a str) -> &'a str {
        let module = self.status.state.modules.iter().find(|m| m.id == id);
        module.map(|m| m.description.as_str()).filter(|d| !d.is_empty()).unwrap_or(id)
    }

    fn sync_buttons(&mut self) {
        self.cancel.enabled =
            !self.status.cancelling && !matches!(self.status.download, Some(DownloadState::Working(Step::Finishing)));
        // A newer release came out: Try again gets that one.
        if let Some(DownloadError::ReleaseChanged(newer)) = self.failure() {
            self.retry.label = format!("Update to {newer}");
        } else {
            self.retry.label = "Try again".into();
        }
    }

    fn refresh(&mut self) {
        self.status = self.updates.status();
        if self.started && self.status.operation != self.operation {
            self.finish = None;
            self.status.download = Some(DownloadState::Failed(DownloadError::Superseded));
        } else if !self.updates.available() {
            self.status.download = Some(DownloadState::Failed(DownloadError::Unavailable));
        }
        if !self.started && !self.updates.checking() {
            self.start();
        }
        self.sync_buttons();
        self.arm_finish();
    }

    /// Queues the exit (or close) the download's end calls for.
    fn arm_finish(&mut self) {
        match &self.status.download {
            Some(DownloadState::Ready(_)) if self.started && !self.refused => {
                self.finish = Some(Action::ExitWith(EXIT_INSTALL))
            }

            _ => {}
        }
    }
}

/// "2.1" of "6.1 MB": the part done, in megabytes.
fn megabytes_done(done: u64) -> String {
    format!("{:.1}", done as f64 / 1e6)
}

impl Screen for UpdateScreen {
    fn draw(&mut self, original: &mut DrawCx) {
        let theme = shell::theme(original.theme, self.screen);
        let t = &theme;
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, t, &mut hints);
        let mut header_theme = theme.clone();
        header_theme.button = t.body.size(t.px_f32(17.)).weight(Weight::SemiBold);
        {
            let mut header_hints = Vec::new();
            let mut header = DrawCx::new(cx.canvas, cx.text, cx.icons, &header_theme, &mut header_hints);
            self.top.draw(&mut header);
        }
        let (heading, line, progress) = self.progress();
        let b = self.body;
        let heading_style = t.title.family(Family::Serif).size(t.px_f32(25.)).weight(Weight::SemiBold);
        let heading_h = cx.text.measure(&heading, heading_style, Some(b.w as f32)).1.ceil() as i32;
        cx.paragraph(&heading, heading_style, Rect { h: heading_h, ..b }, HAlign::Left);
        let style = t.body.size(t.px_f32(14.)).leading(1.4);
        let height = cx.text.measure(&line, style, Some(b.w as f32)).1.ceil() as i32;
        let line_rect = Rect::new(b.x, b.y + heading_h + t.px(12.), b.w, height);
        cx.paragraph(&line, style, line_rect, HAlign::Left);
        let amount = Rect::new(b.x, line_rect.bottom() + t.px(20.), b.w, t.px(18.));
        let bar = Rect::new(b.x, amount.bottom() + t.px(9.), b.w, t.px(6.));
        if let Some(permille) = progress {
            if let Some(DownloadState::Working(Step::Downloading { done, total })) = &self.status.download {
                let amount_style = t.small.size(t.px_f32(12.));
                cx.line(
                    &format!("{} of {}", megabytes_done(*done), update::file_size(*total)),
                    amount_style,
                    amount,
                    HAlign::Left,
                );
                cx.line(
                    &format!("{}%", (permille.min(1000) + 5) / 10),
                    amount_style.weight(Weight::SemiBold),
                    amount,
                    HAlign::Right,
                );
            }
            cx.fill(bar, LINE);
            cx.fill(Rect { w: (bar.w as i64 * permille.min(1000) as i64 / 1000) as i32, ..bar }, INK);
        }
        let failed = self.failure().is_some() || self.refused;
        let note = if failed {
            format!("Verso {} is still installed. No installation has been confirmed.", self.status.current)
        } else if matches!(self.status.download, Some(DownloadState::Ready(_))) {
            "Application files only; no user-data snapshot is restored.".into()
        } else {
            "Verso verifies and stages the update, then saves your reading state before requesting a restart. If saving fails, Verso stays open.".into()
        };
        let note_y = if progress.is_some() { bar.bottom() + t.px(16.) } else { line_rect.bottom() + t.px(16.) };
        let note_style = t.small.gray(INK2).leading(1.5);
        let note_h = cx.text.measure(&note, note_style, Some(b.w as f32)).1.ceil() as i32;
        cx.paragraph(&note, note_style, Rect::new(b.x, note_y, b.w, note_h), HAlign::Left);
        if failed {
            if self.failure().is_none_or(|e| *e != DownloadError::Cancelled && e.retry_helps()) {
                self.retry.draw(&mut cx);
            }
            self.close.draw(&mut cx);
        } else if self.working() && !matches!(self.status.download, Some(DownloadState::Working(Step::Finishing))) {
            self.cancel.draw(&mut cx);
        }
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }

    fn on_gesture(&mut self, g: Gesture, cx: &mut EventCx) -> Action {
        cx.redraw();
        if self.updates.status().operation != self.operation {
            self.finish = None;
            self.started = true;
            self.status.download = Some(DownloadState::Failed(DownloadError::Superseded));
        }
        if self.refused {
            if self.close.on_gesture(&g) {
                return Action::Pop;
            }
            if self.retry.on_gesture(&g) {
                self.refused = false;
                self.finish = Some(Action::ExitWith(EXIT_INSTALL));
            }
        } else if self.failure().is_some() {
            if self.close.on_gesture(&g) {
                return Action::Pop;
            }
            let retry_helps = self.failure().is_some_and(|e| *e != DownloadError::Cancelled && e.retry_helps());
            if retry_helps && self.retry.on_gesture(&g) {
                if let Some(DownloadError::ReleaseChanged(newer)) = self.failure() {
                    self.job = Job::Update(newer.clone());
                }
                self.battery = cx.battery;
                self.start();
                self.sync_buttons();
            }
        } else if self.working() && self.cancel.on_gesture(&g) {
            if self.started {
                self.updates.cancel_download();
                self.status = self.updates.status();
                self.sync_buttons();
            } else {
                return Action::Pop;
            }
        }
        Action::None
    }

    fn on_background(&mut self, cx: &mut EventCx) {
        if self.updates.revision() != self.status.revision || !self.started {
            self.refresh();
            cx.redraw();
        }
    }

    /// Scripted screenshots wait for the download to end.
    fn busy(&self) -> bool {
        self.working()
    }

    fn exit_refused(&mut self) {
        self.finish = None;
        self.refused = true;
    }

    fn has_pending_work(&self) -> bool {
        self.finish.is_some()
    }

    fn run_pending_work(&mut self, _cx: &mut EventCx) -> Action {
        if self.updates.status().operation != self.operation {
            self.finish = None;
        }
        self.finish.take().unwrap_or(Action::None)
    }
}

/// "Go back to Verso 0.2.1?" in Settings → Updates & downloads.
pub struct GoBackSheet {
    decision: Confirmation<()>,
    going: bool,
}
impl GoBackSheet {
    pub fn new(t: &Theme, screen: Rect, current: &Version, previous: &Version) -> Self {
        let message = format!(
            "Verso will restart with the previous application version and won’t offer {current} again.\n\nYour books stay on the device. This does not restore an earlier copy of your settings or reading data."
        );
        let mut decision = Confirmation::new(t, screen, (), &format!("Go back to Verso {previous}?"), message);
        decision.delete.label = "Go back".into();
        Self { decision, going: false }
    }
    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) -> bool {
        !self.going && self.decision.input(input, cx)
    }
    pub fn key(&mut self, key: crate::platform::KeyAction, cx: &mut EventCx) {
        if !self.going {
            self.decision.key(key, cx);
        }
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.decision.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        self.decision.tick(cx);
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.decision.draw_reference(cx);
    }
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> Option<bool> {
        if self.going {
            return None;
        }
        let choice = self.decision.reference_gesture(g, cx, mode);
        if choice == Some(true) {
            self.going = true;
            self.decision.cancel.enabled = false;
            self.decision.delete.enabled = false;
            self.decision.delete.label = "Going back…".into();
        }
        choice
    }
    pub fn exit(&self) -> Option<Action> {
        self.going.then_some(Action::ExitWith(EXIT_GO_BACK))
    }
}

/// Why the launcher went back to this version: shown once, on the first
/// start after a rollback, over whatever screen is open.
pub struct RollbackSheet {
    updates: Arc<Updates>,
    notice: WhatsNewSheet,
}

impl RollbackSheet {
    pub fn new(t: &Theme, screen: Rect, updates: Arc<Updates>, rollback: &Rollback) -> Self {
        let name =
            |v: &Option<Version>| v.as_ref().map_or_else(|| "the new version".to_owned(), |v| format!("Verso {v}"));
        let from = name(&rollback.from);
        let back_to = rollback.to.as_ref().map_or_else(|| "the previous version".to_owned(), ToString::to_string);
        let again = rollback.from.as_ref().map(|v| format!(" It won’t offer {v} again.")).unwrap_or_default();
        let (title, summary) = if rollback.module_change() {
            // A module install or removal kept the version: only it was undone.
            let undone = match rollback.reason {
                Reason::Requested => "The change to your downloads was undone, as you asked.".to_owned(),
                _ => "Verso didn’t start after your downloads changed, so the change was undone.".to_owned(),
            };
            ("Download undone".to_owned(), format!("{undone} {from} is still installed."))
        } else {
            let title = rollback
                .to
                .as_ref()
                .map_or_else(|| "Back to the previous version".to_owned(), |to| format!("Back to Verso {to}"));
            let summary = match rollback.reason {
                Reason::Requested => format!("Verso went back to {back_to}, as you asked.{again}"),
                _ => format!("{from} didn’t start, so Verso went back to {back_to}.{again}"),
            };
            (title, summary)
        };
        let reason = update::rollback_reason(&rollback.reason);
        let details = if reason.is_some() { update::rollback_details(&rollback.log, 8) } else { Vec::new() };
        let mut message = summary;
        if let Some(reason) = reason {
            message.push_str(&format!("\n\n{reason}"));
        }
        if !details.is_empty() {
            message.push_str(&format!("\n\n## Details\n{}", details.join("\n")));
        }
        let notice = WhatsNewSheet::new(t, screen, title, None, &message, None);
        Self { updates, notice }
    }
    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) {
        self.notice.input(input, cx);
    }
    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.notice.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        self.notice.tick(cx);
    }
    pub fn draw(&mut self, cx: &mut DrawCx) {
        self.notice.draw(cx);
    }
    pub fn on_gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> bool {
        if !self.notice.gesture(g, cx, mode) {
            return false;
        }
        if self.updates.dismiss_rollback() {
            return true;
        }
        self.notice.from = Some("Couldn’t dismiss this notice. Try OK again.".into());
        false
    }
}

/// "Updated to Verso X": once, on the first start after an update, over
/// whatever screen is open (an app `Notice`), with the notes of every
/// version since the one before and "From Verso Y" where that is known.
/// Settings opens it for this version alone (`for_version`). The notes
/// fill the sheet above OK; notes that need pages get a pager and, in
/// portrait, the tallest sheet, as on the offer sheet.
pub struct WhatsNewSheet {
    sheet: Sheet,
    title: String,
    heading: Rect,
    screen: Rect,
    /// "From Verso Y", small, above the notes.
    from: Option<String>,
    from_rect: Rect,
    notes: NotePages,
    ok: Button,
    /// After an update: told on close, so the sheet isn't shown again.
    updates: Option<Arc<Updates>>,
}

impl WhatsNewSheet {
    /// After an update; closing it remembers this version as seen.
    pub fn after_update(t: &Theme, screen: Rect, updates: Arc<Updates>, news: &WhatsNew) -> Self {
        let from = news.from.as_ref().map(|v| format!("From Verso {v}"));
        Self::new(t, screen, format!("Updated to Verso {}", news.version), from, &news.text(), Some(updates))
    }

    /// The built-in notes of one version (Settings: this version), or a
    /// line saying there are none.
    pub fn for_version(t: &Theme, screen: Rect, version: &Version) -> Self {
        let notes = whats_new::notes_for(version).unwrap_or_default();
        Self::new(t, screen, format!("What’s new in Verso {version}"), None, notes, None)
    }

    fn new(
        t: &Theme,
        screen: Rect,
        title: String,
        from: Option<String>,
        notes: &str,
        updates: Option<Arc<Updates>>,
    ) -> Self {
        let t = &shell::theme(t, screen);
        let mut this = Self {
            sheet: Sheet::docked(t.px(400.).min(screen.h), screen, ReferenceViewport::new(screen), true)
                .expect("notice fits"),
            title,
            heading: Rect::default(),
            screen,
            from,
            from_rect: Rect::default(),
            notes: NotePages::new(notes, screen, t),
            ok: Button::control("OK", ButtonKind::Primary),
            updates,
        };
        this.place(t);
        this
    }

    /// OK along the bottom, "From" at the top, the notes between.
    fn place(&mut self, t: &Theme) {
        let r = self.sheet.rect();
        let hit = Rect::new(r.x + t.px(16.), r.bottom() - t.px(52.), r.w - 2 * t.px(16.), t.px(44.));
        self.ok.place_with_hit(hit.center_box(hit.w, t.px(40.)), hit);
        self.heading = Rect::new(r.x + t.px(16.), r.y + t.px(16.), r.w - 2 * t.px(16.), t.px(58.));
        self.from_rect = Rect::new(self.heading.x, self.heading.bottom() + t.px(4.), self.heading.w, t.px(36.));
        let top = self.from_rect.bottom() + t.px(8.);
        self.notes.pager.reference = true;
        self.notes.place(Rect::new(self.heading.x, top, self.heading.w, (hit.y - t.px(8.) - top).max(1)), t);
    }

    /// Lays the notes out; notes that need pages get the tallest bottom
    /// sheet, one page a sheet just tall enough.
    fn lay_out(&mut self, text: &mut crate::gfx::TextRenderer, t: &Theme) {
        if self.notes.laid_out() {
            return;
        }
        self.notes.lay_out(text);
        if let Some(height) = fitted_height(&self.sheet, &self.notes, self.screen) {
            self.sheet =
                Sheet::docked(height.min(self.screen.h), self.screen, ReferenceViewport::new(self.screen), true)
                    .expect("notice fits");
            self.place(t);
            self.notes.lay_out(text);
        }
    }

    pub fn draw(&mut self, original: &mut DrawCx) {
        let theme = shell::theme(original.theme, self.screen);
        let mut hints = Vec::new();
        let mut cx = DrawCx::new(original.canvas, original.text, original.icons, &theme, &mut hints);
        self.lay_out(cx.text, &theme);
        self.sheet.draw(&mut cx);
        cx.paragraph(
            &self.title,
            theme.title.family(Family::Serif).size(theme.px_f32(20.)),
            self.heading,
            HAlign::Left,
        );
        if let Some(from) = &self.from {
            cx.paragraph(from, theme.small.gray(INK2), self.from_rect, HAlign::Left);
        }
        self.notes.draw(&mut cx);
        self.ok.draw(&mut cx);
        self.sheet.draw_border(&mut cx);
        for hint in hints {
            original.hint(hint.rect, hint.mode);
        }
    }

    pub fn input(&mut self, input: &crate::platform::TextInput, cx: &mut EventCx) {
        self.notes.pages.text(input, cx);
    }

    pub fn deadline(&self) -> Option<std::time::Instant> {
        self.notes.pages.deadline()
    }
    pub fn tick(&mut self, cx: &mut EventCx) {
        if self.notes.pages.tick(cx.now) {
            cx.redraw();
        }
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction) -> bool {
        self.notes.on_key(key)
    }

    /// True when OK was tapped (or the sheet closed). Swipes turn the pages.
    pub fn gesture(&mut self, g: &Gesture, cx: &mut EventCx, mode: crate::store::PaginationSwipe) -> bool {
        if self.notes.pages.active() {
            self.notes.gesture(g, cx, mode);
            return false;
        }
        if self.on_gesture(g) {
            return true;
        }
        self.notes.gesture(g, cx, mode);
        false
    }
    pub fn on_gesture(&mut self, g: &Gesture) -> bool {
        if self.sheet.on_gesture(g) || self.ok.on_gesture(g) {
            if let Some(updates) = &self.updates
                && !updates.saw_whats_new()
            {
                self.from = Some("Couldn’t save that you’ve seen this. Try OK again.".into());
                return false;
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
fn sample_offer(notes: &str) -> Offer {
    Offer {
        version: "10.12.3".parse().unwrap(),
        released: "2026-12-01".into(),
        notes: notes.into(),
        components: vec!["app".into()],
        download: 12_300_000,
        unpacked: 15_000_000,
    }
}

/// Release notes too long for one page of the offer sheet on any screen.
/// A keeper with Automatic mode off, for an `Updates` in tests.
#[cfg(test)]
fn test_keeper() -> Arc<crate::platform::wifi::Keeper> {
    Arc::new(crate::platform::wifi::Keeper::new(Arc::new(crate::platform::wifi::DeviceRadio), false))
}

#[cfg(test)]
fn long_notes() -> String {
    let item = "- A change that takes a line or two to describe on a small screen.\n";
    format!("The tenth beta.\n\n## Reading\n{}\n## Library\n{}", item.repeat(12), item.repeat(12))
}

/// The offer (with one page of notes, and with several) and go-back
/// sheets, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect, text: &mut crate::gfx::TextRenderer) -> Vec<crate::ui::fit::Parts> {
    use crate::ui::fit::{Parts, text_h};
    let t = &shell::theme(t, screen);
    let mut samples = Vec::new();
    for (name, notes) in
        [("OfferSheet", "Faster page turns.\n\n- Dictionary fixes.".into()), ("OfferSheet pages", long_notes())]
    {
        let mut o = OfferSheet::new(t, screen, sample_offer(&notes));
        o.lay_out(text, t);
        let mut buttons = vec![o.update.hit_rect(), o.later.hit_rect(), o.skip.hit_rect()];
        if o.notes.pager.visible() {
            buttons.push(o.notes.pager.rect());
        }
        let needed = o.notes.one_page_height().unwrap_or(t.body.line_height().ceil() as i32);
        let mut sheet = Parts::new(name, o.sheet.rect(), buttons).reference(16., 16., 44.).body(o.notes.body(), needed);
        let meta = o.meta_line(text, t);
        sheet = sheet.body(o.meta, text_h(text, &meta, t.small.size(t.px_f32(11.)), o.meta.w));
        if let Some(why) = o.blocked {
            let r = o.blocked_rect(t);
            sheet = sheet.body(r, text_h(text, why, t.small.size(t.px_f32(11.)), r.w));
        }
        samples.push(sheet);
    }
    let several = |n: usize| WhatsNew {
        version: "10.12.3".parse().unwrap(),
        from: Some("10.11.0".parse().unwrap()),
        notes: vec![("10.12.3".parse().unwrap(), "Faster page turns.\n\n- Dictionary fixes.\n"); n],
    };
    let updates = Arc::new(Updates::new(
        update::Paths { root: "/nonexistent".into() },
        update::Source::configured(),
        test_keeper(),
    ));
    for (name, news) in [("WhatsNewSheet", several(1)), ("WhatsNewSheet pages", several(5))] {
        let mut w = WhatsNewSheet::after_update(t, screen, updates.clone(), &news);
        w.lay_out(text, t);
        let mut buttons = vec![w.ok.hit_rect()];
        if w.notes.pager.visible() {
            buttons.push(w.notes.pager.rect());
        }
        let needed = w.notes.one_page_height().unwrap_or(t.body.line_height().ceil() as i32);
        let from = w.from.clone().unwrap_or_default();
        samples.push(
            Parts::new(name, w.sheet.rect(), buttons)
                .reference(16., 16., 44.)
                .body(w.notes.body(), needed)
                .body(w.from_rect, text_h(text, &from, t.small, w.from_rect.w)),
        );
    }
    let mut back = GoBackSheet::new(t, screen, &"10.12.3".parse().unwrap(), &"10.11.0".parse().unwrap());
    samples.push(back.decision.fit_parts(t, text, "GoBackSheet"));
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_dates_read_as_words() {
        assert_eq!(release_date("2026-12-01"), "1 December 2026");
        assert_eq!(release_date("2027-01-31"), "31 January 2027");
        assert_eq!(release_date("soon"), "soon");
        assert_eq!(release_date("2026-13-01"), "2026-13-01");
    }

    #[test]
    fn long_notes_turn_in_pages_and_short_ones_fit() {
        use crate::gfx::{Canvas, IconRenderer, TextRenderer};
        use crate::ui::gesture::Direction;
        let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
        for (w, h, dpi) in [(1272, 1696, 300), (800, 600, 167)] {
            let (t, screen) = (Theme::for_dpi(dpi), Rect::new(0, 0, w, h));
            let mut canvas = Canvas::new(w as u32, h as u32);
            let mut draw =
                |o: &mut OfferSheet| o.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]));
            let mut short = OfferSheet::new(&t, screen, sample_offer("Faster page turns."));
            let (before, sheet_h) = (short.notes.body(), short.sheet.rect().h);
            draw(&mut short);
            assert!(!short.notes.pager.visible(), "{w}x{h}");
            if w > h {
                assert!(short.notes.body().h > before.h, "{w}x{h}: one page takes the pager's room too");
            } else {
                assert!(short.sheet.rect().h < sheet_h, "{w}x{h}: the bottom sheet shrinks to its notes");
                assert!(short.notes.one_page_height().is_some_and(|n| n <= short.notes.body().h), "{w}x{h}");
            }
            let mut long = OfferSheet::new(&t, screen, sample_offer(&long_notes()));
            draw(&mut long);
            assert!(long.notes.pager.visible() && long.notes.pager.pages > 1, "{w}x{h}");
            let (body, pager) = (long.notes.body(), long.notes.pager.rect());
            assert!(body.bottom() < pager.y && pager.bottom() < long.update.rect().y, "{w}x{h}: pager between");
            let at = body.center();
            c_tests::with_event(&t, screen, |cx| {
                long.on_gesture(&Gesture::Down(at), cx, Default::default());
                assert_eq!(
                    long.on_gesture(&Gesture::Swipe { dir: Direction::Left, from: at, to: at }, cx, Default::default()),
                    None
                );
            });
            assert_eq!(long.notes.pager.page, 1, "{w}x{h}: a swipe turns the page");
            draw(&mut long);
        }
    }

    #[test]
    fn a_refused_install_exit_offers_try_again_and_close() {
        use crate::geom::Point;
        use crate::update::Source;
        use std::time::Instant;

        let root = tempfile::tempdir().unwrap();
        let updates =
            Arc::new(Updates::new(update::Paths { root: root.path().to_owned() }, Source::configured(), test_keeper()));
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let version: Version = "0.3.0".parse().unwrap();
        let mut cx = EventCx {
            theme: &t,
            screen,
            now: Instant::now(),
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        };
        let mut s = UpdateScreen::new(&t, screen, updates, Waker::new(|| {}), Job::Update(version.clone()), &cx);
        let tap = |s: &mut UpdateScreen, r: Rect, cx: &mut EventCx| {
            let p = Point::new(r.x + r.w / 2, r.y + r.h / 2);
            s.on_gesture(Gesture::Down(p), cx);
            s.on_gesture(Gesture::Tap(p), cx)
        };

        // The download finished: the screen asks to exit, once.
        (s.started, s.status.download) = (true, Some(DownloadState::Ready(version)));
        s.arm_finish();
        assert!(matches!(s.run_pending_work(&mut cx), Action::ExitWith(EXIT_INSTALL)));
        assert!(!s.has_pending_work());

        // The exit is refused: nothing re-asks, and the way out is on screen.
        s.exit_refused();
        s.arm_finish();
        assert!(!s.has_pending_work());
        assert!(s.progress().0.contains("restart"));

        // Try again asks for the exit once more.
        let retry = s.retry.rect();
        tap(&mut s, retry, &mut cx);
        assert!(matches!(s.run_pending_work(&mut cx), Action::ExitWith(EXIT_INSTALL)));

        // Refused again: Close leaves the screen.
        s.exit_refused();
        let close = s.close.rect();
        assert!(matches!(tap(&mut s, close, &mut cx), Action::Pop));
    }
}

#[cfg(test)]
mod c_tests {
    use super::*;
    use crate::geom::Point;
    use crate::gfx::{Canvas, IconRenderer, TextRenderer};
    use std::time::Instant;

    pub(super) fn with_event(t: &Theme, screen: Rect, f: impl FnOnce(&mut EventCx)) {
        f(&mut EventCx {
            theme: t,
            screen,
            now: Instant::now(),
            toast: &mut None,
            forced: &mut vec![],
            needs_redraw: &mut false,
            swipe: &mut None,
            battery: None,
            dark: false,
        });
    }
    fn updates(root: &std::path::Path) -> Arc<Updates> {
        Arc::new(Updates::new(update::Paths { root: root.to_owned() }, update::Source::configured(), test_keeper()))
    }
    fn capture(name: &str, canvas: &Canvas) {
        if let Ok(out) = std::env::var("VERSO_C_EVIDENCE") {
            crate::gfx::save_gray_png(
                &std::path::Path::new(&out).join(format!("{name}.png")),
                canvas.width(),
                canvas.height(),
                canvas.gray_data(),
            )
            .unwrap();
        }
    }
    #[test]
    fn c_lifecycle_states_are_truthful_and_old_results_cannot_request_install() {
        let root = tempfile::tempdir().unwrap();
        for (w, h) in [(1080, 1440), (1440, 1080)] {
            let screen = Rect::new(0, 0, w, h);
            let base = Theme::for_dpi(300);
            let owner = updates(root.path());
            with_event(&base, screen, |cx| {
                let mut s = UpdateScreen::new(
                    &base,
                    screen,
                    owner.clone(),
                    Waker::new(|| {}),
                    Job::Update("0.5.0".parse().unwrap()),
                    cx,
                );
                assert!(!s.working());
                assert_eq!(s.failure(), Some(&DownloadError::Unavailable));
                assert!(!s.has_pending_work());
                assert!(!s.failure().unwrap().retry_helps());
                for (step, measured) in [
                    (Step::Preparing, false),
                    (Step::Downloading { done: 12_600_000, total: 30_000_000 }, true),
                    (Step::Downloading { done: 0, total: 0 }, false),
                    (Step::Unpacking { done: 1, total: 2 }, false),
                    (Step::Finishing, false),
                ] {
                    s.status.download = Some(DownloadState::Working(step.clone()));
                    s.sync_buttons();
                    assert_eq!(s.progress().2.is_some(), measured);
                    if step == Step::Finishing {
                        assert!(!s.cancel.enabled);
                    }
                }
                s.status.download =
                    Some(DownloadState::Working(Step::Downloading { done: 12_600_000, total: 30_000_000 }));
                s.sync_buttons();
                let mut canvas = Canvas::new(w as u32, h as u32);
                canvas.fill(crate::ui::theme::PAPER);
                s.draw(&mut DrawCx::new(
                    &mut canvas,
                    &mut TextRenderer::new(),
                    &mut IconRenderer::default(),
                    &base,
                    &mut vec![],
                ));
                if w > h {
                    capture("progress-landscape", &canvas);
                }
                s.status.cancelling = true;
                assert!(s.progress().1.contains("Cancelling"));
                s.sync_buttons();
                assert!(!s.cancel.enabled);
                s.status.cancelling = false;
                s.status.download = Some(DownloadState::Failed(DownloadError::Cancelled));
                s.arm_finish();
                assert!(!s.has_pending_work(), "Cancelled awaits explicit Close");
                s.status.download = Some(DownloadState::Ready("0.5.0".parse().unwrap()));
                assert!(s.progress().1.contains("not yet confirmed"));
                s.arm_finish();
                s.operation += 1;
                assert!(matches!(s.run_pending_work(cx), Action::None), "old operation cannot install");
                assert!(!s.has_pending_work());
                let close = s.close.hit_rect().center();
                s.on_gesture(Gesture::Down(close), cx);
                assert!(matches!(s.on_gesture(Gesture::Tap(close), cx), Action::Pop));
            });
        }
    }
    #[test]
    fn c_offer_dismissal_is_later_and_sheets_keep_the_capability_gate() {
        let root = tempfile::tempdir().unwrap();
        let owner = updates(root.path());
        for screen in [Rect::new(0, 0, 1080, 1440), Rect::new(0, 0, 1440, 1080)] {
            let base = Theme::for_dpi(300);
            let mut offer = OfferSheet::new(&base, screen, sample_offer(&long_notes()));
            assert!(!offer.update.enabled);
            let mut canvas = Canvas::new(screen.w as u32, screen.h as u32);
            canvas.fill(crate::ui::theme::PAPER);
            let mut text = TextRenderer::new();
            let mut icons = IconRenderer::default();
            offer.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
            assert!(offer.notes.pager.pages > 1);
            assert!(screen.contains_rect(&offer.update.hit_rect()));
            if screen.w < screen.h {
                capture("offer-portrait-gated", &canvas);
            }
            // Applying Close uses the same incumbent state transition as Later.
            offer.apply(&OfferEvent::Close, &owner);
            assert!(!owner.available());
            assert!(!owner.start(Job::Update(offer.offer.version), None, &Waker::new(|| {})));
            let mut back = GoBackSheet::new(&base, screen, &"0.5.0".parse().unwrap(), &"0.4.0".parse().unwrap());
            canvas.fill(crate::ui::theme::PAPER);
            back.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &base, &mut vec![]));
            assert!(!back.going && back.exit().is_none());
            if screen.w < screen.h {
                capture("rollback-confirmation-portrait-gated", &canvas);
            }
            with_event(&base, screen, |cx| {
                let p = Point::new(0, 0);
                back.on_gesture(&Gesture::Down(p), cx, Default::default());
                assert_eq!(back.on_gesture(&Gesture::Tap(p), cx, Default::default()), Some(false));
                let p = back.decision.delete.hit_rect().center();
                back.on_gesture(&Gesture::Down(p), cx, Default::default());
                assert_eq!(back.on_gesture(&Gesture::Tap(p), cx, Default::default()), Some(true));
                assert!(matches!(back.exit(), Some(Action::ExitWith(EXIT_GO_BACK))));
                assert_eq!(back.on_gesture(&Gesture::Tap(Point::new(0, 0)), cx, Default::default()), None);
            });
        }
    }
    #[test]
    fn c_failed_notice_acknowledgements_stay_open_for_retry() {
        let root = tempfile::tempdir().unwrap();
        let owner = updates(root.path());
        let screen = Rect::new(0, 0, 1080, 1440);
        let t = Theme::for_dpi(300);
        // A directory at the incumbent file path is an actual I/O failure.
        let rollback = root.path().join(verso_update::launcher::ROLLBACK_PATH);
        std::fs::create_dir_all(&rollback).unwrap();
        let value = Rollback::parse(br#"{"format":1,"from":"0.5.0","to":"0.4.0","reason":"hang"}"#).unwrap();
        let mut sheet = RollbackSheet::new(&t, screen, owner.clone(), &value);
        let p = sheet.notice.ok.hit_rect().center();
        with_event(&t, screen, |cx| {
            sheet.on_gesture(&Gesture::Down(p), cx, Default::default());
            assert!(!sheet.on_gesture(&Gesture::Tap(p), cx, Default::default()));
        });
        assert!(sheet.notice.from.as_ref().unwrap().contains("Couldn’t dismiss"));
        std::fs::remove_dir(&rollback).unwrap();
        std::fs::write(&rollback, b"retained until OK").unwrap();
        with_event(&t, screen, |cx| {
            sheet.on_gesture(&Gesture::Down(p), cx, Default::default());
            assert!(sheet.on_gesture(&Gesture::Tap(p), cx, Default::default()));
        });
        assert!(!rollback.exists());
        let seen = root.path().join(whats_new::SEEN_PATH);
        std::fs::create_dir_all(&seen).unwrap();
        let news = WhatsNew {
            version: "0.4.0".parse().unwrap(),
            from: Some("0.3.0".parse().unwrap()),
            notes: vec![("0.4.0".parse().unwrap(), "Embedded notes")],
        };
        let mut sheet = WhatsNewSheet::after_update(&t, screen, owner, &news);
        let p = sheet.ok.hit_rect().center();
        sheet.on_gesture(&Gesture::Down(p));
        assert!(!sheet.on_gesture(&Gesture::Tap(p)));
        assert!(sheet.from.as_ref().unwrap().contains("Couldn’t save"));
        std::fs::remove_dir(&seen).unwrap();
        sheet.on_gesture(&Gesture::Down(p));
        assert!(sheet.on_gesture(&Gesture::Tap(p)));
        assert!(seen.is_file());
    }
}
