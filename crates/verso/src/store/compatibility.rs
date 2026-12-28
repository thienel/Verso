//! Compatibility regressions at the existing record owners. All roots disposable.
mod stock;

use super::*;
use sha2::{Digest, Sha256};

fn unchanged(path: &Path, before: &[u8]) -> Result<()> {
    let after = std::fs::read(path)?;
    assert_eq!(after, before);
    println!(
        "preserved {} before={:x} after={:x}",
        path.file_name().unwrap().to_string_lossy(),
        Sha256::digest(before),
        Sha256::digest(&after)
    );
    Ok(())
}

#[test]
fn incompatible_records_and_existing_recovery_survive_retries_and_restart() -> Result<()> {
    for bytes in [b"{truncated".as_slice(), b"", br#"{"position":{},"future":true}"#, b"null", b"[]"] {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        std::fs::create_dir(dir.path().join("books"))?;
        let path = store.book_path("book");
        std::fs::write(&path, bytes)?;
        let backup = path.with_extension("json.bad");
        std::fs::write(&backup, b"prior recovery")?;
        for owner in [&store, &Store::at(dir.path().to_path_buf())] {
            assert!(owner.book_to_edit("book").is_err());
            unchanged(&path, bytes)?;
            unchanged(&backup, b"prior recovery")?;
        }
        let index = dir.path().join("library.json");
        std::fs::write(&index, bytes)?;
        assert!(store.library_to_edit().is_err());
        unchanged(&index, bytes)?;
    }
    Ok(())
}

#[test]
fn replaced_cached_settings_object_is_never_reset_by_an_unrelated_edit() -> Result<()> {
    for bytes in [b"[]".as_slice(), b"null", br#""future-schema""#, b"{truncated"] {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| s.page_flash = 4)?;
        assert_eq!(store.settings().page_flash, 4);
        let path = dir.path().join("settings.json");
        std::fs::write(&path, bytes)?;
        assert!(store.update_settings(|s| s.page_flash = 6).is_err());
        assert!(Store::at(dir.path().to_path_buf()).update_settings(|s| s.page_flash = 6).is_err());
        unchanged(&path, bytes)?;
    }
    Ok(())
}

#[test]
fn malformed_drawer_shapes_block_only_drawer_writes_and_preserve_raw_values() -> Result<()> {
    for value in
        [serde_json::json!(true), serde_json::json!(null), serde_json::json!("future"), serde_json::json!({"v":2})]
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        let raw = serde_json::json!({"drawer_tiles":value,"future":{"kept":true}});
        let bytes = serde_json::to_vec(&raw)?;
        std::fs::write(&path, &bytes)?;
        let store = Store::at(dir.path().to_path_buf());
        assert!(store.drawer_configuration().compatibility.is_some());
        assert!(store.update_drawer_configuration(true, DRAWER_TILES.to_vec()).is_err());
        unchanged(&path, &bytes)?;
        store.update_settings(|s| s.page_flash = 6)?;
        let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert_eq!(after["drawer_tiles"], value);
        assert_eq!(after["future"], raw["future"]);
        assert!(Store::at(dir.path().to_path_buf()).drawer_configuration().compatibility.is_some());
    }
    Ok(())
}

#[test]
fn historical_source_settings_remain_readable_without_automatic_import() -> Result<()> {
    for bytes in [
        include_bytes!("../../tests/fixtures/legacy-storage/5ac4cd7e-settings.json").as_slice(),
        include_bytes!("../../tests/fixtures/legacy-storage/141e247a-settings.json").as_slice(),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.json");
        std::fs::write(&path, bytes)?;
        let store = Store::at(dir.path().to_path_buf());
        store.settings_to_edit()?;
        unchanged(&path, bytes)?;
        store.update_settings(|s| s.page_flash = 6)?;
        let before: serde_json::Value = serde_json::from_slice(bytes)?;
        let after: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
        for (key, value) in before.as_object().unwrap() {
            if key != "page_flash" {
                assert_eq!(&after[key], value);
            }
        }
        unchanged(&path.with_file_name("settings.drawer-v1.original.json"), bytes)?;
        assert_eq!(Store::at(dir.path().to_path_buf()).settings_to_edit()?.page_flash, 6);
    }
    Ok(())
}

#[test]
fn failed_atomic_settings_save_preserves_authority_and_can_retry_after_restart() -> Result<()> {
    for fault in [AtomicFault::Write, AtomicFault::Sync, AtomicFault::Rename] {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path().to_path_buf());
        store.update_settings(|s| s.page_flash = 4)?;
        let path = dir.path().join("settings.json");
        let bytes = std::fs::read(&path)?;
        inject_atomic_fault(path.clone(), fault);
        assert!(store.update_settings(|s| s.page_flash = 6).is_err());
        unchanged(&path, &bytes)?;
        let restarted = Store::at(dir.path().to_path_buf());
        assert_eq!(restarted.settings_to_edit()?.page_flash, 4);
        restarted.update_settings(|s| s.page_flash = 6)?;
        assert_eq!(restarted.settings_to_edit()?.page_flash, 6);
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn permission_denial_is_an_error_without_default_or_quarantine() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path().to_path_buf());
    std::fs::create_dir(dir.path().join("books"))?;
    let path = store.book_path("locked");
    let bytes = br#"{"position":"saved","future":7}"#;
    std::fs::write(&path, bytes)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0))?;
    let result = store.book_to_edit("locked");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    assert!(result.is_err(), "run under an unprivileged host account");
    unchanged(&path, bytes)?;
    assert!(!path.with_extension("json.bad").exists());
    Ok(())
}
