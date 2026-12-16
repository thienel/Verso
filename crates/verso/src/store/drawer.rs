//! Raw-aware Top Drawer compatibility and the existing serialized Settings writer.
//! The immutable v1 archive preserves original bytes before forgiving settings
//! reads. It is a recovery record, not a migration marker. Unsupported/invalid
//! legacy records remain readable; only their new editor writes are deferred.
use super::settings::LEGACY_DRAWER_TILES;
use super::{DRAWER_TILES, MAX_DRAWER_TILES, Store, atomic_bytes};
use crate::lock::MutexExt;
use crate::screens::top_drawer::Tile;
use anyhow::{Context, Result};
use serde_json::Value;
use std::path::Path;

const ORIGINAL: &str = "settings.drawer-v1.original.json";
// A failed durability barrier cannot be cleared by closing/reopening an editor
// or by constructing a new Store in the same process. Only app restart rereads
// the filesystem into a new session. This never writes a migration marker.
static INDETERMINATE: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, DrawerConfiguration>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

pub(super) fn preserve_original(path: &Path) -> Result<()> {
    anyhow::ensure!(verso_update::identity::writable(path), "unsafe original preferences path");
    if let Some(parent) = path.parent() {
        super::atomic::protect_directory(parent)?;
        // Application-owned backups and interrupted temps share the same
        // plaintext privacy boundary; never remove or rewrite their contents.
        if let Ok(entries) = std::fs::read_dir(parent) {
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if (name.starts_with("settings.json") || name.starts_with(ORIGINAL)) && entry.file_type()?.is_file() {
                    super::atomic::protect_existing(&entry.path())?;
                }
            }
        }
    }
    super::atomic::protect_existing(path)?;
    let archive = path.with_file_name(ORIGINAL);
    super::atomic::protect_existing(&archive)?;
    anyhow::ensure!(verso_update::identity::writable(&archive), "unsafe original preferences archive");
    if archive.try_exists()? {
        anyhow::ensure!(std::fs::metadata(&archive)?.is_file(), "original preferences archive is not a file");
        std::fs::File::open(&archive).context("reading original preferences archive")?;
        return Ok(());
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    atomic_bytes(&archive, &bytes).context("archiving original preferences")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawerConfiguration {
    pub enabled: bool,
    /// Saved order before capability filtering. Settings is fixed in the header.
    pub tiles: Vec<Tile>,
    /// Original labels allow inspection even when a legacy entry is unknown.
    pub original_entries: Vec<String>,
    /// Only incompatible legacy lists use the incumbent runtime projection.
    /// A write/recovery notice alone must never cap a valid confirmed list.
    pub legacy_projection: bool,
    pub compatibility: Option<String>,
}
impl DrawerConfiguration {
    fn fresh() -> Self {
        Self {
            enabled: true,
            tiles: DRAWER_TILES.to_vec(),
            original_entries: vec![],
            legacy_projection: false,
            compatibility: None,
        }
    }
    fn read(raw: &Value) -> Self {
        let mut issue = None;
        let enabled = match raw.get("drawer_enabled") {
            None => true,
            Some(Value::Bool(on)) => *on,
            Some(_) => {
                issue = Some("Legacy visibility value is preserved. Editing is deferred.".into());
                true
            }
        };
        let mut tiles = vec![];
        let mut original_entries = vec![];
        let mut legacy_projection = false;
        match raw.get("drawer_tiles") {
            None => tiles.extend(LEGACY_DRAWER_TILES.into_iter().filter(|t| *t != Tile::Settings)),
            Some(value) if !value.is_array() => {
                tiles.extend(LEGACY_DRAWER_TILES.into_iter().filter(|t| *t != Tile::Settings));
                original_entries.push(value.to_string());
                legacy_projection = true;
                issue = Some("Legacy malformed choices are preserved. Editing is deferred.".into());
            }
            Some(value) => {
                let entries = value.as_array().expect("array checked above");
                let mut seen = vec![];
                for value in entries {
                    match serde_json::from_value::<Tile>(value.clone()) {
                        Ok(tile) => {
                            if seen.contains(&tile) {
                                legacy_projection = true;
                                issue = Some("Legacy duplicate choices are preserved. Editing is deferred.".into());
                            }
                            seen.push(tile);
                            if tile != Tile::Settings {
                                tiles.push(tile);
                                original_entries.push(tile.name().to_owned());
                            }
                        }
                        Err(_) => {
                            legacy_projection = true;
                            original_entries.push(value.as_str().map_or_else(|| value.to_string(), str::to_owned));
                            issue =
                                Some("Legacy unknown or malformed choices are preserved. Editing is deferred.".into());
                        }
                    }
                }
                if !(3..=MAX_DRAWER_TILES).contains(&original_entries.len()) {
                    legacy_projection = true;
                    issue = Some("Legacy widget count is preserved. Editing is deferred.".into());
                }
            }
        }
        if original_entries.is_empty() && raw.get("drawer_tiles").and_then(Value::as_array).is_none() {
            original_entries = tiles.iter().map(|t| t.name().to_owned()).collect();
        }
        Self { enabled, tiles, original_entries, legacy_projection, compatibility: issue }
    }
}

impl Store {
    /// Inspect the raw authoritative record before its lenient runtime projection.
    pub fn drawer_configuration(&self) -> DrawerConfiguration {
        let path = self.root.join("settings.json");
        if !verso_update::identity::writable(&path) {
            return DrawerConfiguration {
                compatibility: Some("Preferences path needs recovery. Editing is deferred.".into()),
                ..DrawerConfiguration::fresh()
            };
        }
        let mut configuration = match std::fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if path.with_file_name(ORIGINAL).exists() || path.with_file_name("settings.json.bad").exists() {
                    DrawerConfiguration {
                        compatibility: Some(
                            "Original preferences are retained for recovery. Editing is deferred.".into(),
                        ),
                        ..DrawerConfiguration::fresh()
                    }
                } else {
                    DrawerConfiguration::fresh()
                }
            }
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(raw) if raw.is_object() => {
                    let mut config = DrawerConfiguration::read(&raw);
                    if let Err(error) = preserve_original(&path) {
                        log::warn!("preserving original drawer preferences: {error:#}");
                        config.compatibility =
                            Some("Original preferences could not be archived. Editing is deferred.".into());
                    }
                    config
                }
                _ => DrawerConfiguration {
                    compatibility: Some("Original preferences need recovery. Editing is deferred.".into()),
                    ..DrawerConfiguration::fresh()
                },
            },
            Err(error) => {
                log::warn!("reading drawer configuration: {error}");
                DrawerConfiguration {
                    compatibility: Some("Preferences could not be read. Editing is deferred.".into()),
                    ..DrawerConfiguration::fresh()
                }
            }
        };
        if path.with_file_name("settings.json.bad").exists() {
            configuration.compatibility = Some("Original preferences need recovery. Editing is deferred.".into());
        }
        if let Some(confirmed) = INDETERMINATE.lock_unpoisoned().get(&self.root) {
            // Visible post-rename bytes do not acknowledge durability. Reopening
            // keeps the prior confirmed view while explicitly quarantined.
            configuration = confirmed.clone();
            configuration.compatibility = Some("Save outcome is unknown. Restart before editing again.".into());
        }
        configuration
    }

    /// One editor mutation uses the authoritative Settings mutex, changed-leaf
    /// merge and atomic writer. Invalid legacy records are never reconciled here.
    pub fn update_drawer_configuration(&self, enabled: bool, tiles: Vec<Tile>) -> Result<(u64, u64)> {
        anyhow::ensure!((3..=MAX_DRAWER_TILES).contains(&tiles.len()), "Choose 3–9 widgets");
        anyhow::ensure!(!tiles.contains(&Tile::Settings), "Settings is fixed in the header");
        anyhow::ensure!(tiles.iter().enumerate().all(|(i, t)| !tiles[..i].contains(t)), "Repeated widget");
        let _guard = self.settings_write.lock_unpoisoned();
        let confirmed = self.drawer_configuration();
        anyhow::ensure!(confirmed.compatibility.is_none(), "Legacy configuration editing is deferred");
        let before = self.settings_to_edit()?;
        let mut after = before.clone();
        after.drawer_enabled = enabled;
        after.drawer_tiles = tiles.clone();
        match self.write_settings_locked(&before, &after) {
            Ok(receipt) => Ok(receipt),
            Err(error) => Err(self.drawer_write_failed(error, &confirmed, enabled, &tiles)),
        }
    }

    fn drawer_write_failed(
        &self,
        error: anyhow::Error,
        confirmed: &DrawerConfiguration,
        enabled: bool,
        tiles: &[Tile],
    ) -> anyhow::Error {
        // A post-rename barrier can fail after the new record became visible.
        // Read-back does not establish durability or rollback. Keep this
        // uncertainty at Store/session scope so reopening cannot erase it.
        let observed = self.drawer_configuration();
        if observed.enabled == enabled && observed.tiles == tiles && *confirmed != observed {
            INDETERMINATE.lock_unpoisoned().insert(self.root.clone(), confirmed.clone());
            error.context("Storage outcome is indeterminate; restart before editing again")
        } else {
            error
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn raw_legacy_records_are_classified_without_filtering_or_reconciliation() {
        let valid = json!({"drawer_tiles":["wifi","bluetooth","ssh","dark_mode","orientation","refresh","transfer","sleep","report","settings"],"drawer_enabled":false,"version":19});
        let c = DrawerConfiguration::read(&valid);
        assert!(!c.enabled && c.compatibility.is_none());
        assert_eq!(c.tiles.len(), 9);
        assert_eq!(c.tiles[1], Tile::Bluetooth);
        assert_eq!(c.tiles[8], Tile::Report);
        {
            let raw = json!({});
            let c = DrawerConfiguration::read(&raw);
            assert_eq!(c.tiles, LEGACY_DRAWER_TILES[..7]);
            assert!(c.compatibility.is_none());
            assert!(!c.tiles.contains(&Tile::Connections));
        }
        for entries in [
            json!([]),
            json!(["wifi"]),
            json!(["wifi", "ssh"]),
            json!(["wifi", "ssh", "future"]),
            json!(["wifi", "ssh", 7]),
            json!(["wifi", "ssh", "wifi"]),
            json!([
                "wifi",
                "bluetooth",
                "ssh",
                "dark_mode",
                "orientation",
                "refresh",
                "transfer",
                "sleep",
                "report",
                "exit"
            ]),
            json!([
                "wifi",
                "bluetooth",
                "ssh",
                "dark_mode",
                "orientation",
                "refresh",
                "transfer",
                "sleep",
                "report",
                "exit",
                "sync"
            ]),
        ] {
            let config = DrawerConfiguration::read(&json!({"drawer_tiles":entries.clone(),"drawer_enabled":false}));
            assert!(config.compatibility.is_some(), "{entries}");
            assert!(!config.enabled);
            assert_eq!(config.original_entries.len(), entries.as_array().unwrap().len());
        }
    }

    #[test]
    fn original_bytes_unknown_fields_restart_and_idempotence_survive_editor_writes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let original = b"{\n \"version\":47, \"drawer_tiles\":[\"wifi\",\"bluetooth\",\"ssh\",\"settings\"],\"future\":{\"raw\":[7,false]}\n}";
        std::fs::write(&path, original)?;
        let store = Store::at(dir.path().to_path_buf());
        let config = store.drawer_configuration();
        assert_eq!(std::fs::read(path.with_file_name(ORIGINAL))?, original);
        store.update_drawer_configuration(false, config.tiles.clone())?;
        let restarted = Store::at(dir.path().to_path_buf());
        assert_eq!(restarted.drawer_configuration().tiles, config.tiles);
        assert!(!restarted.drawer_configuration().enabled);
        let raw: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(raw["future"], json!({"raw":[7,false]}));
        assert_eq!(raw["version"], 47);
        assert_eq!(std::fs::read(path.with_file_name(ORIGINAL))?, original);
        assert_eq!(restarted.settings().drawer_tiles, config.tiles);
        Ok(())
    }

    #[test]
    fn visible_record_after_failed_barrier_quarantines_reopened_editors() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| s.drawer_tiles = DRAWER_TILES.to_vec())?;
        let confirmed = store.drawer_configuration();
        // Model the exact owner input after rename succeeded and a later
        // barrier reported failure. This is not a physical fsync injection.
        let mut raw: Value = serde_json::from_slice(&std::fs::read(dir.path().join("settings.json"))?)?;
        raw["drawer_enabled"] = Value::Bool(false);
        std::fs::write(dir.path().join("settings.json"), serde_json::to_vec(&raw)?)?;
        let error =
            store.drawer_write_failed(anyhow::anyhow!("post-rename fsync failed"), &confirmed, false, &confirmed.tiles);
        assert!(error.to_string().contains("indeterminate"));
        let reopened = Store::at(dir.path().to_path_buf());
        assert_eq!(reopened.drawer_configuration().enabled, confirmed.enabled);
        assert_eq!(reopened.drawer_configuration().tiles, confirmed.tiles);
        assert!(
            !reopened.drawer_configuration().legacy_projection,
            "unknown durability is not an incompatible legacy list"
        );
        assert!(
            reopened.drawer_configuration().compatibility.as_deref().is_some_and(|message| message.contains("unknown"))
        );
        assert!(reopened.update_drawer_configuration(true, confirmed.tiles).is_err());
        let still: Value = serde_json::from_slice(&std::fs::read(dir.path().join("settings.json"))?)?;
        assert_eq!(still["drawer_enabled"], false);
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn redirected_preferences_are_not_read_or_archived_by_the_new_owner() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("state");
        std::fs::create_dir(&root)?;
        let foreign = dir.path().join("foreign.json");
        let bytes = br#"{"drawer_tiles":["wifi","ssh","refresh"],"future":"kept"}"#;
        std::fs::write(&foreign, bytes)?;
        let path = root.join("settings.json");
        std::os::unix::fs::symlink(&foreign, &path)?;
        assert!(preserve_original(&path).is_err());
        let store = Store::at(root.clone());
        assert!(store.drawer_configuration().compatibility.is_some());
        assert!(store.update_drawer_configuration(true, DRAWER_TILES.to_vec()).is_err());
        assert!(!root.join(ORIGINAL).exists());
        assert_eq!(std::fs::read(&foreign)?, bytes);
        std::fs::remove_file(&path)?;
        std::fs::write(&path, bytes)?;
        std::os::unix::fs::symlink(&foreign, root.join(ORIGINAL))?;
        assert!(preserve_original(&path).is_err());
        assert!(store.drawer_configuration().compatibility.is_some());
        assert!(store.update_drawer_configuration(true, DRAWER_TILES.to_vec()).is_err());
        assert_eq!(std::fs::read(&path)?, bytes);
        std::fs::remove_file(root.join(ORIGINAL))?;
        std::fs::create_dir(root.join(ORIGINAL))?;
        assert!(preserve_original(&path).is_err(), "an archive directory does not preserve original bytes");
        assert!(store.drawer_configuration().compatibility.is_some());
        assert!(store.update_drawer_configuration(true, DRAWER_TILES.to_vec()).is_err());
        assert_eq!(std::fs::read(&path)?, bytes);
        assert_eq!(std::fs::read(foreign)?, bytes);
        Ok(())
    }

    #[test]
    fn invalid_legacy_writes_are_deferred_without_blocking_other_settings() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let original = br#"{"drawer_tiles":["wifi","future",7],"version":82,"drawer_enabled":false}"#;
        std::fs::write(&path, original)?;
        let store = Store::at(dir.path().to_path_buf());
        assert!(store.update_drawer_configuration(true, DRAWER_TILES.to_vec()).is_err());
        assert_eq!(std::fs::read(&path)?, original);
        store.update_settings(|s| s.page_flash = 6)?;
        let raw: Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(raw["drawer_tiles"], json!(["wifi", "future", 7]));
        assert_eq!(raw["version"], 82);
        assert_eq!(std::fs::read(path.with_file_name(ORIGINAL))?, original);
        assert!(Store::at(dir.path().to_path_buf()).drawer_configuration().compatibility.is_some());
        Ok(())
    }
}
