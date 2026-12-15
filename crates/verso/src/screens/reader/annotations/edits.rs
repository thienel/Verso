//! Adding, changing and removing entries.

use super::*;

impl State {
    /// A revised failed note is still one exact editor target. Keep the failed
    /// snapshot intact if the replacement cannot be admitted, and keep the
    /// error until the replacement's actual save acknowledgement.
    pub fn save_note(&mut self, target: NoteTarget, note: Option<String>) -> Result<bool, &'static str> {
        let failure = self.save_error.clone();
        let snapshot =
            failure.as_ref().map(|_| (self.collection.clone(), self.before_edit.clone(), self.resolved.clone()));
        self.revise_failed();
        let result = match target {
            NoteTarget::New(mut a) => {
                a.note = note;
                self.add(*a).map(|()| true)
            }
            NoteTarget::Existing(i) => self.set_note(i, note),
        };
        if result.is_err()
            && let Some((collection, before, resolved)) = snapshot
        {
            self.collection = collection;
            self.before_edit = before;
            self.resolved = resolved;
        }
        if failure.is_some() {
            self.save_error = failure;
            if matches!(result, Ok(false)) {
                self.save();
                return Ok(true);
            }
        }
        result
    }

    /// True when a new highlight or note can be saved now.
    pub fn can_save(&self) -> bool {
        self.ready && !self.pending && self.save_error.is_none()
    }
    /// Adds a highlight (with any note) and starts saving it; the caller
    /// starts a fresh resolution. Nothing changes when saving can't start.
    pub fn add(&mut self, annotation: Annotation) -> Result<(), &'static str> {
        if !self.can_save() {
            return Err(NOT_READY);
        }
        if self
            .collection
            .records
            .iter()
            .any(|a| a.kind == Kind::Highlight && annotation.kind == Kind::Highlight && a.range == annotation.range)
        {
            return Ok(());
        }
        self.begin_edit();
        self.collection.add(annotation);
        self.save();
        Ok(())
    }
    /// Gives entry `index` a new note (`None` deletes it, keeping the
    /// highlight) and starts saving. The edit is a new record in the same
    /// place, so the current resolution stays valid. Ok(false): unchanged.
    pub fn set_note(&mut self, index: usize, note: Option<String>) -> Result<bool, &'static str> {
        if !self.can_save() {
            return Err(NOT_READY);
        }
        let Some(old) = self.collection.records.get(index) else { return Err("This highlight is no longer here.") };
        if old.note == note {
            return Ok(false);
        }
        let (id, new) = (old.id.clone(), old.with_note(note));
        self.begin_edit();
        self.collection.replace(&id, new);
        self.save();
        Ok(true)
    }
    /// Gives highlight `index` a new style and colour and starts saving. The
    /// edit is a new record in the same place (like `set_note`), but it
    /// changes what pages paint, so a fresh resolution starts and the book
    /// thread renders the highlight's pages again. Ok(false): unchanged.
    #[cfg(test)]
    pub(super) fn set_style_with(
        &mut self,
        index: usize,
        style: Style,
        color: Color,
        generation: u64,
        send: &mut dyn FnMut(Command),
    ) -> Result<bool, &'static str> {
        if !self.can_save() {
            return Err(NOT_READY);
        }
        let Some(old) = self.collection.records.get(index).filter(|a| a.kind == Kind::Highlight) else {
            return Err("This highlight is no longer here.");
        };
        if (old.style, old.color) == (style, color) {
            return Ok(false);
        }
        let (id, new) = (old.id.clone(), old.with_style(style, color));
        self.begin_edit();
        self.collection.replace(&id, new);
        self.save();
        // The picked button is the confirmation; failures still show.
        self.quiet = true;
        self.resolve_with(generation, send);
        Ok(true)
    }
    /// Removes saved entry `index` and starts saving. A page bookmark leaves
    /// the resolution as it is (nothing painted changes, so no page is
    /// rendered again); a highlight, or any entry while a resolution runs,
    /// starts a fresh one.
    pub fn remove(&mut self, index: usize, generation: u64, worker: &Worker) -> bool {
        self.remove_with(index, generation, &mut |c| worker.send(c))
    }
    pub(super) fn remove_with(&mut self, index: usize, generation: u64, send: &mut dyn FnMut(Command)) -> bool {
        if !self.can_save() {
            return false;
        }
        let Some(a) = self.collection.records.get(index) else { return false };
        let bookmark = a.kind == Kind::Bookmark;
        let id = a.id.clone();
        self.begin_edit();
        if bookmark && !self.resolving && self.resolved.len() == self.collection.records.len() {
            self.remove_resolved(&[index]);
            self.save();
        } else {
            self.collection.remove(&id);
            self.save();
            let _ = (generation, send);
        }
        true
    }
}
