//! Shared Home/Book Details display values, borrowed from source metadata.
//! Library captions, search and sorting keep the original title. Reading
//! status remains owned by BookState and groups::ReadingStatus.
use super::Metadata;
use crate::store::{BookState, ProgressStyle, Settings};

#[cfg_attr(not(test), allow(dead_code))] // I4.6.B Home/Details consumer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Title<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
}

impl Metadata {
    /// Approved 60C/57A–C title presentation; never modifies source fields.
    #[cfg_attr(not(test), allow(dead_code))] // I4.6.B Home/Details consumer
    pub fn current_title(&self) -> Title<'_> {
        let explicit = self.subtitle.trim();
        if !explicit.is_empty() {
            let title = self.title.trim();
            // Match on character boundaries: case folding can change byte length.
            let folded = explicit.to_lowercase();
            let mut suffix_bytes = 0;
            for (i, c) in title.char_indices().rev() {
                suffix_bytes += c.to_lowercase().map(char::len_utf8).sum::<usize>();
                if suffix_bytes > folded.len() {
                    break;
                }
                if suffix_bytes == folded.len() && title[i..].to_lowercase() == folded {
                    let prefix = title[..i].trim_end();
                    if prefix.ends_with([':', '—', '–', '-']) {
                        return Title { title: prefix, subtitle: Some(explicit) };
                    }
                }
            }
            return Title { title: &self.title, subtitle: Some(explicit) };
        }
        if let Some((main, tail)) = self.title.split_once(':')
            && !main.trim().is_empty()
            && !tail.trim().is_empty()
        {
            return Title { title: self.title[..main.len() + 1].trim(), subtitle: Some(tail.trim()) };
        }
        Title { title: &self.title, subtitle: None }
    }
}

/// The bars' settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgressLook {
    pub style: ProgressStyle,
    pub by_length: bool,
}

impl ProgressLook {
    pub fn of(s: &Settings) -> Self {
        Self { style: s.library_progress_style, by_length: s.library_progress_by_length }
    }
}

/// How much of a bar is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressFill {
    /// In 1/10000ths; 0 for an unopened book's track.
    Read(u32),
    /// Finished and not being re-read: the whole bar.
    Done,
}

impl ProgressFill {
    /// None draws no bar: an unopened book shows its track only by length,
    /// where it tells how long the book is.
    pub fn of(state: Option<&BookState>, look: ProgressLook) -> Option<Self> {
        match state {
            Some(s) if s.done() => Some(Self::Done),
            Some(s) if !s.position.0.is_empty() => Some(Self::Read(s.progress.min(10000))),
            _ => look.by_length.then_some(Self::Read(0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_titles_preserve_metadata_and_prefer_explicit_subtitles() {
        for (title, subtitle, main, tail) in [
            ("Exercised: Why: Science", "", "Exercised:", Some("Why: Science")),
            ("Dune", "   ", "Dune", None),
            (": Empty", "", ": Empty", None),
            ("Title: ", "", "Title: ", None),
            ("Title — SUBTITLE", "Subtitle", "Title —", Some("Subtitle")),
            ("Title: tail", "Other", "Title: tail", Some("Other")),
            ("Title - 世界", "世界", "Title -", Some("世界")),
            ("Title: École", "école", "Title:", Some("école")),
        ] {
            let m = Metadata { title: title.into(), subtitle: subtitle.into(), ..Default::default() };
            assert_eq!(m.current_title(), Title { title: main, subtitle: tail });
            assert_eq!((&*m.title, &*m.subtitle), (title, subtitle));
        }
    }
}
