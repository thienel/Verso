//! Prepare a byte-exact undo record before touching a live file. A pending
//! marker always means "restore", even if the last write reached disk.
//! A subsequent edit to any affected record vetoes the entire restore.
use super::*;
use crate::store::{acknowledge_directory, acknowledge_removal, atomic_bytes};
use source::{RECORD, TOTAL, digest, read, valid_hash};
use verso_update::identity::writable;

const BACKUP_LIMIT: usize = TOTAL * 3;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Original {
    before: Option<String>,
    after: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    version: u32,
    source: String,
    matches: String,
    originals: BTreeMap<String, Original>,
}

fn target(name: &str) -> bool {
    (source::record(name) && !matches!(name, "library.json" | "library-navigation.json"))
        || matches!(name, "home.json" | "opened.json" | "stats/summary.json")
}

pub(super) fn current(root: &Path, name: &str) -> Result<Option<String>> {
    ensure!(target(name) && writable(&root.join(name)), "Unsafe import destination");
    read(&root.join(name), RECORD)
}

pub(super) fn write(path: &Path, content: Option<&str>) -> Result<()> {
    ensure!(writable(path) && !crate::store::frozen(path), "Unavailable import destination");
    if let Some(text) = content {
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        match fs::symlink_metadata(temp) {
            Ok(m) => {
                use std::os::unix::fs::MetadataExt;
                ensure!(m.is_file() && m.nlink() == 1, "Unsafe import temporary file");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        atomic_bytes(path, text.as_bytes())?;
        ensure!(read(path, text.len())?.as_deref() == Some(text), "Could not verify imported file");
    } else {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        acknowledge_removal(path)?;
    }
    Ok(())
}

fn preserve(path: &Path, text: &str, limit: usize) -> Result<()> {
    ensure!(text.len() <= limit, "Import archive is too large");
    match read(path, limit)? {
        None => write(path, Some(text)),
        Some(saved) => {
            ensure!(saved == text, "Existing import archive changed");
            Ok(())
        }
    }
}

pub(super) struct Changes {
    root: PathBuf,
    backup: Backup,
    writes: BTreeMap<String, Option<String>>,
    observed: BTreeMap<String, Option<String>>,
    budget: usize,
}

impl Changes {
    pub fn new(root: &Path, source: String) -> Self {
        Self {
            root: root.into(),
            backup: Backup { version: 1, source, matches: String::new(), originals: BTreeMap::new() },
            writes: BTreeMap::new(),
            observed: BTreeMap::new(),
            budget: TOTAL,
        }
    }
    pub fn bind(&mut self, matches: &str) {
        self.backup.matches = digest(matches);
    }
    pub fn get(&mut self, name: &str) -> Result<Option<String>> {
        match self.writes.get(name) {
            Some(value) => Ok(value.clone()),
            None => {
                let original = current(&self.root, name)?;
                self.observed.entry(name.into()).or_insert_with(|| original.as_deref().map(digest));
                Ok(original)
            }
        }
    }
    pub fn put(&mut self, name: &str, value: &impl Serialize) -> Result<()> {
        self.stage(name, Some(serde_json::to_string(value)?))
    }
    pub fn invalidate(&mut self, name: &str) -> Result<()> {
        self.stage(name, None)
    }
    fn stage(&mut self, name: &str, after: Option<String>) -> Result<()> {
        ensure!(!self.writes.contains_key(name), "Duplicate import destination");
        let before = current(&self.root, name)?;
        if let Some(expected) = self.observed.get(name) {
            ensure!(&before.as_deref().map(digest) == expected, "Destination changed during planning");
        }
        if before == after {
            return Ok(());
        }
        let size = after.as_ref().map_or(0, String::len);
        ensure!(size <= RECORD, "Oversized import output");
        self.budget = self
            .budget
            .checked_sub(size + before.as_ref().map_or(0, String::len))
            .context("Import exceeds backup budget")?;
        self.backup.originals.insert(name.into(), Original { before, after: after.as_deref().map(digest) });
        self.writes.insert(name.into(), after);
        Ok(())
    }
    pub fn len(&self) -> usize {
        self.writes.len()
    }
    // Include inputs that caused conflicts even if no write targets them.
    pub fn review(&mut self) -> Result<String> {
        self.backup.matches = digest(&serde_json::to_string(&(&self.backup.matches, &self.observed))?);
        self.token()
    }
    fn token(&self) -> Result<String> {
        Ok(digest(&serde_json::to_string(&self.backup)?))
    }
    pub fn commit(&self, token: &str, archive: &str) -> Result<()> {
        let dir = self.root.join(PRIVATE);
        let pending = dir.join(PENDING);
        ensure!(self.token()? == token && self.backup.source == digest(archive), "Import changed. Preview again");
        ensure!(read(&pending, 64)?.is_none(), "An earlier import needs recovery");
        for (name, expected) in &self.observed {
            if !self.writes.contains_key(name) {
                ensure!(
                    &current(&self.root, name)?.as_deref().map(digest) == expected,
                    "Destination changed. Preview again"
                );
            }
        }
        for (name, edit) in &self.backup.originals {
            ensure!(current(&self.root, name)? == edit.before, "Destination changed. Preview again");
        }
        preserve(&dir.join(format!("settings.json.{}.source", self.backup.source)), archive, TOTAL * 3)?;
        if self.writes.is_empty() {
            acknowledge_directory(&self.root)?;
            return storage::sync_storage(&dir);
        }
        preserve(
            &dir.join(format!("settings.json.{token}.backup")),
            &serde_json::to_string(&self.backup)?,
            BACKUP_LIMIT,
        )?;
        acknowledge_directory(&self.root)?;
        write(&pending, Some(token))?;
        storage::sync_storage(&dir)?;
        let result = (|| -> Result<()> {
            // Immutable annotations precede the manifests that reference them.
            for (name, after) in ordered(&self.writes) {
                ensure!(
                    current(&self.root, name)? == self.backup.originals[name].before,
                    "Destination changed during import"
                );
                write(&self.root.join(name), after.as_deref())?;
            }
            storage::sync_storage(&self.root)?;
            Ok(())
        })();
        if let Err(error) = result {
            restore(&self.root, token, true).context("Import interrupted. Recovery required")?;
            return Err(error.context("Import rolled back"));
        }
        write(&pending, None)
    }
}

fn ordered<T>(items: &BTreeMap<String, T>) -> impl DoubleEndedIterator<Item = (&String, &T)> {
    let manifest = |name: &String| name.starts_with("annotations/book-");
    items.iter().filter(move |(name, _)| !manifest(name)).chain(items.iter().filter(move |(name, _)| manifest(name)))
}

pub(super) fn restore(root: &Path, token: &str, recovering: bool) -> Result<()> {
    ensure!(valid_hash(token), "Invalid import backup ID");
    let dir = root.join(PRIVATE);
    let pending = dir.join(PENDING);
    let text =
        read(&dir.join(format!("settings.json.{token}.backup")), BACKUP_LIMIT)?.context("Missing import backup")?;
    ensure!(digest(&text) == token, "Import backup changed");
    let backup: Backup = serde_json::from_str(&text)?;
    ensure!(backup.version == 1 && valid_hash(&backup.source), "Unsupported import backup");
    let mut undo = BTreeMap::new();
    for (name, edit) in backup.originals {
        ensure!(edit.before.as_ref().is_none_or(|s| s.len() <= RECORD), "Oversized backup record");
        let now = current(root, &name)?;
        if recovering && now == edit.before {
            continue;
        }
        ensure!(now.as_deref().map(digest) == edit.after, "Newer data prevents restoring this backup");
        undo.insert(name, edit);
    }
    if !recovering {
        ensure!(read(&pending, 64)?.is_none(), "An earlier import needs recovery");
        write(&pending, Some(token))?;
        storage::sync_storage(&dir)?;
    }
    for (name, edit) in ordered(&undo).rev() {
        ensure!(current(root, name)?.as_deref().map(digest) == edit.after, "Destination changed during restore");
        write(&root.join(name), edit.before.as_deref())?;
    }
    storage::sync_storage(root)?;
    write(&pending, None)
}
