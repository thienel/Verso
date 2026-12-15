//! Protected provider/profile access and optimistic atomic transactions on the
//! incumbent Settings writer. Storage is plaintext. Presentation uses presence
//! and tier. SSH and Transfer sessions keep their independent owners.
use super::{Settings, Store, TranslateProvider};
use crate::lock::MutexExt;
use crate::online::translate::{DeepLTier, deepl_tier, parse_deepl_key};
use crate::sync::{Config, Preset, parse_address, password_key};
use anyhow::{Result, ensure};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
static QUARANTINE: Mutex<BTreeMap<PathBuf, Settings>> = Mutex::new(BTreeMap::new());
static GENERATIONS: Mutex<BTreeMap<PathBuf, Arc<AtomicU64>>> = Mutex::new(BTreeMap::new());
pub(super) fn quarantined(store: &Store) -> Option<Settings> {
    QUARANTINE.lock_unpoisoned().get(&store.root()).cloned()
}
pub(super) fn quarantine(store: &Store, before: Settings) {
    QUARANTINE.lock_unpoisoned().insert(store.root().to_owned(), before);
    invalidate(store);
}
pub(super) fn ensure_writable(store: &Store) -> Result<()> {
    ensure!(quarantined(store).is_none(), "Storage outcome is unknown. Restart before editing again.");
    ensure!(!super::atomic::frozen(&store.root()), "Settings are read-only until restart");
    ensure!(!store.live_data_edited(), "Restart before changing credentials");
    Ok(())
}
pub(super) fn same_protected(a: &Settings, b: &Settings) -> bool {
    a.deepl_api_key == b.deepl_api_key
        && a.translate_provider == b.translate_provider
        && a.progress_sync.login() == b.progress_sync.login()
        && a.progress_sync.redirect_origins == b.progress_sync.redirect_origins
}
fn clock(store: &Store) -> Arc<AtomicU64> {
    GENERATIONS.lock_unpoisoned().entry(store.root().to_owned()).or_default().clone()
}
pub(super) fn invalidate(store: &Store) {
    clock(store).fetch_add(1, Ordering::AcqRel);
}
/// One captured authorization generation, with no credential text. Never grants
/// historical-upload consent. Old work cannot acquire a newer profile's secret.
#[derive(Clone, Debug)]
pub struct Authorization {
    clock: Arc<AtomicU64>,
    generation: u64,
    allowed: bool,
}
impl PartialEq for Authorization {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.clock, &other.clock) && self.generation == other.generation && self.allowed == other.allowed
    }
}
impl Eq for Authorization {}
impl Authorization {
    pub fn current(&self) -> bool {
        self.allowed && self.clock.load(Ordering::Acquire) == self.generation
    }
}
#[derive(Clone, Copy, Debug)]
pub struct TranslationState {
    pub provider: TranslateProvider,
    pub tier: Option<DeepLTier>,
    pub revision: u64,
}
#[derive(Clone)]
pub enum KeyChange {
    Keep,
    Replace(String),
    Remove,
}
/// Blank password drafts use Keep only for the same effective identity.
#[derive(Clone)]
pub struct SyncProfileEdit {
    pub preset: Preset,
    pub address: String,
    pub username: String,
    pub password: KeyChange,
}
impl Store {
    pub fn translation_state(&self) -> TranslationState {
        let _guard = self.settings_write.lock_unpoisoned();
        let settings = self.settings();
        TranslationState {
            provider: settings.translate_provider,
            tier: settings.deepl_api_key.as_deref().map(deepl_tier),
            revision: self.settings_saves(),
        }
    }
    pub fn translation_authorization(&self, provider: TranslateProvider, key: &TranslationAccess) -> Authorization {
        let _guard = self.settings_write.lock_unpoisoned();
        let settings = self.settings();
        let clock = clock(self);
        let generation = clock.load(Ordering::Acquire);
        Authorization {
            clock,
            generation,
            allowed: quarantined(self).is_none()
                && key.current()
                && settings.translate_provider == provider
                && (provider == TranslateProvider::Google || settings.deepl_api_key.as_deref() == key.key()),
        }
    }
    pub fn translation_access(&self) -> TranslationAccess {
        let _guard = self.settings_write.lock_unpoisoned();
        let settings = self.settings();
        TranslationAccess {
            provider: settings.translate_provider,
            key: settings.deepl_api_key.as_deref().map(Arc::from),
            authorization: Some(self.credential_authorization()),
        }
    }
    pub(crate) fn cancel_sync_requests(&self) {
        let _guard = self.settings_write.lock_unpoisoned();
        invalidate(self);
    }
    pub(crate) fn fence_sync_navigation(&self, expected: &Authorization, account: &str) -> Option<Authorization> {
        let _guard = self.settings_write.lock_unpoisoned();
        if !expected.current() || self.settings().progress_sync.account_fingerprint() != account {
            return None;
        }
        invalidate(self);
        Some(self.credential_authorization())
    }
    pub fn sync_authorized_snapshot(&self) -> (Config, Authorization, u64) {
        let _guard = self.settings_write.lock_unpoisoned();
        (self.settings().progress_sync, self.credential_authorization(), self.settings_saves())
    }
    pub fn credential_authorization(&self) -> Authorization {
        let clock = clock(self);
        let generation = clock.load(Ordering::Acquire);
        Authorization { clock, generation, allowed: quarantined(self).is_none() }
    }
    pub fn save_translation(&self, revision: u64, provider: Option<TranslateProvider>, key: KeyChange) -> Result<u64> {
        let parsed = match key {
            KeyChange::Keep => None,
            KeyChange::Remove => Some(None),
            KeyChange::Replace(raw) => Some(Some(
                parse_deepl_key(&raw)
                    .map_err(anyhow::Error::msg)?
                    .ok_or_else(|| anyhow::anyhow!("Enter an API key"))?,
            )),
        };
        let mut forced: Vec<&[&str]> = vec![];
        if parsed.is_some() {
            forced.push(&["deepl_api_key"]);
        }
        if provider.is_some() {
            forced.push(&["translate_provider"]);
        }
        self.credential_transaction(revision, &forced, |after| {
            if let Some(key) = parsed {
                after.deepl_api_key = key;
            }
            if let Some(provider) = provider {
                after.translate_provider = provider;
            }
            Ok(())
        })
    }
    pub fn save_sync_profile(&self, revision: u64, edit: SyncProfileEdit) -> Result<u64> {
        let address = parse_address(&edit.address).map_err(anyhow::Error::msg)?;
        let username = edit.username.trim().to_owned();
        ensure!(address.len() <= 512, "The address is too long");
        ensure!(username.len() <= 256 && !username.chars().any(char::is_control), "Invalid username");
        let mut forced: Vec<&[&str]> = vec![
            &["progress_sync", "preset"],
            &["progress_sync", "address"],
            &["progress_sync", "username"],
            &["progress_sync", "redirect_origins"],
        ];
        if !matches!(edit.password, KeyChange::Keep) {
            forced.push(&["progress_sync", "key"]);
        }
        self.credential_transaction(revision, &forced, |after| {
            let mut next = after.progress_sync.clone();
            next.preset = edit.preset;
            next.address = address;
            next.username = username;
            let new = next.account_identity()?;
            let reset_trust =
                !matches!(edit.password, KeyChange::Keep) || after.progress_sync.account_identity()? != new;
            match edit.password {
                KeyChange::Keep => ensure!(
                    after.progress_sync.account_identity()? == new,
                    "Enter a new password for the changed server or account"
                ),
                KeyChange::Remove => next.key.clear(),
                KeyChange::Replace(password) => {
                    ensure!(!password.is_empty() && password.len() <= 256, "Enter a valid password");
                    next.key = password_key(&password);
                }
            }
            if reset_trust {
                next.redirect_origins.clear();
            }
            // Storage only: no service, transport, consent, backfill or queue mutation.
            after.progress_sync = next;
            Ok(())
        })
    }
    /// Existing profile transaction owns trust too. Confirmation must retain its
    /// displayed revision, account and opaque generation through durable Save.
    pub fn save_sync_redirect_trust(
        &self,
        revision: u64,
        authorization: &Authorization,
        account: &str,
        origin: Option<&str>,
    ) -> Result<u64> {
        let origin = origin
            .map(|origin| -> Result<String> {
                let normalized = crate::net::credential_origin(origin)?;
                ensure!(origin == normalized, "Trust requires an exact destination origin");
                Ok(normalized)
            })
            .transpose()?;
        self.credential_transaction(revision, &[&["progress_sync", "redirect_origins"]], |settings| {
            ensure!(
                authorization.current() && settings.progress_sync.account_fingerprint() == account,
                "Profile changed. Review the destination again."
            );
            ensure!(settings.progress_sync.has_login(), "Save a complete profile first");
            if let Some(origin) = origin {
                if !settings.progress_sync.redirect_origins.contains(&origin) {
                    ensure!(
                        settings.progress_sync.redirect_origins.len() < 16,
                        "Revoke saved redirect trust before adding more destinations"
                    );
                    settings.progress_sync.redirect_origins.push(origin);
                }
            } else {
                settings.progress_sync.redirect_origins.clear();
            }
            Ok(())
        })
    }

    fn credential_transaction(
        &self,
        revision: u64,
        forced: &[&[&str]],
        edit: impl FnOnce(&mut Settings) -> Result<()>,
    ) -> Result<u64> {
        let _guard = self.settings_write.lock_unpoisoned();
        ensure_writable(self)?;
        ensure!(self.settings_saves() == revision, "Settings changed. Reopen the editor and try again.");
        let path = self.root.join("settings.json");
        ensure!(verso_update::identity::writable(&path), "unsafe credential record path");
        let raw = super::read_checked::<serde_json::Value>(&path)?;
        if let Some(raw) = &raw {
            ensure!(raw.is_object(), "Stored settings need recovery");
            ensure!(raw.get("deepl_api_key").is_none_or(|v| v.is_null() || v.is_string()), "Stored key needs recovery");
            if let Some(sync) = raw.get("progress_sync") {
                ensure!(sync.is_object(), "Stored profile needs recovery");
                ensure!(
                    sync.get("redirect_origins").is_none_or(|v| v.as_array().is_some_and(|items| items.iter().all(
                        |v| {
                            v.as_str().is_some_and(|origin| {
                                crate::net::credential_origin(origin).ok().as_deref() == Some(origin)
                            })
                        }
                    ))),
                    "Stored redirect trust needs recovery"
                );
                for field in ["address", "username", "key"] {
                    ensure!(sync.get(field).is_none_or(serde_json::Value::is_string), "Stored profile needs recovery");
                }
                ensure!(
                    sync.get("preset").is_none_or(|v| serde_json::from_value::<Preset>(v.clone()).is_ok()),
                    "Unsupported server profile is preserved"
                );
            }
        }
        let before = self.settings_to_edit()?;
        let mut after = before.clone();
        edit(&mut after)?;
        self.write_settings_changes_locked(&before, &after, forced).map(|(_, revision)| revision)
    }
    pub fn sync_profile_state(&self) -> SyncProfileState {
        let (config, revision) = self.sync_profile();
        let address_needs_recovery = parse_address(&config.address).is_err();
        SyncProfileState {
            redirect_origins: config.redirect_origins.clone(),
            address_needs_recovery,
            on: config.on,
            preset: config.preset,
            address: if address_needs_recovery { String::new() } else { config.address },
            username: config.username,
            has_password: !config.key.is_empty(),
            revision,
        }
    }
    pub fn sync_profile(&self) -> (Config, u64) {
        let _guard = self.settings_write.lock_unpoisoned();
        (self.settings().progress_sync, self.settings_saves())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::atomic::{Fault, inject};
    use serde_json::json;
    fn env() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        (dir, store)
    }
    fn profile(address: &str, username: &str, password: KeyChange) -> SyncProfileEdit {
        SyncProfileEdit { preset: Preset::Other, address: address.into(), username: username.into(), password }
    }
    #[test]
    fn atomic_translation_preserves_raw_unknowns_and_rejects_stale_drafts() {
        let (_dir, store) = env();
        std::fs::create_dir_all(store.root()).unwrap();
        let raw = json!({"deepl_api_key":" synthetic-old:fx ","translate_provider":"google",
            "translate_language":"de","future":{"key":"opaque"},"progress_sync":{"key":"legacy","future":17}});
        std::fs::write(store.root().join("settings.json"), raw.to_string()).unwrap();
        let revision = store.translation_state().revision;
        store.save_translation(revision, Some(TranslateProvider::DeepL), KeyChange::Keep).unwrap();
        let after: serde_json::Value =
            super::super::read_checked(&store.root().join("settings.json")).unwrap().unwrap();
        assert_eq!(after["deepl_api_key"], raw["deepl_api_key"], "switch retains exact legacy raw key");
        assert_eq!(after["future"], raw["future"]);
        assert_eq!(after["progress_sync"], raw["progress_sync"]);
        assert_eq!(after["translate_language"], "de");
        assert!(store.save_translation(revision, None, KeyChange::Remove).is_err());
        let lease = store.translation_authorization(TranslateProvider::DeepL, &store.translation_access());
        assert!(lease.current());
        store.save_translation(store.settings_saves(), None, KeyChange::Replace("s".into())).unwrap();
        assert!(!lease.current());
        assert!(store.settings().deepl_api_key.is_some());
        store.save_translation(store.settings_saves(), None, KeyChange::Remove).unwrap();
        assert!(Store::at(store.root()).settings().deepl_api_key.is_none());
        assert_eq!(store.settings().translate_provider, TranslateProvider::DeepL);
        assert!(store.sync_started().is_none());
    }
    #[test]
    fn identity_changes_require_explicit_credentials_but_password_replacement_keeps_account() {
        let (_dir, store) = env();
        store
            .save_sync_profile(
                0,
                profile("https://EXAMPLE.test:443/root/", " Reader ", KeyChange::Replace("old synthetic".into())),
            )
            .unwrap();
        let before = store.settings().progress_sync;
        let identity = before.account_identity().unwrap();
        store
            .save_sync_profile(store.settings_saves(), profile("https://example.test/root", "Reader", KeyChange::Keep))
            .unwrap();
        assert_eq!(store.settings().progress_sync.account_identity().unwrap(), identity);
        let old_lease = store.credential_authorization();
        for (address, user) in [
            ("https://other.test/root", "Reader"),
            ("https://example.test/root", "reader"),
            ("http://example.test/root", "Reader"),
            ("https://example.test:444/root", "Reader"),
            ("https://example.test/ROOT", "Reader"),
        ] {
            let committed = store.settings().progress_sync;
            assert!(store.save_sync_profile(store.settings_saves(), profile(address, user, KeyChange::Keep)).is_err());
            assert_eq!(store.settings().progress_sync, committed);
        }
        store
            .save_sync_profile(
                store.settings_saves(),
                profile("https://example.test/root", "Reader", KeyChange::Replace("new synthetic".into())),
            )
            .unwrap();
        assert!(!old_lease.current());
        assert_eq!(store.settings().progress_sync.account_identity().unwrap(), identity);
        assert_ne!(before.key, store.settings().progress_sync.key);
        assert!(!store.settings().progress_sync.on);
        assert!(store.sync_started().is_none());
        assert!(!store.root().join("sync-state.json").exists(), "saving grants no history consent or queue lifecycle");
        store
            .save_sync_profile(
                store.settings_saves(),
                profile("https://example.test/root", "Reader", KeyChange::Remove),
            )
            .unwrap();
        assert!(store.settings().progress_sync.key.is_empty());
    }
    #[test]
    fn malformed_and_future_records_are_preserved_without_silent_migration() {
        for raw in ["not JSON", "[]", r#"{"deepl_api_key":17}"#, r#"{"progress_sync":{"preset":"future","key":"old"}}"#]
        {
            let (_dir, store) = env();
            std::fs::create_dir_all(store.root()).unwrap();
            let path = store.root().join("settings.json");
            std::fs::write(&path, raw).unwrap();
            assert!(store.save_translation(0, None, KeyChange::Replace("synthetic".into())).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
            assert!(!store.root().join("settings.json.bad").exists());
        }
    }
    #[test]
    fn atomic_faults_preserve_confirmed_credentials_or_quarantine_unknown_outcomes() {
        for stage in [Fault::Write, Fault::Sync, Fault::Rename, Fault::PostRename, Fault::DirectorySync] {
            let (_dir, store) = env();
            store
                .save_translation(0, Some(TranslateProvider::DeepL), KeyChange::Replace("old-synthetic".into()))
                .unwrap();
            let authorization = store.credential_authorization();
            let revision = store.settings_saves();
            inject(store.root().join("settings.json"), stage);
            assert!(store.save_translation(revision, None, KeyChange::Replace("new-synthetic".into())).is_err());
            assert_eq!(store.settings_saves(), revision);
            assert_eq!(store.settings().deepl_api_key.as_deref(), Some("old-synthetic"));
            assert!(!store.root().join("settings.json.tmp").exists());
            let uncertain = matches!(stage, Fault::PostRename | Fault::DirectorySync);
            assert_eq!(quarantined(&store).is_some(), uncertain);
            assert_eq!(authorization.current(), !uncertain);
            let raw: serde_json::Value =
                super::super::read_checked(&store.root().join("settings.json")).unwrap().unwrap();
            assert_eq!(raw["deepl_api_key"], if uncertain { "new-synthetic" } else { "old-synthetic" });
            if uncertain {
                let reopened = Store::at(store.root());
                assert!(reopened.save_translation(0, None, KeyChange::Remove).is_err());
                assert!(store.update_settings(|s| s.check_updates = false).is_err());
                // Emulate a new process: this is the same session-only reconciliation
                // policy as Drawer. A visible record alone never clears quarantine.
                QUARANTINE.lock_unpoisoned().remove(&store.root());
                assert_eq!(Store::at(store.root()).settings().deepl_api_key.as_deref(), Some("new-synthetic"));
            } else {
                store.save_translation(revision, None, KeyChange::Remove).unwrap();
                assert!(Store::at(store.root()).settings().deepl_api_key.is_none());
            }
        }
    }
    #[test]
    fn frozen_and_redirected_storage_never_acknowledges_a_credential_save() {
        let (_dir, store) = env();
        store.save_translation(0, None, KeyChange::Replace("synthetic".into())).unwrap();
        store.clone().freeze();
        assert!(store.save_translation(store.settings_saves(), None, KeyChange::Remove).is_err());
        assert!(store.settings().deepl_api_key.is_some());
        #[cfg(unix)]
        {
            let (dir, other) = env();
            std::fs::create_dir_all(other.root()).unwrap();
            let target = dir.path().join("foreign");
            std::fs::write(&target, "kept").unwrap();
            std::os::unix::fs::symlink(&target, other.root().join("settings.json.tmp")).unwrap();
            assert!(other.save_translation(0, None, KeyChange::Replace("synthetic".into())).is_err());
            assert_eq!(std::fs::read_to_string(target).unwrap(), "kept");
        }
    }
    #[test]
    #[cfg(unix)]
    fn settings_and_original_archives_have_private_permissions_and_redacted_debug() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, store) = env();
        store.save_translation(0, None, KeyChange::Replace("synthetic-privacy".into())).unwrap();
        std::fs::set_permissions(store.root().join("settings.json"), std::fs::Permissions::from_mode(0o666)).unwrap();
        let reopened = Store::at(store.root());
        let settings = reopened.settings();
        for name in ["settings.json", "settings.drawer-v1.original.json"] {
            assert_eq!(std::fs::metadata(store.root().join(name)).unwrap().permissions().mode() & 0o077, 0);
        }
        assert_eq!(std::fs::metadata(store.root()).unwrap().permissions().mode() & 0o777, 0o700);
        // Read-only POSIX storage is a real filesystem error, not a successful
        // no-op. Restore its mode before the isolated fixture is cleaned up.
        std::fs::set_permissions(store.root(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let result =
            reopened.save_translation(reopened.settings_saves(), None, KeyChange::Replace("replacement".into()));
        std::fs::set_permissions(store.root(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert_eq!(Store::at(store.root()).settings().deepl_api_key.as_deref(), Some("synthetic-privacy"));
        assert!(!format!("{settings:?}").contains("synthetic-privacy"));
        assert!(!format!("{:?}", settings.progress_sync.login()).contains("synthetic"));
    }
}

/// Opaque runtime snapshot. UI/history may retain this revocable handle, never
/// a raw String; only the network dispatch owner reads credential bytes.
#[derive(Clone, Default)]
pub struct TranslationAccess {
    provider: TranslateProvider,
    key: Option<Arc<str>>,
    authorization: Option<Authorization>,
}
impl TranslationAccess {
    pub fn provider(&self) -> TranslateProvider {
        self.provider
    }
    pub fn has_key(&self) -> bool {
        self.key.is_some()
    }
    pub fn tier(&self) -> Option<DeepLTier> {
        self.key.as_deref().map(deepl_tier)
    }
    pub fn current(&self) -> bool {
        self.authorization.as_ref().is_none_or(Authorization::current)
    }
    pub(crate) fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    pub(crate) fn authorization(&self) -> Option<Authorization> {
        self.authorization.clone()
    }
    #[cfg(test)]
    pub(crate) fn synthetic(key: Option<&str>) -> Self {
        Self {
            provider: if key.is_some() { TranslateProvider::DeepL } else { TranslateProvider::Google },
            key: key.map(Arc::from),
            authorization: None,
        }
    }
}
impl std::fmt::Debug for TranslationAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranslationAccess").field("has_key", &self.has_key()).finish_non_exhaustive()
    }
}
impl PartialEq for TranslationAccess {
    fn eq(&self, other: &Self) -> bool {
        self.provider == other.provider
            && self.key == other.key
            && match (&self.authorization, &other.authorization) {
                (Some(a), Some(b)) => {
                    Arc::ptr_eq(&a.clock, &b.clock) && a.generation == b.generation && a.allowed == b.allowed
                }
                (None, None) => true,
                _ => false,
            }
    }
}
impl Eq for TranslationAccess {}

/// Address/account are explicit editable identity metadata, never authentication
/// proof. The reusable derived key is absent from this presentation projection.
pub struct SyncProfileState {
    pub redirect_origins: Vec<String>,
    pub on: bool,
    pub preset: Preset,
    pub address: String,
    pub username: String,
    pub has_password: bool,
    pub address_needs_recovery: bool,
    pub revision: u64,
}

#[cfg(test)]
mod boundary_regressions {
    use super::*;
    #[test]
    fn retained_handles_cannot_reauthorize_after_same_value_aba() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        store.save_translation(0, Some(TranslateProvider::DeepL), KeyChange::Replace("synthetic-A:fx".into())).unwrap();
        let access = store.translation_access();
        store.save_translation(store.settings_saves(), None, KeyChange::Replace("synthetic-B:fx".into())).unwrap();
        store.save_translation(store.settings_saves(), None, KeyChange::Replace("synthetic-A:fx".into())).unwrap();
        assert!(!access.current());
        assert!(!store.translation_authorization(TranslateProvider::DeepL, &access).current());
        assert!(store.translation_authorization(TranslateProvider::DeepL, &store.translation_access()).current());
    }
    #[test]
    #[cfg(unix)]
    fn redirected_settings_never_load_or_rewrite_foreign_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let foreign = dir.path().join("foreign.json");
        let bytes = br#"{"deepl_api_key":"foreign-canary:fx","translate_provider":"deepl"}"#;
        std::fs::write(&foreign, bytes).unwrap();
        for parent_link in [false, true] {
            let root = dir.path().join(if parent_link { "linked-root" } else { "data" });
            if parent_link {
                let target = dir.path().join("other");
                std::fs::create_dir(&target).unwrap();
                std::fs::write(target.join("settings.json"), bytes).unwrap();
                std::os::unix::fs::symlink(&target, &root).unwrap();
            } else {
                std::fs::create_dir(&root).unwrap();
                std::os::unix::fs::symlink(&foreign, root.join("settings.json")).unwrap();
            }
            let store = Store::at(root);
            assert!(store.translation_state().tier.is_none());
            assert_eq!(store.translation_state().provider, TranslateProvider::Google);
            assert!(store.save_translation(0, None, KeyChange::Replace("new-canary".into())).is_err());
            assert_eq!(std::fs::read(&foreign).unwrap(), bytes);
        }
    }
}

#[cfg(test)]
mod legacy_profile_recovery {
    use super::*;
    #[test]
    fn explicit_new_login_repairs_invalid_legacy_endpoint_without_disclosing_or_inheriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("data"));
        std::fs::create_dir_all(store.root()).unwrap();
        let raw = br#"{"progress_sync":{"preset":"other","address":"https://user:legacy-url-canary@host.invalid/path","username":"reader","key":"legacy-key","future":23}}"#;
        let path = store.root().join("settings.json");
        std::fs::write(&path, raw).unwrap();
        let safe = store.sync_profile_state();
        assert!(safe.address_needs_recovery && safe.address.is_empty());
        let edit = |password| SyncProfileEdit {
            preset: Preset::Other,
            address: "https://new.invalid/root".into(),
            username: "reader".into(),
            password,
        };
        assert!(store.save_sync_profile(0, edit(KeyChange::Keep)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), raw);
        store.save_sync_profile(0, edit(KeyChange::Replace("synthetic replacement".into()))).unwrap();
        let saved: serde_json::Value = super::super::read_checked(&path).unwrap().unwrap();
        assert_eq!(saved["progress_sync"]["future"], 23);
        assert_eq!(saved["progress_sync"]["address"], "https://new.invalid/root");
        assert_ne!(saved["progress_sync"]["key"], "legacy-key");
        assert!(!store.sync_profile_state().address_needs_recovery);
        assert!(store.sync_started().is_none());
    }
}
