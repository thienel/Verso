//! Reader decisions for local sidecar, retained legacy and server positions.
//! Incomparable clocks never replace an active decision. Late server data waits
//! in the passive entry. Decline is session-scoped; a server version authorizes
//! replacement only after Go reaches the display and the position FIFO confirms
//! its durable save. Relayout locates the candidate again. The shared single
//! document origin supplies Return, including recovery after failed presentation.
use super::*;
use crate::clock::LocalDateTime;
use crate::document::Position;
use crate::document::thread::LocateRequest;
use crate::geom::Rect;
use crate::gfx::HAlign;
use crate::koreader::{OnOpen, Progress, Seen};
use crate::store::BookState;
use crate::sync::Remote;
use crate::ui::gesture::Gesture;
use crate::ui::theme::{RULE, SECONDARY, Theme, TypeRole};
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{Button, ButtonKind};

/// When the saved position came from KOReader and isn't in the book.
pub(super) const LOST: &str = "Couldn't find your KOReader position. Opened at the start.";

/// Where an offered position comes from.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    Retained(crate::sync::Local),
    Koreader(Progress),
    /// With our last push's timestamp, as `server_sync::State::pulled`.
    Server(Remote, u64),
}
impl Source {
    fn fingerprint(&self) -> String {
        match self {
            Self::Retained(p) => format!("retained:{}:{}:{}", p.position.0, p.progress, p.at),
            Self::Server(remote, _) => remote.fingerprint(),
            Self::Koreader(p) => format!("sidecar:{}:{}", p.modified, p.position.0),
        }
    }
    fn time_label(&self) -> String {
        let label = match self {
            Self::Retained(_) => "Verso queued",
            Self::Koreader(_) => "Sidecar updated",
            Self::Server(r, _) => match r.time {
                crate::sync::RemoteTime::ServerReceived => "Server received",
                crate::sync::RemoteTime::Mixed => "Reported time",
                crate::sync::RemoteTime::Unknown => "Reported time",
            },
        };
        let time = (self.at() > 0).then(|| LocalDateTime::at(self.at())).flatten();
        time.map_or_else(
            || "Reading time unavailable".into(),
            |at| {
                if let Some(now) = LocalDateTime::now()
                    && (at.year, at.month, at.day) != (now.year, now.month, now.day)
                {
                    format!(
                        "{} · {:04}-{:02}-{:02}",
                        match self {
                            Self::Koreader(_) => "Sidecar",
                            Self::Retained(_) => "Queued",
                            Self::Server(r, _) if r.time == crate::sync::RemoteTime::ServerReceived => "Received",
                            _ => "Reported",
                        },
                        at.year,
                        at.month,
                        at.day
                    )
                } else {
                    format!("{label} {:02}:{:02}", at.time.hour, at.time.minute)
                }
            },
        )
    }
    /// When it was saved, Unix seconds: the sidecar's modified time, or the
    /// server's timestamp.
    pub fn at(&self) -> u64 {
        match self {
            Source::Retained(p) => p.at,
            Source::Koreader(p) => p.modified,
            Source::Server(r, _) => r.timestamp,
        }
    }
    pub fn position(&self) -> Option<&Position> {
        match self {
            Source::Retained(p) => Some(&p.position),
            Source::Koreader(p) => Some(&p.position).filter(|p| !p.0.is_empty()),
            Source::Server(r, _) => r.position.as_ref(),
        }
    }
    /// 0–1. KOReader's 0 means missing.
    fn percent(&self) -> Option<f64> {
        match self {
            Source::Retained(p) => Some(f64::from(p.progress) / 10_000.),
            Source::Koreader(p) => Some(p.percent).filter(|&p| p > 0.0),
            Source::Server(r, _) => r.percent,
        }
    }
    /// The name the card shows.
    pub fn device(&self) -> &str {
        match self {
            Source::Retained(_) => "Retained local position",
            Source::Koreader(_) => "KOReader",
            Source::Server(r, _) => device_name(r),
        }
    }
    /// For the log, which never names the user's devices.
    fn kind(&self) -> &'static str {
        match self {
            Source::Retained(_) => "Retained local position",
            Source::Koreader(_) => "KOReader",
            Source::Server(..) => "server",
        }
    }
}

/// The name a server record's device goes by on the card and the pill.
pub(super) fn device_name(remote: &Remote) -> &str {
    if remote.device.is_empty() { "Another device" } else { &remote.device }
}

/// The page `percent` (0–1) falls on, with its progress (0–10000).
pub(super) fn page_by_progress(percent: f64, pages: usize) -> (usize, u32) {
    let percent = percent.clamp(0.0, 1.0);
    let page = ((percent * pages as f64) as usize).min(pages.saturating_sub(1));
    (page, (percent * 10000.0).round() as u32)
}

#[derive(Default)]
pub(super) struct Check {
    /// What this open loaded: Verso's position and the KOReader position
    /// last dealt with.
    saved: Position,
    seen: Option<Position>,
    /// The I/O thread is checking the sidecar.
    reading: bool,
    stage: Stage,
    /// Source time for presentation metadata only.
    newest: u64,
    declined: std::collections::BTreeSet<String>,
    local_saved_at: u64,
    navigation: Option<Navigation>,
    deferred: Vec<Source>,
    /// The first page shown for this open, as (generation, number).
    opened: Option<(u64, usize)>,
    next_id: u64,
}
#[derive(Default)]
enum Stage {
    /// Nothing to offer: nothing was found, or it's dealt with.
    #[default]
    Idle,
    /// A new position, to locate once the book is open.
    Found(Source),
    /// The book thread is finding the position's page.
    Locating(LocateRequest, Source),
    Card(Box<Card>),
}
/// What the book thread's answer means (`Check::located`).
#[derive(Debug, PartialEq)]
pub(super) enum Located {
    /// A stale reply.
    Ignore,
    /// The reader moved on: nothing shown or recorded, so KOReader's
    /// position is offered again on the next open and the server's waits.
    Late(Source),
    /// The located screen page matches; Reader still checks exact document
    /// equivalence before suppressing a server decision.
    Record(Source),
    /// On another page: show the card. `by_progress`: found by percentage.
    Offer { source: Source, page: usize, page_progress: u32, by_progress: bool, here: (u64, usize) },
}
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Stay,
    Go,
}
impl Check {
    pub(super) fn decline_server(&mut self, remote: &Remote) {
        self.declined.insert(remote.fingerprint());
    }

    /// `checking`: the KOReader setting is on and the check was sent to the
    /// I/O thread.
    pub fn new(saved: &BookState, checking: bool) -> Self {
        Self {
            saved: saved.position.clone(),
            local_saved_at: saved.last_opened,
            seen: saved.koreader_seen.as_ref().map(|s| s.position.clone()),
            reading: checking,
            ..Self::default()
        }
    }
    /// Waiting for the I/O or the book thread.
    pub fn busy(&self) -> bool {
        self.reading || matches!(self.stage, Stage::Found(_) | Stage::Locating(..))
    }
    /// The saved position is the KOReader position Verso last dealt with
    /// (imported, or taken from the card).
    pub fn saved_from_koreader(&self) -> bool {
        !self.saved.0.is_empty() && self.seen.as_ref() == Some(&self.saved)
    }
    /// The I/O thread's reply. Returns a position to record at once: one
    /// exactly where Verso opened needs no page lookup.
    pub fn checked(&mut self, result: Result<Option<(OnOpen, Progress)>, String>) -> Option<Seen> {
        if !std::mem::take(&mut self.reading) {
            return None;
        }
        match result {
            Err(e) => log::warn!("KOReader progress: {e}"),
            Ok(Some((OnOpen::Offer, progress))) => {
                self.offer(Source::Koreader(progress));
            }
            Ok(Some((OnOpen::Record, progress))) => {
                // Where Verso is: an older offer from the server is stale.
                self.newest = self.newest.max(progress.modified);
                return Some(progress.seen());
            }
            Ok(Some((OnOpen::Nothing, _)) | None) => {}
        }
        None
    }
    /// Keeps the current decision; other candidates wait without clock ordering.
    pub fn offer(&mut self, source: Source) -> bool {
        let fingerprint = source.fingerprint();
        if self.declined.contains(&fingerprint) {
            return false;
        }
        if !matches!(self.stage, Stage::Idle) {
            if !self.deferred.iter().any(|s| s.fingerprint() == fingerprint) {
                self.deferred.push(source);
            }
            return false;
        }
        self.newest = source.at(); // presentation metadata only, never ordering
        self.stage = Stage::Found(source);
        true
    }
    /// Cancels only network-owned offers; local KOReader checking remains.
    pub fn invalidate_server(&mut self) {
        if self.navigation.as_ref().is_some_and(|n| matches!(n.source, Source::Server(..))) {
            self.navigation = None;
        }
        self.declined.retain(|f| f.starts_with("sidecar:") || f.starts_with("retained:"));
        self.deferred.retain(|s| !matches!(s, Source::Server(..)));
        let server = match &self.stage {
            Stage::Found(Source::Server(..)) | Stage::Locating(_, Source::Server(..)) => true,
            Stage::Card(card) => matches!(card.source, Source::Server(..)),
            _ => false,
        };
        if server {
            self.stage = Stage::Idle;
        }
    }
    /// The offer waiting for its page.
    #[cfg(test)]
    pub fn waiting(&self) -> Option<&Source> {
        match &self.stage {
            Stage::Found(source) | Stage::Locating(_, source) => Some(source),
            _ => None,
        }
    }
    /// The first page shown for this open.
    pub fn shown(&mut self, generation: u64, page: usize) {
        if self.opened.is_some_and(|(old, _)| old != generation) && !matches!(self.stage, Stage::Idle) {
            self.opened = None;
        }
        self.opened.get_or_insert((generation, page));
    }
    /// Whether `here`, the page on screen, is still the one the book opened
    /// at (or none was shown yet): only then may a card come up.
    pub(super) fn recover_at(&mut self, here: Option<(u64, usize)>) {
        self.opened = here;
    }
    pub fn on_opened_page(&self, here: Option<(u64, usize)>) -> bool {
        self.opened.is_none() || here == self.opened
    }
    /// The book-thread query for a found position, once. A source with only
    /// a percentage has no position to look up.
    pub fn locate(&mut self, generation: u64) -> Option<(LocateRequest, Option<Position>)> {
        if !matches!(self.stage, Stage::Found(_)) {
            return None;
        }
        let Stage::Found(source) = std::mem::take(&mut self.stage) else { unreachable!() };
        let request = self.request(generation);
        let position = source.position().cloned();
        self.stage = Stage::Locating(request, source);
        Some((request, position))
    }
    /// A new book-thread query id, for the card's lookups and the pill's.
    pub fn request(&mut self, generation: u64) -> LocateRequest {
        self.next_id += 1;
        LocateRequest { generation, id: self.next_id }
    }
    /// The layout changed or the open failed before the card: a pending
    /// lookup is dropped (the book thread drops it too) and nothing is
    /// recorded. Returns its source.
    pub fn abandon(&mut self) -> Option<Source> {
        match std::mem::take(&mut self.stage) {
            Stage::Found(source) | Stage::Locating(_, source) => Some(source),
            other => {
                self.stage = other;
                None
            }
        }
    }
    /// The book thread's answer (`found` None: not in the book). `here`
    /// is the page on screen with no turn under way, `generation` the
    /// current layout's and `pages` its page count.
    pub fn located(
        &mut self,
        request: LocateRequest,
        found: Option<(usize, u32)>,
        here: Option<(u64, usize)>,
        generation: u64,
        pages: usize,
    ) -> Located {
        let Stage::Locating(pending, _) = &self.stage else { return Located::Ignore };
        if *pending != request {
            return Located::Ignore;
        }
        let Stage::Locating(_, source) = std::mem::take(&mut self.stage) else { unreachable!() };
        // Still on the page the book opened at, in its layout.
        let Some(here) = here.filter(|&h| request.generation == generation && Some(h) == self.opened) else {
            return Located::Late(source);
        };
        let by_progress = found.is_none();
        match found.or_else(|| source.percent().map(|p| page_by_progress(p, pages))) {
            Some((page, page_progress)) if page != here.1 => {
                Located::Offer { source, page, page_progress, by_progress, here }
            }
            Some(_) => Located::Record(source),
            None => Located::Late(source),
        }
    }
    pub fn show(&mut self, card: Card) {
        self.stage = Stage::Card(Box::new(card));
    }
    pub fn card(&self) -> Option<&Card> {
        if let Stage::Card(card) = &self.stage { Some(card) } else { None }
    }
    pub fn card_mut(&mut self) -> Option<&mut Card> {
        if let Stage::Card(card) = &mut self.stage { Some(card) } else { None }
    }
    /// Closes the card, answered either way.
    pub fn take_card(&mut self) -> Option<Box<Card>> {
        match std::mem::take(&mut self.stage) {
            Stage::Card(card) => {
                if let Some(next) = self.deferred.first().cloned() {
                    self.deferred.remove(0);
                    self.stage = Stage::Found(next);
                }
                Some(card)
            }
            other => {
                self.stage = other;
                None
            }
        }
    }
}

#[derive(Clone)]
struct Navigation {
    source: Source,
    anchor: Option<Position>,
    page: usize,
    jump: u64,
    destination: Option<(u64, usize, usize)>,
    percent: u32,
    presented: bool,
    fenced: bool,
}
#[derive(Clone, Debug)]
pub struct Resume {
    pub book: String,
    account: String,
    authorization: Option<crate::store::credentials::Authorization>,
    epoch: Option<u64>,
    declined: std::collections::BTreeSet<String>,
    candidate: Option<Source>,
    passive: Option<(Remote, u64)>,
    deferred: Vec<Source>,
    woke: bool,
    local_saved_anchor: Position,
    local_saved_at: u64,
}

impl PartialEq for Resume {
    fn eq(&self, other: &Self) -> bool {
        self.book == other.book
            && self.account == other.account
            && self.authorization == other.authorization
            && self.epoch == other.epoch
            && self.declined == other.declined
            && self.local_saved_anchor == other.local_saved_anchor
            && self.local_saved_at == other.local_saved_at
            && self.woke == other.woke
            && self.candidate.as_ref().map(Source::fingerprint) == other.candidate.as_ref().map(Source::fingerprint)
            && self.passive.as_ref().map(|(r, p)| (r.fingerprint(), p))
                == other.passive.as_ref().map(|(r, p)| (r.fingerprint(), p))
            && self.deferred.iter().map(Source::fingerprint).eq(other.deferred.iter().map(Source::fingerprint))
    }
}
impl Eq for Resume {}

/// The card above the bottom bar: the device, its page and percentage in
/// Verso's layout, how long ago it was saved there, and the two answers.
pub(super) struct Card {
    pub source: Source,
    /// The source's page in layout `here.0`.
    pub page: usize,
    /// Where *Go there* jumps: the source's position, or None when it was
    /// located by its percentage (the page then).
    pub jump: Option<Position>,
    /// The page the card is shown over, as (generation, number).
    pub here: (u64, usize),
    pub title: String,
    #[cfg_attr(not(test), allow(dead_code))] // Kept for source age diagnostics in consent tests.
    pub detail: String,
    stay: Button,
    go: Button,
    rect: Rect,

    theme: Theme,
    sheet: crate::ui::widgets::Sheet,
    here_label: String,
    here_time: String,
    pub failed: bool,
    percent: u32,
}
impl Card {
    /// `label` and `percent` are Verso's page number and percentage for
    /// the source's page; `now` the local time.
    /// `by_progress`: the page came from the percentage. The card is
    /// centred in `area`, at its bottom.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: Source,
        page: usize,
        label: &str,
        by_progress: bool,
        percent: u32,
        here: (u64, usize),
        now: Option<LocalDateTime>,
        t: &Theme,
        area: Rect,
    ) -> Self {
        let title = format!("Screen p. {label} · {percent}%");
        let side = if page > here.1 { "ahead of this page" } else { "behind this page" };
        let age = now.zip(LocalDateTime::at(source.at())).map(|(now, at)| at.ago(now));
        let detail = match age {
            Some(age) => format!("{age} · {side}"),
            None => format!("{}{}", side[..1].to_uppercase(), &side[1..]),
        };
        let viewport = crate::ui::layout::ReferenceViewport::new(area);
        let reference = t.with_reference(viewport);
        let panel = crate::ui::widgets::Sheet::docked(reference.px(244.), area, viewport, true)
            .expect("position confirmation fits");
        let rect = panel.rect();
        let w = reference.px(112.);
        let h = reference.px(40.);
        let y = rect.bottom() - reference.px(50.);
        let mut go = Button::control("Go there", ButtonKind::Primary);
        go.place(Rect::new(rect.right() - reference.px(16.) - w, y, w, h), &reference);
        let mut stay = Button::control("Stay here", ButtonKind::Secondary);
        stay.place(Rect::new(go.rect().x - reference.px(8.) - w, y, w, h), &reference);
        let jump = if by_progress { None } else { source.position().cloned() };
        Self {
            source,
            page,
            jump,
            here,
            title,
            detail,
            stay,
            go,
            rect,
            theme: reference,
            sheet: panel,
            here_label: format!("Screen p. {}", here.1 + 1),
            here_time: "Verso · Saved time unavailable".into(),
            failed: false,
            percent,
        }
    }
    #[cfg(test)]
    pub fn rect(&self) -> Rect {
        self.rect
    }
    #[cfg(test)]
    pub fn buttons(&self) -> (Rect, Rect) {
        (self.stay.rect(), self.go.rect())
    }
    pub(super) fn set_here_label(&mut self, label: String) {
        self.here_label = label;
    }

    /// A touch that starts on the card belongs to it (true), and a tap on a
    /// button answers it. Touches elsewhere are the reader's.
    pub fn on_gesture(&mut self, g: &Gesture) -> (bool, Option<Answer>) {
        use crate::ui::widgets::sheet::PanelGesture;
        match self.sheet.route(g) {
            PanelGesture::Dismiss => return (true, Some(Answer::Stay)),
            PanelGesture::Consumed => return (true, None),
            PanelGesture::Content => {}
        }
        let answer = if self.go.on_gesture(g) {
            Some(Answer::Go)
        } else if self.stay.on_gesture(g) {
            Some(Answer::Stay)
        } else {
            None
        };
        (true, answer)
    }
    pub fn draw(&self, cx: &mut DrawCx) {
        let t = &self.theme;
        let mut hints = vec![];
        let mut c = DrawCx::new(cx.canvas, cx.text, cx.icons, t, &mut hints);
        self.sheet.draw(&mut c);
        let r = self.rect;
        let at = |y, h| Rect::new(r.x + t.px(16.), r.y + t.px(y), r.w - t.px(32.), t.px(h));
        c.line(
            if self.failed { "Couldn’t open position" } else { "Reading position available" },
            t.text(TypeRole::Heading).family(crate::gfx::Family::Serif).size(t.px_f32(20.)),
            at(12., 32.),
            HAlign::Left,
        );
        c.paragraph(
            &format!(
                "{}{}",
                if self.failed {
                    "Original position retained. Retry or stay here."
                } else {
                    if matches!(&self.source, Source::Retained(_)) {
                        "Unknown owner. Local recovery only; queue retained."
                    } else if matches!(&self.source,Source::Server(r,_) if r.cached) {
                        "Previously received. Reading order unknown."
                    } else {
                        "Reading order unknown. Choose a position."
                    }
                },
                if self.jump.is_none() { " Approximate location." } else { "" }
            ),
            t.text(TypeRole::Body).size(t.px_f32(14.)).gray(SECONDARY),
            at(50., 40.),
            HAlign::Left,
        );
        let comparison = at(94., 74.);
        c.fill(comparison, 0xf3);
        c.canvas.stroke_rounded_rect(comparison, t.px_f32(2.), t.hairline as f32, RULE);
        let (local_name, local_time) = self.here_time.split_once(" · ").unwrap_or(("Verso saved", "Time unavailable"));
        let source_name = self.source.device();
        let source_time = self.source.time_label();
        for (y, name, time, value) in [
            (94., local_name, local_time, self.here_label.as_str()),
            (131., source_name, source_time.as_str(), self.title.as_str()),
        ] {
            let row = at(y, 37.);
            self.sheet.divider(&mut c, Rect { h: t.hairline, ..row }, RULE);
            let left = Rect { w: t.px(150.), h: t.px(20.), ..row };
            c.line(name, t.text(TypeRole::Label).size(t.px_f32(13.)), left, HAlign::Left);
            c.line(
                time,
                t.text(TypeRole::Label).size(t.px_f32(12.)).gray(SECONDARY),
                Rect { y: left.y + t.px(18.), ..left },
                HAlign::Left,
            );
            c.line(
                value,
                t.text(TypeRole::Label).size(t.px_f32(14.)),
                Rect { x: row.x + t.px(154.), w: row.w - t.px(154.), ..row },
                HAlign::Right,
            );
        }
        self.stay.draw(&mut c);
        self.go.draw(&mut c);
        self.sheet.draw_border(&mut c);
        for h in hints {
            cx.hint(h.rect, h.mode);
        }
    }
}

impl Reader {
    /// The I/O thread's KOReader check arrived.
    pub(super) fn koreader_checked(
        &mut self,
        result: Result<Option<(crate::koreader::OnOpen, crate::koreader::Progress)>, String>,
        cx: &mut EventCx,
    ) {
        let had_card = self.offer.card().is_some();
        if let Some(seen) = self.offer.checked(result) {
            self.persistence.save_seen(seen);
        }
        self.offer_changed(had_card, cx);
    }
    /// A new position from the server (rules 1–3 hold): offered while the
    /// reader is still on the page it opened at, and not after a wake;
    /// otherwise it waits for the pill.
    pub(super) fn offer_server(&mut self, remote: Remote, pushed: u64, cx: &mut EventCx) {
        if self.offer.declined.contains(&remote.fingerprint()) {
            return;
        }
        let here = self.shown.as_ref().map(|p| (p.generation, p.number));
        if self.sync.woke || !matches!(self.offer.stage, Stage::Idle) || !self.offer.on_opened_page(here) {
            self.sync_later(remote, pushed);
            self.pill_locate(cx);
            return;
        }
        let had_card = self.offer.card().is_some();
        if self.offer.offer(offer::Source::Server(remote, pushed)) {
            self.offer_changed(had_card, cx);
        }
    }
    /// A newer offer may have replaced the card; locate it.
    fn offer_changed(&mut self, had_card: bool, cx: &mut EventCx) {
        if had_card && self.offer.card().is_none() {
            cx.redraw();
        }
        self.offer_locate(cx);
    }
    /// Asks the book thread for a found position's page, once the book is
    /// open. Only in the layout it opened with: after a relayout the offer
    /// is dropped (KOReader's comes up on the next open, the server's waits).
    pub(super) fn offer_locate(&mut self, cx: &mut EventCx) {
        if let Some(card) = self.offer.card()
            && card.here.0 != self.cache.generation
            && !self.layout.busy()
        {
            let source = card.source.clone();
            self.offer.stage = Stage::Found(source);
            self.offer.opened = self.shown.as_ref().map(|p| (p.generation, p.number));
        }
        if self.pages > 0
            && let Some((request, position)) = self.offer.locate(self.cache.generation)
        {
            match position {
                Some(position) => self.worker.send(Command::Locate { request, position }),
                // A percentage alone needs no lookup.
                None => self.offer_located(request, None, cx),
            }
        }
    }
    pub(super) fn offer_located(&mut self, request: LocateRequest, found: Option<(usize, u32)>, cx: &mut EventCx) {
        // The page on screen, unless a turn is under way.
        let here = (self.shown.as_ref())
            .filter(|p| self.is_target(p) && !self.pending_turn && !self.turn_pending)
            .map(|p| (p.generation, p.number));
        match self.offer.located(request, found, here, self.cache.generation, self.pages) {
            offer::Located::Ignore => {}
            offer::Located::Late(source) => {
                self.offer_dropped(Some(source));
                self.pill_locate(cx);
            }
            offer::Located::Record(Source::Server(remote, pushed)) => {
                let equivalent = self.remote_equivalent(&remote);
                if equivalent {
                    self.offer.declined.insert(remote.fingerprint());
                } else if let Some(here) = here {
                    // Sharing a raster page does not make different document
                    // anchors equivalent. The explicit decision remains reachable.
                    let progress =
                        found.map_or_else(|| (remote.percent.unwrap_or(0.) * 10_000.).round() as u32, |(_, p)| p);
                    let percent = reader::bars::book_percent(
                        here.1,
                        self.bars.hidden.last_main_page(self.pages),
                        self.bars.main_progress(progress, None),
                    );
                    let mut card = Card::new(
                        Source::Server(remote, pushed),
                        here.1,
                        &self.bars.hidden.point_label(here.1),
                        found.is_none(),
                        percent,
                        here,
                        LocalDateTime::now(),
                        cx.theme,
                        self.screen,
                    );
                    self.configure_offer_card(&mut card);
                    self.offer.show(card);
                    cx.redraw();
                }
            }
            offer::Located::Record(source) => {
                self.offer_record(source);
            }
            offer::Located::Offer { source, page, page_progress, by_progress, here } => {
                let t = cx.theme;
                // Main progress and page numbers, as the bars would show there.
                let hidden = &self.bars.hidden;
                let main = self.bars.main_progress(page_progress, None);
                let percent = reader::bars::book_percent(page, hidden.last_main_page(self.pages), main);
                let label = hidden.point_label(page);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .and_then(|d| crate::clock::LocalDateTime::at(d.as_secs()));
                log::info!("{} position offered: p. {} of {}", source.kind(), page + 1, self.pages);
                let mut card = offer::Card::new(source, page, &label, by_progress, percent, here, now, t, self.screen);
                card.here_label = format!(
                    "p. {} · {}%",
                    self.bars.hidden.point_label(self.target),
                    self.shown.as_ref().map_or(0, |p| p.progress / 100)
                );
                self.configure_offer_card(&mut card);
                self.offer.show(card);
                cx.redraw();
            }
        }
    }
    /// An offer the reader moved on from: the server's waits for the pill.
    pub(super) fn offer_dropped(&mut self, source: Option<offer::Source>) {
        if let Some(offer::Source::Server(remote, pushed)) = source {
            self.sync_later(remote, pushed);
        }
    }
    /// Records an offer as dealt with, through the position writer.
    fn offer_record(&mut self, source: offer::Source) -> bool {
        match source {
            offer::Source::Retained(_) => true,
            offer::Source::Koreader(progress) => {
                self.persistence.save_seen(progress.seen());
                true
            }
            offer::Source::Server(remote, _) => self.record_sync_seen(&remote),
        }
    }
    /// The card shows over the page it was offered on, with nothing else
    /// over it.
    pub(super) fn card_visible(&self) -> bool {
        let Some(card) = self.offer.card() else { return false };
        (!matches!(card.source, Source::Server(..)) || self.sync_authorized())
            && (!matches!(card.source, Source::Retained(_)) || !self.store.settings().progress_sync.on)
            && self.recovery.is_none()
            && !self.covered
            && matches!(self.overlay, Overlay::None)
            && self.selection.selected.is_none()
            && !self.selection.extending
            && self.search_bar.is_none()
            && !self.layout.busy()
            && self.shown.as_ref().is_some_and(|p| (p.generation, p.number) == card.here)
    }
    /// Closes the card: *Go there* jumps, with the way back offered;
    /// anything else is *Stay here*. Either way the position is recorded as
    /// dealt with.
    pub(super) fn offer_answer(&mut self, answer: offer::Answer, cx: Option<&mut EventCx>) {
        let Some(card) = self.offer.take_card() else { return };
        if matches!(card.source, Source::Retained(_)) && self.store.settings().progress_sync.on {
            return;
        }
        if matches!(card.source, offer::Source::Server(..)) && !self.sync_authorized() {
            return;
        }
        let offer::Card { source, page, jump, here, percent, .. } = *card;
        if answer == offer::Answer::Stay {
            self.offer.declined.insert(source.fingerprint());
            if let Source::Koreader(progress) = source {
                self.persistence.save_seen(progress.seen());
            }
        } else if let Some(cx) = cx {
            let same_layout = here.0 == self.cache.generation;
            let anchor = jump.clone();
            match jump {
                Some(position) => self.jump_away(same_layout.then_some(page), position, cx),
                None if same_layout => self.jump_away_to_page(page, cx),
                None => return,
            }
            self.offer.navigation = Some(Navigation {
                source,
                anchor,
                page,
                jump: self.jump,
                destination: None,
                percent,
                presented: false,
                fenced: false,
            });
            cx.redraw();
            return;
        }
        let Some(cx) = cx else { return };
        self.offer_locate(cx);
        cx.redraw();
    }
}

/// The card over a full screen, for `screens/fit_tests.rs`.
#[cfg(test)]
pub(super) fn fit_samples(t: &Theme, screen: Rect) -> Vec<crate::ui::fit::Parts> {
    let progress = Progress {
        position: Position("/k".into()),
        percent: 0.62,
        status: crate::koreader::Status::Reading,
        modified: 100,
        status_day: None,
    };
    let card = Card::new(Source::Koreader(progress), 213, "214", false, 62, (1, 4), None, t, screen);
    let (stay, go) = card.buttons();
    vec![crate::ui::fit::Parts::new("Card", card.rect(), [stay, go]).reference(16., 16., 40.)]
}

impl Reader {
    pub(super) fn preserve_offer_for_relayout(&mut self) {
        let source = match std::mem::take(&mut self.offer.stage) {
            Stage::Found(s) | Stage::Locating(_, s) => Some(s),
            Stage::Card(c) => Some(c.source),
            _ => None,
        };
        let source = if let Some(n) = self.offer.navigation.take() {
            self.jump = 0;
            self.jump_destination = None;
            self.pending_position = None;
            self.retain_presented();
            Some(n.source)
        } else {
            source
        };
        if let Some(source) = source {
            self.offer.stage = Stage::Found(source);
            self.offer.opened = None;
        }
    }
    #[cfg(feature = "desktop")]
    pub(super) fn sync_offer_capture(&self) -> serde_json::Value {
        let rect = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
        let card = self.offer.card().map(|c| {
            serde_json::json!({
                "source":c.source.device(),"source_time":c.source.time_label(),
                "local_time":c.here_time,"local":c.here_label,"remote":c.title,
                "failed":c.failed,"approximate":c.jump.is_none(),
                "cached":matches!(&c.source,Source::Server(r,_) if r.cached),
                "panel":rect(c.rect),"stay":rect(c.stay.rect()),"go":rect(c.go.rect())
            })
        });
        serde_json::json!({"card":card,"passive":self.sync.pill.as_ref().map(|_|self.pill_label()),"passive_rect":rect(self.sync.rect),"return":self.back.as_ref().map(|_|self.back_label()),"pending_navigation":self.offer.navigation.is_some()})
    }
    pub fn sync_offer_resume(&self) -> Option<Resume> {
        let candidate = match &self.offer.stage {
            Stage::Found(s) | Stage::Locating(_, s) => Some(s.clone()),
            Stage::Card(c) => Some(c.source.clone()),
            _ => self.offer.navigation.as_ref().map(|n| n.source.clone()),
        };
        if candidate.is_none()
            && self.offer.declined.is_empty()
            && self.sync.pulled.is_none()
            && self.offer.deferred.is_empty()
        {
            return None;
        }
        Some(Resume {
            book: self.id.clone(),
            account: self.settings.progress_sync.account_fingerprint(),
            authorization: self.sync.authorization.clone(),
            epoch: self.store.sync_started().and_then(|s| s.cancellation_generation()),
            declined: self.offer.declined.clone(),
            candidate,
            passive: self.sync.pulled.clone(),
            deferred: self.offer.deferred.clone(),
            woke: self.sync.woke,
            local_saved_anchor: self.offer.saved.clone(),
            local_saved_at: self.offer.local_saved_at,
        })
    }
    pub fn restore_sync_offer(&mut self, resume: Option<&Resume>) {
        let Some(resume) = resume.filter(|r| r.book == self.id) else {
            return;
        };
        let network = resume.account == self.settings.progress_sync.account_fingerprint()
            && resume.authorization.as_ref().is_none_or(|a| a.current())
            && resume.epoch == self.store.sync_started().and_then(|s| s.cancellation_generation());
        self.offer.opened = self.shown.as_ref().map(|p| (p.generation, p.number));
        self.offer.declined = resume.declined.clone();
        if !network {
            self.offer.invalidate_server();
        }
        self.offer.saved = resume.local_saved_anchor.clone();
        self.offer.local_saved_at = resume.local_saved_at;
        let saved = self.store.book(&self.id);
        let allowed = |source: &Source| match source {
            Source::Server(remote, _) => {
                network
                    && !saved.sync_seen.as_ref().is_some_and(|seen| {
                        seen.account == self.settings.progress_sync.account_fingerprint()
                            && seen.record.as_deref().is_some_and(|seen| crate::sync::same_record(remote, seen))
                    })
            }
            Source::Koreader(progress) => {
                !saved.koreader_seen.as_ref().is_some_and(|seen| seen.position == progress.position)
            }
            Source::Retained(_) => true,
        };
        self.offer.deferred = resume.deferred.iter().filter(|s| allowed(s)).cloned().collect();
        self.sync.pulled =
            resume.passive.clone().filter(|(remote, pushed)| allowed(&Source::Server(remote.clone(), *pushed)));
        self.sync.pill = None;
        self.sync.lookup = None;
        self.sync.woke = resume.woke;
        if let Some(source) = resume.candidate.clone().filter(allowed) {
            self.offer.stage = Stage::Found(source);
        }
    }
    pub(super) fn offer_jump_valid(&mut self, jump: u64) -> bool {
        if self.offer.navigation.as_ref().is_some_and(|n| {
            n.jump == jump
                && (matches!(n.source, Source::Server(..)) && !self.sync_authorized()
                    || matches!(n.source, Source::Retained(_)) && self.store.settings().progress_sync.on)
        }) {
            self.offer.navigation = None;
            self.jump = 0;
            self.jump_destination = None;
            self.turn_pending = false;
            self.retain_presented();
            self.target_shown();
            return false;
        }
        true
    }
    pub(super) fn offer_jump_arrived(&mut self, jump: u64, page: &super::Page) {
        if let Some(n) = &mut self.offer.navigation
            && n.jump == jump
        {
            n.destination = Some((page.generation, page.number, page.part));
        }
    }
    pub(super) fn offer_presented(&mut self) {
        let Some(page) = self.last_presented.as_ref() else { return };
        let destination = (page.generation, page.number, page.part);
        let ready =
            self.offer.navigation.as_ref().is_some_and(|n| {
                n.presented || n.destination == Some(destination) || n.jump == 0 && n.page == page.number
            });
        if !ready {
            return;
        }
        self.offer.navigation.as_mut().unwrap().presented = true;
        let n = self.offer.navigation.as_ref().unwrap().clone();
        if matches!(n.source, Source::Server(..)) && !self.sync_authorized() {
            return;
        }
        let retained = matches!(n.source, Source::Retained(_));
        if retained && self.store.settings().progress_sync.on {
            self.offer.navigation = None;
            return;
        }
        // Fence any older request already dispatching the previous local page.
        if matches!(n.source, Source::Server(..)) && !n.fenced && !self.fence_sync_navigation() {
            return;
        }
        self.offer.navigation.as_mut().unwrap().fenced = true;
        if !self.offer_record(n.source) {
            return;
        }
        self.offer.navigation = None;
        // Pending work now represents the explicitly accepted presented location,
        // never the previous local conflict. The service still revalidates account.
        if retained {
            return;
        }
        self.sync.sent = None;
        self.queue_sync(crate::sync::service::Trigger::Reading);
    }
    pub(super) fn offer_navigation_failed(&mut self, cx: &mut EventCx) {
        let Some(n) = self.offer.navigation.take() else { return };
        self.retain_presented();
        let Some(here) = self.last_presented.as_ref().map(|p| (p.generation, p.number)) else { return };
        let label = if n.page < self.pages { self.bars.hidden.point_label(n.page) } else { "Unavailable".into() };
        let mut card = Card::new(
            n.source,
            n.page,
            &label,
            n.anchor.is_none(),
            n.percent,
            here,
            LocalDateTime::now(),
            cx.theme,
            self.screen,
        );
        card.jump = n.anchor;
        self.configure_offer_card(&mut card);
        card.failed = true;
        card.go.label = "Retry".into();
        self.offer.show(card);
        cx.redraw();
    }
    pub(super) fn configure_offer_card(&self, card: &mut Card) {
        let numbering =
            PageNumbering { map: &self.page_map, mode: self.settings.page_numbers(), hidden: &self.bars.hidden };
        let here = self.last_presented.as_ref();
        if let Some(page) = here {
            card.here_label = format!(
                "{} · {}%",
                numbering.reference_label(page.number),
                reader::bars::book_percent(
                    page.number,
                    self.bars.hidden.last_main_page(self.pages),
                    self.bars.main_progress(page.progress, None)
                )
            );
        }
        card.here_time = "Verso · Current position".into();
        if here.is_some_and(|p| p.position == self.offer.saved)
            && let Some(at) = LocalDateTime::at(self.offer.local_saved_at).filter(|_| self.offer.local_saved_at > 0)
        {
            card.here_time = if let Some(now) = LocalDateTime::now()
                && (at.year, at.month, at.day) != (now.year, now.month, now.day)
            {
                format!("Verso saved · {:04}-{:02}-{:02}", at.year, at.month, at.day)
            } else {
                format!("Verso saved · {:02}:{:02}", at.time.hour, at.time.minute)
            };
        }
        let remote_percent = card.title.rsplit(" · ").next().unwrap_or("?");
        card.title = if card.page >= self.pages {
            "Position unavailable".into()
        } else {
            format!("{} · {}", numbering.reference_label(card.page), remote_percent)
        };
        if let Source::Server(remote, _) = &card.source
            && self.sync_authorized()
        {
            self.store.sync().set_remote_reference(self.bars.opened, remote, card.title.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::koreader::Status;

    fn progress(position: &str) -> Progress {
        Progress {
            position: Position(position.into()),
            percent: 0.6,
            status: Status::Reading,
            modified: 100,
            status_day: None,
        }
    }
    fn koreader(position: &str) -> Source {
        Source::Koreader(progress(position))
    }

    #[test]
    fn a_found_position_is_located_once_and_answered_by_page() {
        let mut check = Check::new(&BookState::default(), true);
        assert!(check.busy());
        assert_eq!(check.checked(Ok(Some((OnOpen::Offer, progress("/k"))))), None);
        assert!(check.busy(), "waiting for the book to open");
        check.shown(1, 0);
        check.shown(1, 1);
        let (request, position) = check.locate(1).unwrap();
        assert_eq!(position.unwrap().0, "/k");
        assert!(check.locate(1).is_none(), "asked once");
        // Another request's reply is ignored; this one's offers the card.
        let other = LocateRequest { id: request.id + 1, ..request };
        assert_eq!(check.located(other, Some((9, 6000)), Some((1, 0)), 1, 20), Located::Ignore);
        assert!(matches!(
            check.located(request, Some((9, 6000)), Some((1, 0)), 1, 20),
            Located::Offer { page: 9, page_progress: 6000, by_progress: false, here: (1, 0), .. }
        ));
        assert!(!check.busy());
        // The same page, by position or by percentage: recorded. Not in the
        // book: by percentage. Moved, or relaid out: late.
        let mut no_percent = progress("/k");
        no_percent.percent = 0.0;
        for (source, found, here, generation, expected) in [
            (koreader("/k"), Some((0, 0)), Some((1, 0)), 1, Located::Record(koreader("/k"))),
            (koreader("/k"), None, Some((1, 12)), 1, Located::Record(koreader("/k"))),
            (Source::Koreader(no_percent.clone()), None, Some((1, 0)), 1, Located::Late(Source::Koreader(no_percent))),
            (
                koreader("/k"),
                None,
                Some((1, 0)),
                1,
                Located::Offer {
                    source: koreader("/k"),
                    page: 12,
                    page_progress: 6000,
                    by_progress: true,
                    here: (1, 0),
                },
            ),
            (koreader("/k"), Some((9, 0)), Some((1, 1)), 1, Located::Late(koreader("/k"))),
            (koreader("/k"), Some((9, 0)), None, 1, Located::Late(koreader("/k"))),
            (koreader("/k"), Some((9, 0)), Some((1, 0)), 2, Located::Late(koreader("/k"))),
        ] {
            let mut check = Check::default();
            assert!(check.offer(source));
            let opened = here.filter(|h| h.1 == 12).unwrap_or((1, 0));
            check.shown(opened.0, opened.1);
            let (request, _) = check.locate(1).unwrap();
            assert_eq!(check.located(request, found, here, generation, 20), expected);
            assert!(!check.busy());
        }
    }

    #[test]
    fn replies_that_need_no_card() {
        // Exactly where Verso opened: recorded without a lookup.
        let mut check = Check::new(&BookState::default(), true);
        assert_eq!(check.checked(Ok(Some((OnOpen::Record, progress("/v"))))), Some(progress("/v").seen()));
        assert!(!check.busy() && check.locate(1).is_none());
        // Nothing, or an unreadable sidecar.
        for result in [Ok(None), Err("bad".to_string())] {
            let mut check = Check::new(&BookState::default(), true);
            assert_eq!(check.checked(result), None);
            assert!(!check.busy());
        }
        // Off: nothing is waited for, and a stray reply changes nothing.
        let mut check = Check::new(&BookState::default(), false);
        assert!(!check.busy());
        assert_eq!(check.checked(Ok(Some((OnOpen::Record, progress("/v"))))), None);
        // A relayout before the lookup drops it.
        let mut check = Check::new(&BookState::default(), true);
        check.checked(Ok(Some((OnOpen::Offer, progress("/k")))));
        assert_eq!(check.abandon(), Some(koreader("/k")));
        assert!(!check.busy() && check.locate(1).is_none());
    }

    #[test]
    fn the_saved_position_is_from_koreader_when_it_was_the_one_seen() {
        let mut state = BookState { position: Position("/k".into()), ..Default::default() };
        assert!(!Check::new(&state, false).saved_from_koreader());
        state.koreader_seen = Some(progress("/k").seen());
        assert!(Check::new(&state, false).saved_from_koreader());
        state.position = Position("/v".into());
        assert!(!Check::new(&state, false).saved_from_koreader());
        assert!(!Check::new(&BookState::default(), false).saved_from_koreader());
    }

    #[test]
    fn the_card_says_where_and_when() {
        let t = Theme::for_dpi(300);
        let screen = Rect::new(0, 0, 1272, 1696);
        let at = |day| LocalDateTime::at(100).map(|d| LocalDateTime { day, ..d });
        let now = at(LocalDateTime::at(100).unwrap().day + 3);
        let area = Rect { h: 1600, ..screen };
        let card = Card::new(koreader("/k"), 213, "214", false, 62, (1, 4), now, &t, area);
        assert_eq!(card.title, "Screen p. 214 · 62%");
        assert_eq!(card.detail, "3 days ago · ahead of this page");
        assert_eq!(card.rect().bottom(), 1600);
        let (stay, go) = card.buttons();
        assert!(card.rect().contains(stay.center()) && card.rect().contains(go.center()) && stay.right() < go.x);
        let card = Card::new(koreader("/k"), 2, "3", false, 1, (1, 4), None, &t, area);
        assert_eq!(card.detail, "Behind this page");
        // A server's record names its device, or says it has none.
        let mut remote = Remote {
            cached: false,
            time: crate::sync::RemoteTime::Unknown,
            position: None,
            percent: Some(0.62),
            device: "Phone".into(),
            device_id: "P".into(),
            timestamp: 100,
        };
        let card = Card::new(Source::Server(remote.clone(), 0), 213, "214", true, 62, (1, 4), None, &t, area);
        assert_eq!((card.title.as_str(), card.jump.as_ref()), ("Screen p. 214 · 62%", None));
        remote.device.clear();
        let card = Card::new(Source::Server(remote, 0), 213, "214", true, 62, (1, 4), None, &t, area);
        assert_eq!(card.title, "Screen p. 214 · 62%");
    }
}
