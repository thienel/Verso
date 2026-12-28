//! Translate only reading preferences. Retain higher-fidelity layout and
//! typography values in the raw document across unrelated Settings edits.
use super::*;
use crate::dictionary::sets::Preferences;
use crate::store::Settings;

fn selectable(name: &str) -> bool {
    matches!(
        name,
        "typography"
            | "page_layout"
            | "page_numbers"
            | "page_flash"
            | "tap_zones"
            | "bookmark_corner"
            | "rtl_page_turns"
            | "swap_page_buttons"
            | "orientation"
            | "auto_rotate"
            | "page_animation"
            | "text_shaping"
            | "hanging_punctuation"
            | "folder_preview"
            | "show_empty_folders"
            | "library_sort"
            | "series_badges"
            | "stretch_covers"
            | "library_view"
            | "library_grid"
            | "library_progress_style"
            | "library_progress_by_length"
            | "home_recent_books"
            | "text_files"
            | "text_files_min_kb"
            | "home_reading_stats"
            | "home_progress_mode"
            | "home_chapter_scope"
            | "hide_notes"
            | "skip_hidden"
            | "dictionary_expanded"
            | "dictionary_at_bottom"
            | "translate_language"
            | "dark_mode"
            | "dark_page_flash"
            | "dark_chapter_flash"
            | "dark_pictures"
            | "dark_full_updates"
            | "sleep_show"
            | "sleep_order"
            | "sleep_fit"
            | "sleep_cover_fit"
            | "sleep_background"
            | "drawer_tiles"
            | "daily_reading_goal_mins"
            | "stats_group_by_book"
            | "confirm_exit"
            | "keyboard_layouts"
            | "highlight"
            | "ui_font"
            | "daily_goal_kind"
            | "daily_reading_goal_pages"
            | "page_chars"
            | "font_hinting"
            | "format_tags"
            | "language"
            | "double_tap_turn"
            | "reading_mark"
    )
}

fn convert(raw: &mut Value) {
    if let Some(ty) = raw.get_mut("typography").and_then(Value::as_object_mut) {
        if let Some(index) = ty.remove("spacing").and_then(|x| x.as_u64()) {
            ty.entry("line_spacing").or_insert(json!([100, 120, 140][index.min(2) as usize]));
        }
        if ty.remove("justify") == Some(json!(false)) {
            ty.entry("alignment").or_insert(json!("left"));
        }
    }
    if (raw.get("footer").is_some() || raw["typography"].get("margins").is_some())
        && raw.get("page_layout").is_none()
        && let Ok(mut s) = serde_json::from_value::<Settings>(
            json!({"footer":raw["footer"],"typography":{"margins":raw["typography"]["margins"]}}),
        )
    {
        s.normalize();
        raw["page_layout"] = json!(s.page_layout);
        if let Some(ty) = raw["typography"].as_object_mut() {
            ty.remove("margins");
        }
    }
}

// Never replace a user's explicit local choice. New nested fields may be
// adopted later even when the parent object has already been edited.
fn fill(local: &mut Value, source: Value, report: &mut Report) {
    match (local, source) {
        (Value::Object(to), Value::Object(from)) => {
            for (key, val) in from {
                if let Some(old) = to.get_mut(&key) {
                    fill(old, val, report)
                } else {
                    to.insert(key, val);
                }
            }
        }
        (old, new) if *old != new => report.conflicts += 1,
        _ => {}
    }
}

fn folders(storage: &Path, raw: &Value, report: &mut Report) -> Option<Vec<PathBuf>> {
    let paths = serde_json::from_value::<Vec<PathBuf>>(raw.clone()).ok()?;
    let filtered: Vec<_> = paths
        .into_iter()
        .filter(|p| {
            let safe = storage::kindle_content_at(p, storage) && p.is_dir();
            if !safe {
                report.defer("folder references");
            }
            safe
        })
        .collect();
    if filtered.is_empty() && !raw.as_array()?.is_empty() { None } else { Some(filtered) }
}

pub(super) fn plan(
    storage: &Path,
    snapshot: &Snapshot,
    changes: &mut Changes,
    report: &mut Report,
) -> Result<Settings> {
    let name = "settings.json";
    let stored = changes.get(name)?;
    let mut local = stored.as_deref().map(|s| unique_json(s.as_bytes())).transpose()?.unwrap_or(json!({}));
    ensure!(local.is_object() && local.get("version").is_none(), "Unsupported destination settings");
    let before = local.clone();
    let defaults = serde_json::to_value(Settings::default())?;
    let onboarding = local["setup_done"] == false;
    if let Some(mut raw) = snapshot.get(name) {
        if raw.get("version").is_some() || !raw.is_object() {
            report.defer("settings");
        } else {
            convert(&mut raw);
            let single = json!([raw["library_folder"]]);
            let paths = raw
                .get("library_folders")
                .filter(|v| !v.is_null())
                .or_else(|| raw["library_folder"].is_string().then_some(&single));
            if let Some(paths) = paths {
                if let Some(folders) = folders(storage, paths, report) {
                    if local["library_folder"].is_null() && local["library_folders"].is_null() {
                        local["library_folders"] = json!(folders);
                    } else if local["library_folders"] != json!(folders) {
                        report.conflicts += 1
                    }
                } else {
                    report.defer("library folders");
                }
            }
            for (key, value) in raw.as_object().unwrap() {
                if matches!(key.as_str(), "footer" | "library_folders" | "library_folder") || value.is_null() {
                    continue;
                }
                if !selectable(key)
                    || (key == "ui_font"
                        && !value["file"].as_str().is_some_and(|p| {
                            let path = Path::new(p);
                            path.strip_prefix(storage.join("fonts")).is_ok_and(verso_update::identity::library_relative)
                                && verso_update::identity::no_symlinks(path)
                                && path.is_file()
                        }))
                {
                    report.defer("settings");
                    continue;
                }
                let Ok(mut parsed) = serde_json::from_value::<Settings>(json!({(key):value})) else {
                    report.defer("settings");
                    continue;
                };
                parsed.normalize();
                let effective = serde_json::to_value(parsed)?;
                if effective.get(key) != Some(value) {
                    report.defer("settings");
                }
                // A drawer editor refuses unsupported lists. Keep the full list in the archive.
                let value = if key == "drawer_tiles" {
                    if !value.is_array() || effective[key].as_array().is_none_or(|a| a.len() < 3) {
                        continue;
                    }
                    effective[key].clone()
                } else {
                    value.clone()
                };
                if onboarding && local.get(key) == defaults.get(key) {
                    local[key] = value;
                } else {
                    fill(&mut local, json!({(key):value}), report);
                }
            }
        }
    }
    let mut settings: Settings = serde_json::from_value(local.clone()).context("Invalid destination settings")?;
    settings.normalize();
    if before != local {
        changes.put(name, &local)?;
    }
    for (name, group) in [
        ("library-navigation.json", "library navigation"),
        ("calibre.json", "Calibre metadata"),
        ("catalogs.json", "catalogue names"),
    ] {
        if snapshot.files.contains_key(name) {
            report.defer(group);
        }
    }
    for name in ["dictionaries.json", "dictionary-folders.json", "reading-speed.json"] {
        let Some(raw) = snapshot.get(name) else { continue };
        let value = match name {
            "dictionaries.json" if raw.get("version").is_none() => {
                Preferences::parse(&raw.to_string()).ok().map(|(p, _)| json!(p))
            }
            "dictionary-folders.json" if raw["version"] == 1 => folders(storage, &raw["folders"], report)
                .filter(|f| f.len() <= crate::store::MAX_DICTIONARY_FOLDERS)
                .map(|f| json!({"version":1,"folders":f}))
                .filter(|v| v.to_string().len() <= 64 * 1024),
            "reading-speed.json" if raw.get("version").is_none() => {
                serde_json::from_value::<crate::reader::speed::ReadingSpeed>(raw)
                    .ok()
                    .filter(|v| v.valid())
                    .map(|v| json!(v))
            }
            _ => None,
        };
        let Some(value) = value else {
            report.defer("dictionary or reading preferences");
            continue;
        };
        if let Some(existing) = changes.get(name)? {
            if unique_json(existing.as_bytes())? != value {
                report.conflicts += 1
            }
        } else {
            changes.put(name, &value)?;
        }
    }
    Ok(settings)
}
