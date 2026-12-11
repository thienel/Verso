//! Opt-in collection-body swipes. Hosts route modal/keyboard/bar/control input
//! first and cancel this latch when a child takes over. Navigation is an intent:
//! bounds, tickets, content replacement and presentation remain with the host.
use super::collection::Navigation;
use crate::{
    geom::Rect,
    store::PaginationSwipe,
    ui::gesture::{Direction, Gesture},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    pub key: u64,
    pub revision: u64,
    pub body: Rect,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Previous,
    Next,
}
impl From<Step> for Navigation {
    fn from(step: Step) -> Self {
        match step {
            Step::Previous => Self::Previous,
            Step::Next => Self::Next,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    Consumed,
    Navigate(Step),
}
#[derive(Default)]
pub struct PaginationGesture {
    contact: Option<(Owner, PaginationSwipe, bool)>,
}
impl PaginationGesture {
    pub fn cancel(&mut self) {
        self.contact = None;
    }
    pub fn on_gesture(&mut self, g: &Gesture, owner: Owner, mode: PaginationSwipe) -> Outcome {
        if let Gesture::Down(p) = g {
            self.contact = owner.body.contains(*p).then_some((owner, mode, true));
            return Outcome::Ignored;
        }
        let Some((start, mode, eligible)) = self.contact else { return Outcome::Ignored };
        if let Gesture::LongPress(_) = g {
            self.contact = Some((start, mode, false));
        }
        if g.ends_touch() {
            self.contact = None;
        }
        if let Gesture::Swipe { dir, .. } = g {
            // Detector has already selected exactly one dominant axis, ties H.
            if start != owner || !eligible {
                return Outcome::Consumed;
            }
            let horizontal = matches!(dir, Direction::Left | Direction::Right);
            let allowed = mode == PaginationSwipe::Both || horizontal == (mode == PaginationSwipe::Horizontal);
            if !allowed {
                return Outcome::Consumed;
            }
            return Outcome::Navigate(match dir {
                Direction::Left | Direction::Up => Step::Next,
                Direction::Right | Direction::Down => Step::Previous,
            });
        }
        Outcome::Ignored
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    #[test]
    fn boundaries_and_long_press_never_escape_to_a_parent() {
        use super::super::collection::{Bounds, Collection};
        let p = Point::new(20, 20);
        let swipe = Gesture::Swipe { dir: Direction::Left, from: p, to: Point::new(-100, 20) };
        for (page, pages) in [(1, 1), (1, 3), (3, 3)] {
            let mut collection = Collection::new(1, 5, Bounds::Known(pages), page);
            let owner = collection.gesture_owner(Rect::new(0, 0, 100, 100));
            let mut s = PaginationGesture::default();
            s.on_gesture(&Gesture::Down(p), owner, PaginationSwipe::Both);
            let Outcome::Navigate(n) = s.on_gesture(&swipe, owner, PaginationSwipe::Both) else {
                panic!("owned navigation")
            };
            if let Some(ticket) = collection.navigate(n.into()) {
                collection.accept(ticket);
            }
            assert_eq!(collection.displayed, (page + 1).min(pages));
            assert_eq!(s.on_gesture(&swipe, owner, PaginationSwipe::Both), Outcome::Ignored);
            s.on_gesture(&Gesture::Down(p), owner, PaginationSwipe::Both);
            s.on_gesture(&Gesture::LongPress(p), owner, PaginationSwipe::Both);
            assert_eq!(s.on_gesture(&swipe, owner, PaginationSwipe::Both), Outcome::Consumed);
            s.on_gesture(&Gesture::Down(p), owner, PaginationSwipe::Both);
            s.cancel();
            assert_eq!(s.on_gesture(&swipe, owner, PaginationSwipe::Both), Outcome::Ignored);
        }
    }
    #[test]
    fn modes_latch_at_down_and_emit_once_without_retargeting() {
        let a = Owner { key: 1, revision: 0, body: Rect::new(0, 0, 100, 100) };
        let p = Point::new(50, 50);
        for mode in [PaginationSwipe::Horizontal, PaginationSwipe::Vertical, PaginationSwipe::Both] {
            for dir in [Direction::Left, Direction::Right, Direction::Up, Direction::Down] {
                let mut s = PaginationGesture::default();
                s.on_gesture(&Gesture::Down(p), a, mode);
                let swipe = Gesture::Swipe { dir, from: p, to: Point::new(200, 200) };
                let allowed = mode == PaginationSwipe::Both
                    || matches!(dir, Direction::Left | Direction::Right) == (mode == PaginationSwipe::Horizontal);
                let expected = if allowed {
                    Outcome::Navigate(if matches!(dir, Direction::Left | Direction::Up) {
                        Step::Next
                    } else {
                        Step::Previous
                    })
                } else {
                    Outcome::Consumed
                };
                assert_eq!(s.on_gesture(&swipe, a, PaginationSwipe::Both), expected);
                assert_eq!(s.on_gesture(&swipe, a, mode), Outcome::Ignored);
                s.on_gesture(&Gesture::Down(p), a, mode);
                assert_eq!(s.on_gesture(&swipe, Owner { key: 2, ..a }, mode), Outcome::Consumed);
                s.on_gesture(&Gesture::Down(p), a, mode);
                assert_eq!(s.on_gesture(&swipe, Owner { revision: 1, ..a }, mode), Outcome::Consumed);
                s.on_gesture(&Gesture::Down(p), a, mode);
                assert_eq!(
                    s.on_gesture(&swipe, Owner { body: Rect::new(0, 0, 99, 100), ..a }, mode),
                    Outcome::Consumed
                );
                s.on_gesture(&Gesture::Down(p), a, mode);
                s.on_gesture(&Gesture::Cancel(p), a, mode);
                assert_eq!(s.on_gesture(&swipe, a, mode), Outcome::Ignored);
                s.on_gesture(&Gesture::Down(Point::new(200, 200)), a, mode);
                assert_eq!(s.on_gesture(&swipe, a, mode), Outcome::Ignored);
            }
        }
    }
}
