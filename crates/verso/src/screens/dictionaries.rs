//! Shared dictionary management, reachable from Settings and a retained lookup.

mod actions;
pub(in crate::screens) mod confirm;
use confirm::Confirmation as ConfirmDelete;
mod editor;
mod layout;
mod screen;
mod state;

use crate::gfx::{Icon, TextRenderer};
use crate::screens::{dictionary::pagination::Navigation, settings::shell};
use crate::ui::widgets::{IconButton, Toggle};
use layout::{wants_russian_forms, word_forms_details};

use crate::{
    dictionary::{
        Dictionary, Source, WordFormsSource, WordFormsStatus,
        languages::{all_languages, language_name},
        sets::{DEFAULT, Edit, Preferences, Set},
        worker::Worker,
    },
    geom::Rect,
    gfx::HAlign,
    platform::{TextInput, Waker},
    screens::{
        Action, EventCx, Screen,
        books::Details,
        dictionary_folders::DictionaryFolders,
        downloads::ModuleSheet,
        get_dictionaries::{GetDictionaries, credits},
        update::UpdateScreen,
    },
    store::Store,
    ui::{
        gesture::Gesture,
        theme::{INK2, Theme},
        widget::DrawCx,
        widgets::{Button, ButtonKind, Keyboard, KeyboardLayout, List, ListEvent, Pager, Row, TextField},
    },
    update::file_size,
};
use verso_update::check::Module;

/// The module with Russian word forms.
const RUSSIAN_FORMS: &str = "wordforms-ru";

#[derive(Clone, Debug, PartialEq, Eq)]
enum View {
    Sets,
    Installed,
    Set(String),
    Languages(String),
    Dictionary(String, String),
    /// Word-form languages (built-in, pack, Hunspell).
    WordForms,
}
/// One row in `View::Sets`.
#[derive(Clone, Copy)]
enum SetsRow {
    Heading(&'static str),
    Set(usize),
    New,
    Installed,
    Folders,
    Get,
    Rescan,
}
enum Field {
    New,
    Rename(String),
    Languages(String),
}
struct Entry {
    index: usize,
    rect: Rect,
    details: Button,
    toggle: Toggle,
    up: IconButton,
    down: IconButton,
}

struct Editor {
    field: Field,
    input: TextField,
    keyboard: Keyboard,
    cancel: Button,
    save: Button,
    hint: Rect,
}

/// One row of a set: a discovered dictionary, or saved preferences for one
/// that is not on disk now. Only a found dictionary has a path or source.
#[derive(Clone)]
enum Item {
    Found(Dictionary),
    Missing { id: String, disabled: bool },
}
impl Item {
    fn id(&self) -> &str {
        match self {
            Item::Found(d) => &d.id,
            Item::Missing { id, .. } => id,
        }
    }
    fn disabled(&self) -> bool {
        match self {
            Item::Found(d) => d.disabled,
            Item::Missing { disabled, .. } => *disabled,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resume {
    view: View,
    first: usize,
    root_entry: bool,
    inventory_detail: bool,
}
pub struct Dictionaries {
    store: Store,
    waker: Waker,
    worker: Worker,
    screen: Rect,
    top: shell::Header,
    view: View,
    sets: Vec<Set>,
    /// The viewed set's rows in set order.
    dictionaries: Vec<Item>,
    unprepared: Vec<String>,
    sources: Vec<Source>,
    warnings: Vec<String>,
    /// Word-form languages, shown in `View::WordForms`.
    word_forms: Vec<WordFormsStatus>,
    /// The Russian word-forms pack, when it isn't installed, a set covers
    /// Russian and Downloads can install it: its row offers the download.
    offer: Option<Module>,
    /// Asks before installing `offer`.
    install: Option<ModuleSheet>,
    request: u64,
    pending: bool,
    returning: bool,
    list: List,
    list_rect: Rect,
    pager: Pager,
    toolbar: Vec<Button>,
    rescan: Button,
    folders: Button,
    note: Rect,
    details: Option<Details>,
    editor: Option<Editor>,
    /// Asks before deleting this set.
    confirm: Option<ConfirmDelete<Edit>>,
    navigation: Navigation,
    entries: Vec<Entry>,
    awaiting_editor: bool,
    root_entry: bool,
    inventory_detail: bool,
    fit_error: bool,
    restore_first: Option<usize>,
    follow_dictionary: Option<String>,
}

#[cfg(test)]
mod tests;
