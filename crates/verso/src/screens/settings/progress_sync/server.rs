//! Settings → Reading → Progress sync → Server: the preset, the address,
//! username and a blank obscured password draft, explicit atomic profile Save
//! and the native plain-HTTP warning. The password is
//! never stored: kosync takes its MD5 as the key, so only that is saved.
//! Save never starts transport or historical upload; online verification stays gated.
use crate::geom::Rect;
use crate::platform::TextInput;
use crate::screens::{Action, EventCx};
use crate::store::Settings;
use crate::sync::kosync::is_plain_http;
use crate::sync::{Preset, parse_address};
use crate::ui::gesture::Gesture;
use crate::ui::theme::Theme;
use crate::ui::widget::DrawCx;
use crate::ui::widgets::{ButtonKind, TextField};

use super::super::input_panel::{InputPanel, PanelEvent};
use super::super::model::{Page, Row, RowEvent, RowId, Section};
use super::super::{Env, PageId};
use super::{PRESET_NAMES, PRESETS, UNAVAILABLE_REASON, index, preset_name};
use crate::store::credentials::{KeyChange, SyncProfileEdit};
use std::sync::mpsc::{self, Receiver};

/// Under an `http://` address.
pub(in crate::screens::settings) const HTTP_WARNING: &str =
    "This server isn’t encrypted: your login and positions can be read on the network.";

/// KOReader's server has no address to type: what to do instead.
const KOREADER_NOTE: &str = "KOReader’s public server. Create the account in KOReader first.";

/// The Server row's value: the server's name, and whether its login is
/// still missing.
pub(in crate::screens::settings) fn server_summary(s: &Settings) -> String {
    let sync = &s.progress_sync;
    match sync.has_login() {
        true => preset_name(sync).into(),
        false => format!("{} · login not set", preset_name(sync)),
    }
}

/// `rect` split in two side by side, with a gap.
pub(super) fn halves(rect: Rect, t: &Theme) -> (Rect, Rect) {
    let w = (rect.w - t.mm(3.0)) / 2;
    (Rect::new(rect.x, rect.y, w, rect.h), Rect::new(rect.right() - w, rect.y, w, rect.h))
}

/// A login field the panel is typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Field {
    Address,
    Username,
    Password,
}

pub(in crate::screens::settings) struct SyncServerPage {
    env: Env,
    draft: crate::store::credentials::SyncProfileState,
    revision: u64,
    password: Option<String>,
    pending: Option<Receiver<Result<u64, String>>>,
    screen: Rect,
    /// The field being typed, with its panel open (built only then).
    pub(super) editing: Option<(Field, InputPanel)>,
    /// The login row: each field opens its panel.
    username_field: TextField,
    password_field: TextField,
}

impl SyncServerPage {
    pub(in crate::screens::settings) fn new(screen: Rect, env: Env) -> Self {
        let draft = env.store.sync_profile_state();
        let revision = draft.revision;
        Self {
            env,
            draft,
            revision,
            password: None,
            pending: None,
            screen,
            editing: None,
            username_field: TextField::new("Username"),
            password_field: TextField::new("Password"),
        }
    }

    /// The login fields side by side: the saved username, and dots for a
    /// saved password (only its MD5 is kept, so there is nothing to show).
    fn show_login(&mut self, rect: Rect, t: &Theme) {
        let sync = &self.draft;
        let (left, right) = halves(rect, t);
        if self.username_field.value() != sync.username {
            self.username_field.edit(&TextInput::Clear);
            self.username_field.edit(&TextInput::Insert(sync.username.clone()));
        }
        self.password_field.placeholder = if self.password.is_some() {
            "Entered"
        } else if !sync.has_password {
            "Password"
        } else {
            "Saved"
        };
        self.username_field.place(left);
        self.password_field.place(right);
    }

    /// Opens `field`'s panel with its saved value; the password's starts empty.
    fn edit(&mut self, field: Field, t: &Theme) {
        let s = self.env.store.settings();
        let sync = &self.draft;
        let (heading, placeholder, value, limit) = match field {
            Field::Address => ("Server address", "https://…", sync.address.clone(), 512),
            Field::Username => ("Username", "Username", sync.username.clone(), 256),
            Field::Password => ("Password", "Password", String::new(), 256),
        };
        let mut panel = InputPanel::new(t, self.screen, &s.keyboard_layouts, heading, placeholder);
        if field == Field::Password {
            panel = panel.sensitive();
        }
        panel.open(t, &value, limit);
        self.editing = Some((field, panel));
    }

    fn close(&mut self) {
        self.editing = None;
    }

    /// Saves what was typed; a value that can't be one stays with a toast
    /// saying why.
    fn save_field(&mut self, cx: &mut EventCx) {
        let Some((field, panel)) = &self.editing else { return };
        let (field, typed) = (*field, panel.field.value().to_owned());
        match field {
            Field::Address => match parse_address(&typed) {
                Ok(address) => self.draft.address = address,
                Err(why) => return cx.toast(why, None),
            },
            Field::Username => {
                let username = typed.trim().to_owned();
                if username.chars().any(char::is_control) {
                    return cx.toast("Invalid username", None);
                }
                self.draft.username = username;
            }
            Field::Password if typed.is_empty() => return cx.toast("Enter a password", None),
            Field::Password => self.password = Some(typed),
        }
        self.close();
    }

    fn save_profile(&mut self, cx: &mut EventCx) {
        if self.pending.is_some() {
            return;
        }
        let edit = SyncProfileEdit {
            preset: self.draft.preset,
            address: self.draft.address.clone(),
            username: self.draft.username.clone(),
            password: self.password.clone().map_or(KeyChange::Keep, KeyChange::Replace),
        };
        let store = self.env.store.clone();
        let revision = self.revision;
        let waker = self.env.waker.clone();
        let (tx, rx) = mpsc::channel();
        if std::thread::Builder::new()
            .name("sync-profile-preferences".into())
            .spawn(move || {
                let result = store.save_sync_profile(revision, edit).map_err(|error| error.to_string());
                let _ = tx.send(result);
                waker.wake();
            })
            .is_err()
        {
            return cx.toast("Couldn't start saving the profile", None);
        }
        self.pending = Some(rx);
    }

    fn apply_input(&mut self, input: &TextInput, cx: &mut EventCx) {
        if matches!(input, TextInput::Submit) {
            self.save_field(cx);
        } else if let Some((_, panel)) = &mut self.editing {
            panel.field.edit(input);
        }
    }
}

impl Page for SyncServerPage {
    fn id(&self) -> PageId {
        PageId::SyncServer
    }

    fn sections(&self) -> Vec<Section> {
        let sync = &self.draft;
        let preset = index(&PRESETS, &sync.preset);
        let mut preset_row = Row::picker("preset", "Server", PRESET_NAMES.to_vec(), Some(preset))
            .search("Sync server")
            .keywords(&["bookorbit", "koreader", "kosync"]);
        if sync.preset == Preset::Koreader {
            preset_row = preset_row.note(KOREADER_NOTE);
        }
        let mut rows = vec![preset_row];
        if sync.preset != Preset::Koreader {
            let unset = |value: &str| if value.is_empty() { "Not set".to_owned() } else { value.to_owned() };
            rows.push(
                Row::link("address", "Address")
                    .value(unset(&sync.address))
                    .search("Sync server address")
                    .keywords(&["server", "url"]),
            );
            if is_plain_http(sync.address.trim()) {
                rows.push(Row::text("http_warning", HTTP_WARNING));
            }
        }
        if sync.address_needs_recovery {
            rows.push(Row::text("recovery", "Saved address needs recovery. Enter the server and a new password; the original profile is kept until Save."));
        }
        rows.push(Row::custom("login", "Username and password").keywords(&["login", "account", "user name"]));
        rows.push(
            Row::button(
                "save_profile",
                if self.pending.is_some() { "Saving profile…" } else { "Save" },
                ButtonKind::Primary,
            )
            .enabled(self.pending.is_none()),
        );
        rows.push(Row::text("profile_note", "Save stores the complete profile without testing or syncing. A changed server or account requires a new password."));
        rows.push(Row::text("transport_note", UNAVAILABLE_REASON));
        // Two sections, so the login and Save start the second column
        // on a screen held sideways.
        let login = rows.split_off(rows.len() - 4);
        vec![Section::new(rows), Section::new(login)]
    }

    fn custom_height(&self, id: RowId, _w: i32, t: &Theme, _text: &mut crate::gfx::TextRenderer) -> i32 {
        if id == "login" { t.target } else { t.button_h }
    }

    fn draw_custom(&mut self, id: RowId, rect: Rect, cx: &mut DrawCx) {
        if id == "login" {
            self.show_login(rect, cx.theme);
            self.username_field.draw(cx);
            self.password_field.draw(cx);
        }
    }

    fn custom_gesture(&mut self, id: RowId, rect: Rect, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        if id == "login" {
            self.show_login(rect, cx.theme);
            if self.username_field.on_gesture(g) {
                self.edit(Field::Username, cx.theme);
            } else if self.password_field.on_gesture(g) {
                self.edit(Field::Password, cx.theme);
            }
        }
        Action::None
    }

    fn on_row(&mut self, id: RowId, event: RowEvent, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        match (id, event) {
            ("preset", RowEvent::Choose(i)) if i < PRESETS.len() && self.pending.is_none() => {
                self.draft.preset = PRESETS[i];
            }
            ("save_profile", RowEvent::Tap) => self.save_profile(cx),
            ("address", RowEvent::Tap) => self.edit(Field::Address, cx.theme),
            _ => {}
        }
        Action::None
    }

    fn has_overlay(&self) -> bool {
        self.editing.is_some()
    }

    fn draw_overlay(&mut self, cx: &mut DrawCx) {
        if let Some((_, panel)) = &mut self.editing {
            panel.draw(cx);
        }
    }

    fn overlay_gesture(&mut self, g: &Gesture, cx: &mut EventCx) -> Action {
        if self.pending.is_some() {
            return Action::None;
        }
        let Some((_, panel)) = &mut self.editing else { return Action::None };
        match panel.on_gesture(g, cx.theme) {
            Some(PanelEvent::Input(input)) => self.apply_input(&input, cx),
            Some(PanelEvent::Cancel) => self.close(),
            Some(PanelEvent::Save) => self.save_field(cx),
            None => {}
        }
        Action::None
    }

    fn on_text_input(&mut self, input: &TextInput, cx: &mut EventCx) -> bool {
        if self.editing.is_none() {
            return false;
        }
        cx.redraw();
        self.apply_input(input, cx);
        true
    }

    /// Takes the acknowledged profile transaction.
    fn on_background(&mut self, cx: &mut EventCx) {
        if let Some(pending) = &self.pending {
            let answer = match pending.try_recv() {
                Ok(answer) => answer,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("Profile writer stopped before acknowledgement".into()),
            };
            self.pending = None;
            match answer {
                Ok(revision) if revision == self.env.store.settings_saves() => {
                    self.draft = self.env.store.sync_profile_state();
                    self.revision = self.draft.revision;
                    self.password = None;
                    cx.toast("Profile saved. Stored, not verified.", None);
                }
                Ok(_) => cx.toast("Profile changed again. Reopen the editor before saving.", None),
                Err(error) => cx.toast(error, None),
            }
            cx.redraw();
        }
    }

    fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// As on the Progress sync page: an answer arriving during a rebuild
    /// would go unshown.
    fn can_leave(&self) -> bool {
        self.pending.is_none()
    }

    fn on_sleep(&mut self) {
        self.close();
        self.password = None;
    }

    fn can_auto_turn(&self) -> bool {
        self.pending.is_none() && self.editing.is_none()
    }
}
