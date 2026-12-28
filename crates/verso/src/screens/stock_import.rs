//! Optional import shared by Welcome and Library settings. Listing the sources
//! never opens a book. A selected source gets a cancellable, read-only preview.
//! The app owns shutdown and only the offline position writer can apply it.
mod preview;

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
use crate::ui::theme::{DIVIDER, INK, INK2, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press};
use crate::ui::widgets::{Button, ButtonKind, feedback};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum Resume {
    #[default]
    Sources,
    Review {
        source: Source,
        from_list: bool,
        details: bool,
    },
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
    reply: mpsc::Receiver<(Resume, State)>,
}

// Keep discovery and preview on one worker, but let the screen acknowledge
// a single source before the slower book matching pass.
fn load(store: Store, request: &mut Resume, stop: &AtomicBool, found: impl FnOnce(&Resume)) -> anyhow::Result<State> {
    if matches!(request, Resume::Sources) {
        let sources = migration::sources(&store.root())?;
        let [source] = sources.as_slice() else { return Ok(State::Sources(sources)) };
        *request = Resume::Review { source: source.clone(), from_list: false, details: false };
        found(request);
    }
    let Resume::Review { source, .. } = request else { unreachable!() };
    migration::preview(&store, source, &|| stop.load(Ordering::Relaxed)).map(State::Ready)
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
    details_link: Option<(Rect, Press)>,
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
            details_link: None,
        };
        if let Resume::Result(outcome) = this.resume {
            this.state = State::Result(outcome);
            return this;
        }
        let (tx, reply) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let wake = waker.clone();
        let store = store.dictionary_context();
        let mut request = this.resume.clone();
        let started = std::thread::Builder::new().name("verso-import-preview".into()).spawn(move || {
            let send = |resume, state| {
                if !stop.load(Ordering::Relaxed) && tx.send((resume, state)).is_ok() {
                    wake.wake();
                }
            };
            let result = load(store, &mut request, &stop, |r| send(r.clone(), State::Loading));
            send(request, result.unwrap_or(State::Failed));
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
    #[cfg(test)]
    pub(super) fn details_rect(&self) -> Rect {
        self.details_link.as_ref().unwrap().0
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
        // Wakes can coalesce. Drain a fast preview in the same frame so
        // the progress message never hides an already available result.
        while let Some(job) = &self.pending {
            match job.reply.try_recv() {
                Ok((resume, state)) => {
                    self.resume = resume;
                    self.state = state;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.state = State::Failed,
            }
            if !matches!(self.state, State::Loading) {
                self.pending = None;
            }
            cx.redraw();
        }
    }
    pub fn in_details(&self) -> bool {
        matches!(self.state, State::Ready(_)) && matches!(self.resume, Resume::Review { details: true, .. })
    }

    fn set_details(&mut self, visible: bool) {
        if let Resume::Review { details, .. } = &mut self.resume {
            *details = visible;
            self.action = None;
            self.details_link = None;
            self.pages = Pages::new(0x7611);
        }
    }

    pub fn back(&mut self, store: &Store, waker: &Waker) -> bool {
        if self.in_details() {
            self.set_details(false);
            return true;
        }
        if matches!(self.resume, Resume::Review { from_list: true, .. }) {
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
            State::Ready(_) if self.in_details() => None,
            State::Ready(review) => {
                let Resume::Review { source, .. } = &self.resume else { return None };
                let restart = verso_update::launcher::protocol() >= 2;
                if review.changes > 0 {
                    Some(if restart { "Import & restart" } else { "Import & exit" })
                } else if source.saved() {
                    None
                } else {
                    Some(if restart { "Save & restart" } else { "Save & exit" })
                }
            }
            State::Sources(items) if items.is_empty() => Some("Check again"),
            State::Failed | State::Result(Outcome::Changed | Outcome::Failed) => Some("Try again"),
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
                let row_h = t.control_target().max(t.px(48.));
                self.pages.measure_rows(content, std::iter::repeat_n(row_h, items.len()), 1, t);
                let mut previous = std::mem::take(&mut self.rows);
                for (i, row) in self.pages.rows() {
                    let press = previous
                        .iter_mut()
                        .find(|(id, rect, _)| *id == i && *rect == row)
                        .map(|(_, _, press)| std::mem::take(press))
                        .unwrap_or_default();
                    link(&items[i].label, row, &press, cx);
                    cx.hline(row.bottom(), row.x, row.right(), t.hairline, DIVIDER);
                    self.rows.push((i, row, press));
                }
            }
            State::Ready(review) => {
                let Resume::Review { source, details, .. } = &self.resume else { return };
                if *details {
                    preview::details(review, source, content, &mut self.pages, cx);
                } else {
                    let (rect, press) = self.details_link.get_or_insert_with(Default::default);
                    *rect = preview::summary(review, source, content, cx);
                    link("View details", *rect, press, cx);
                }
            }
            State::Sources(_) => {
                feedback::empty(cx, content, "No data found", Some("Open Verso, then close it and check again."))
            }
            State::Loading => match &self.resume {
                Resume::Review { source, .. } if source.saved() => {
                    cx.line("Reading saved copy…", t.body, content, HAlign::Center)
                }
                Resume::Review { .. } => {
                    feedback::empty(cx, content, "Verso found", Some("Reading data and matching books…"))
                }
                _ => cx.line("Looking for Verso…", t.body, content, HAlign::Center),
            },
            State::Closing => cx.line("Saving…", t.body, content, HAlign::Center),
            State::Failed => feedback::empty(
                cx,
                content,
                "Preview unavailable",
                Some("Check the source and available storage, then try again."),
            ),
            State::Result(Outcome::Changed) => feedback::empty(
                cx,
                content,
                "Preview out of date",
                Some("The data changed. Nothing was imported. Check the new preview before continuing."),
            ),
            State::Result(Outcome::Failed) => feedback::empty(
                cx,
                content,
                "Import interrupted",
                Some("Some data may have changed. Check storage and preview again."),
            ),
            State::Result(outcome) => {
                let label = match outcome {
                    Outcome::Imported => "Import complete",
                    Outcome::Saved => "Copy saved",
                    Outcome::Unchanged => "Already up to date",
                    Outcome::Changed | Outcome::Failed => unreachable!(),
                };
                let (mark, title) = content.center_box(content.w, t.px(88.)).split_top(t.px(48.));
                cx.icon(Icon::Check, mark, t.px(36.), INK);
                cx.line(label, t.title, title, HAlign::Center);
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
                    *self = Self::new(
                        store,
                        waker,
                        Resume::Review { source: sources[*id].clone(), from_list: true, details: false },
                    );
                    return Action::None;
                }
            }
        }
        if let Some((rect, press)) = &mut self.details_link
            && press.clicked(g, *rect, true)
        {
            self.set_details(true);
            return Action::None;
        }
        if self.action.as_mut().is_some_and(|b| b.on_gesture(g)) {
            match (&mut self.state, &self.resume) {
                (State::Ready(review), Resume::Review { source, .. }) => {
                    let request = review.confirm(source, store);
                    self.details_link = None;
                    self.state = State::Closing;
                    self.pages = Pages::new(0x7611);
                    return Action::ImportVerso(request);
                }
                (State::Result(Outcome::Changed | Outcome::Failed) | State::Sources(_), _) => {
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

fn link(title: &str, row: Rect, press: &Press, cx: &mut DrawCx) {
    let t = cx.theme;
    let (arrow, label) = row.split_right(t.px(20.));
    if press.is_down() {
        cx.fill(row, INK);
    }
    cx.line(title, t.body.gray(if press.is_down() { PAPER } else { INK }), label, HAlign::Left);
    cx.icon(Icon::ChevronRight, arrow, t.px(12.), if press.is_down() { PAPER } else { INK2 });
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
        if !self.flow.done() {
            self.header.draw(cx);
        }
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
        if !self.flow.done() && !self.flow.pages.active() {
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
        if !self.flow.done()
            && !self.flow.pages.active()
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
    use crate::ui::fit::Parts;
    let t = &shell::theme(base, screen);
    let settings = shell::content(screen, t).split_bottom(t.px(10.)).1;
    let setup = super::setup::body_rect(t, screen);
    let (later, confirm) = setup_footer(screen, t);
    let (action, content) = with_action(settings, t);
    [("Setup import", setup, vec![later, confirm]), ("Settings import", content, vec![action])]
        .into_iter()
        .map(|(name, content, mut buttons)| {
            let (link, rows) = content.split_bottom(t.control_target());
            buttons.push(link);
            let needed = preview::required_height(text, t, rows.w);
            Parts::new(name, screen, buttons).reference(12., 12., 44.).body(rows, needed)
        })
        .collect()
}
