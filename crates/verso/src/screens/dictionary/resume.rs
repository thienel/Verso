//! In-memory lookup restoration for orientation/interface rebuilds. No history
//! is persisted. Pending workers are invalidated by dropping the old Reader;
//! finished replies and logical content positions belong to the restored visit.
use super::*;
#[derive(Clone, PartialEq, Eq)]
pub struct Resume {
    query: String,
    context: Option<ContextWindow>,
    original: bool,
    expanded: bool,
    folded: bool,
    tab: Tab,
    pages: [usize; 3],
    history: Vec<Visit>,
    online: Replies,
    selected: Option<String>,
    source: Option<&'static str>,
    target: Option<&'static str>,
    edition: Edition,
    provider: Provider,
    picker: Option<(bool, usize)>,
    chooser: Option<(Choosing, usize)>,
    editor: Option<crate::ui::widgets::text_field::EditState>,
    origin: Option<(usize, usize)>,
}
impl std::fmt::Debug for Resume {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LookupResume")
            .field("tab", &self.tab)
            .field("depth", &self.history.len())
            .field("editing", &self.editor.is_some())
            .finish_non_exhaustive()
    }
}
impl Lookup {
    pub(in crate::screens) fn notice_context(&self) -> u64 {
        crate::ui::widgets::toast::context((
            (&self.query, self.navigation.notice_context()),
            self.pager.page,
            self.pager.pages,
            self.chooser.as_ref().map(|(choice, _)| std::mem::discriminant(choice)),
        ))
    }

    pub fn resume(&self) -> Resume {
        let tab = self.tabs.current();
        let mut pages = self.tab_pages;
        pages[tab.index()] = self.pager.page;
        Resume {
            query: self.query.clone(),
            context: self.context.clone(),
            original: self.original,
            expanded: self.expanded,
            folded: self.folded,
            tab,
            pages,
            history: self.history.clone(),
            online: self.tabs.snapshot(),
            selected: self.selected.clone(),
            source: self.tabs.languages().source,
            target: self.tabs.languages().target,
            edition: self.tabs.languages().wikipedia,
            provider: self.tabs.languages().provider,
            picker: self.picker.as_ref().map(|p| (p.sets, p.list.first_index())),
            chooser: self.chooser.as_ref().map(|(kind, c)| (kind.clone(), c.page())),
            editor: self.keyboard.visible.then(|| self.field.state()),
            origin: self.content_origin(),
        }
    }
    pub fn restore(
        r: Resume,
        worker: Rc<Worker>,
        base: &Theme,
        screen: Rect,
        selection: crate::dictionary::sets::Selection,
        mut tabs: Tabs,
    ) -> Self {
        tabs.restore_choices(r.source, r.target, r.edition, r.provider);
        tabs.restore(r.tab, r.online);
        let mut l = Self::in_context(&r.query, r.context, worker, base, screen, None, selection, tabs);
        l.original = r.original;
        l.expanded = r.expanded;
        l.folded = r.folded;
        l.history = r.history;
        l.tab_pages = r.pages;
        l.restore_page = Some(r.pages[r.tab.index()]);
        l.restore_origin = r.origin;
        if l.asked
            && let Some(id) = r.selected
        {
            l.worker.open(&id);
            l.selected = Some(id);
        }
        if let Some((sets, page)) = r.picker {
            let mut p = DictionaryPicker::new();
            p.sets = sets;
            p.restore_first(page);
            l.picker = Some(p);
        }
        if let Some((kind, page)) = r.chooser {
            match &kind {
                Choosing::Edition(_) => l.choose_edition(),
                Choosing::Source(_) => l.choose_source(),
                Choosing::Target(_) => l.choose_target(),
                Choosing::Provider => l.choose_provider(),
            }
            if let Some((_, c)) = &mut l.chooser {
                c.set_page(page);
            }
        }
        if let Some(editor) = r.editor {
            l.start_editing();
            l.field.restore(&editor);
        }
        l.place(base);
        l
    }
    /// Settings shares the native translation preference owner. Only a changed
    /// translation configuration invalidates its result; dictionary state stays.
    pub fn settings_changed(
        &mut self,
        settings: &crate::store::Settings,
        credentials: crate::store::credentials::TranslationAccess,
        base: &Theme,
    ) {
        self.pagination_swipe = settings.pagination_swipe;
        if self.tabs.saved_provider(credentials.provider(), credentials) {
            for visit in &mut self.history {
                visit.online.forget_translation();
            }
            if self.tabs.current() == Tab::Translate {
                self.reset_online_layout();
                self.tabs.ask(&self.query);
            }
        }
        // Reflow by logical origin only when placement actually changes.
        if self.fixed != settings.dictionary_at_bottom {
            self.fixed = settings.dictionary_at_bottom;
            self.place(base);
        }
    }

    pub fn placement_changed(&mut self, fixed: bool, obstacles: Vec<Rect>, base: &Theme) {
        self.fixed = fixed;
        self.obstacles = obstacles;
        self.place(base);
    }
    pub(super) fn content_origin(&self) -> Option<(usize, usize)> {
        let pages = self.pages.as_ref()?;
        let part = pages.pages().get(self.pager.page)?.paragraphs.first()?;
        let piece = &pages.paragraphs()[part.paragraph];
        let line = piece.lines.get(part.lines.start)?;
        Some((piece.block, piece.source_bytes.start + line.bytes.start))
    }
    pub(super) fn origin_page(pages: &StyledPagination, origin: (usize, usize)) -> Option<usize> {
        pages.pages().iter().position(|page| {
            page.paragraphs.iter().any(|part| {
                let piece = &pages.paragraphs()[part.paragraph];
                let first = piece.source_bytes.start + piece.lines[part.lines.start].bytes.start;
                let last = piece.source_bytes.start + piece.lines[part.lines.end - 1].bytes.end;
                piece.block == origin.0 && first <= origin.1 && origin.1 <= last
            })
        })
    }
}
