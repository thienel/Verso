//! Optional host-owned collection navigation. Pages here are one-based collection
//! coordinates, never document Screens, publisher labels or reading anchors.
//! The host retains items/capacity and commits accepted content atomically. A
//! ticket is valid only for this collection, membership revision and request.
use std::time::{Duration, Instant};

pub const SLIDER_DEBOUNCE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bounds {
    Known(usize),
    Unknown { available: usize },
}
impl Bounds {
    pub fn available(self) -> usize {
        match self {
            Self::Known(n) | Self::Unknown { available: n } => n,
        }
    }
    pub fn total(self) -> Option<usize> {
        match self {
            Self::Known(n) => Some(n),
            Self::Unknown { .. } => None,
        }
    }
    fn clamp(self, page: usize) -> usize {
        page.clamp(1, self.available().max(1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    First,
    Previous,
    Next,
    Last,
    Page(usize),
    Return,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    collection: u64,
    revision: u64,
    request: u64,
    pub page: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    key: u64,
    revision: u64,
    serial: u64,
    capacity: usize,
    pub bounds: Bounds,
    pub requested: usize,
    pub displayed: usize,
    pub pending: Option<Ticket>,
    pub origin: Option<usize>,
    pub expanded: bool,
    due: Option<Instant>,
}
impl Collection {
    pub fn new(key: u64, capacity: usize, bounds: Bounds, page: usize) -> Self {
        let page = bounds.clamp(page);
        Self {
            key,
            revision: 0,
            serial: 0,
            capacity: capacity.max(1),
            bounds,
            requested: page,
            displayed: page,
            pending: None,
            origin: None,
            expanded: false,
            due: None,
        }
    }
    pub fn gesture_owner(&self, body: crate::geom::Rect) -> super::gesture::Owner {
        super::gesture::Owner { key: self.key, revision: self.revision, body }
    }
    pub fn open(&mut self) {
        if self.bounds.total().is_some_and(|n| n >= 4) && !self.expanded {
            self.origin = Some(self.displayed);
            self.expanded = true;
        }
    }
    /// Collapse keeps the latest request, ending only the expansion origin.
    pub fn collapse(&mut self) {
        self.expanded = false;
        self.origin = None;
    }
    pub fn return_enabled(&self) -> bool {
        self.origin
            .is_some_and(|p| p != self.requested || p != self.displayed || self.pending.is_some() || self.due.is_some())
    }
    pub fn target(&self, action: Navigation) -> Option<usize> {
        let page = match action {
            Navigation::First => {
                self.bounds.total()?;
                1
            }
            Navigation::Previous => self.requested.checked_sub(1)?,
            Navigation::Next => self.requested.checked_add(1)?,
            Navigation::Last => self.bounds.total()?,
            Navigation::Page(p) => p,
            Navigation::Return => self.origin?,
        };
        (page > 0 && page <= self.bounds.available()).then_some(page)
    }
    pub fn navigate(&mut self, action: Navigation) -> Option<Ticket> {
        let page = self.target(action)?;
        if page == self.requested && self.pending.is_some() && self.due.is_none() {
            return None;
        }
        self.invalidate();
        self.requested = page;
        self.issue()
    }
    /// Changing the desired page immediately invalidates old in-flight work.
    /// Each new slider stop restarts the same approved inactivity interval.
    pub fn slide(&mut self, page: usize, now: Instant) {
        if page == self.requested || page == 0 || page > self.bounds.available() || self.bounds.total().is_none() {
            return;
        }
        self.invalidate();
        self.requested = page;
        self.due = Some(now + SLIDER_DEBOUNCE);
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.due
    }
    pub fn on_tick(&mut self, now: Instant) -> Option<Ticket> {
        if now < self.due? {
            return None;
        }
        self.due = None;
        self.issue()
    }
    fn issue(&mut self) -> Option<Ticket> {
        if self.displayed == self.requested {
            return None;
        }
        self.serial += 1;
        let ticket =
            Ticket { collection: self.key, revision: self.revision, request: self.serial, page: self.requested };
        self.pending = Some(ticket);
        Some(ticket)
    }
    fn invalidate(&mut self) {
        self.serial += 1;
        self.pending = None;
        self.due = None;
    }
    /// Call before replacing host content. Failure/stale replies leave it intact.
    pub fn accept(&mut self, ticket: Ticket) -> bool {
        if self.pending != Some(ticket) || ticket.collection != self.key || ticket.revision != self.revision {
            return false;
        }
        self.displayed = ticket.page;
        self.pending = None;
        true
    }
    pub fn fail(&mut self, ticket: Ticket) -> bool {
        if self.pending != Some(ticket) {
            return false;
        }
        self.pending = None;
        self.requested = self.displayed;
        true
    }
    /// A new collection/membership resets the session. Capacity-only changes
    /// preserve the first-item projection of displayed/requested/origin pages.
    /// Resolving an unknown total alone preserves valid requests and position.
    pub fn reconfigure(&mut self, key: u64, revision: u64, capacity: usize, bounds: Bounds) {
        let capacity = capacity.max(1);
        if key != self.key || revision != self.revision {
            let serial = self.serial + 1;
            *self = Self::new(key, capacity, bounds, 1);
            self.serial = serial;
            self.revision = revision;
            return;
        }
        if capacity != self.capacity {
            let remap = |p: usize| {
                bounds.clamp((p.saturating_sub(1).saturating_mul(self.capacity) / capacity).saturating_add(1))
            };
            self.displayed = remap(self.displayed);
            self.requested = remap(self.requested);
            self.origin = self.origin.map(remap);
            self.capacity = capacity;
            self.invalidate();
        }
        self.bounds = bounds;
        self.displayed = bounds.clamp(self.displayed);
        if self.requested > bounds.available().max(1) {
            self.invalidate();
            self.requested = bounds.clamp(self.requested);
        }
        self.origin = self.origin.map(|p| bounds.clamp(p));
        if bounds.total().is_none_or(|n| n < 4) {
            self.collapse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn home_library_shelf_nested_and_picker_owners_keep_independent_pages_and_tickets() {
        use super::super::gesture::{Outcome, PaginationGesture, Step};
        use crate::{
            geom::{Point, Rect},
            store::PaginationSwipe,
            ui::gesture::{Direction, Gesture},
        };
        // Recent books, main Library, Empty folders, nested collection, picker.
        let mut panes: Vec<_> = (1..=5).map(|key| Collection::new(key, 4, Bounds::Known(8), 2)).collect();
        panes[0].open();
        let main_ticket = panes[1].navigate(Navigation::Next).unwrap();
        assert!(!panes[2].accept(main_ticket), "one pane cannot accept another pane's work");
        assert!(panes[1].accept(main_ticket));
        let mut gesture = PaginationGesture::default();
        let body = Rect::new(0, 0, 100, 100);
        let owner = panes[2].gesture_owner(body);
        let point = Point::new(50, 50);
        gesture.on_gesture(&Gesture::Down(point), owner, PaginationSwipe::Both);
        let action = gesture.on_gesture(
            &Gesture::Swipe { dir: Direction::Up, from: point, to: Point::new(50, -10) },
            owner,
            PaginationSwipe::Both,
        );
        assert_eq!(action, Outcome::Navigate(Step::Next));
        let ticket = panes[2].navigate(Navigation::Next).unwrap();
        assert!(panes[2].accept(ticket));
        assert_eq!(panes.iter().map(|p| p.displayed).collect::<Vec<_>>(), [2, 3, 3, 2, 2]);
        assert_eq!(panes[0].origin, Some(2));
        // A modal or expanded pagination control takes precedence over bodies.
        gesture.on_gesture(&Gesture::Down(point), owner, PaginationSwipe::Both);
        gesture.cancel();
        assert_eq!(
            gesture.on_gesture(
                &Gesture::Swipe { dir: Direction::Left, from: point, to: point },
                owner,
                PaginationSwipe::Both
            ),
            Outcome::Ignored
        );
    }
    #[test]
    fn slider_stops_and_stale_async_replies_use_virtual_time() {
        let now = Instant::now();
        let mut c = Collection::new(1, 6, Bounds::Known(1200), 12);
        c.open();
        let old = c.navigate(Navigation::Page(47)).unwrap();
        c.slide(1000, now);
        assert!(!c.accept(old));
        c.slide(1200, now + Duration::from_millis(200));
        assert_eq!(c.on_tick(now + Duration::from_millis(449)), None);
        let latest = c.on_tick(now + Duration::from_millis(450)).unwrap();
        assert_eq!(c.displayed, 12);
        c.slide(1200, now + Duration::from_millis(500));
        assert_eq!(c.pending, Some(latest), "lifting at the same slider stop coalesces work");
        let newer = c.navigate(Navigation::Previous).unwrap();
        assert!(!c.accept(latest));
        assert!(c.accept(newer));
        assert_eq!(c.displayed, 1199);
        assert!(c.return_enabled());
        let back = c.navigate(Navigation::Return).unwrap();
        assert!(c.return_enabled(), "requested origin is not yet displayed");
        assert!(!c.fail(latest), "a stale failure cannot cancel Return");
        assert_eq!(c.pending, Some(back));
        assert!(c.fail(back));
        assert_eq!((c.displayed, c.origin), (1199, Some(12)));
        assert!(c.expanded && c.return_enabled(), "failed Return retains the expansion origin");
        let retry = c.navigate(Navigation::Return).unwrap();
        assert!(!c.accept(back));
        assert!(c.accept(retry));
        assert!(!c.return_enabled());
        c.collapse();
        c.open();
        assert_eq!(c.origin, Some(12));
    }
    #[test]
    fn bounds_availability_resolution_failure_and_collection_identity() {
        let mut c = Collection::new(1, 6, Bounds::Unknown { available: 3 }, 2);
        c.open();
        assert!(!c.expanded);
        assert_eq!(c.target(Navigation::Last), None);
        let last = c.navigate(Navigation::Next).unwrap();
        assert_eq!(c.navigate(Navigation::Next), None);
        c.reconfigure(1, 0, 6, Bounds::Known(9));
        assert_eq!(c.pending, Some(last));
        assert!(c.accept(last));
        assert_eq!(c.displayed, 3);
        c.open();
        let fail = c.navigate(Navigation::Page(8)).unwrap();
        assert!(c.fail(fail));
        assert_eq!((c.displayed, c.requested, c.origin), (3, 3, Some(3)));
        let stale = c.navigate(Navigation::Last).unwrap();
        c.reconfigure(2, 0, 6, Bounds::Known(9));
        assert!(!c.accept(stale));
        assert_eq!(c.origin, None);
        assert_eq!(c.target(Navigation::Previous), None);
        assert_eq!(c.target(Navigation::Page(0)), None);
        assert_eq!(c.target(Navigation::Page(10)), None);
        let mut other = Collection::new(3, 6, Bounds::Known(9), 1);
        other.open();
        let a = c.navigate(Navigation::Page(5)).unwrap();
        let b = other.navigate(Navigation::Page(5)).unwrap();
        assert!(!other.accept(a));
        assert!(!c.accept(b));
        assert!(other.accept(b));
        assert_eq!(c.displayed, 1);
        assert_eq!(other.origin, Some(1));
        assert!(c.accept(a));
    }
    #[test]
    fn capacity_remaps_origins_and_membership_change_resets_session() {
        let mut c = Collection::new(1, 6, Bounds::Known(20), 12);
        c.open();
        let pending = c.navigate(Navigation::Last).unwrap();
        c.reconfigure(1, 0, 10, Bounds::Known(12));
        assert_eq!((c.displayed, c.requested, c.origin), (7, 12, Some(7)));
        assert!(!c.accept(pending));
        assert!(c.expanded);
        c.reconfigure(1, 1, 10, Bounds::Known(4));
        assert_eq!((c.displayed, c.requested, c.origin), (1, 1, None));
    }
}
