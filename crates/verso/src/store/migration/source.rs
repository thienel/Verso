//! Read-only stock inputs. Never construct a writable Store for another installation.
//! The archive retains the original JSON values of deferred reader data, independent
//! of the current Settings and BookState serializers.
use super::*;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use verso_update::identity::no_symlinks;

pub(super) const RECORD: usize = 8 * 1024 * 1024;
pub(super) const TOTAL: usize = 24 * 1024 * 1024;
const COUNT: usize = 25_000;

pub(super) fn read(path: &Path, limit: usize) -> Result<Option<String>> {
    Ok(read_bytes(path, limit)?.map(String::from_utf8).transpose()?)
}

fn read_bytes(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    ensure!(no_symlinks(path), "Redirected import path");
    let f = match fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let meta = f.metadata()?;
    ensure!(meta.is_file() && meta.nlink() == 1 && meta.len() <= limit as u64, "Unsafe or oversized import record");
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    f.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == meta.len(), "Record changed during import");
    Ok(Some(bytes))
}

pub(super) fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
pub(super) fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn personal(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace(['-', '_'], "");
    matches!(
        key.as_str(),
        "developer"
            | "hostname"
            | "setupdone"
            | "light"
            | "lighton"
            | "wifiauto"
            | "checkupdates"
            | "untestedseen"
            | "deviceid"
            | "deviceinfo"
            | "account"
            | "accountid"
            | "userid"
            | "email"
            | "otp"
            | "sessionkey"
            | "username"
            | "login"
            | "stopkindlestore"
            | "autobrightness"
            | "calibre"
            | "ssh"
            | "auth"
            | "cookie"
            | "headers"
            | "transfercode"
            | "pairingcode"
            | "opds"
            | "catalogs"
            | "server"
            | "url"
            | "address"
    ) || [
        "password",
        "passwd",
        "token",
        "credential",
        "authorization",
        "apikey",
        "secret",
        "privatekey",
        "koreader",
        "sync",
        "pairing",
        "deepl",
    ]
    .iter()
    .any(|s| key.contains(s))
}

fn sanitize(value: &mut Value) {
    match value {
        Value::Object(obj) => {
            obj.retain(|k, _| !personal(k));
            for v in obj.values_mut() {
                sanitize(v);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(sanitize),
        _ => {}
    }
}

const READER_FILES: &[&str] = &[
    "settings.json",
    "library.json",
    "dictionaries.json",
    "dictionary-folders.json",
    "reading-speed.json",
    "library-navigation.json",
];
const METADATA_FILES: &[&str] = &["calibre.json", "catalogs.json"];
const GROUPS: &[&str] = &["annotations", "books", "stats"];

/// Probe known paths only, without walking the Library or reading any records.
pub(super) fn present(dir: &Path) -> bool {
    no_symlinks(dir)
        && dir.is_dir()
        && (READER_FILES
            .iter()
            .chain(METADATA_FILES)
            .any(|file| fs::symlink_metadata(dir.join(file)).is_ok_and(|meta| meta.is_file()))
            || GROUPS.iter().any(|name| {
                let group = dir.join(name);
                fs::symlink_metadata(&group).is_ok_and(|meta| meta.is_dir())
                    && fs::read_dir(group).is_ok_and(|mut entries| entries.next().is_some())
            }))
}

pub(super) fn record(name: &str) -> bool {
    match name.split_once('/') {
        None => READER_FILES.contains(&name),
        Some((group, base)) => base.strip_suffix(".json").is_some_and(|id| match group {
            "annotations" | "books" => crate::annotations::valid_id(id),
            "stats" => id == "books" || (id.len() == 4 && id.bytes().all(|b| b.is_ascii_digit())),
            _ => false,
        }),
    }
}

fn archivable(name: &str) -> bool {
    record(name) || METADATA_FILES.contains(&name)
}

// Service files have narrower rules than reader records. Never restore a
// connection, device identity or catalogue URL (which can contain an API key).
fn archived_record(name: &str, mut raw: Value) -> Result<String> {
    match name {
        "calibre.json" => {
            let mut books = raw.get_mut("books").map(Value::take).unwrap_or_default();
            if let Some(items) = books.as_object_mut() {
                for item in items.values_mut() {
                    if let Some(fields) = item.as_object_mut() {
                        fields.retain(|k, _| matches!(k.as_str(), "file" | "identity" | "metadata"));
                        sanitize(item);
                    } else {
                        *item = Value::Null;
                    }
                }
            } else {
                books = json!({});
            }
            raw = json!({"books":books});
        }
        "catalogs.json" => {
            let mut catalogs = Vec::new();
            for item in raw["catalogs"].as_array().into_iter().flatten() {
                let mut label = json!({});
                for key in ["id", "name", "preset"] {
                    if let Some(s) = item[key].as_str().filter(|s| !s.contains("://")) {
                        label[key] = json!(s);
                    }
                }
                catalogs.push(label);
            }
            raw = json!({"version":raw["version"].as_u64(), "catalogs":catalogs});
        }
        _ => sanitize(&mut raw),
    }
    let text = serde_json::to_string(&raw)?;
    ensure!(text.len() <= RECORD, "Oversized archived record");
    Ok(text)
}

fn archive_id(entry: &fs::DirEntry) -> std::io::Result<Option<String>> {
    let name = entry.file_name();
    if let Some(id) =
        name.to_str().and_then(|n| n.strip_prefix("settings.json.")).and_then(|n| n.strip_suffix(".source"))
        && valid_hash(id)
        && entry.file_type()?.is_file()
    {
        return Ok(Some(id.to_owned()));
    }
    Ok(None)
}

pub(super) fn has_archive(dir: &Path) -> bool {
    no_symlinks(dir)
        && fs::read_dir(dir)
            .is_ok_and(|entries| entries.take(COUNT).flatten().any(|entry| matches!(archive_id(&entry), Ok(Some(_)))))
}

/// Discover replay candidates without decoding every archive or exposing contents.
pub(super) fn archives(dir: &Path) -> Result<Vec<String>> {
    ensure!(no_symlinks(dir), "Redirected archive folder");
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut ids = Vec::new();
    for entry in entries {
        if let Some(id) = archive_id(&entry?)? {
            ensure!(ids.len() < COUNT, "Too many import archives");
            ids.push(id);
        }
    }
    ids.sort_unstable();
    Ok(ids)
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    pub version: u32,
    // Decode one record at a time, including when a later release replays this archive.
    pub files: BTreeMap<String, String>,
    pub invalid: usize,
}

impl Snapshot {
    pub fn capture(root: &Path, cancelled: &impl Fn() -> bool) -> Result<Self> {
        ensure!(no_symlinks(root) && root.is_dir(), "Stock data is unavailable");
        let mut data = Self { version: 1, files: BTreeMap::new(), invalid: 0 };
        let mut budget = TOTAL;
        let mut remaining = COUNT;
        for folder in std::iter::once("").chain(GROUPS.iter().copied()) {
            let dir = root.join(folder);
            ensure!(no_symlinks(&dir), "Redirected source folder");
            let entries = match fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            for entry in entries {
                ensure!(!cancelled(), "Preview cancelled");
                let entry = entry?;
                remaining = remaining.checked_sub(1).context("Too many source records")?;
                let name = entry.file_name().into_string().map_err(|_| anyhow::anyhow!("Invalid source name"))?;
                let name = if folder.is_empty() { name } else { format!("{folder}/{name}") };
                if !archivable(&name) {
                    continue;
                }
                let text = read_bytes(&entry.path(), budget.min(RECORD))?.context("Missing source record")?;
                let Ok(raw) = unique_json(&text) else {
                    budget -= text.len();
                    data.invalid += 1;
                    continue;
                };
                let saved = archived_record(&name, raw)?;
                budget = budget.checked_sub(text.len().max(saved.len())).context("Source exceeds import budget")?;
                data.files.insert(name, saved);
            }
        }
        ensure!(!data.files.is_empty(), "No readable stock data");
        Ok(data)
    }

    pub fn load(dir: &Path, id: &str) -> Result<Self> {
        ensure!(valid_hash(id), "Invalid archive ID");
        let text =
            read(&dir.join(format!("settings.json.{id}.source")), TOTAL * 3)?.context("Missing import archive")?;
        ensure!(digest(&text) == id, "Changed import archive");
        let mut snapshot: Self = serde_json::from_str(&text)?;
        ensure!(snapshot.version == 1 && snapshot.files.len() <= COUNT, "Unsupported import archive");
        let mut budget = TOTAL;
        for (name, text) in &mut snapshot.files {
            ensure!(archivable(name) && text.len() <= RECORD, "Invalid archived record");
            *text = archived_record(name, unique_json(text.as_bytes())?)?;
            budget = budget.checked_sub(text.len()).context("Archive exceeds import budget")?;
        }
        Ok(snapshot)
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.files.get(name).and_then(|text| serde_json::from_str(text).ok())
    }
}
