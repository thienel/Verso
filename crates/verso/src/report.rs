//! Problem and crash reports.
//!
//! Reports are built by `verso/tools/report.sh` (POSIX sh + BusyBox awk) so the
//! same script works from Settings, from KUAL when Verso can't start, and from
//! the launcher after a crash.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError};

use anyhow::{Context, Result, anyhow, bail};

use crate::platform::Waker;
use crate::update::Paths;

pub(crate) mod export;

/// A crash report written since the user last dismissed one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrashNotice {
    /// File name under `verso/reports/`, e.g. `crash-20261122-123000.txt`.
    pub filename: String,
}

impl CrashNotice {
    /// Display path relative to the Kindle's USB storage root.
    pub fn display_path(&self) -> String {
        format!("verso-redesign/reports/{}", self.filename)
    }
}

/// Where crash and problem reports live (`<storage_root>/verso/reports`).
pub fn reports_dir(data: &Path) -> PathBuf {
    Paths::for_device(data).root.join("verso-redesign/reports")
}

/// The marker file recording the newest crash report already seen by the user.
fn seen_path(data: &Path) -> PathBuf {
    data.join("crash-seen.txt")
}

/// Returns the newest crash report if the user hasn't dismissed it yet.
pub fn newest_unseen_crash(data: &Path) -> Option<CrashNotice> {
    let dir = reports_dir(data);
    let entries = std::fs::read_dir(&dir).ok()?;
    let mut crashes: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with("crash-") && name.ends_with(".txt") && e.file_type().ok()?.is_file() {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    // Filenames are crash-YYYYMMDD-HHMMSS[_NN].txt; reverse lexical order is newest first.
    crashes.sort();
    let newest = crashes.pop()?;
    let seen = std::fs::read_to_string(seen_path(data)).ok().map(|s| s.trim().to_owned());
    if seen.as_deref() == Some(newest.as_str()) {
        return None;
    }
    Some(CrashNotice { filename: newest })
}

/// Marks `filename` as seen so the Home notice isn't shown again for this crash.
pub fn dismiss_crash(data: &Path, filename: &str) -> Result<()> {
    crate::store::atomic_bytes(&seen_path(data), format!("{filename}\n").as_bytes())
}

/// Locates `report.sh`: installed under `<storage_root>/verso/tools/report.sh`,
/// with a checkout fallback on desktop so the simulator can run it too.
fn report_script(storage_root: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let installed = storage_root.join("verso-redesign/tools/report.sh");
    if installed.is_file() {
        return Some((installed, None));
    }
    #[cfg(feature = "desktop")]
    {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let script = repo_root.join("dist/kindle/verso/tools/report.sh");
        let collector = repo_root.join("scripts/collect-diagnostics.sh");
        if script.is_file() {
            return Some((script, collector.is_file().then_some(collector)));
        }
    }
    None
}

/// A problem report being built on its own `verso-report` thread (from
/// Settings → Help or the Top Drawer), so the UI thread never waits on it.
pub struct Building(Receiver<Result<String>>);

impl Building {
    /// Starts `create_report`; `waker` is woken when it ends.
    pub fn start(data: PathBuf, waker: Waker) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("verso-report".into()).spawn(move || {
            let _ = tx.send(create_report(&data));
            waker.wake();
        });
        if let Err(e) = spawned {
            log::error!("starting the report thread: {e}");
        }
        Self(rx)
    }

    /// The report's file name (under `verso/reports/`) once it's done.
    pub fn finished(&self) -> Option<Result<String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow!("the report thread ended"))),
        }
    }

    /// Already done, for tests.
    #[cfg(test)]
    pub fn done(result: Result<String>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(result).unwrap();
        Self(rx)
    }
}

/// Runs `report.sh report` and returns the created report's filename (under
/// `verso/reports/`).
pub fn create_report(data: &Path) -> Result<String> {
    let storage_root = Paths::for_device(data).root;
    anyhow::ensure!(
        verso_update::identity::writable(&storage_root.join("verso-redesign/reports")),
        "redirected reports path"
    );
    let (script, collector) = report_script(&storage_root)
        .context("report.sh not found; reinstall Verso to restore verso/tools/report.sh")?;
    let mut cmd = Command::new("sh");
    cmd.arg(&script).arg("report").env("VERSO_STORAGE_ROOT", &storage_root).env("VERSO_DATA", data);
    if let Some(c) = collector {
        cmd.env("VERSO_COLLECTOR", c);
    }
    let out = cmd.output().with_context(|| format!("running {}", script.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("report.sh failed ({}): {}", out.status, err.trim());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let created =
        stdout.lines().last().map(str::trim).filter(|s| !s.is_empty()).context("report.sh printed no path")?;
    let name = Path::new(created)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_owned)
        .context("invalid report filename")?;
    validate_report(data, created, &name)?;
    Ok(name)
}

/// Success requires the worker's actual regular file in the report directory.
fn validate_report(data: &Path, created: &str, name: &str) -> Result<()> {
    let expected = reports_dir(data).canonicalize().context("report directory missing")?;
    let path = Path::new(created);
    let metadata = std::fs::symlink_metadata(path).context("reported file missing")?;
    anyhow::ensure!(metadata.is_file() && !metadata.file_type().is_symlink(), "report is not a regular file");
    anyhow::ensure!(name.starts_with("report-") && name.ends_with(".txt"), "invalid report filename");
    let actual = path.canonicalize().context("reported path missing")?;
    anyhow::ensure!(actual.parent() == Some(expected.as_path()), "report outside report directory");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn script_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/kindle/verso/tools/report.sh")
    }

    fn write_fake_collector(dir: &Path) -> PathBuf {
        let p = dir.join("collect-diagnostics.sh");
        fs::write(&p, "#!/bin/sh\necho 'Verso device diagnostics - format 1'\necho 'Fake hardware ok'\n").unwrap();
        p
    }

    #[test]
    fn report_success_requires_actual_local_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("verso-redesign/data");
        std::fs::create_dir_all(&data).unwrap();
        let reports = reports_dir(&data);
        std::fs::create_dir_all(&reports).unwrap();
        let file = reports.join("report-isolated.txt");
        assert!(validate_report(&data, file.to_str().unwrap(), "report-isolated.txt").is_err());
        std::fs::write(&file, "synthetic local report").unwrap();
        validate_report(&data, file.to_str().unwrap(), "report-isolated.txt").unwrap();
        let outside = dir.path().join("report-outside.txt");
        std::fs::write(&outside, "synthetic").unwrap();
        assert!(validate_report(&data, outside.to_str().unwrap(), "report-outside.txt").is_err());
        #[cfg(unix)]
        {
            let link = reports.join("report-alias.txt");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(validate_report(&data, link.to_str().unwrap(), "report-alias.txt").is_err());
        }
    }

    #[test]
    fn problem_report_has_all_sections_in_order_and_redacts_books() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let app = root.join(verso_update::identity::PREFIX);
        let data = app.join("data");
        let update = app.join("update");
        let prev = update.join("previous");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&prev).unwrap();

        fs::write(app.join("installed.json"), r#"{"format":1,"version":"0.1.0","dev":true,"components":[]}"#).unwrap();
        fs::write(
            data.join("settings.json"),
            r#"{
                "tap_zones": "halves",
                "library_folders": ["/mnt/us/documents", "/mnt/us/Secret Shelf"],
                "page_flash": 6,
                "hostname": "my-private-kindle",
                "translate_provider": "deepl",
                "deepl_api_key": "12345678-1234-1234-1234-1234567890ab:fx",
                "progress_sync": {"on": true, "check": "manual", "send": "automatic", "check_on_open": true, "send_every": 15, "wifi": "battery_10", "preset": "other", "address": "http://sync.example.lan:3000", "username": "shelf-owner", "key": "0123456789abcdef0123456789abcdef"},
                "orientation": "portrait",
                "sleep_show": "pictures"
            }"#,
        )
        .unwrap();
        fs::write(prev.join("plan.txt"), "verso-plan\t1\nversion\t0.1.0\nfrom\t0.0.9\n").unwrap();
        fs::write(
            update.join("rollback.json"),
            r#"{"format":1,"from":"0.2.0","to":"0.1.0","reason":"exit","status":139,"time":1700000000,"log":["reading /mnt/us/Secret Shelf/Sub","opening /mnt/us/Secret Shelf/Private Book.epub"]}"#,
        )
        .unwrap();

        let old_log = (1..=600)
            .map(|i| format!("[old {i}] reading /mnt/us/documents/Tolkien/The Hobbit.epub"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(app.join("verso-redesign.log.old"), format!("{old_log}\n")).unwrap();

        let cur_log = [
            "[2026-11-22T08:00:00.000Z INFO  verso] === Verso session ===",
            "    version: 0.1.0 (abc1234)",
            "    device: Paperwhite 6 (bellatrix, mt8110, id=0x1234)",
            "    === end session ===",
            "session frontlight: flIntensity=yes, currentAmberLevel=yes",
            "2026-11-22T08:00:01Z launcher: launched from library (waited 3 of 50 times for Home)",
            "2026-11-22T08:00:01Z launcher: pausing the Kindle UI",
            "[2026-11-22T08:00:02.000Z INFO  verso] frame check 2.0 s after the launch frame: framebuffer intact",
            "[2026-11-22T08:00:03.000Z INFO  verso] screen: Library",
            "2026-11-22T08:00:04Z launcher: Verso ended: bye (code 0) (after 3s, 100B logged)",
            "deleted /mnt/us/documents/Tolkien/The Hobbit.epub",
            "deleting /mnt/us/Secret Shelf/Война и мир.epub: Permission denied",
            "open book removed: Some(\"/mnt/us/documents/Tolkien/The Hobbit.epub\")",
            "moved /mnt/us/documents/A.epub to /mnt/us/documents/B.epub",
            "opened /mnt/us/documents/Gwynne, John - Malice [Gwynne, John] (2024).epub: parse 186 ms",
            "ERROR ldomDocCache::openExisting - File Gwynne_John_Malice.epub.571d7876.0.cr3 is not found",
            "book \"The Secret Title\", authors \"Jane Doe\", language \"EN-US\"",
            "library folders changed: [\"/mnt/us/Secret Shelf\"]",
        ]
        .join("\n");
        // Lines and what the report shows of them, earlier versions' included.
        let redacted = [
            // Where a path ends: quotes, colons, commas and arrows don't end it.
            ("opened /mnt/us/documents/The Hitchhiker's Guide.epub: parse 1 ms", "opened <book 6>: parse 1 ms"),
            ("opened /mnt/us/documents/The Hitchhiker's Guide.epub: bad zip", "opened <book 6>: bad zip"),
            (r#"removed Some("/mnt/us/documents/O'Brian")"#, r#"removed Some("<book 7>")"#),
            (r#"removed Some("/mnt/us/documents/Sci-Fi: Best, of")"#, r#"removed Some("<book 8>")"#),
            (r#"removed Some("/mnt/us/documents/Say \"Hi\".epub")"#, r#"removed Some("<book 9>")"#),
            ("read /mnt/us/documents/Sci-Fi: Two: Denied (os error 13)", "read <book 10>: Denied (os error 13)"),
            ("moved /mnt/us/documents/D1 to /mnt/us/documents/D2", "moved <book 11> to <book 12>"),
            ("deleted /mnt/us/documents/Own.epub/Chapter.txt (files)", "deleted <book 13> (files)"),
            // Library folders themselves, and one whose name only starts like one.
            (
                r#"collection switch Some("/mnt/us/Secret Shelf"): 3 ms"#,
                r#"collection switch Some("<library folder>"): 3 ms"#,
            ),
            (r#"collection switch Some("/mnt/us/Cafe\u{301}"): 3 ms"#, r#"collection switch Some("<book 14>"): 3 ms"#),
            (
                "Couldn't read /mnt/us/Secret Shelf: Denied (os error 13)",
                "Couldn't read <library folder>: Denied (os error 13)",
            ),
            (
                "Couldn't read /mnt/us/documents: Denied (os error 13)",
                "Couldn't read /mnt/us/documents: Denied (os error 13)",
            ),
            ("opened /mnt/us/Secret Shelf 2/Two.epub: parse", "opened <book 15>: parse"),
            // Names outside library folders.
            ("web app: received Up.epub → /mnt/us/documents/Up.epub (id 1)", "web app: received <book 16> (id 1)"),
            (
                "web app: received A → B → C.epub → /mnt/us/documents/C.epub (id 2)",
                "web app: received <book 17> (id 2)",
            ),
            ("web app: received /mnt/us/Outside/Title.epub (files)", "web app: received <book 18> (files)"),
            ("web app: moved /mnt/us/Outside/E1 → /mnt/us/Outside/E2", "web app: moved <book 19> → <book 20>"),
            (
                "web app: deleted /mnt/us/verso-redesign/data/dictionaries/x.ifo",
                "web app: deleted /mnt/us/verso-redesign/data/dictionaries/x.ifo",
            ),
            ("loading /mnt/us/fonts/Font.ttf: bad", "loading /mnt/us/fonts/Font.ttf: bad"),
            ("[x] listing /mnt/us/Browsed: Denied (os error 13)", "[x] listing <book 21>: Denied (os error 13)"),
            (
                "web app: writing highlights zip entry Zip (1).md: full",
                "web app: writing highlights zip entry <redacted>: full",
            ),
            (
                "web app: refusing Ref in X.epub in /mnt/us/documents: not",
                "web app: refusing a name in /mnt/us/documents: not",
            ),
            ("File ABC_.epub_noname.571d7876.0.cr3 is not", "File <cache> is not"),
            // The device's name and addresses.
            ("mDNS: advertising my-private-kindle.local", "mDNS: advertising <redacted>"),
            (
                r#"Wi-Fi transfer: Ready at Some(192.168.1.23) as Some("my-private-kindle")"#,
                "Wi-Fi transfer: Ready at <redacted> as <redacted>",
            ),
            ("web app: preparing a connection from 192.168.1.23:5000: bad", "web app: preparing a connection: bad"),
            // Stored API keys and DeepL authorization headers never leak.
            (
                "Authorization: DeepL-Auth-Key 99999999-aaaa-bbbb-cccc-ddddeeeeffff:fx",
                "Authorization: DeepL-Auth-Key <redacted>",
            ),
            ("debug key 12345678-1234-1234-1234-1234567890ab:fx leaked", "debug key <redacted> leaked"),
            // So does the progress sync login.
            (
                "sync: shelf-owner at http://sync.example.lan:3000 key 0123456789abcdef0123456789abcdef",
                "sync: <redacted> at <redacted> key <redacted>",
            ),
            // Markdown (.md and .markdown) book paths and cache files.
            ("opened /mnt/us/documents/Field Notes.md: parse 3 ms", "opened <book 22>: parse 3 ms"),
            ("opened /mnt/us/documents/Long Essay.markdown: parse 5 ms", "opened <book 23>: parse 5 ms"),
            ("writing /mnt/us/documents/Draft.md.part: full", "writing <book 24>: full"),
            ("moved /mnt/us/documents/A.md to /mnt/us/documents/B.markdown", "moved <book 25> to <book 26>"),
            ("deleted /mnt/us/documents/Own.md/note.txt (files)", "deleted <book 27> (files)"),
            ("File Field_Notes.md.571d7876.0.cr3 is not", "File <cache> is not"),
            // PDF book paths.
            ("opened /mnt/us/documents/Tax Return 2025.PDF: crop", "opened <book 28>: crop"),
            ("writing /mnt/us/documents/Scan.pdf.part: full", "writing <book 29>: full"),
            // Comics.
            ("opened /mnt/us/documents/Saga 12.CBZ: crop", "opened <book 30>: crop"),
            ("writing /mnt/us/documents/Manga.cbt.part: full", "writing <book 31>: full"),
            // FB2 and TXT books; Verso's own report names stay readable.
            ("opened /mnt/us/documents/War and Peace.FB2: parse 9 ms", "opened <book 32>: parse 9 ms"),
            ("writing /mnt/us/documents/Tale.fb2.zip.part: full", "writing <book 33>: full"),
            ("opened /mnt/us/documents/Tale 2.fbz: parse", "opened <book 34>: parse"),
            ("opened /mnt/us/documents/Diary, 1999.txt: parse 2 ms", "opened <book 35>: parse 2 ms"),
            (
                "opened /mnt/us/documents/A.txt, crash report /mnt/us/verso-redesign/reports/crash-20261122-120000.txt",
                "opened <book 36>, crash report /mnt/us/verso-redesign/reports/crash-20261122-120000.txt",
            ),
            (
                "web app: received /mnt/us/documents/B.txt (files) /mnt/us/verso-redesign/reports/report-20261122-120000.txt",
                "web app: received <book 37> (files) /mnt/us/verso-redesign/reports/report-20261122-120000.txt",
            ),
        ];
        let lines: String = redacted.iter().map(|(line, _)| format!("{line}\n")).collect();
        fs::write(app.join("verso-redesign.log"), format!("{cur_log}\n{lines}")).unwrap();

        // Also create a crash report first so section 3 includes it.
        let collector = write_fake_collector(root);
        let crash_out = Command::new("sh")
            .arg(script_path())
            .args(["crash", "crash (SIGSEGV, code 139)"])
            .env("VERSO_STORAGE_ROOT", root)
            .env("VERSO_DATA", &data)
            .output()
            .unwrap();
        assert!(crash_out.status.success(), "{}", String::from_utf8_lossy(&crash_out.stderr));

        let out_file = root.join("out-report.txt");
        let rep = Command::new("sh")
            .arg(script_path())
            .args(["report", "--output", out_file.to_str().unwrap()])
            .env("VERSO_STORAGE_ROOT", root)
            .env("VERSO_DATA", &data)
            .env("VERSO_COLLECTOR", &collector)
            .output()
            .unwrap();
        assert!(rep.status.success(), "{}", String::from_utf8_lossy(&rep.stderr));

        let text = fs::read_to_string(&out_file).unwrap();

        // 1. All 5 sections present and in exact order.
        let sessions = text.find("== Sessions (newest last) ==").expect("sessions");
        let s1 = text.find("== 1. Verso version and settings ==").expect("section 1");
        let s2 = text.find("== 2. Update state ==").expect("section 2");
        let s3 = text.find("== 3. Crash reports ==").expect("section 3");
        let s4 =
            text.find("== 4. Logs (up to 1000 lines, safe diagnostic events; raw text omitted) ==").expect("section 4");
        let s5 = text.find("== 5. Hardware diagnostics ==").expect("section 5");
        assert!(sessions < s1 && s1 < s2 && s2 < s3 && s3 < s4 && s4 < s5, "sections out of order");

        // The summary has the sessions' key lines and nothing else.
        let summary: Vec<_> = text[sessions..s1].lines().filter(|l| !l.is_empty()).skip(1).collect();
        assert!(summary.len() >= 4, "every selected input retains an ordered event slot");
        assert!(summary.iter().any(|line| line.contains("launch-library")));
        assert!(summary.iter().any(|line| line.contains("frame-check")));
        assert!(summary.iter().any(|line| line.contains("session-end") && line.contains("bye")));

        // 2. Version, commit, settings summary without library folders, hostname or API keys.
        assert!(text.contains("Installed version: 0.1.0"));
        assert!(text.contains("Last session version: 0.1.0 (abc1234)"));
        assert!(text.contains("tap_zones: \"halves\""));
        assert!(text.contains("page_flash: 6"));
        assert!(text.contains("sleep_show: \"pictures\""));
        assert!(text.contains("translate_provider: \"deepl\""));
        assert!(text.contains("deepl_api_key: <redacted>"));
        assert!(
            text.contains(
                r#"progress_sync: {"on": true, "check": "manual", "send": "automatic", "send_every": 15, "wifi": "battery_10", "preset": "other"} (address, username and key redacted)"#
            ),
            "{text}"
        );
        for login in ["sync.example.lan", "shelf-owner", "0123456789abcdef"] {
            assert!(!text.contains(login), "progress sync login leaked into report:\n{text}");
        }
        assert!(!text.contains("12345678-1234-1234-1234-1234567890ab"), "DeepL API key leaked into report:\n{text}");
        assert!(!text.contains("99999999-aaaa-bbbb"), "DeepL-Auth-Key header leaked into report:\n{text}");
        assert!(!text.contains("Secret Shelf"), "library folder leaked into report:\n{text}");
        assert!(!text.contains("my-private-kindle"), "hostname leaked into report");

        // 3. Update state present.
        assert!(text.contains("Previous version (available to go back): 0.0.9"));
        assert!(text.contains("event=rollback cause=process-exit"));
        assert!(!text.contains("Private Book.epub"), "book in rollback.json leaked");
        assert!(!text.contains("opening /mnt/us/"), "raw rollback/log paths are omitted");

        // 4. Crash report listed and included.
        assert!(text.contains("--- Newest crash report: crash-"));
        assert!(text.contains("component=crash"));
        assert!(!text.contains("session frontlight:"));

        // 5. Book names redacted consistently; same book keeps same number.
        assert!(!text.contains("The Hobbit.epub"), "book name leaked");
        assert!(!text.contains("Война и мир.epub"), "Cyrillic book name leaked");
        assert!(!text.contains("A.epub") && !text.contains("B.epub"), "moved book names leaked");
        assert!(!text.contains("Gwynne"), "comma/paren/cache book name leaked:\n{text}");
        assert!(text.contains("[Raw log and historical report text omitted for credential privacy.]"));
        for (raw, _) in &redacted {
            assert!(!text.contains(raw), "unstructured raw log line must not be exported");
        }
        assert!(!text.contains("The Secret Title") && !text.contains("Jane Doe"));
        assert!(!text.contains("Ref in X.epub"));

        // 6. Diagnostics output included.
        assert!(text.contains("Fake hardware ok"));

        // A crash report of an earlier version, with part of a title left.
        let old = "Verso crash report - format 1\nEnded: old\n== Last 300 log lines ==\nopened <book 1>'s Guide.epub\n";
        fs::write(app.join("reports/crash-29990101-000000.txt"), old).unwrap();
        let rep = Command::new("sh")
            .arg(script_path())
            .args(["report", "--output", out_file.to_str().unwrap()])
            .env("VERSO_STORAGE_ROOT", root)
            .env("VERSO_DATA", &data)
            .env("VERSO_COLLECTOR", &collector)
            .output()
            .unwrap();
        assert!(rep.status.success());
        let text = fs::read_to_string(&out_file).unwrap();
        assert!(!text.contains("Ended: old") && !text.contains("'s Guide"), "old raw crash text is omitted:\n{text}");

        // 7. Original log on device still has real book names.
        let raw_log = fs::read_to_string(app.join("verso-redesign.log")).unwrap();
        assert!(raw_log.contains("The Hobbit.epub"));
        assert!(raw_log.contains("Война и мир.epub"));
    }

    #[test]
    fn short_deepl_secret_redaction_consumes_input_without_rescanning_placeholder() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let app = root.join(verso_update::identity::PREFIX);
        let data = app.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("settings.json"), r#"{"deepl_api_key":"a","progress_sync":{"username":"QX","key":"JZ"}}"#)
            .unwrap();
        fs::write(app.join("verso-redesign.log"), "aaaa\nuser QX, key JZ\n").unwrap();
        let collector = write_fake_collector(root);
        let output = root.join("report-short.txt");
        let result = Command::new("sh")
            .arg(script_path())
            .args(["report", "--output", output.to_str().unwrap()])
            .env("VERSO_STORAGE_ROOT", root)
            .env("VERSO_DATA", &data)
            .env("VERSO_COLLECTOR", collector)
            .output()
            .unwrap();
        assert!(result.status.success());
        let report = fs::read_to_string(output).unwrap();
        assert!(report.contains("Raw log and historical report text omitted"));
        assert!(!report.contains("aaaa"));
        assert!(!report.contains("QX") && !report.contains("JZ"));
    }

    #[test]
    fn report_projects_no_unknown_escaped_or_historical_credentials() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let app = root.join(verso_update::identity::PREFIX);
        let data = app.join("data");
        fs::create_dir_all(&data).unwrap();
        let collector = write_fake_collector(root);
        let fixtures = [
            r#"{"deepl\u005fapi_key":"escaped-canary","future":{"token":"future-canary"},"page_flash":6}"#,
            r#"{"deepl_api_key":"a","progress_sync":{"username":"}秘密\\\"unicode-canary","key":"KZ"},"future_secret":"unknown-canary"}"#,
            r#"{"progress_sync":{"key":"\u79d8\u5bc6","on":"malformed-canary"},"tap_zones":{"secret":"nested-canary"}}"#,
            r#"{"future":"malformed-canary","deepl_api_key":"unterminated"#,
        ];
        for fixture in fixtures {
            fs::write(data.join("settings.json"), fixture).unwrap();
            fs::write(app.join("verso-redesign.log"), "former-canary\nAuthorization: DeepL-Auth-Key old-canary\n{\"key\":\"escaped-canary\"}\n秘密 unicode-canary\n").unwrap();
            let output = root.join("report-safe.txt");
            let result = Command::new("sh")
                .arg(script_path())
                .args(["report", "--output", output.to_str().unwrap()])
                .env("VERSO_STORAGE_ROOT", root)
                .env("VERSO_DATA", &data)
                .env("VERSO_COLLECTOR", &collector)
                .output()
                .unwrap();
            assert!(result.status.success());
            let report = fs::read_to_string(output).unwrap();
            for canary in [
                "escaped-canary",
                "future-canary",
                "unicode-canary",
                "unknown-canary",
                "malformed-canary",
                "nested-canary",
                "former-canary",
                "old-canary",
                "秘密",
                "KZ",
                "unterminated",
            ] {
                assert!(!report.contains(canary), "credential canary escaped safe projection");
            }
            assert!(report.contains("Raw log and historical report text omitted"));
            assert!(report.contains("Fake hardware ok"));
            assert_eq!(fs::read_to_string(data.join("settings.json")).unwrap(), fixture);
        }
    }

    #[test]
    fn crash_reports_preserve_history_and_unseen_notice_tracks_dismissal() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let app = root.join(verso_update::identity::PREFIX);
        let data = app.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(
            app.join("verso-redesign.log"),
            "=== Verso session ===\nversion: 0.1.0 (deadbee)\n=== end session ===\n",
        )
        .unwrap();

        let mut created = Vec::new();
        for i in 1..=7 {
            let out = Command::new("sh")
                .arg(script_path())
                .args(["crash", &format!("crash #{i}")])
                .env("VERSO_STORAGE_ROOT", root)
                .env("VERSO_DATA", &data)
                .output()
                .unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            created.push(String::from_utf8_lossy(&out.stdout).trim().to_owned());
        }

        let reports: Vec<_> = fs::read_dir(app.join("reports"))
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().into_string().unwrap())
            .filter(|n| n.starts_with("crash-") && n.ends_with(".txt"))
            .collect();
        assert_eq!(reports.len(), 7, "report generation must retain owner history: {reports:?}");

        // Newest unseen crash is detected, then dismissed.
        // Point VERSO_STORAGE_ROOT via direct helper test using reports dir.
        let mut sorted = reports.clone();
        sorted.sort();
        let newest = sorted.last().unwrap().clone();
        // Verify newest file contains crash #7.
        let body = fs::read_to_string(app.join("reports").join(&newest)).unwrap();
        assert!(body.contains("event=fatal-signal"), "newest crash body:\n{body}");
        assert!(body.contains("Raw log and historical report text omitted"));

        // Verify seen marker logic directly on a data dir whose device root has reports.
        let dev_reports = data.join("device/verso-redesign/reports");
        fs::create_dir_all(&dev_reports).unwrap();
        fs::write(dev_reports.join("crash-20261122-120000.txt"), "old").unwrap();
        fs::write(dev_reports.join("crash-20261122-120005.txt"), "new").unwrap();
        let notice = newest_unseen_crash(&data).expect("unseen crash");
        assert_eq!(notice.filename, "crash-20261122-120005.txt");
        dismiss_crash(&data, &notice.filename).unwrap();
        assert_eq!(newest_unseen_crash(&data), None);

        // A newer crash shows the notice again.
        fs::write(dev_reports.join("crash-20261122-120010.txt"), "newer").unwrap();
        let notice2 = newest_unseen_crash(&data).expect("newer unseen crash");
        assert_eq!(notice2.filename, "crash-20261122-120010.txt");
    }

    #[test]
    fn diagnostics_and_crash_report_identify_kindle_model_without_leaking_serial() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        let app = root.join(verso_update::identity::PREFIX);
        let data = app.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(app.join("installed.json"), r#"{"format":1,"version":"0.1.0-beta.5","dev":false}"#).unwrap();
        fs::write(app.join("verso-redesign.log"), "2026-11-24 19:47:47 launcher: starting Verso (0.1.0-beta.5)\n")
            .unwrap();

        let usid = root.join("usid");
        let pv = root.join("prettyversion.txt");
        // Modern base32 serial: "11L" -> 0x434 (Kindle Oasis 3); trailing digits must never appear.
        fs::write(&usid, "G0011L9876543210\n").unwrap();
        fs::write(&pv, "Kindle 5.18.2.1.1 (4358970010)\n").unwrap();

        let collector = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/collect-diagnostics.sh");

        let id_out = Command::new("sh")
            .arg(&collector)
            .arg("--identity")
            .env("VERSO_USID_FILE", &usid)
            .env("VERSO_PRETTYVERSION_FILE", &pv)
            .output()
            .unwrap();
        assert!(id_out.status.success(), "{}", String::from_utf8_lossy(&id_out.stderr));
        let id_text = String::from_utf8_lossy(&id_out.stdout);
        assert!(id_text.contains("Kindle model: Kindle Oasis 3 (2019) (code 11L, id=0x434)"), "{id_text}");
        assert!(id_text.contains("Kindle firmware: Kindle 5.18.2.1.1 (4358970010)"), "{id_text}");
        assert!(id_text.contains("host libc: "), "{id_text}");
        assert!(!id_text.contains("9876543210"), "serial digits leaked:\n{id_text}");

        // Legacy hex serial: B0[17]... -> 0x17 (Kindle Paperwhite 2).
        let legacy_usid = root.join("usid-legacy");
        fs::write(&legacy_usid, "B017987654321012\n").unwrap();
        // A placeholder the firmware never filled in is dropped, the version kept.
        fs::write(&pv, "Kindle 5.18.5.0.1 (~~otaVersion~~)\n").unwrap();
        let leg_out = Command::new("sh")
            .arg(&collector)
            .arg("--identity")
            .env("VERSO_USID_FILE", &legacy_usid)
            .env("VERSO_PRETTYVERSION_FILE", &pv)
            .output()
            .unwrap();
        assert!(leg_out.status.success());
        let leg_text = String::from_utf8_lossy(&leg_out.stdout);
        assert!(leg_text.contains("Kindle model: Kindle Paperwhite 2 (2013) (code 17, id=0x17)"), "{leg_text}");
        assert!(leg_text.contains("Kindle firmware: Kindle 5.18.5.0.1\n"), "{leg_text}");
        assert!(!leg_text.contains("987654321012"), "legacy serial digits leaked:\n{leg_text}");

        // A Kobo: model from the version file's last three characters, no Kindle lines, no serial.
        let kobo_version = root.join("kobo-version");
        fs::write(&kobo_version, "N4181234567890,4.9.77,4.46.23852,4.9.77,4.9.77,00000000-0000-0000-0000-000000000391")
            .unwrap();
        let kobo_out = Command::new("sh")
            .arg(&collector)
            .arg("--identity")
            .env("VERSO_KOBO_VERSION_FILE", &kobo_version)
            .env("VERSO_USID_FILE", &usid)
            .output()
            .unwrap();
        let kobo_text = String::from_utf8_lossy(&kobo_out.stdout);
        assert!(
            kobo_text.contains("Kobo model: Kobo Clara BW (2024) (id 391)\nKobo firmware: 4.46.23852\n"),
            "{kobo_text}"
        );
        assert!(!kobo_text.contains("Kindle") && !kobo_text.contains("1234567890"), "{kobo_text}");
        fs::write(&pv, "Kindle 5.18.2.1.1 (4358970010)\n").unwrap();

        // Crash report embeds Installed version + Device identity even with no session header.
        let crash = Command::new("sh")
            .arg(script_path())
            .args(["crash", "crash (SIGSEGV, code 139)"])
            .env("VERSO_STORAGE_ROOT", root)
            .env("VERSO_DATA", &data)
            .env("VERSO_COLLECTOR", &collector)
            .env("VERSO_USID_FILE", &usid)
            .env("VERSO_PRETTYVERSION_FILE", &pv)
            .output()
            .unwrap();
        assert!(crash.status.success(), "{}", String::from_utf8_lossy(&crash.stderr));
        let crash_path = String::from_utf8_lossy(&crash.stdout).trim().to_owned();
        let crash_text = fs::read_to_string(&crash_path).unwrap();
        assert!(crash_text.contains("Installed version: 0.1.0-beta.5"), "{crash_text}");
        assert!(crash_text.contains("Kindle model: Kindle Oasis 3 (2019) (code 11L, id=0x434)"), "{crash_text}");
        assert!(crash_text.contains("Kindle firmware: Kindle 5.18.2.1.1 (4358970010)"), "{crash_text}");
        assert!(crash_text.contains("host libc: "), "{crash_text}");
        assert!(!crash_text.contains("9876543210"), "serial digits leaked into crash report:\n{crash_text}");
    }
}

#[cfg(test)]
mod diagnostic_parity {
    use super::*;
    #[test]
    fn production_reports_keep_ordered_actionable_fault_context_without_raw_payloads() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let app = root.join("verso-redesign");
        let data = app.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/kindle/verso/tools/report.sh");
        let fixtures = [
            (
                "verso::screens::settings::translate",
                "saving translation settings: No space left (os error 28)",
                "event=credential-save cause=disk-full",
                "metrics=errno:28",
            ),
            (
                "verso::store::position",
                "saving position: Read-only file system (os error 30)",
                "event=position-save cause=read-only",
                "component=position",
            ),
            (
                "verso::store",
                "reading record: Permission denied (os error 13)",
                "event=read cause=permission-denied",
                "metrics=errno:13",
            ),
            (
                "verso::online::worker",
                "online: translation: HTTP 401 after 25ms",
                "cause=authentication",
                "metrics=25ms",
            ),
            (
                "verso::dictionary::worker",
                "worker timed out waiting for result",
                "event=worker-timeout cause=timeout",
                "component=dictionary",
            ),
            (
                "verso::update",
                "rollback failed: Input/output error (os error 5)",
                "event=rollback cause=rollback-failed",
                "metrics=errno:5",
            ),
            (
                "verso::main",
                "frame check 2.0 s after the wake frame: framebuffer OVERWRITTEN in 3 of 40 rows, panel rows 100 to 200",
                "event=frame-check cause=frame-overwritten",
                "metrics=frame_check_2.0_s_after_the_wake_frame,overwritten=3_of_40_rows,_panel_rows_100_to_200",
            ),
            (
                "verso::main",
                "first touch 1.2 s after the wake frame",
                "event=display-timing",
                "metrics=first_touch_1.2_s_after_the_wake_frame",
            ),
            (
                "verso::platform::mdns",
                "mDNS: couldn't start the responder: No space left (os error 28)",
                "event=service-start-failed cause=disk-full",
                "metrics=errno:28",
            ),
            (
                "verso::transfer",
                "Wi-Fi transfer: port 8080 is in use",
                "event=listener-bind-failed cause=address-in-use",
                "component=transfer",
            ),
            (
                "verso::platform::wifi",
                "starting the Wi-Fi thread: Permission denied (os error 13)",
                "event=worker-failure cause=permission-denied",
                "component=platform",
            ),
        ];
        let log = fixtures
            .iter()
            .enumerate()
            .map(|(i, (target, msg, _, _))| format!("[2026-12-14T10:00:{i:02}.123Z ERROR {target}] {msg}\n"))
            .collect::<String>();
        let secrets = "former-canary 当前秘密 escaped-canary https://user:password-canary@private.invalid Authorization: secret-header SSH-PRIVATE-MATERIAL Personal-Book-Title";
        let header = "=== Verso session ===\nversion: 0.4.0 (b4f9cd93, static musl)\norientation: Portrait\nscreen: pw5 1236x1648 @ 300 dpi\n=== end session ===\n";
        std::fs::write(data.join("settings.json"), r#"{"deepl_api_key":"x","future":{"key":"unknown-canary"}}"#)
            .unwrap();
        std::fs::write(
            app.join("verso-redesign.log"),
            format!("{header}{log}{secrets}\nvrd-mdns [    1.1s] can't open the mDNS socket: Permission denied (os error 13)\nvrd-mdns [    1.2s] stopping: error; 3 queries for our name from 2 address(es)\n2026-12-14T10:01:00Z launcher: finishing an interrupted rollback\n2026-12-14T10:01:01Z launcher: the new version hasn't started after 12 s; stopping it\nOut of memory: Killed process 42 (Personal-Book-Title former-canary)\nAlignment trap: unknown module secret-header\nfatal signal: SIGSEGV (11) code=1 (SEGV_MAPERR)\n  #0 verso+0x1234\n"),
        )
        .unwrap();
        let collector = root.join("collector.sh");
        std::fs::write(&collector, "echo 'Hardware fixture: memory=1024 KiB'\n").unwrap();
        for mode in ["crash", "report"] {
            if mode == "report" {
                std::fs::rename(app.join("verso-redesign.log"), root.join("retained-original.log")).unwrap();
            }
            let output = Command::new("sh")
                .arg(&script)
                .arg(mode)
                .env("VERSO_STORAGE_ROOT", root)
                .env("VERSO_DATA", &data)
                .env("VERSO_COLLECTOR", &collector)
                .output()
                .unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let path = String::from_utf8(output.stdout).unwrap();
            let report = std::fs::read_to_string(path.trim()).unwrap();
            let mut cursor = 0;
            for (_, _, category, context) in fixtures {
                let found = report[cursor..].find(category).expect("failure remains actionable");
                cursor += found + category.len();
                assert!(report.contains(context), "typed context preserved: {context}");
            }
            for positive in [
                "2026-12-14T10:00:00",
                "event=kernel-fault cause=out-of-memory",
                "event=kernel-fault cause=alignment-fault",
                "detail=SIGSEGV",
                "cause=unmapped-address",
                "event=module-offset",
                "0:verso+0x1234",
                "0.4.0",
                "b4f9cd93",
                "static_musl",
                "metrics=elapsed:1.1s,errno:13",
                "event=service-stop cause=service-error detail=none metrics=elapsed:1.2s,queries:3,askers:2",
                "event=update-recovery cause=interrupted-rollback",
                "event=update-start-timeout cause=timeout detail=none metrics=12s",
            ] {
                assert!(report.contains(positive), "lost {positive}");
            }
            for secret in secrets.split_whitespace().chain(["unknown-canary"]) {
                assert!(!report.contains(secret), "raw sensitive field exported");
            }
        }
        assert!(std::fs::read_to_string(root.join("retained-original.log")).unwrap().contains(secrets));
    }
}
