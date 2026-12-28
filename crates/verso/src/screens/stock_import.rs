//! Optional import shared by Welcome and Library settings. Listing the sources
//! never opens a book. A selected source gets a cancellable, read-only preview.
//! The app owns shutdown and only the offline position writer can apply it.
use super::paged_list::Pages;
use super::settings::{PageId, SettingsScreen, shell};
use super::{Action, EventCx, RelayoutState, Screen, SettingsLayer};
use crate::geom::Rect;
use crate::gfx::{HAlign, Icon};
use crate::platform::{KeyAction, TextInput, Waker};
use crate::store::{
    Store,
    migration::{self, Outcome, Review, Source},
};
use crate::ui::gesture::Gesture;
use crate::ui::theme::{DIVIDER, INK2, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press};
use crate::ui::widgets::{Button, ButtonKind};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum Resume {
    #[default]
    Sources,
    Review(Source),
    Result(Outcome),
}

enum State {
    Loading,
    Sources(Vec<Source>),
    Ready(Review),
    Failed,
    Closing,
    Result(Outcome),
}

struct Pending {
    cancelled: Arc<AtomicBool>,
    reply: mpsc::Receiver<State>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

pub(super) struct Flow {
    resume: Resume,
    state: State,
    pending: Option<Pending>,
    pub pages: Pages,
    rows: Vec<(usize, Rect, Press)>,
    action: Option<Button>,
}

impl Flow {
    pub fn new(store: &Store, waker: &Waker, resume: Resume) -> Self {
        let mut this = Self {
            resume,
            state: State::Loading,
            pending: None,
            pages: Pages::new(0x7611),
            rows: Vec::new(),
            action: None,
        };
        if let Resume::Result(outcome) = this.resume {
            this.state = State::Result(outcome);
            return this;
        }
        let (tx, reply) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let wake = waker.clone();
        let root = store.root();
        let request = this.resume.clone();
        let started = std::thread::Builder::new().name("verso-import-preview".into()).spawn(move || {
            let result = match request {
                Resume::Sources => migration::sources(&root).map(State::Sources),
                Resume::Review(source) => {
                    migration::preview(root, &source, &|| stop.load(Ordering::Relaxed)).map(State::Ready)
                }
                Resume::Result(_) => unreachable!(),
            };
            if !stop.load(Ordering::Relaxed) && tx.send(result.unwrap_or(State::Failed)).is_ok() {
                wake.wake();
            }
        });
        if started.is_ok() {
            this.pending = Some(Pending { cancelled, reply });
        } else {
            this.state = State::Failed;
        }
        this
    }

    pub fn resume(&self) -> Resume {
        self.resume.clone()
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn closing(&self) -> bool {
        matches!(self.state, State::Closing)
    }
    pub fn done(&self) -> bool {
        matches!(self.state, State::Result(Outcome::Imported | Outcome::Saved | Outcome::Unchanged))
    }
    pub fn poll(&mut self, cx: &mut EventCx) {
        let Some(job) = &self.pending else { return };
        self.state = match job.reply.try_recv() {
            Ok(state) => state,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => State::Failed,
        };
        self.pending = None;
        cx.redraw();
    }
    pub fn back(&mut self, store: &Store, waker: &Waker) -> bool {
        if matches!(self.resume, Resume::Review(_)) {
            *self = Self::new(store, waker, Resume::Sources);
            return true;
        }
        false
    }

    pub fn refused(&mut self) {
        if self.closing() {
            self.state = State::Failed;
            self.action = None;
        }
    }

    fn button(&self, setup: bool) -> Option<&'static str> {
        match &self.state {
            State::Ready(review)
                if review.changes == 0 && matches!(&self.resume, Resume::Review(source) if source.saved()) =>
            {
                None
            }
            State::Ready(review) if review.changes == 0 => Some("Save a copy"),
            State::Ready(_) => {
                Some(if verso_update::launcher::protocol() >= 2 { "Import & restart" } else { "Import & exit" })
            }
            State::Sources(items) if items.is_empty() => Some("Check again"),
            State::Failed | State::Result(Outcome::Failed) => Some("Try again"),
            State::Result(_) if !setup => Some("Done"),
            _ => None,
        }
    }

    pub fn has_setup_action(&self) -> bool {
        self.button(true).is_some()
    }

    pub fn draw(&mut self, area: Rect, screen: Rect, setup: bool, cx: &mut DrawCx) {
        let t = cx.theme;
        let content = if let Some(label) = self.button(setup) {
            let (hit, body) = if setup { (setup_footer(screen, t).1, area) } else { with_action(area, t) };
            let action = self.action.get_or_insert_with(|| Button::control(label, ButtonKind::Primary));
            action.place_in(hit, t.form_action_height());
            action.draw(cx);
            body
        } else {
            self.action = None;
            area
        };
        match &self.state {
            State::Sources(items) if !items.is_empty() => {
                let intro = "Choose a source to preview your reading data and settings. Your books and the original data stay in place.";
                let list = titled(content, "Available sources", intro, cx);
                let row_h = t.control_target().max(t.px(48.));
                self.pages.measure_rows(list, std::iter::repeat_n(row_h, items.len()), 1, t);
                let mut previous = std::mem::take(&mut self.rows);
                for (i, row) in self.pages.rows() {
                    let press = previous
                        .iter_mut()
                        .find(|(id, rect, _)| *id == i && *rect == row)
                        .map(|(_, _, press)| std::mem::take(press))
                        .unwrap_or_default();
                    let (arrow, label) = row.split_right(t.px(20.));
                    cx.line(&items[i].label, t.body, label, HAlign::Left);
                    cx.icon(Icon::ChevronRight, arrow, t.px(12.), INK2);
                    cx.hline(row.bottom(), row.x, row.right(), t.hairline, DIVIDER);
                    self.rows.push((i, row, press));
                }
            }
            State::Ready(review) => {
                let Resume::Review(source) = &self.resume else { return };
                let r = &review.report;
                let details = details(review, source.saved());
                let height = t.px(32.);
                let title = Rect { h: height, ..content };
                cx.line(&source.label, t.section, title, HAlign::Left);
                let list = content.split_top(height).1;
                let fields = [
                    ("Books matched", r.matched_books),
                    ("Reading states", r.positions),
                    ("Notes and marks", r.annotations),
                    ("Reading sessions", r.sessions),
                    ("Local choices kept", r.conflicts),
                    ("Invalid records", review.invalid),
                ];
                let metric_h = t.px(26.);
                let metrics = fields.len() / 2;
                let heights =
                    std::iter::repeat_n(metric_h, metrics).chain(details.iter().map(|s| paragraph_h(s, list.w, cx)));
                self.pages.measure_rows(list, heights, 2, t);
                for (i, row) in self.pages.rows() {
                    if i < metrics {
                        let halves = row.columns::<2>(t.px(16.));
                        for (cell, (label, n)) in halves.into_iter().zip(&fields[i * 2..]) {
                            let count = n.to_string();
                            let w = cx.text.width(&count, t.section).ceil() as i32 + t.px(4.);
                            let (number, name) = cell.split_right(w);
                            cx.line(label, t.small.gray(INK2), name, HAlign::Left);
                            cx.line(&count, t.section, number, HAlign::Right);
                        }
                        cx.hline(row.bottom(), row.x, row.right(), t.hairline, DIVIDER);
                    } else {
                        paragraph(&details[i - metrics], row, cx);
                    }
                }
            }
            state => {
                let (title, note) = match state {
                    State::Loading if matches!(self.resume, Resume::Review(_)) => {
                        ("Checking books…", "Matching books by content. You can go back to cancel.")
                    }
                    State::Loading => ("Looking for Verso…", "Checking this device for saved data."),
                    State::Sources(_) => {
                        ("No data found", "Open Verso on this device first, then close it and check again.")
                    }
                    State::Failed => ("Preview unavailable", "Check the source and available storage, then try again."),
                    State::Closing => ("Importing…", "Saving your reading data and a private copy. Please wait."),
                    State::Result(Outcome::Imported) => (
                        "Import complete",
                        "Your reading data is ready. A private copy is available in Library & Home.",
                    ),
                    State::Result(Outcome::Saved) => {
                        ("Copy saved", "You can revisit this copy in Library & Home after an update.")
                    }
                    State::Result(Outcome::Unchanged) => {
                        ("Already up to date", "This saved copy has no new data to import.")
                    }
                    State::Result(Outcome::Failed) => (
                        "Import interrupted",
                        "Your data may have changed. Check storage and review a new preview before trying again.",
                    ),
                    State::Ready(_) => unreachable!(),
                };
                let h = t.px(32.) + paragraph_h(note, content.w, cx);
                titled(content.center_box(content.w, h), title, note, cx);
            }
        }
        self.pages.draw(screen, cx);
    }

    pub fn gesture(&mut self, g: &Gesture, store: &Store, waker: &Waker, cx: &mut EventCx) -> Action {
        if self.closing() {
            return Action::None;
        }
        if self.pages.page_count() > 1 && self.pages.gesture(g, cx.screen, store.settings().pagination_swipe, cx) {
            return Action::None;
        }
        if let State::Sources(sources) = &self.state {
            for (id, rect, press) in &mut self.rows {
                if press.clicked(g, *rect, true) {
                    *self = Self::new(store, waker, Resume::Review(sources[*id].clone()));
                    return Action::None;
                }
            }
        }
        if self.action.as_mut().is_some_and(|b| b.on_gesture(g)) {
            match (&self.state, &self.resume) {
                (State::Ready(review), Resume::Review(source)) => {
                    let request = review.confirm(source, store);
                    self.state = State::Closing;
                    self.pages = Pages::new(0x7611);
                    return Action::ImportVerso(request);
                }
                (State::Result(Outcome::Failed) | State::Sources(_), _) => {
                    *self = Self::new(store, waker, Resume::Sources)
                }
                (State::Failed, _) => *self = Self::new(store, waker, self.resume()),
                (State::Result(_), _) => return Action::Pop,
                _ => {}
            }
        }
        Action::None
    }
}
/// Setup shares one row between Back, Later and the primary action.
pub(super) fn setup_footer(screen: Rect, t: &Theme) -> (Rect, Rect) {
    let right = screen.right() - t.px(16.);
    let y = screen.bottom() - t.px(54.);
    let primary = Rect::new(right - t.px(148.), y, t.px(148.), t.control_target());
    let later = Rect::new(primary.x - t.px(80.), y, t.px(72.), t.control_target());
    (later, primary)
}

fn with_action(area: Rect, t: &Theme) -> (Rect, Rect) {
    let (hit, rest) = area.split_bottom(t.control_target());
    (hit, Rect { h: rest.h - t.px(6.), ..rest })
}

const POLICY: &str = "Import reading data and settings. Keep newer local changes and a private copy of the source. Accounts stay separate.";

fn details(review: &Review, saved: bool) -> Vec<String> {
    let mut lines = vec![
        if review.changes == 0 {
            if saved {
                "No changes to apply. This copy is still available for future updates."
            } else {
                "No changes to apply today. Save a private copy for future updates."
            }
        } else {
            POLICY
        }
        .to_owned(),
    ];
    if review.invalid > 0 {
        lines.push("Invalid records will be skipped.".into());
    }
    if !review.report.deferred.is_empty() {
        let groups: Vec<_> = review.report.deferred.iter().copied().collect();
        for chunk in groups.chunks(5) {
            lines.push(format!("Saved for later · {}", chunk.join(", ")));
        }
    }
    if review.changes > 0 || !saved {
        lines.push(
            if verso_update::launcher::protocol() >= 2 {
                "Verso Redesign will restart after saving."
            } else {
                "Open Verso Redesign again after it closes."
            }
            .into(),
        );
    }
    lines
}

fn paragraph_h(label: &str, width: i32, cx: &mut DrawCx) -> i32 {
    cx.text.measure(label, cx.theme.small, Some(width as f32)).1.ceil() as i32 + cx.theme.px(10.)
}

fn paragraph(label: &str, r: Rect, cx: &mut DrawCx) {
    let pad = cx.theme.px(5.);
    cx.paragraph(label, cx.theme.small.gray(INK2), Rect { y: r.y + pad, h: r.h - pad, ..r }, HAlign::Left);
}

fn titled(area: Rect, title: &str, note: &str, cx: &mut DrawCx) -> Rect {
    let (heading, rest) = area.split_top(cx.theme.px(32.));
    cx.line(title, cx.theme.section, heading, HAlign::Left);
    let (body, list) = rest.split_top(paragraph_h(note, area.w, cx));
    paragraph(note, body, cx);
    list
}

pub(crate) struct ImportScreen {
    store: Store,
    waker: Waker,
    screen: Rect,
    theme: Theme,
    header: shell::Header,
    flow: Flow,
}

impl ImportScreen {
    pub(crate) fn new(t: &Theme, screen: Rect, store: Store, waker: Waker, resume: Resume) -> Self {
        let theme = shell::theme(t, screen);
        let header = shell::Header::child(PageId::StockImport.title(), screen, &theme);
        let flow = Flow::new(&store, &waker, resume);
        Self { store, waker, screen, theme, header, flow }
    }
}

impl Screen for ImportScreen {
    fn name(&self) -> &'static str {
        PageId::StockImport.title()
    }
    fn settings_layer(&self) -> SettingsLayer {
        SettingsLayer::Page
    }
    fn allows_top_drawer(&self) -> bool {
        false
    }
    fn can_auto_turn(&self) -> bool {
        self.can_relayout()
    }
    fn can_relayout(&self) -> bool {
        !self.flow.closing() && !self.flow.pages.active()
    }
    fn relayout_state(&self, state: &mut RelayoutState) {
        state.settings.push(SettingsScreen::StockImport(self.flow.resume()));
    }
    fn draw(&mut self, outer: &mut DrawCx) {
        let t = &self.theme;
        let cx = &mut outer.content_with_theme(t);
        cx.fill(self.screen, PAPER);
        self.header.draw(cx);
        let content = shell::content(self.screen, t).split_bottom(t.px(10.)).1;
        self.flow.draw(content, self.screen, false, cx);
    }
    fn on_background(&mut self, cx: &mut EventCx) {
        self.flow.poll(cx);
    }
    fn busy(&self) -> bool {
        self.flow.busy()
    }
    fn exit_refused(&mut self) {
        self.flow.refused();
    }
    fn deadline(&self) -> Option<std::time::Instant> {
        self.flow.pages.deadline()
    }
    fn on_tick(&mut self, cx: &mut EventCx) -> Action {
        if self.flow.pages.tick(cx.now) {
            cx.redraw();
        }
        Action::None
    }
    fn on_key(&mut self, key: KeyAction, cx: &mut EventCx) -> Action {
        self.flow.pages.key(key);
        cx.redraw();
        Action::None
    }
    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if !self.flow.pages.active() {
            return false;
        }
        self.flow.pages.text(input, cx);
        true
    }
    fn on_gesture(&mut self, g: Gesture, outer: &mut EventCx) -> Action {
        let cx = &mut outer.with_theme(&self.theme);
        cx.redraw();
        if self.flow.closing() {
            return Action::None;
        }
        if !self.flow.pages.active()
            && let Some(action) = self.header.on_gesture(&g)
        {
            if matches!(action, Action::Pop) && self.flow.back(&self.store, &self.waker) {
                return Action::None;
            }
            return action;
        }
        self.flow.gesture(&g, &self.store, &self.waker, cx)
    }
}
#[cfg(test)]
pub(super) fn fit_samples(
    base: &Theme,
    screen: Rect,
    text: &mut crate::gfx::TextRenderer,
) -> Vec<crate::ui::fit::Parts> {
    use crate::ui::fit::{Parts, text_h};
    let t = &shell::theme(base, screen);
    let settings = shell::content(screen, t).split_bottom(t.px(10.)).1;
    let setup = super::setup::body_rect(t, screen);
    let (later, confirm) = setup_footer(screen, t);
    let (action, content) = with_action(settings, t);
    [("Setup import", setup, vec![later, confirm]), ("Settings import", content, vec![action])]
        .into_iter()
        .map(|(name, content, mut buttons)| {
            let list = content.split_top(t.px(32.)).1;
            let (pager, body) = super::paged_list::split_area(list, true, t);
            let needed = text_h(text, POLICY, t.small, body.w) + t.px(10.);
            buttons.push(pager);
            Parts::new(name, screen, buttons).reference(12., 12., 44.).body(body, needed)
        })
        .collect()
}
