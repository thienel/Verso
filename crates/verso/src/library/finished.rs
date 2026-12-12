//! Finished V2 deterministic selection. Uses Library's explicit grouping keys,
//! actual native statuses and natural titles; never Home visibility or inferred
//! series positions. The worker feeds verified books incrementally, retaining
//! only two cards and independent eligible collection triggers.
use super::{Book, groups, sort::Natural};
use crate::store::BookState;

/// Finished only displays explicitly supplied positive integer indices.
pub fn index(book: &Book) -> Option<u64> {
    let raw = book.metadata.series_index.trim();
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) || !fraction.bytes().all(|b| b == b'0') {
        return None;
    }
    let number = whole.parse::<u64>().ok()?;
    (number > 0).then_some(number)
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub books: Vec<Book>,
    pub series: Option<String>,
    pub author: Option<String>,
    pub all_finished: bool,
    pub incomplete: bool,
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Rank(u8, Option<u64>, Natural, String);

pub(super) struct Selector {
    current: Book,
    series: Option<String>,
    authors: Vec<String>,
    author_match: Option<usize>,
    ranked: Vec<(Rank, Book)>,
    pub result: Selection,
}
impl Selector {
    pub fn unverified(current: Book) -> Self {
        Self {
            current,
            series: None,
            authors: Vec::new(),
            author_match: None,
            ranked: Vec::new(),
            result: Selection::default(),
        }
    }
    pub fn new(current: Book) -> Self {
        let series = groups::explicit_series_key(&current);
        let authors = groups::creators(&current).into_iter().map(|(n, _)| groups::author_key(n)).collect();
        Self { current, series, authors, author_match: None, ranked: Vec::new(), result: Selection::default() }
    }
    pub fn visit(&mut self, book: &Book, state: &BookState) {
        if book.id == self.current.id || state.done() || state.did_not_finish {
            return;
        }
        let same_series = self.series.is_some() && groups::explicit_series_key(book) == self.series;
        if same_series {
            self.result.series = self.series.clone();
        }
        let creators: Vec<_> = groups::creators(book).into_iter().map(|(n, _)| groups::author_key(n)).collect();
        let author = self.authors.iter().position(|key| creators.contains(key));
        if let Some(i) = author {
            let first = self.author_match.map_or(i, |old| old.min(i));
            self.author_match = Some(first);
            self.result.author = Some(self.authors[first].clone());
        }
        let number = index(book);
        let series_priority = same_series && index(&self.current).is_none_or(|n| number.is_none_or(|v| v > n));
        let source = if series_priority {
            0
        } else if author.is_some() {
            1
        } else if book.path.parent() == self.current.path.parent() {
            2
        } else {
            3
        };
        // Missing indices follow known forward indices, in natural title order.
        let rank = Rank(
            source,
            if source == 0 { Some(number.unwrap_or(u64::MAX)) } else { None },
            Natural::new(super::sort::sort_title(&book.metadata)),
            book.id.clone(),
        );
        if let Some(i) = self.ranked.iter().position(|(_, b)| b.id == book.id) {
            if self.ranked[i].0 <= rank {
                return;
            }
            self.ranked.remove(i);
        }
        self.ranked.push((rank, book.clone()));
        self.ranked.sort_by(|a, b| a.0.cmp(&b.0));
        self.ranked.truncate(2);
    }
    pub fn finish(mut self) -> Selection {
        self.result.books = self.ranked.into_iter().map(|(_, b)| b).collect();
        self.result
    }
}

#[cfg(test)]
pub(crate) fn sample_book(id: &str) -> Book {
    Book {
        id: id.into(),
        path: format!("/books/{id}.epub").into(),
        legacy_id: String::new(),
        annotation_id: String::new(),
        fingerprint: String::new(),
        fingerprint_attempted: false,
        stamp: Default::default(),
        metadata: super::Metadata { title: id.into(), ..Default::default() },
        cover: super::Cover::Pending,
        error: None,
        available: true,
        metadata_pending: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Creator;
    fn book(id: &str, title: &str, series: &str, index: &str, authors: &[&str], folder: &str) -> Book {
        let mut b = sample_book(id);
        b.path = format!("/{folder}/{id}.epub").into();
        b.metadata.title = title.into();
        b.metadata.series = series.into();
        b.metadata.series_index = index.into();
        b.metadata.creators = authors.iter().map(|n| Creator { name: n.to_string(), sort: String::new() }).collect();
        b
    }
    fn select(current: &Book, books: &[(Book, BookState)]) -> Selection {
        let mut s = Selector::new(current.clone());
        for (b, state) in books {
            s.visit(b, state);
        }
        s.finish()
    }
    fn ids(s: &Selection) -> Vec<&str> {
        s.books.iter().map(|b| b.id.as_str()).collect()
    }
    #[test]
    fn series_forward_priority_missing_indices_and_no_forced_diversity() {
        let current = book("current", "Book 2", " Saga ", "2", &["Ann"], "here");
        let books = vec![
            book("earlier", "A", "saga", "1", &[], "other"),
            book("later10", "Z", "SAGA", "10", &[], "other"),
            book("missing", "A", "saga", "", &[], "other"),
            book("later3", "Z", "saga", "3", &[], "other"),
            book("author", "A", "", "", &["Ann"], "here"),
        ];
        let mut states: Vec<_> = books.into_iter().map(|b| (b, BookState::default())).collect();
        assert_eq!(ids(&select(&current, &states)), ["later3", "later10"]);
        states.reverse();
        assert_eq!(ids(&select(&current, &states)), ["later3", "later10"], "input order cannot rank books");
        states.retain(|(b, _)| !b.id.starts_with("later"));
        assert_eq!(ids(&select(&current, &states)), ["missing", "author"]);
        states.retain(|(b, _)| b.id == "earlier");
        assert_eq!(ids(&select(&current, &states)), ["earlier"], "earlier books may enter through Library fallback");
        let mut current = current;
        for invalid in ["", "-1", "0", "III", "1.5", "1.0000001", "1e2"] {
            current.metadata.series_index = invalid.into();
            assert_eq!(index(&current), None);
            assert_eq!(ids(&select(&current, &states)), ["earlier"]);
        }
    }
    #[test]
    fn fallback_natural_titles_identity_dedup_and_multiauthor_shortcut_are_independent() {
        let current = book("current", "Completed", "saga", "1", &["First", "Second"], "here");
        let specs = [
            book("series2", "Z", "saga", "2", &[], "other"),
            book("series3", "Z", "saga", "3", &[], "other"),
            book("second", "Book 2", "", "", &["Second", "Third"], "other"),
            book("first", "Book 10", "", "", &["First"], "other"),
            book("folder", "A", "", "", &[], "here"),
            book("library", "A", "", "", &[], "far"),
        ];
        let mut states: Vec<_> = specs.into_iter().map(|b| (b, BookState::default())).collect();
        let s = select(&current, &states);
        assert_eq!(ids(&s), ["series2", "series3"]);
        assert_eq!(s.author.as_deref(), Some("first"), "first eligible creator need not appear on either card");
        states.retain(|(b, _)| !b.id.starts_with("series"));
        assert_eq!(
            ids(&select(&current, &states)),
            ["second", "first"],
            "author fallback uses natural title order across real creators"
        );
        states.retain(|(b, _)| b.id != "first" && b.id != "second");
        assert_eq!(ids(&select(&current, &states)), ["folder", "library"]);
        let mut duplicate = states[0].0.clone();
        duplicate.metadata.title = "Duplicate".into();
        states.push((duplicate.clone(), BookState::default()));
        duplicate.id = "another-identity".into();
        states.push((duplicate, BookState::default()));
        let s = select(&current, &states);
        assert_eq!(
            ids(&s),
            ["folder", "another-identity"],
            "duplicate title is a distinct book; repeated identity occupies one slot"
        );
    }
    #[test]
    fn native_status_mapping_hidden_books_and_zero_one_two() {
        let current = sample_book("current");
        let mut other = sample_book("other");
        let mut s = Selector::new(current.clone());
        s.visit(&current, &BookState::default());
        assert!(s.finish().books.is_empty());
        for (finished, rereading, dnf, expected) in [
            (false, false, false, 1),
            (true, false, false, 0),
            (true, true, false, 1),
            (false, false, true, 0),
            (true, true, true, 0),
        ] {
            let state = BookState {
                finished,
                rereading,
                did_not_finish: dnf,
                hidden_from_continue: true,
                ..Default::default()
            };
            assert_eq!(select(&current, &[(other.clone(), state)]).books.len(), expected);
        }
        other.metadata.title = "Same title".into();
        let mut twin = other.clone();
        twin.id = "twin".into();
        assert_eq!(select(&current, &[(other, BookState::default()), (twin, BookState::default())]).books.len(), 2);
    }
}
