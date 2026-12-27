//! Search in book: the session (query, hits, where the search began), the
//! full-screen results list and the bar shown while visiting results.
//! Hits arrive in bounded batches from the book thread; only the reply for the
//! current request ID and layout generation is accepted. The reader's side:
//! `open_search`, `open_hit`, `show_hit`, `hit_shown`, `return_to_origin`,
//! `on_bar`, `on_search`.
use super::*;
use crate::document::{
    Position, SearchBatch, SearchHit, SearchStatus, TocEntry,
    thread::{Command, SearchRequest, Worker},
};
use crate::geom::{Point, Rect};
use crate::gfx::{HAlign, Icon, Weight};
use crate::platform::TextInput;
use crate::reader;
use crate::store::PaginationSwipe;
use crate::ui::gesture::{Direction, Gesture};
use crate::ui::theme::{INK, INK2, INK3, PAPER, Theme};
use crate::ui::widget::{DrawCx, Press, PressEvent};
use crate::ui::widgets::pager::gesture::{Outcome, PaginationGesture};
use crate::ui::widgets::{Button, ButtonKind, IconButton, Keyboard, KeyboardLayout, TextField};
use unicode_segmentation::UnicodeSegmentation;

/// Must match `SNIPPET_BEFORE` in the crengine shim: a context this long was cut.
const SNIPPET_BEFORE: usize = 80;

/// The last presented document location when the Search session began.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Origin {
    pub position: Position,
    pub page: usize,
    pub generation: u64,
}

#[derive(Default)]
pub(super) struct Session {
    pub query: String,
    request: Option<SearchRequest>,
    next_id: u64,
    pub hits: Vec<SearchHit>,
    /// None before the first search.
    pub status: Option<SearchStatus>,
    pub searched_pages: usize,
    pub pages: usize,
    pub error: Option<String>,
    /// Cancelled before finishing (sleep); resumed when search is used again.
    interrupted: bool,
    /// The last opened hit.
    pub current: Option<usize>,
    pub origin: Option<Origin>,
    pub list_page: usize,
    pub(super) pending: Option<Pending>,
    restore_hit: Option<Position>,
    remapping: bool,
    reveal_result: bool,
    mark_page: Option<(u64, usize, usize, usize)>,
    mark_requests: Vec<(SelectionRequest, Position)>,
    marks: Vec<(Position, Vec<Rect>)>,
}
#[derive(Clone)]
pub(super) struct Pending {
    jump: u64,
    destination: Option<(u64, usize, usize)>,
    hit: Option<usize>,
    notice_at: Instant,
    notice: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    book: String,
    query: String,
    origin: Option<Origin>,
    hit: Option<Position>,
    draft: Option<crate::ui::widgets::text_field::EditState>,
    keyboard: Option<crate::ui::widgets::keyboard::KeyboardState>,
    folded: Option<bool>,
    results: bool,
    keyboard_visible: bool,
    collection: Option<CollectionResume>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct CollectionResume {
    expanded: bool,
    displayed: Option<Position>,
    requested: Option<Position>,
    origin: Option<Position>,
    draft: Option<crate::ui::widgets::text_field::EditState>,
}

impl Session {
    /// Starts a new query from the beginning of the book.
    pub fn start(&mut self, query: &str, generation: u64, worker: &Worker) {
        self.remapping = false;
        self.reveal_result = false;
        self.query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        self.hits.clear();
        self.mark_page = None;
        self.mark_requests.clear();
        self.marks.clear();
        self.error = None;
        self.current = None;
        self.pending = None;
        self.restore_hit = None;
        self.list_page = 0;
        self.searched_pages = 0;
        self.interrupted = false;
        if self.query.is_empty() {
            self.request = None;
            self.status = None;
            worker.send(Command::CancelSearch);
            return;
        }
        self.next_id += 1;
        let request = SearchRequest { generation, id: self.next_id };
        self.request = Some(request);
        self.status = Some(SearchStatus::Searching);
        worker.send(Command::Search { request, query: self.query.clone() });
    }

    /// Reconcile the opened hit by its document range after layout/interruption.
    /// An old ordinal never identifies a hit in a new layout.
    pub fn refresh(&mut self, generation: u64, worker: &Worker) {
        if self.request.is_none() || !self.interrupted && !self.stale(generation) {
            return;
        }
        self.refresh_after_layout(generation, worker);
    }

    /// A search queued during layout debounce can be dropped by the worker
    /// before it receives `Layout`. Reissue after that command is queued.
    pub fn refresh_after_layout(&mut self, generation: u64, worker: &Worker) {
        if self.request.is_none() {
            return;
        }
        let (hit, list_page) = (
            self.current
                .and_then(|i| self.hits.get(i))
                .map(|h| h.range.start.clone())
                .or_else(|| self.restore_hit.clone()),
            self.list_page,
        );
        let remapping = self.stale(generation);
        let query = self.query.clone();
        self.start(&query, generation, worker);
        self.remapping = remapping;
        self.reveal_result = remapping;
        self.restore_hit = hit;
        self.list_page = list_page;
    }

    pub fn stale(&self, generation: u64) -> bool {
        self.request.is_some_and(|r| r.generation != generation)
    }

    pub fn running(&self) -> bool {
        self.status == Some(SearchStatus::Searching) && !self.interrupted
    }

    pub fn cancel(&mut self, worker: &Worker) {
        if self.running() {
            worker.send(Command::CancelSearch);
            self.interrupted = true;
        }
    }

    /// True when the reply belongs to the current request.
    pub fn receive(&mut self, request: SearchRequest, result: Result<SearchBatch, String>) -> bool {
        if self.request != Some(request) || self.interrupted {
            return false;
        }
        match result {
            Ok(batch) => {
                self.hits.extend(batch.hits);
                if let Some(at) = &self.restore_hit
                    && let Some(i) = self.hits.iter().position(|h| &h.range.start == at)
                {
                    self.current = Some(i);
                    self.restore_hit = None;
                }
                self.searched_pages = batch.searched_pages;
                self.pages = batch.pages;
                self.status = Some(batch.status);
                if batch.status == SearchStatus::Incomplete {
                    self.error = Some("A page could not be searched. Results found so far are kept.".into());
                }
                if batch.status != SearchStatus::Searching {
                    self.remapping = false;
                }
            }
            Err(message) => {
                log::warn!("search: {message}");
                self.error = Some(message);
                self.remapping = false;
                self.status = Some(SearchStatus::Finished);
            }
        }
        true
    }

    fn summary(&self) -> String {
        let n = self.hits.len();
        if self.remapping {
            return "Updating results…".into();
        }
        if self.pending.as_ref().is_some_and(|p| p.notice) {
            return "Opening…".into();
        }
        if self.error.is_some() {
            return if n == 0 { "Couldn’t search".into() } else { format!("{n} results · incomplete") };
        }
        match self.status {
            None => String::new(),
            Some(SearchStatus::Searching) => {
                if n == 0 {
                    "Searching…".into()
                } else {
                    format!("Searching… · {n} found")
                }
            }
            Some(SearchStatus::Finished) => format!("{n} results for ‘{}’", self.query),
            Some(SearchStatus::Limited) => format!("{n}+ results · limit reached"),
            Some(SearchStatus::Incomplete) => format!("{n} results · incomplete"),
        }
    }
}

pub(super) enum SearchEvent {
    Close,
    Submit(String),
    Open(usize),
}

/// Fullscreen result collection. Document hits and origin remain in Session;
/// this view owns only query editing, keyboard and collection presentation.
pub(super) struct SearchView {
    theme: Theme,
    screen: Rect,
    close: IconButton,
    field: TextField,
    keyboard: Keyboard,
    status: Rect,
    list: Rect,
    pager: crate::ui::widgets::pager::universal::UniversalPagination,
    swipe: PaginationGesture,
    pub pagination_swipe: PaginationSwipe,
    navigation: crate::ui::widgets::pager::collection::Collection,
    heights: Vec<i32>,
    breaks: Vec<usize>,
    measured: usize,
    query: String,
    press: Press,
    pressed: Option<usize>,
    retry: Button,
    recovery: bool,
    recovery_view: Option<crate::ui::widgets::recovery::Recovery>,
    reveal_hit: Option<usize>,
    fixed: bool,
    restore_collection: Option<CollectionResume>,
}
impl SearchView {
    pub(super) fn notice_area(&self, screen: Rect) -> Rect {
        Rect {
            h: if self.keyboard.visible { self.keyboard.rect().y - screen.y } else { self.status.y - screen.y },
            ..screen
        }
    }

    pub fn new(t: &Theme, screen: Rect, session: &Session, focus: bool, layouts: &[KeyboardLayout]) -> Self {
        use crate::ui::{
            layout::ReferenceViewport,
            widgets::pager::collection::{Bounds, Collection},
        };
        let t = t.with_reference(ReferenceViewport::new(screen));
        let mut close = IconButton::control(Icon::Close);
        close.place(Rect::new(
            screen.right() - t.control_target(),
            screen.y + t.px(6.),
            t.control_target(),
            t.control_target(),
        ));
        let mut field = TextField::search();
        field.place(Rect::new(screen.x + t.px(100.), screen.y, screen.w - t.px(144.), t.px(56.)));
        field.edit(&TextInput::Insert(session.query.clone()));
        field.focused = focus;
        let mut keyboard = Keyboard::reference(layouts, Some("Search"));
        keyboard.place(screen, &t);
        keyboard.visible = focus;
        let status =
            Rect::new(t.px(16.), screen.bottom() - t.control_target(), t.content_width(screen.w), t.control_target());
        let top = t.px(56.);
        let list = Rect::new(0, top, screen.w, status.y - top);
        let mut retry = Button::control("Try again", ButtonKind::Secondary);
        let r = Rect::new(t.px(16.), list.y + t.px(100.), t.px(110.), t.control_target());
        retry.place_with_hit(r, r);
        Self {
            theme: t,
            screen,
            close,
            field,
            keyboard,
            status,
            list,
            pager: Default::default(),
            navigation: Collection::new(2, 1, Bounds::Known(1), session.list_page + 1),
            heights: vec![],
            swipe: PaginationGesture::default(),
            pagination_swipe: PaginationSwipe::Both,
            breaks: vec![0],
            measured: 0,
            query: session.query.clone(),
            press: Press::default(),
            pressed: None,
            retry,
            recovery: false,
            recovery_view: None,
            reveal_hit: session.current,
            fixed: false,
            restore_collection: None,
        }
    }
    fn collection_resume(&self, session: &Session) -> CollectionResume {
        let at = |page: usize| {
            self.breaks.get(page.saturating_sub(1)).and_then(|&i| session.hits.get(i)).map(|h| h.range.start.clone())
        };
        CollectionResume {
            expanded: self.navigation.expanded,
            displayed: at(self.navigation.displayed),
            requested: at(self.navigation.requested),
            origin: self.navigation.origin.and_then(at),
            draft: self.pager.draft(),
        }
    }
    fn restore_collection(&mut self, session: &mut Session) {
        if session.remapping || session.running() {
            return;
        }
        let Some(state) = self.restore_collection.take() else { return };
        let page = |at: &Option<Position>| {
            at.as_ref()
                .and_then(|at| session.hits.iter().position(|h| &h.range.start == at))
                .map(|i| self.page_of(i) + 1)
        };
        let displayed = page(&state.displayed).unwrap_or(1);
        let requested = page(&state.requested).unwrap_or(displayed);
        let origin = page(&state.origin);
        if let Some(ticket) =
            self.navigation.navigate(crate::ui::widgets::pager::collection::Navigation::Page(displayed))
        {
            self.navigation.accept(ticket);
        }
        if state.expanded {
            self.navigation.open();
            self.navigation.origin = origin;
        }
        if let Some(ticket) =
            self.navigation.navigate(crate::ui::widgets::pager::collection::Navigation::Page(requested))
        {
            self.navigation.accept(ticket);
        }
        session.list_page = self.navigation.displayed - 1;
        self.pager.restore_draft(&state.draft, &self.navigation, self.screen, &self.theme);
    }
    fn page_of(&self, index: usize) -> usize {
        self.breaks.partition_point(|&b| b <= index).saturating_sub(1)
    }
    fn sync(&mut self, session: &Session) {
        use crate::ui::widgets::pager::collection::Bounds;
        let n = self.breaks.len().max(1);
        let bounds = if session.running() { Bounds::Unknown { available: n } } else { Bounds::Known(n) };
        self.navigation.reconfigure(2, session.request.map_or(0, |r| r.id), 1, bounds);
    }
    pub fn reveal(&mut self, session: &mut Session) {
        self.reveal_hit = session.current;
    }
    fn rows(&self, session: &Session) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let p = session.list_page.min(self.breaks.len() - 1);
        let first = self.breaks[p];
        let end = self.breaks.get(p + 1).copied().unwrap_or(self.heights.len()).min(session.hits.len());
        self.list.measured_rows((first..end).map(|i| (i, self.heights[i])))
    }
    fn measure(&mut self, cx: &mut DrawCx, session: &Session) {
        if self.query != session.query || self.measured > session.hits.len() {
            self.heights.clear();
            self.breaks = vec![0];
            self.measured = 0;
            self.query = session.query.clone();
        }
        let t = &self.theme;
        let style = t.dictionary_body.size(t.px_f32(12.5)).leading(18. / 12.5);
        let width = t.content_width(self.list.w);
        let mut used = self.heights[self.breaks.last().copied().unwrap_or(0)..].iter().sum::<i32>();
        for (i, hit) in session.hits.iter().enumerate().skip(self.measured) {
            let lines = snippet_lines(hit, width, usize::MAX, |s, bold| {
                cx.text.width(s, style.weight(if bold { Weight::SemiBold } else { Weight::Regular })).ceil() as i32
            })
            .len();
            let h = (t.px(14.) + lines as i32 * t.px(18.) + t.px(20.)).max(t.control_target());
            if used + h > self.list.h && used > 0 {
                self.breaks.push(i);
                used = 0;
            }
            self.heights.push(h);
            used += h;
        }
        self.measured = session.hits.len();
        self.sync(session);
    }
    pub fn on_text_input(&mut self, input: &TextInput) -> (bool, Option<SearchEvent>) {
        if self.pager.editing() {
            return (true, None);
        }
        if !self.field.focused {
            return (false, None);
        }
        match input {
            TextInput::Submit if !self.field.value().trim().is_empty() => {
                self.field.focused = false;
                self.keyboard.visible = false;
                return (true, Some(SearchEvent::Submit(self.field.value().to_owned())));
            }
            TextInput::Dismiss => {
                self.field.focused = false;
                self.keyboard.visible = false;
            }
            TextInput::Submit => {}
            _ => {
                self.field.edit(input);
            }
        }
        (true, None)
    }
    pub fn visual_state(&self) -> impl PartialEq + use<> {
        (
            self.keyboard.visual_state(),
            self.field.value().to_owned(),
            self.field.focused,
            self.close.is_pressed(),
            self.navigation.clone(),
            self.pager.visual_state(),
            self.pressed,
            self.recovery,
        )
    }
    fn intent(&mut self, intent: crate::ui::widgets::pager::universal::Intent, session: &mut Session) {
        use crate::ui::widgets::pager::universal::Intent;
        match intent {
            Intent::Open => self.navigation.open(),
            Intent::Collapse => self.navigation.collapse(),
            Intent::Navigate(n) => {
                if let Some(ticket) = self.navigation.navigate(n)
                    && self.navigation.accept(ticket)
                {
                    session.list_page = self.navigation.displayed - 1;
                }
            }
            Intent::Slide(p) => self.navigation.slide(p, Instant::now()),
            _ => {}
        }
    }
    pub fn input(&mut self, input: &TextInput, session: &mut Session) -> (bool, Option<SearchEvent>) {
        if let Some(intent) = self.pager.input(input, &self.navigation) {
            self.intent(intent, session);
            return (true, None);
        }
        self.on_text_input(input)
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.navigation.deadline()
    }
    pub fn tick(&mut self, session: &mut Session, now: Instant) -> bool {
        if let Some(ticket) = self.navigation.on_tick(now)
            && self.navigation.accept(ticket)
        {
            session.list_page = self.navigation.displayed - 1;
            return true;
        }
        false
    }
    pub fn on_key(&mut self, key: crate::platform::KeyAction, session: &mut Session) -> bool {
        if self.keyboard.visible || self.pager.editing() {
            return false;
        }
        use crate::ui::widgets::pager::collection::Navigation;
        let n = if key.step() < 0 { Navigation::Previous } else { Navigation::Next };
        self.intent(crate::ui::widgets::pager::universal::Intent::Navigate(n), session);
        true
    }
    pub fn on_gesture(&mut self, g: &Gesture, session: &mut Session, _t: &Theme) -> Option<SearchEvent> {
        if self.recovery {
            self.swipe.cancel();
            if let Some(choice) = self.recovery_view.as_mut().and_then(|v| v.gesture(g)) {
                self.recovery = false;
                self.recovery_view = None;
                if choice == 1 {
                    return Some(SearchEvent::Submit(session.query.clone()));
                }
            }
            return None;
        }
        if self.keyboard.visible {
            self.swipe.cancel();
            if self.field.on_gesture(g) {
                self.field.focused = true;
                return None;
            }
            if let Some(input) = self.keyboard.on_gesture(g, &self.theme) {
                return self.on_text_input(&input).1;
            }
            return None;
        }
        if let Some(intent) = self.pager.on_gesture(g, &self.navigation, self.screen, &self.theme) {
            self.swipe.cancel();
            self.intent(intent, session);
            return None;
        }
        if session.error.is_some() && !session.hits.is_empty() && matches!(g,Gesture::Tap(p)if self.status.contains(*p))
        {
            self.recovery = true;
            return None;
        }
        if self.close.on_gesture(g) {
            return Some(SearchEvent::Close);
        }
        if self.field.on_gesture(g) {
            self.field.focused = true;
            self.keyboard.visible = true;
            return None;
        }
        if session.error.is_some() && self.retry.on_gesture(g) {
            return Some(SearchEvent::Submit(session.query.clone()));
        }
        match self.swipe.on_gesture(
            g,
            self.navigation.gesture_owner(if session.error.is_some() && session.hits.is_empty() {
                Rect::default()
            } else {
                self.list
            }),
            self.pagination_swipe,
        ) {
            Outcome::Navigate(n) => {
                self.press.on_gesture(&Gesture::Cancel(g.pos()), self.list);
                self.pressed = None;
                self.intent(crate::ui::widgets::pager::universal::Intent::Navigate(n.into()), session);
                return None;
            }
            Outcome::Consumed => {
                self.press.on_gesture(&Gesture::Cancel(g.pos()), self.list);
                self.pressed = None;
                return None;
            }
            Outcome::Ignored => {}
        }
        let (i, r) = if let Gesture::Down(p) = g {
            let hit = self.rows(session).find(|(_, r)| r.contains(*p));
            self.pressed = hit.map(|(i, _)| i);
            hit?
        } else {
            let i = self.pressed?;
            let rect = self.rows(session).find(|(j, _)| *j == i).map(|(_, r)| r).unwrap_or_default();
            (i, rect)
        };
        let event = self.press.on_gesture(g, r);
        if !self.press.is_down() {
            self.pressed = None;
        }
        (event == Some(PressEvent::Tap)).then_some(SearchEvent::Open(i))
    }
    pub fn draw(
        &mut self,
        outer: &mut DrawCx,
        session: &mut Session,
        toc: &[TocEntry],
        generation: u64,
        numbering: PageNumbering<'_>,
    ) {
        self.measure(outer, session);
        if session.reveal_result
            && let Some(i) = session.current
        {
            session.list_page = self.page_of(i);
            session.reveal_result = false;
        }
        if let Some(i) = self.reveal_hit.take().or(session.current.filter(|_| self.measured == 0)) {
            session.list_page = self.page_of(i);
        }
        self.restore_collection(session);
        if self.navigation.displayed != session.list_page + 1
            && let Some(ticket) =
                self.navigation.navigate(crate::ui::widgets::pager::collection::Navigation::Page(session.list_page + 1))
        {
            self.navigation.accept(ticket);
        }
        let mut hints = vec![];
        let mut local = DrawCx::new(outer.canvas, outer.text, outer.icons, &self.theme, &mut hints);
        let cx = &mut local;
        let t = &self.theme;
        cx.canvas.fill(PAPER);
        cx.line(
            "Search",
            t.text(crate::ui::theme::TypeRole::ScreenTitle),
            Rect::new(t.px(16.), 0, t.px(84.), t.px(56.)),
            HAlign::Left,
        );
        self.close.draw(cx);
        cx.hline(self.screen.y, self.screen.x, self.screen.right(), t.hairline, crate::ui::theme::SECONDARY);
        cx.hline(self.list.y - t.hairline, self.screen.x, self.screen.right(), t.hairline, crate::ui::theme::SECONDARY);
        self.field.draw(cx);
        cx.hline(self.status.y, self.screen.x, self.screen.right(), t.hairline, crate::ui::theme::DIVIDER);
        for (i, r) in self.rows(session) {
            let hit = &session.hits[i];
            let inner = r.inset_xy(t.px(16.), t.px(10.));
            if session.current == Some(i) {
                cx.fill(r, crate::ui::theme::ROW);
                cx.fill(Rect::new(r.x, r.y, t.px(3.), r.h), INK);
            }
            let chapter = reader::chapter(toc, hit.page).map_or("", |c| toc[c].title.as_str());
            let caption = t.px(14.);
            cx.line(
                &if self.fixed
                    && !session.stale(generation)
                    && (numbering.mode == crate::page_layout::PageNumbers::Screen
                        || numbering.map.format_page(hit.page).is_none())
                {
                    format!("{}{}Page {}", chapter, if chapter.is_empty() { "" } else { " · " }, hit.page + 1)
                } else {
                    result_context(chapter, hit.page, session.stale(generation), numbering)
                },
                t.text(crate::ui::theme::TypeRole::Metadata)
                    .weight(if session.current == Some(i) { Weight::SemiBold } else { Weight::Regular })
                    .gray(if session.current == Some(i) { INK } else { INK2 }),
                Rect { h: caption, ..inner },
                HAlign::Left,
            );
            draw_snippet(cx, hit, Rect { y: inner.y + caption, h: inner.h - caption, ..inner }, INK, true);
            cx.hline(r.bottom() - t.hairline, r.x, r.right(), t.hairline, crate::ui::theme::RULE);
        }
        if session.hits.is_empty() {
            let title = if session.error.is_some() {
                "Couldn’t search"
            } else if session.status == Some(SearchStatus::Finished) {
                "No results"
            } else if session.running() {
                "Searching…"
            } else {
                "Type a word or phrase, then tap Search."
            };
            cx.line(
                title,
                t.text(crate::ui::theme::TypeRole::Body),
                Rect::new(t.px(16.), self.list.y + t.px(24.), t.content_width(self.list.w), t.px(44.)),
                HAlign::Left,
            );
            let detail = if session.error.is_some() {
                "The search could not be completed.".into()
            } else if session.status == Some(SearchStatus::Finished) {
                format!("No matches for ‘{}’ in this book.", session.query)
            } else {
                String::new()
            };
            cx.text.draw(
                cx.canvas,
                &detail,
                t.text(crate::ui::theme::TypeRole::Body),
                Rect::new(t.px(16.), self.list.y + t.px(68.), t.content_width(self.list.w), t.px(60.)),
                HAlign::Left,
            );
            if session.error.is_some() {
                self.retry.draw(cx);
            }
        }
        use crate::ui::widgets::pager::universal::Placement;
        let owner = Rect::new(self.status.right() - t.px(132.), self.status.y, t.px(132.), self.status.h);
        self.pager.place(
            Placement { owner, parent: self.screen, screen: self.screen, centered: false },
            &self.navigation,
            t,
            cx.text,
        );
        cx.line(
            &session.summary(),
            t.text(crate::ui::theme::TypeRole::Metadata),
            Rect {
                w: if self.pager.geometry.collapsed.is_empty() {
                    self.status.w
                } else {
                    (self.pager.geometry.collapsed.x - self.status.x - t.px(8.)).max(0)
                },
                ..self.status
            },
            HAlign::Left,
        );
        self.pager.draw(cx, &self.navigation);
        if (self.keyboard.visible || self.navigation.expanded)
            && self.field.value() != session.query
            && !session.query.is_empty()
        {
            cx.line(
                &format!("Showing results for ‘{}’", session.query),
                t.text(crate::ui::theme::TypeRole::Metadata),
                Rect::new(t.px(16.), self.keyboard.rect().y - t.px(24.), t.content_width(self.list.w), t.px(24.)),
                HAlign::Left,
            );
        }
        self.keyboard.draw(cx);
        if self.recovery {
            use crate::ui::widgets::recovery::Recovery;
            let title = "Search didn’t finish";
            let body = "The search stopped before reaching the end of the book. The results found so far are kept.";
            if self.recovery_view.is_none() {
                self.recovery_view = Recovery::new(self.screen, t, cx.text, title, body, 2, "Keep results");
                if let Some(v) = &mut self.recovery_view {
                    v.buttons[1].label = "Try again".into();
                }
            }
            if let Some(v) = &self.recovery_view {
                v.sheet.draw(cx);
                Recovery::body(
                    cx,
                    &v.sheet,
                    v.areas,
                    title,
                    body,
                    &[("Query", &session.query), ("Results kept", &session.hits.len().to_string())],
                );
                for b in &v.buttons {
                    b.draw(cx);
                }
                v.sheet.draw_border(cx);
            }
        }
        for hint in hints {
            outer.hint(hint.rect, hint.mode);
        }
    }
}

fn result_context(chapter: &str, page: usize, stale: bool, numbering: PageNumbering<'_>) -> String {
    if stale {
        chapter.to_owned()
    } else {
        if chapter.is_empty() {
            numbering.reference_label(page)
        } else {
            format!("{} · {}", crate::gfx::isolate_bidi(chapter), numbering.reference_label(page))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    text: String,
    matched: bool,
    x: i32,
}

/// Lays out "…before MATCH after…" into at most `lines` lines of `width`,
/// keeping the match on the first line where possible. `measure(text, bold)`
/// returns a width in pixels.
fn snippet_lines(
    hit: &SearchHit,
    width: i32,
    lines: usize,
    mut measure: impl FnMut(&str, bool) -> i32,
) -> Vec<Vec<Piece>> {
    let clean = |s: &str| s.replace('\u{ad}', "").split_whitespace().collect::<Vec<_>>().join(" ");
    let spaced_end = hit.before.ends_with(char::is_whitespace);
    let spaced_start = hit.after.starts_with(char::is_whitespace);
    let mut before: Vec<String> = clean(&hit.before).split(' ').filter(|w| !w.is_empty()).map(Into::into).collect();
    let mut cut = hit.before.chars().count() >= SNIPPET_BEFORE && !before.is_empty();
    // A partial first word is dropped, but only when there are other words to keep: text
    // without spaces (Chinese, Japanese, Thai) is one token, and dropping it would lose it all.
    if cut && before.len() > 1 && !hit.before.starts_with(char::is_whitespace) {
        before.remove(0); // a partial word
    }
    let space = (measure("x x", false) - measure("xx", false)).max(1);
    let ellipsis = measure("…", false);
    // Keep the match within the first part of the first line.
    let joined = |words: &[String], measure: &mut dyn FnMut(&str, bool) -> i32| measure(&words.join(" "), false);
    while !before.is_empty() && joined(&before, &mut measure) + ellipsis > width * 2 / 5 {
        cut = true;
        if before.len() == 1 {
            // One unspaced run: shorten it from the front one grapheme at a time
            // so combining marks (stress marks, Thai vowels/tones) aren't orphaned.
            let mut graphemes = before[0].graphemes(true);
            graphemes.next();
            before[0] = graphemes.as_str().to_string();
            if before[0].is_empty() {
                before.clear();
            }
        } else {
            before.remove(0);
        }
    }
    // (text, matched, space before)
    let mut tokens: Vec<(String, bool, bool)> = Vec::new();
    if cut {
        tokens.push(("…".into(), false, false));
    }
    for (k, w) in before.iter().enumerate() {
        tokens.push((w.clone(), false, k > 0));
    }
    for (k, w) in clean(&hit.matched).split(' ').filter(|w| !w.is_empty()).enumerate() {
        tokens.push((w.into(), true, if k == 0 { spaced_end && !before.is_empty() } else { true }));
    }
    for (k, w) in clean(&hit.after).split(' ').filter(|w| !w.is_empty()).enumerate() {
        tokens.push((w.into(), false, k > 0 || spaced_start));
    }
    struct LaidToken {
        text: String,
        matched: bool,
        spaced: bool,
        w: i32,
    }
    let mut wrapped: Vec<Vec<LaidToken>> = vec![Vec::new()];
    let mut x = 0;
    for (i, (text, matched, spaced)) in tokens.iter().enumerate() {
        let w = measure(text, *matched);
        let gap = if *spaced && x > 0 { space } else { 0 };
        let last_line = wrapped.len() == lines;
        let more = i + 1 < tokens.len();
        let limit = if last_line && more { width - ellipsis } else { width };
        if x > 0 && x + gap + w > limit {
            if last_line {
                wrapped.last_mut().unwrap().push(LaidToken {
                    text: "…".into(),
                    matched: false,
                    spaced: false,
                    w: ellipsis,
                });
                break;
            }
            wrapped.push(Vec::new());
            wrapped.last_mut().unwrap().push(LaidToken { text: text.clone(), matched: *matched, spaced: false, w });
            x = w;
            continue;
        }
        wrapped.last_mut().unwrap().push(LaidToken {
            text: text.clone(),
            matched: *matched,
            spaced: *spaced && x > 0,
            w,
        });
        x += gap + w;
    }
    wrapped
        .into_iter()
        .map(|mut line| {
            reorder_rtl_runs(&mut line, |t| &t.text, |t| t.spaced, |t, s| t.spaced = s);
            let mut x = 0;
            line.into_iter()
                .map(|t| {
                    let gap = if t.spaced && x > 0 { space } else { 0 };
                    let piece = Piece { text: t.text, matched: t.matched, x: x + gap };
                    x += gap + t.w;
                    piece
                })
                .collect()
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenDir {
    Ltr,
    Rtl,
    Neutral,
}

fn token_dir(text: &str) -> TokenDir {
    for c in text.chars() {
        if crate::gfx::is_rtl_char(c) {
            return TokenDir::Rtl;
        }
        if c.is_alphabetic() {
            return TokenDir::Ltr;
        }
    }
    TokenDir::Neutral
}

/// Reverses contiguous RTL runs (including neutral tokens between RTL tokens)
/// into visual left-to-right order while preserving inter-token spacing.
fn reorder_rtl_runs<T>(
    line: &mut [T],
    text: impl Fn(&T) -> &str,
    spaced: impl Fn(&T) -> bool,
    set_spaced: impl Fn(&mut T, bool),
) {
    let dirs: Vec<TokenDir> = line.iter().map(|t| token_dir(text(t))).collect();
    let mut i = 0;
    while i < dirs.len() {
        if dirs[i] != TokenDir::Rtl {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i;
        let mut j = i + 1;
        while j < dirs.len() && dirs[j] != TokenDir::Ltr {
            if dirs[j] == TokenDir::Rtl {
                end = j;
            }
            j += 1;
        }
        if end > start {
            // Preserve the gap before the run and reverse the internal gaps
            // along with the tokens so spaced and unspaced neighbours stay intact.
            let before_run = spaced(&line[start]);
            let internal: Vec<bool> = (start + 1..=end).map(|k| spaced(&line[k])).collect();
            line[start..=end].reverse();
            set_spaced(&mut line[start], before_run);
            for (offset, &gap) in internal.iter().rev().enumerate() {
                set_spaced(&mut line[start + 1 + offset], gap);
            }
        }
        i = end + 1;
    }
}

fn draw_snippet(cx: &mut DrawCx, hit: &SearchHit, rect: Rect, fg: u8, underline_match: bool) {
    let t = cx.theme;
    let regular = t.dictionary_body.size(t.px_f32(12.5)).leading(18. / 12.5).gray(fg);
    let bold = regular.weight(Weight::SemiBold);
    let line_h = regular.line_height().ceil() as i32;
    let lines = (rect.h / line_h).max(1) as usize;
    let laid = snippet_lines(hit, rect.w, lines, |s, matched| {
        cx.text.width(s, if matched { bold } else { regular }).ceil() as i32
    });
    let pad = t.mm(0.5);
    for (n, line) in laid.iter().enumerate() {
        let y = rect.y + n as i32 * line_h;
        for (k, piece) in line.iter().enumerate() {
            let style = if piece.matched { bold } else { regular };
            let w = cx.text.width(&piece.text, style).ceil() as i32;
            let r = Rect::new(rect.x + piece.x, y, (w + pad).min(rect.right() - rect.x - piece.x).max(0), line_h);
            if piece.matched && underline_match {
                // Exactly the glyphs, so touching punctuation stays visible;
                // adjacent words of a phrase join into one block.
                let joined = k > 0 && line[k - 1].matched;
                let left =
                    if joined { line[k - 1].x + cx.text.width(&line[k - 1].text, bold).ceil() as i32 } else { piece.x };
                cx.fill(Rect::new(rect.x + left, y + line_h - t.px(2.), piece.x + w - left, t.hairline), INK);
                cx.line(&piece.text, style, r, HAlign::Left);
            } else {
                cx.line(&piece.text, style, r, HAlign::Left);
            }
        }
    }
}

pub(super) enum BarEvent {
    Previous,
    Next,
    Results,
    Return,
    Close,
    /// The fold button, or a swipe down on the bar: fold it.
    Fold,
    /// Show bar, or a swipe up on the folded bar: unfold it.
    Unfold,
}

/// The hit counter, `10 of 200`, with `…` while the search runs.
fn counter(session: &Session) -> String {
    if session.remapping {
        return "Updating…".into();
    }
    let total = if session.running() {
        format!("{}…", session.hits.len())
    } else if session.status == Some(SearchStatus::Limited) {
        format!("{}+", session.hits.len())
    } else if session.error.is_some() {
        format!("{}…", session.hits.len())
    } else {
        session.hits.len().to_string()
    };
    // No hit of a new query opened yet, or while a restarted search streams
    // hits again, the opened one may not be back yet.
    match session.current {
        Some(current) if current < session.hits.len() => format!("{} / {total}", current + 1),
        _ if session.status == Some(SearchStatus::Limited) => format!("{}+ results", session.hits.len()),
        _ if session.error.is_some() => format!("{} results · incomplete", session.hits.len()),
        _ => format!("{} results", session.hits.len()),
    }
}

/// The hit › opens: the first one when none of this query's is open.
fn next_hit(session: &Session) -> usize {
    session.current.map_or(0, |c| c + 1)
}

/// Which part of the folded bar a touch started on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FoldedPart {
    Previous,
    Next,
    Show,
}

/// Frozen 52 px row: Return, Close, query/results, Fold, Previous and Next.
/// Folding uses the configured bottom bar or a handle wholly outside the text.
/// Page taps fold and are consumed; manual unfolding holds for the active hit.
pub(super) struct SearchBar {
    rect: Rect,
    folded: bool,
    /// The bottom bar's band the folded bar shows in, or None for the edge
    /// line. Set by `place_folded` before each draw.
    band: Option<Rect>,
    /// Tap areas of the folded band's ‹, › and Show bar, laid out by `draw`.
    band_touch: [(FoldedPart, Rect); 3],
    /// The edge line drawn when the bottom bar is off.
    edge: Rect,
    /// Where a touch reaches the edge line: at least a touch target.
    edge_touch: Rect,
    /// The folded part the current touch started on.
    pressed: Option<FoldedPart>,
    previous: IconButton,
    next: IconButton,
    counter: Rect,
    results: Button,
    back: IconButton,
    fold: IconButton,
    close: IconButton,
    owns: bool,
    page_touch: bool,
    manual_unfold: bool,
    updating: bool,
    theme: Theme,
}

impl SearchBar {
    pub fn new(t: &Theme, screen: Rect) -> Self {
        let t = t.with_reference(crate::ui::layout::ReferenceViewport::new(screen));
        let rect = screen.split_bottom(t.px(52.)).0;
        let row = Rect::new(rect.x, rect.y + t.px(4.), rect.w, t.control_target());
        let mut back = IconButton::control(Icon::PaginationReturn);
        let r = Rect::new(row.x, row.y, t.px(50.), row.h);
        back.place(r);
        let mut close = IconButton::control(Icon::Close);
        close.place(Rect::new(row.x + t.px(50.), row.y, t.control_target(), row.h));
        let mut next = IconButton::control(Icon::ChevronRight);
        next.place(Rect::new(row.right() - t.control_target(), row.y, t.control_target(), row.h));
        let mut previous = IconButton::control(Icon::ChevronLeft);
        previous.place(Rect::new(row.right() - t.px(88.), row.y, t.control_target(), row.h));
        let mut fold = IconButton::control(Icon::ChevronDown);
        fold.place(Rect::new(row.right() - t.px(132.), row.y, t.control_target(), row.h));
        let query = Rect::new(close.rect().right(), row.y, fold.rect().x - close.rect().right(), row.h);
        let counter = Rect::new(query.x, query.y + t.px(22.), query.w, t.px(20.));
        let mut results = Button::control("", ButtonKind::Text);
        results.place_with_hit(query, query);
        let edge = Rect::new(screen.center().x - t.px(36.), screen.bottom() - t.px(3.), t.px(72.), t.px(3.));
        // Hit area remains in the outer margin. It must never cover document text.
        let edge_touch = Rect::new(screen.right() - t.px(12.), screen.center().y - t.px(36.), t.px(12.), t.px(72.));
        Self {
            rect,
            folded: false,
            band: None,
            band_touch: [FoldedPart::Previous, FoldedPart::Next, FoldedPart::Show].map(|p| (p, Rect::default())),
            edge,
            edge_touch,
            pressed: None,
            previous,
            next,
            counter,
            results,
            back,
            fold,
            close,
            owns: false,
            page_touch: false,
            manual_unfold: false,
            updating: false,
            theme: t,
        }
    }

    pub fn folded(&self) -> bool {
        self.folded
    }

    pub fn set_updating(&mut self, value: bool) {
        self.updating = value;
    }
    pub fn begin_hit(&mut self) {
        self.manual_unfold = false;
    }
    pub fn auto_fold(&mut self, rects: &[Rect]) {
        if !self.manual_unfold
            && rects.iter().any(|r| r.bottom() - self.rect.y > self.theme.px(2.) && r.y < self.rect.bottom())
        {
            self.folded = true;
        }
    }
    pub fn set_folded(&mut self, folded: bool) {
        self.folded = folded;
        self.manual_unfold = !folded;
    }

    /// Where the folded bar shows: the page's bottom bar band, or the edge
    /// line when that bar is off. Call before each `draw`.
    pub fn bottom_clearance(&mut self, clearance: i32) {
        let t = &self.theme;
        if clearance < t.px(28.) {
            self.edge = Rect::default();
            self.edge_touch = Rect::default();
        } else {
            self.edge = Rect::new(self.rect.center().x - t.px(36.), self.rect.bottom() - t.px(3.), t.px(72.), t.px(3.));
            self.edge_touch = Rect::new(self.edge.x, self.rect.bottom() - t.px(28.), self.edge.w, t.px(28.));
        }
    }
    pub fn place_folded(&mut self, bottom_bar: Option<Rect>) {
        self.band = bottom_bar;
    }

    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.rect
    }

    #[cfg(test)]
    pub fn fold_button(&self) -> Rect {
        self.fold.rect()
    }

    /// The folded bar's tap areas: ‹, › and Show bar in the band, or just
    /// the edge line's.
    #[cfg(test)]
    pub fn folded_touch(&self) -> Vec<Rect> {
        match self.band {
            Some(_) => self.band_touch.iter().map(|(_, r)| *r).collect(),
            None => vec![self.edge_touch],
        }
    }

    /// The folded part at `p`, if any.
    fn folded_part(&self, p: Point) -> Option<FoldedPart> {
        match self.band {
            Some(_) => self.band_touch.iter().find(|(_, r)| r.contains(p)).map(|(part, _)| *part),
            None => self.edge_touch.contains(p).then_some(FoldedPart::Show),
        }
    }

    /// Returns whether the bar owns this touch (it started on the bar, or on
    /// a folded bar's tap areas).
    pub fn on_gesture(&mut self, g: &Gesture) -> (bool, Option<BarEvent>) {
        if let Gesture::Down(p) = *g {
            self.page_touch = !self.folded && !self.rect.contains(p);
            self.pressed = if self.folded { self.folded_part(p) } else { None };
            self.owns = if self.folded { self.pressed.is_some() } else { self.rect.contains(p) };
        }
        if !self.owns {
            if self.page_touch && matches!(g, Gesture::Tap(_)) {
                self.page_touch = false;
                return (true, Some(BarEvent::Fold));
            }
            if g.ends_touch() {
                self.page_touch = false;
            }
            return (false, None);
        }
        if g.ends_touch() {
            self.owns = false;
        }
        if self.folded {
            let event = match (g, self.pressed) {
                (Gesture::Swipe { dir: Direction::Up, .. }, _) | (Gesture::Tap(_), Some(FoldedPart::Show)) => {
                    Some(BarEvent::Unfold)
                }
                (Gesture::Tap(_), Some(FoldedPart::Previous)) if self.previous.enabled => Some(BarEvent::Previous),
                (Gesture::Tap(_), Some(FoldedPart::Next)) if self.next.enabled => Some(BarEvent::Next),
                _ => None,
            };
            return (true, event);
        }
        let event = if self.previous.on_gesture(g) {
            Some(BarEvent::Previous)
        } else if self.next.on_gesture(g) {
            Some(BarEvent::Next)
        } else if self.results.on_gesture(g) {
            Some(BarEvent::Results)
        } else if self.back.on_gesture(g) {
            Some(BarEvent::Return)
        } else if self.fold.on_gesture(g) {
            Some(BarEvent::Fold)
        } else if self.close.on_gesture(g) {
            Some(BarEvent::Close)
        } else if matches!(g, Gesture::Swipe { dir: Direction::Down, .. }) {
            Some(BarEvent::Fold)
        } else {
            None
        };
        (true, event)
    }

    pub fn draw(&mut self, outer: &mut DrawCx, session: &Session) {
        let theme = self.theme.clone();
        let mut hints = vec![];
        let mut local = DrawCx::new(outer.canvas, outer.text, outer.icons, &theme, &mut hints);
        let cx = &mut local;
        let t = &theme;
        self.previous.enabled = !self.updating && !session.remapping && session.current.is_some_and(|c| c > 0);
        self.next.enabled =
            !self.updating && !session.remapping && session.current.is_some() && next_hit(session) < session.hits.len();
        if self.folded {
            match self.band {
                Some(band) => self.draw_band(cx, session, band),
                None => {
                    // Rises from the screen edge: only its top corners are round.
                    let r = self.edge;
                    cx.canvas.fill_rounded_rect(r, r.h as f32 / 2.0, INK);
                    cx.fill(Rect::new(r.x, r.y + r.h / 2, r.w, r.h - r.h / 2), INK);
                }
            }
            return;
        }
        cx.fill(self.rect, PAPER);
        cx.hline(self.rect.y, self.rect.x, self.rect.right(), t.border, INK);
        let query = self.results.rect();
        cx.line(
            &session.query,
            t.text(crate::ui::theme::TypeRole::Secondary),
            Rect { h: t.px(22.), ..query },
            HAlign::Left,
        );
        cx.line(
            &format!("{} · Results", if self.updating { "Updating…".into() } else { counter(session) }),
            t.text(crate::ui::theme::TypeRole::Metadata),
            self.counter,
            HAlign::Left,
        );
        self.previous.draw(cx);
        self.next.draw(cx);

        self.back.enabled = session.origin.is_some();
        self.back.draw(cx);
        self.fold.draw(cx);
        self.close.draw(cx);
        if session.pending.as_ref().is_some_and(|p| p.notice) {
            let r = Rect::new(self.rect.right() - t.px(88.), self.rect.y - t.px(18.), t.px(88.), t.px(18.));
            cx.fill(r, PAPER);
            cx.line("Opening…", t.text(crate::ui::theme::TypeRole::Metadata), r, HAlign::Right);
        }
        for hint in hints {
            outer.hint(hint.rect, hint.mode);
        }
    }

    /// The folded bar in the bottom bar's band, in place of its slots: the
    /// query on the left, `‹ 10 of 200 ›` in the centre and Show bar on the
    /// right, all clipped to the band. Lays out the tap areas too.
    fn draw_band(&mut self, cx: &mut DrawCx, session: &Session, band: Rect) {
        let t = cx.theme;
        let caption = t.caption.gray(INK2);
        let bold = t.caption.weight(Weight::SemiBold).gray(INK);
        let (gap, small_gap) = (t.mm(2.0), t.mm(0.5));
        let chevron = ((t.caption.size * 1.25).round() as i32).min(band.h);
        let square = |x: i32, size: i32| Rect::new(x, band.y + (band.h - size) / 2, size, size);
        cx.fill(band, PAPER);

        // Centre: ‹ counter ›.
        let counter = counter(session);
        let counter_w = cx.text.width(&counter, bold).ceil() as i32;
        let previous = square(band.center().x - (counter_w + 2 * gap + 2 * chevron) / 2, chevron);
        let counter_x = previous.right() + gap;
        let next = square(counter_x + counter_w + gap, chevron);
        let gray = |enabled: bool| if enabled { INK } else { INK3 };
        cx.icon(Icon::ChevronLeft, previous, chevron, gray(self.previous.enabled));
        cx.line_measured(&counter, bold, Rect::new(counter_x, band.y, band.right() - counter_x, band.h));
        cx.icon(Icon::ChevronRight, next, chevron, gray(self.next.enabled));

        // Right: Show bar ⌃.
        let label = "Show search";
        let label_w = cx.text.width(label, bold).ceil() as i32;
        let up = square(band.right() - chevron, chevron);
        let label_x = up.x - small_gap - label_w;
        cx.line_measured(label, bold, Rect::new(label_x, band.y, band.right() - label_x, band.h));
        cx.icon(Icon::ChevronUp, up, chevron, INK);

        // Left: the query, ellipsized to fit before the counter.
        let search = square(band.x, (t.caption.size.round() as i32).min(band.h));
        let query_x = search.right() + small_gap;
        let query_w = previous.x - gap - query_x;
        if query_w > 0 {
            cx.icon(Icon::Search, search, search.w, INK2);
            let query = Rect::new(query_x, band.y, query_w, band.h);
            cx.line(&format!("“{}”", session.query), caption, query, HAlign::Left);
        }

        // Tap areas: a target tall from the screen bottom, over the last line.
        let bottom = self.rect.bottom();
        let target = |x: i32, w: i32| Rect::new(x, bottom - t.target, w, t.target);
        let around = |r: Rect| target(r.center().x - t.target / 2, t.target);
        let show_x = label_x - gap;
        self.band_touch = [
            (FoldedPart::Previous, around(previous)),
            (FoldedPart::Next, around(next)),
            (FoldedPart::Show, target(show_x, band.right() - show_x)),
        ];
    }
}

impl Reader {
    pub(super) fn request_search_marks(&mut self) {
        if self.search_bar.is_none() || self.layout.busy() || self.search.stale(self.cache.generation) {
            return;
        }
        let Some(page) = &self.shown else { return };
        let identity = (page.generation, page.number, page.part, self.search.hits.len());
        if self.search.mark_page == Some(identity) {
            return;
        }
        self.search.mark_page = Some(identity);
        self.search.marks.clear();
        self.search.mark_requests.clear();
        for hit in self.search.hits.iter().filter(|h| h.page == page.number) {
            self.next_highlight += 1;
            let request = SelectionRequest {
                generation: page.generation,
                page: page.number,
                id: (1 << 62) | self.next_highlight,
            };
            self.search.mark_requests.push((request, hit.range.start.clone()));
            let query = if self.pdf.is_some() {
                SelectionQuery::Boxes { at: hit.range.start.clone(), boxes: hit.boxes.clone() }
            } else {
                SelectionQuery::Range(hit.range.clone())
            };
            self.worker.send(Command::Select { request, query });
        }
    }
    pub(super) fn search_mark_reply(
        &mut self,
        request: SelectionRequest,
        result: Result<Option<crate::document::Selection>, String>,
        cx: &mut EventCx,
    ) {
        let Some(i) = self.search.mark_requests.iter().position(|(r, _)| *r == request) else { return };
        let (_, at) = self.search.mark_requests.remove(i);
        if let Ok(Some(found)) = result
            && self.hit_shown(request, &found.range.start)
        {
            self.search.marks.push((at, found.rects));
            cx.redraw();
        }
    }
    pub(super) fn draw_search_marks(&self, cx: &mut DrawCx) {
        if self.layout.busy() || self.search.stale(self.cache.generation) || self.search_bar.is_none() {
            return;
        }
        let Some(page) = &self.shown else { return };
        if self.search.mark_page.is_none_or(|(g, n, p, _)| (g, n, p) != (page.generation, page.number, page.part)) {
            return;
        }
        let active = self.search.current.and_then(|i| self.search.hits.get(i)).map(|h| &h.range.start);
        let t = cx.theme.with_reference(crate::ui::layout::ReferenceViewport::new(self.screen));
        for (at, rects) in &self.search.marks {
            let selected = Some(at) == active;
            let line = t.px(if selected { 2.5 } else { 1.25 });
            for r in rects {
                cx.fill(Rect::new(r.x, r.bottom() - line, r.w, line), if selected { INK } else { INK2 });
            }
        }
    }
    #[cfg(feature = "desktop")]
    pub(super) fn search_capture(&self) -> serde_json::Value {
        serde_json::json!({"summary":self.search.summary(),"status":format!("{:?}",self.search.status),"counter":counter(&self.search),"clear":match &self.overlay {Overlay::Search(v)=>{let r=v.field.clear_rect();Some([r.x,r.y,r.w,r.h])},_=>None},"query":self.search.query,"hits":self.search.hits.len(),"current":self.search.current,"origin":self.search.origin.as_ref().map(|o|&o.position.0),"pending":self.search.pending.is_some(),"folded":self.search_bar.as_ref().map(|b|b.folded()),"error":self.search.error,"results":match &self.overlay{Overlay::Search(v)=>v.rows(&self.search).map(|(i,r)|serde_json::json!({"selected":self.search.current==Some(i),"index":i,"position":self.search.hits[i].range.start.0,"page":self.search.hits[i].page,"rect":[r.x,r.y,r.w,r.h]})).collect::<Vec<_>>(),_=>vec![]},"pagination":match &self.overlay{Overlay::Search(v)=>Some(serde_json::json!({"expanded":v.navigation.expanded,"editing":v.pager.editing(),"draft":v.pager.field.value(),"counter":[v.pager.geometry.counter.x,v.pager.geometry.counter.y,v.pager.geometry.counter.w,v.pager.geometry.counter.h],"field":[v.pager.geometry.field_hit.x,v.pager.geometry.field_hit.y,v.pager.geometry.field_hit.w,v.pager.geometry.field_hit.h]})),_=>None},"draft":match &self.overlay{Overlay::Search(v)=>Some(v.field.value()),_=>None},"keyboard":matches!(&self.overlay,Overlay::Search(v)if v.keyboard.visible),"marks":self.search.marks.len(),"list_page":self.search.list_page})
    }
    pub(super) fn open_search(&mut self, prefill: Option<&str>, cx: &mut EventCx) {
        if self.search.origin.is_none() {
            self.search.origin = self.here();
        }
        let generation = self.cache.generation;
        let query = prefill.map(|q| q.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        if !query.is_empty() && query != self.search.query {
            self.start_query(&query);
        } else {
            self.search.refresh(generation, &self.worker);
        }
        self.selection.clear();
        let mut view = SearchView::new(
            cx.theme,
            self.screen,
            &self.search,
            self.search.query.is_empty(),
            &self.store.settings().keyboard_layouts,
        );
        view.fixed = self.pdf.is_some();
        view.reveal(&mut self.search);
        self.overlay = Overlay::Search(Box::new(view));
        cx.redraw();
    }
    /// Opens hit `index`; `unfold` shows the bar open (from Results)
    /// rather than keeping its folded state (stepping from the bar).
    pub(super) fn open_hit(&mut self, index: usize, unfold: bool, cx: &mut EventCx) {
        let Some(hit) = self.search.hits.get(index).cloned() else { return };
        let Some(shown) = self.last_presented.clone() else { return };
        // During a relayout the page numbers are about to change: queue the
        // hit's stable text position, like any other jump.
        let relayout = self.layout.busy();
        if !relayout && self.search.stale(self.cache.generation) {
            return;
        }
        self.search.origin.get_or_insert_with(|| Origin {
            position: shown.position.clone(),
            page: shown.number,
            generation: shown.generation,
        });

        // The search bar's Return is the way back from hits.
        // General exploration Return retains its own anchor until Return or explicit X.
        let bar = self.search_bar.get_or_insert_with(|| SearchBar::new(cx.theme, self.screen));
        if unfold {
            bar.set_folded(false);
        }
        if self.search.current != Some(index) {
            bar.begin_hit();
        }
        self.highlight = None;
        self.highlight_found = None;
        if self.jump_position(Some(hit.page), hit.range.start.clone(), cx) && !relayout {
            self.next_highlight += 1;
            let request = SelectionRequest {
                generation: self.cache.generation,
                page: hit.page,
                id: HIGHLIGHT_ID | self.next_highlight,
            };
            self.highlight_pending = Some(request);
            let query = if self.pdf.is_some() {
                SelectionQuery::Boxes { at: hit.range.start.clone(), boxes: hit.boxes.clone() }
            } else {
                SelectionQuery::Range(hit.range.clone())
            };
            self.worker.send(Command::Select { request, query });
        }
        self.search.pending = Some(Pending {
            jump: self.jump,
            destination: if self.jump == 0 {
                self.shown.as_ref().map(|p| (p.generation, p.number, p.part))
            } else {
                None
            },
            hit: Some(index),
            notice_at: cx.now + Duration::from_millis(300),
            notice: false,
        });
        if self.jump == 0 {
            self.overlay = Overlay::None;
        }
        cx.redraw();
    }
    /// Highlights a search hit on the displayed page.
    pub(super) fn show_hit(&mut self, request: SelectionRequest, rects: Vec<Rect>) {
        self.highlight = Some((request, rects));
    }
    /// The highlight of a search hit for `request` fits the displayed page
    /// in the current layout (and, in a PDF, the part `at` names).
    pub(super) fn hit_shown(&self, request: SelectionRequest, at: &Position) -> bool {
        if self.layout.busy() {
            return false;
        }
        self.shown.as_ref().is_some_and(|p| {
            (p.generation, p.number) == (self.cache.generation, request.page)
                && p.generation == request.generation
                && (self.pdf.is_none() || pdf::parse_position(at).is_some_and(|(_, part)| part == p.part))
        })
    }
    fn return_to_origin(&mut self, cx: &mut EventCx) {
        let Some(origin) = self.search.origin.clone() else { return };
        if self.jump_position(None, origin.position, cx) {
            self.search.pending = Some(Pending {
                jump: self.jump,
                destination: if self.jump == 0 {
                    self.shown.as_ref().map(|p| (p.generation, p.number, p.part))
                } else {
                    None
                },
                hit: None,
                notice_at: cx.now + Duration::from_millis(300),
                notice: false,
            });
            if self.jump == 0 {
                self.overlay = Overlay::None;
            }
        }
        cx.redraw();
    }
    pub(super) fn search_deadline(&self) -> Option<Instant> {
        self.search.pending.as_ref().filter(|p| !p.notice).map(|p| p.notice_at)
    }
    pub(super) fn search_tick(&mut self, now: Instant) -> bool {
        if let Some(p) = &mut self.search.pending
            && !p.notice
            && now >= p.notice_at
        {
            p.notice = true;
            return true;
        }
        false
    }
    pub(super) fn search_returning(&self) -> bool {
        self.search.pending.as_ref().is_some_and(|p| p.hit.is_none())
    }
    pub(super) fn search_jump_arrived(&mut self, jump: u64, destination: (u64, usize, usize)) {
        if let Some(p) = &mut self.search.pending
            && p.jump == jump
        {
            p.destination = Some(destination);
            self.overlay = Overlay::None;
        }
    }
    pub(super) fn search_presented(&mut self, destination: (u64, usize, usize)) {
        let Some(pending) = self.search.pending.as_ref().filter(|p| p.destination == Some(destination)) else { return };
        let hit = pending.hit;
        self.search.pending = None;
        if let Some(i) = hit {
            self.search.current = Some(i);
        } else {
            self.end_search();
        }
        self.navigation_redraw = true;
        self.worker.waker().wake();
    }
    fn end_search(&mut self) {
        self.search.cancel(&self.worker);
        self.search.origin = None;
        self.search.interrupted = true;
        self.search.current = None;
        self.search.pending = None;
        self.search.mark_page = None;
        self.search.mark_requests.clear();
        self.search.marks.clear();
        self.search_bar = None;
        self.highlight = None;
        self.highlight_pending = None;
        self.highlight_found = None;
    }
    pub fn search_resume(&self) -> Option<Resume> {
        if self.search.origin.is_none() && self.search.query.is_empty() {
            return None;
        }
        let view = if let Overlay::Search(v) = &self.overlay { Some(v) } else { None };
        Some(Resume {
            book: self.id.clone(),
            query: self.search.query.clone(),
            origin: self.search.origin.clone(),
            hit: self.search.current.and_then(|i| self.search.hits.get(i)).map(|h| h.range.start.clone()),
            draft: view.map(|v| v.field.state()),
            keyboard: view.map(|v| v.keyboard.state()),
            folded: self.search_bar.as_ref().map(|b| b.folded()),
            results: view.is_some(),
            keyboard_visible: view.is_some_and(|v| v.keyboard.visible),
            collection: view.map(|v| v.collection_resume(&self.search)),
        })
    }
    pub fn restore_search(&mut self, resume: Option<&Resume>, t: &Theme) {
        let Some(r) = resume.filter(|r| r.book == self.id) else { return };
        self.search.query = r.query.clone();
        self.search.origin = r.origin.clone();
        self.search.restore_hit = r.hit.clone();
        self.search.request = Some(SearchRequest { generation: 0, id: self.search.next_id });
        self.search.interrupted = true;
        if let Some(folded) = r.folded {
            let mut bar = SearchBar::new(t, self.screen);
            bar.set_folded(folded);
            self.search_bar = Some(bar);
        }
        if r.results {
            let mut view =
                SearchView::new(t, self.screen, &self.search, false, &self.store.settings().keyboard_layouts);
            view.fixed = self.pdf.is_some();
            view.restore_collection = r.collection.clone();
            if let Some(d) = &r.draft {
                view.field.restore(d);
            }
            if let Some(k) = &r.keyboard {
                view.keyboard.restore(k);
                view.keyboard.visible = r.keyboard_visible;
                view.field.focused = r.keyboard_visible;
            }
            self.overlay = Overlay::Search(Box::new(view));
        }
    }
    pub(super) fn on_bar(&mut self, event: BarEvent, cx: &mut EventCx) {
        if matches!(event, BarEvent::Previous | BarEvent::Next) && self.layout.busy() {
            return;
        }
        // After a relayout the old hits are useless, so restart first; during
        // the layout debounce the book thread would drop that, so on_tick
        // restarts it once Layout is queued and a hit opened meanwhile goes by
        // its text position. After a sleep interruption the hits are still
        // valid: step through them, then restart the search so it streams the
        // rest. Closing the bar or returning never restarts it.
        let restart = matches!(event, BarEvent::Previous | BarEvent::Next) && self.layout.due().is_none();
        let stale = self.search.stale(self.cache.generation);
        if restart && stale {
            self.search.refresh(self.cache.generation, &self.worker);
        }
        match event {
            BarEvent::Previous => {
                if let Some(current) = self.search.current.filter(|&c| c > 0) {
                    self.open_hit(current - 1, false, cx);
                }
            }
            BarEvent::Next if self.search.current.is_some() => self.open_hit(next_hit(&self.search), false, cx),
            BarEvent::Next => {}
            BarEvent::Results => self.open_search(None, cx),
            BarEvent::Return => self.return_to_origin(cx),
            BarEvent::Close => {
                self.cancel_tool_navigation();
                self.end_search();
            }
            BarEvent::Fold | BarEvent::Unfold => {
                if let Some(bar) = &mut self.search_bar {
                    bar.set_folded(matches!(event, BarEvent::Fold));
                }
            }
        }
        if restart && !stale {
            self.search.refresh(self.cache.generation, &self.worker);
        }
    }
    /// A new query: the old one's hit mark goes, but the bar and the way
    /// back to where searching began stay until a hit of the new one opens.
    fn start_query(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty()
            || query == self.search.query
                && self.search.error.is_none()
                && self.search.status != Some(SearchStatus::Searching)
        {
            return;
        }
        if self.search.origin.is_none() {
            self.search.origin = self.here();
        }
        self.cancel_tool_navigation();
        self.search_redraw = None;
        self.highlight = None;
        self.highlight_pending = None;
        self.highlight_found = None;
        self.search.start(query, self.cache.generation, &self.worker);
    }
    pub(super) fn on_search(&mut self, event: SearchEvent, cx: &mut EventCx) {
        match event {
            SearchEvent::Close => {
                self.cancel_tool_navigation();
                self.overlay = Overlay::None;
            }
            SearchEvent::Submit(query) => self.start_query(&query),
            SearchEvent::Open(index) => self.open_hit(index, true, cx),
        }
        cx.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::TextRange;

    fn hit(before: &str, matched: &str, after: &str) -> SearchHit {
        SearchHit {
            range: TextRange { start: Position("s".into()), end: Position("e".into()) },
            page: 3,
            before: before.into(),
            matched: matched.into(),
            after: after.into(),
            boxes: Vec::new(),
        }
    }

    fn text(lines: &[Vec<Piece>]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                let mut s = String::new();
                for p in line {
                    while s.chars().count() < p.x as usize {
                        s.push(' ');
                    }
                    if p.matched {
                        s.push('[');
                        s.push_str(&p.text);
                        s.push(']');
                    } else {
                        s.push_str(&p.text);
                    }
                }
                s
            })
            .collect()
    }

    /// The folded bar never draws over text: only in the bottom bar's band,
    /// or in the bottom millimetre when that bar is off.
    #[test]
    fn a_folded_bar_draws_only_in_the_bottom_bar_or_on_the_edge() {
        use crate::gfx::{Canvas, IconRenderer, TextRenderer};
        let t = Theme::for_dpi(150);
        let screen = Rect::new(0, 0, 600, 800);
        let session = Session {
            query: "a long query that cannot fit before the counter".into(),
            hits: vec![hit("a ", "Ada", " b"); 200],
            current: Some(9),
            ..Session::default()
        };
        let band = crate::page_layout::PageLayout::default().geometry(600, 800, t.dpi).bottom_bar.unwrap();
        let edge = Rect::new(0, 800 - t.mm(1.0), 600, t.mm(1.0));
        for (bottom_bar, inside) in [(Some(band), band), (None, edge)] {
            let mut canvas = Canvas::new(600, 800);
            canvas.fill(PAPER);
            let mut bar = SearchBar::new(&t, screen);
            bar.set_folded(true);
            bar.place_folded(bottom_bar);
            let (mut text, mut icons) = (TextRenderer::new(), IconRenderer::default());
            bar.draw(&mut DrawCx::new(&mut canvas, &mut text, &mut icons, &t, &mut vec![]), &session);
            let pixels = canvas.gray_data();
            let ink = |r: Rect| {
                (r.y..r.bottom())
                    .flat_map(|y| (r.x..r.right()).map(move |x| pixels[y as usize * 600 + x as usize]))
                    .filter(|&p| p < PAPER)
                    .count()
            };
            let all = ink(screen);
            assert!(all > 0);
            assert_eq!(ink(inside), all, "nothing outside {inside:?}");
        }
    }

    /// One pixel per character; brackets mark the match in `text`.
    fn mono(s: &str, matched: bool) -> i32 {
        s.chars().count() as i32 + if matched { 2 } else { 0 }
    }

    #[test]
    fn snippets_keep_the_match_early_and_respect_punctuation_and_width() {
        let laid = snippet_lines(&hit("“Paragraph 12. ", "Ada", ", watched the tide while ships came"), 40, 2, mono);
        assert_eq!(text(&laid), ["“Paragraph 12. [Ada], watched the tide", "while ships came"]);
        // Long context before the match is shortened to a leading ellipsis,
        // a partial first word is dropped, and the last line ends in an ellipsis.
        let long = format!("{}tail words before ", "x".repeat(SNIPPET_BEFORE));
        let laid =
            snippet_lines(&hit(&long, "New York", " and a long list of places after it and more beyond"), 30, 2, mono);
        let lines = text(&laid);
        assert!(lines[0].starts_with('…') && lines[0].contains("[New] [York]"), "{lines:?}");
        assert!(lines[1].ends_with('…') && lines[1].chars().count() <= 30, "{lines:?}");
        assert!(laid.iter().flatten().all(|p| p.x + mono(&p.text, p.matched) <= 30));
        // Matches inside a word keep their neighbours attached; soft hyphens go.
        let laid = snippet_lines(&hit("Love", "lace", "\u{ad}ly"), 30, 2, mono);
        assert_eq!(text(&laid), ["Love[lace]ly"]);
    }

    #[test]
    fn unspaced_text_keeps_its_before_context() {
        let before = "字".repeat(SNIPPET_BEFORE);
        let laid = snippet_lines(&hit(&before, "匹配", "后文"), 40, 2, mono);
        let lines = text(&laid);
        assert!(lines[0].starts_with('…') && lines[0].contains("字字字[匹配]"), "{lines:?}");
    }

    #[test]
    fn unspaced_before_context_drops_whole_graphemes() {
        // 12 chars (11 graphemes), width 30 -> before limit 12, ellipsis 1 -> max 11.
        // Dropping a single code point would orphan U+0301 at the start of the token.
        let laid = snippet_lines(&hit("о\u{0301}бвгдежзикл", "м", ""), 30, 2, mono);
        let kept = &laid[0][1].text;
        assert_eq!(kept, "бвгдежзикл");
        assert!(!kept.starts_with('\u{0301}'));

        // Same with zero-width combining marks (e.g. Thai vowel + tone mark).
        let by_grapheme = |s: &str, matched: bool| s.graphemes(true).count() as i32 + if matched { 2 } else { 0 };
        let laid = snippet_lines(&hit("ก\u{0e34}\u{0e49}ข\u{0e35}\u{0e48}คงจ", "ฉ", ""), 12, 2, by_grapheme);
        assert_eq!(laid[0][1].text, "คงจ");
    }

    #[test]
    fn multi_word_rtl_phrases_display_in_visual_rtl_order() {
        // Pure multi-word Hebrew phrase: logical "שלום עליכם" places "עליכם" to the left of "שלום".
        let laid = snippet_lines(&hit("", "שלום עליכם", ""), 40, 2, mono);
        assert_eq!(text(&laid), ["[עליכם] [שלום]"]);
        // Mixed LTR + multi-word RTL phrase: LTR stays LTR, embedded RTL run reverses.
        let laid = snippet_lines(&hit("He said ", "שלום עליכם", " today"), 60, 2, mono);
        assert_eq!(text(&laid), ["He said [עליכם] [שלום] today"]);
        // Multi-word Arabic with neutral punctuation inside the RTL run.
        let laid = snippet_lines(&hit("«", "السلام عليكم", "»"), 40, 2, mono);
        assert_eq!(text(&laid), ["«[عليكم] [السلام]»"]);
        // Match inside an RTL word keeps pieces unspaced in RTL order.
        let laid = snippet_lines(&hit("ב", "שלום", "ו"), 40, 2, mono);
        assert_eq!(text(&laid), ["ו[שלום]ב"]);
    }

    #[test]
    fn incomplete_batch_keeps_results_and_exposes_recovery() {
        let mut session = Session::default();
        let request = SearchRequest { generation: 1, id: 1 };
        session.request = Some(request);
        assert!(session.receive(
            request,
            Ok(SearchBatch { hits: vec![hit("", "Ada", "")], status: SearchStatus::Incomplete, ..Default::default() })
        ));
        assert_eq!(session.hits.len(), 1);
        assert!(session.error.is_some());
        assert_eq!(session.summary(), "1 results · incomplete");
        assert_eq!(counter(&session), "1 results · incomplete");
        session.current = Some(0);
        assert_eq!(counter(&session), "1 / 1…");
    }

    #[test]
    fn clear_only_edits_the_draft_and_limited_counts_never_claim_an_exhaustive_total() {
        let mut session = Session {
            query: "Ada".into(),
            hits: vec![hit("", "Ada", ""); 500],
            status: Some(SearchStatus::Limited),
            current: Some(2),
            ..Default::default()
        };
        assert_eq!(session.summary(), "500+ results · limit reached");
        assert_eq!(counter(&session), "3 / 500+");
        let t = Theme::for_dpi(300);
        let mut view = SearchView::new(&t, Rect::new(0, 0, 1236, 1648), &session, false, &[]);
        let point = view.field.clear_rect().center();
        view.on_gesture(&Gesture::Down(point), &mut session, &t);
        assert!(view.on_gesture(&Gesture::Tap(point), &mut session, &t).is_none());
        assert!(view.field.value().is_empty() && view.keyboard.visible && view.field.focused);
        assert_eq!((session.query.as_str(), session.hits.len(), session.current), ("Ada", 500, Some(2)));
        view.on_text_input(&TextInput::Insert("draft".into()));
        view.on_gesture(&Gesture::Down(point), &mut session, &t);
        view.on_gesture(&Gesture::Tap(point), &mut session, &t);
        assert!(view.field.value().is_empty() && view.keyboard.visible);
        session.current = None;
        assert_eq!(counter(&session), "500+ results");
    }

    #[test]
    fn session_accepts_only_current_replies_and_refreshes_stale_layouts() {
        let (worker, commands) = Worker::recording_stub();
        let mut session = Session::default();
        session.start("  Ada   Lovelace ", 4, &worker);
        assert_eq!(session.query, "Ada Lovelace");
        let first = match commands.try_recv().unwrap() {
            Command::Search { request, query } => {
                assert_eq!(query, "Ada Lovelace");
                request
            }
            _ => panic!("expected a search"),
        };
        let batch = |n: usize, status| SearchBatch {
            hits: (0..n).map(|_| hit("", "Ada", "")).collect(),
            searched_pages: 5,
            pages: 10,
            status,
        };
        assert!(session.receive(first, Ok(batch(2, SearchStatus::Searching))));
        assert_eq!(session.summary(), "Searching… · 2 found");
        session.current = Some(1);
        session.start("other", 4, &worker);
        assert!(!session.receive(first, Ok(batch(3, SearchStatus::Finished))), "obsolete request");
        assert!(session.hits.is_empty() && session.current.is_none());
        let second = match commands.try_recv().unwrap() {
            Command::Search { request, .. } => request,
            _ => panic!("expected a search"),
        };
        assert!(second.id > first.id);
        session.cancel(&worker);
        assert!(matches!(commands.try_recv(), Ok(Command::CancelSearch)));
        assert!(!session.receive(second, Ok(batch(1, SearchStatus::Finished))), "cancelled before sleep");
        // Using search again resumes an interrupted or relaid-out session,
        // keeping the opened hit.
        session.current = Some(0);
        session.refresh(4, &worker);
        let third = match commands.try_recv().unwrap() {
            Command::Search { request, .. } => request,
            _ => panic!("expected a resumed search"),
        };
        assert_eq!(session.current, None);
        assert!(session.receive(third, Ok(batch(1, SearchStatus::Finished))));
        assert_eq!(session.summary(), "1 results for ‘other’");
        session.refresh(4, &worker);
        assert!(commands.try_recv().is_err(), "fresh results are kept");
        session.refresh(5, &worker);
        assert!(matches!(
            commands.try_recv(),
            Ok(Command::Search { request: SearchRequest { generation: 5, .. }, .. })
        ));
        assert!(session.stale(4) && !session.stale(5));
        session.start("   ", 5, &worker);
        assert!(matches!(commands.try_recv(), Ok(Command::CancelSearch)));
        assert_eq!(session.summary(), "");
    }

    #[test]
    fn partial_failure_keeps_found_hits_and_the_session_origin() {
        let (worker, commands) = Worker::recording_stub();
        let mut session = Session {
            origin: Some(Origin { position: Position("original sentence".into()), page: 2, generation: 4 }),
            ..Default::default()
        };
        session.start("Ada", 4, &worker);
        let request = match commands.try_recv().unwrap() {
            Command::Search { request, .. } => request,
            _ => panic!("search"),
        };
        session.receive(
            request,
            Ok(SearchBatch {
                hits: vec![hit("", "Ada", "")],
                searched_pages: 2,
                pages: 10,
                status: SearchStatus::Searching,
            }),
        );
        session.receive(request, Err("read failed".into()));
        assert_eq!(session.hits.len(), 1);
        assert_eq!(session.summary(), "1 results · incomplete");
        let origin = session.origin.clone();
        session.start("Ada", 4, &worker);
        assert_eq!(session.origin, origin);
        assert!(session.hits.is_empty() && session.error.is_none());
    }
    #[test]
    fn search_labels_use_book_pages_and_hide_stale_results() {
        use crate::document::{PageMap, PageMapEntry};
        use crate::page_layout::PageNumbers;
        let map = PageMap {
            entries: vec![PageMapEntry { label: "12".into(), page: 3 }, PageMapEntry { label: "13".into(), page: 3 }],
        };
        let screen =
            PageNumbering { map: &map, mode: PageNumbers::Screen, hidden: crate::reader::hidden::Hidden::none() };
        let book = PageNumbering { map: &map, mode: PageNumbers::Book, hidden: crate::reader::hidden::Hidden::none() };
        assert_eq!(result_context("Chapter 1", 3, false, screen), "Chapter 1 · p. 4");
        assert_eq!(result_context("Chapter 1", 3, false, book), "Chapter 1 · Book p. 12–13");
        assert_eq!(result_context("الفصل الأول", 3, false, screen), "\u{2068}الفصل الأول\u{2069} · p. 4");
        assert_eq!(result_context("الفصل الأول", 3, true, book), "الفصل الأول");
        assert_eq!(result_context("Cover", 0, false, book), "Cover · Screen p. 1");
        assert_eq!(result_context("Chapter 1", 3, true, book), "Chapter 1");
    }
}
