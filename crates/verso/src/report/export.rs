//! Narrow Transfer copies of selected reports. The original is never edited.
//! Even format 3 is re-projected by the incumbent report.sh allowlist; headers
//! identify the input format, not trust. Unknown free-form detail stays local.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("../../../../dist/kindle/verso/tools/report.sh");
const INPUT_LIMIT: usize = 2 * 1024 * 1024;
const LINE_LIMIT: usize = 10_000;
const OUTPUT_LIMIT: u64 = 8 * 1024 * 1024;
static PROJECTING: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    Read,
    Unsupported,
    TooLarge,
    Changed,
    Busy,
    Projection,
    Stopped,
}

/// Only timestamped, top-level owner names are report selections. Attachments,
/// raw logs, temporary files and arbitrary .txt files have no download grant.
pub(crate) fn kind(name: &str) -> Option<&'static str> {
    let (kind, stamp) = if let Some(s) = name.strip_prefix("report-") {
        ("Problem report", s)
    } else {
        ("Crash report", name.strip_prefix("crash-")?)
    };
    let stamp = stamp.strip_suffix(".txt")?;
    let (stamp, suffix) = stamp.split_once('_').map_or((stamp, None), |(a, b)| (a, Some(b)));
    if stamp.len() != 15
        || stamp.as_bytes()[8] != b'-'
        || !stamp.bytes().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
        || suffix.is_some_and(|s| s.len() < 2 || s.len() > 8 || !s.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(kind)
}

/// Writes a bounded diagnostic projection to an already owned scratch file.
/// One projector at a time bounds host/device memory and child processes; the
/// incumbent HTTP server bounds concurrent streams. No raw input scratch exists.
pub(crate) fn project(mut source: File, output: &mut File, stopped: impl Fn() -> bool) -> Result<(), Failure> {
    let waiting = Instant::now() + Duration::from_secs(10);
    let _one = loop {
        match PROJECTING.try_lock() {
            Ok(one) => break one,
            Err(_) if stopped() => return Err(Failure::Stopped),
            Err(_) if Instant::now() >= waiting => return Err(Failure::Busy),
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    if stopped() {
        return Err(Failure::Stopped);
    }
    let before = source.metadata().map_err(|_| Failure::Read)?;
    if !before.is_file() || before.len() > INPUT_LIMIT as u64 {
        return Err(Failure::TooLarge);
    }
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        if stopped() {
            return Err(Failure::Stopped);
        }
        let n = source.read(&mut chunk).map_err(|_| Failure::Read)?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > INPUT_LIMIT {
            return Err(Failure::TooLarge);
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
    let after = source.metadata().map_err(|_| Failure::Read)?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err(Failure::Changed);
    }
    #[cfg(test)]
    if let Some(hook) = hooks().lock().unwrap().remove(&file_id(&source)) {
        hook.started.store(true, std::sync::atomic::Ordering::SeqCst);
        while !hook.release.load(std::sync::atomic::Ordering::SeqCst) {
            if stopped() {
                return Err(Failure::Stopped);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if hook.fail {
            return Err(Failure::Projection);
        }
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Failure::Unsupported)?;
    if text.contains('\0') || text.lines().count() > LINE_LIMIT {
        return Err(Failure::TooLarge);
    }
    let first = text.lines().next().ok_or(Failure::Unsupported)?;
    let (kind, format) = first
        .strip_prefix("Verso problem report - format ")
        .map(|v| ("Problem", v))
        .or_else(|| first.strip_prefix("Verso crash report - format ").map(|v| ("Crash", v)))
        .filter(|(_, v)| matches!(*v, "1" | "2" | "3"))
        .ok_or(Failure::Unsupported)?;
    writeln!(output, "Verso projected diagnostic copy\nType: {kind}; source format: {format}\nOnly recognized diagnostic events and scalar context follow. Unknown details and optional attachments are omitted. The original report remains unchanged.\n")
        .map_err(|_| Failure::Projection)?;
    let mut cmd = Command::new("sh");
    cmd.args(["-c", SCRIPT, "report.sh", "project"])
        .stdin(Stdio::piped())
        .stdout(output.try_clone().map_err(|_| Failure::Projection)?)
        .stderr(Stdio::null());
    // Killing the whole owned group also terminates the shell's awk child on Stop.
    // No other report builder or permanent report is part of this operation.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|_| Failure::Projection)?;
    let mut stdin = child.stdin.take().ok_or(Failure::Projection)?;
    let writer =
        match std::thread::Builder::new().name("verso-report-input".into()).spawn(move || stdin.write_all(&bytes)) {
            Ok(writer) => writer,
            Err(_) => {
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(Failure::Projection);
            }
        };
    let deadline = Instant::now() + Duration::from_secs(10);
    let result = loop {
        if stopped() {
            break Err(Failure::Stopped);
        }
        if Instant::now() >= deadline || output.metadata().map_or(true, |m| m.len() > OUTPUT_LIMIT) {
            break Err(Failure::Projection);
        }
        match child.try_wait() {
            Ok(Some(status)) => break if status.success() { Ok(()) } else { Err(Failure::Projection) },
            Err(_) => break Err(Failure::Projection),
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    if result.is_err() {
        #[cfg(unix)]
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        let _ = child.kill();
    }
    let _ = child.wait();
    let written = writer.join().map_err(|_| Failure::Projection)?;
    result?;
    written.map_err(|_| Failure::Projection)?;
    if stopped() {
        return Err(Failure::Stopped);
    }
    if output.metadata().map_or(true, |m| m.len() > OUTPUT_LIMIT) {
        return Err(Failure::Projection);
    }
    output.seek(SeekFrom::Start(0)).map_err(|_| Failure::Projection)?;
    Ok(())
}

#[cfg(test)]
pub(crate) struct Hook {
    pub started: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub release: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub fail: bool,
}

#[cfg(test)]
fn file_id(file: &File) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata().unwrap();
    (meta.dev(), meta.ino())
}

#[cfg(test)]
fn hooks() -> &'static Mutex<std::collections::HashMap<(u64, u64), Hook>> {
    static HOOKS: std::sync::OnceLock<Mutex<std::collections::HashMap<(u64, u64), Hook>>> = std::sync::OnceLock::new();
    HOOKS.get_or_init(Default::default)
}

#[cfg(test)]
pub(crate) fn intercept(
    path: &std::path::Path,
    fail: bool,
) -> (std::sync::Arc<std::sync::atomic::AtomicBool>, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    hooks()
        .lock()
        .unwrap()
        .insert(file_id(&File::open(path).unwrap()), Hook { started: started.clone(), release: release.clone(), fail });
    (started, release)
}
