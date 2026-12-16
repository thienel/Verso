//! Disposable reports through production API/auth/server/projector owners.
use super::*;
use crate::report::export;

const NAME: &str = "report-20261216-120000.txt";
const CANARIES: &str = "old-password-canary current-key-canary escaped-secret-canary private-user-canary SSH-PRIVATE-MATERIAL https://user:secret@private.invalid Personal-Book-Title";

fn fixture(env: &Env, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let dir = env.root.join("verso-redesign/reports");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn url(name: &str) -> String {
    format!("/api/files/download?path=verso-redesign/reports/{}", encode(name))
}

fn no_scratch(env: &Env) {
    assert!(
        !fs::read_dir(env.store.root())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".verso-scratch-"))
    );
}

#[test]
fn current_and_legacy_reports_are_reprojected_without_trusting_the_header() {
    let env = Env::new();
    for format in ["1", "2", "3"] {
        for kind in ["problem", "crash"] {
            let original = format!(
                "Verso {kind} report - format {format}\n{CANARIES}\n[2026-12-16T10:00:00.000Z ERROR verso::store::position] saving position: No space left (os error 28) {CANARIES}\nfatal signal: SIGSEGV (11) code=1 (SEGV_MAPERR)\n  #0 verso+0x1234\n"
            );
            let source = fixture(&env, NAME, &original);
            for _ in 0..2 {
                let (status, headers, body) = env.req("GET", &url(NAME), b"");
                assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
                assert!(headers.contains("X-Verso-Report-Projection: diagnostic-events"));
                assert!(headers.contains("projected-report-20261216-120000.txt"));
                let body = String::from_utf8(body).unwrap();
                assert!(body.contains(&format!("source format: {format}")));
                assert!(body.contains("event=position-save cause=disk-full"));
                assert!(body.contains("event=fatal-signal cause=unmapped-address"));
                assert!(body.contains("0:verso+0x1234"));
                for canary in CANARIES.split_whitespace() {
                    assert!(!body.contains(canary), "secret escaped whole-report projection");
                }
                assert_eq!(fs::read_to_string(&source).unwrap(), original);
                no_scratch(&env);
            }
        }
    }
}

#[test]
fn actual_generated_report_retrieval_and_generation_failure_preserve_history() {
    let env = Env::new();
    let tools = env.root.join("verso-redesign/tools");
    fs::create_dir_all(&tools).unwrap();
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/kindle/verso/tools/report.sh"),
        tools.join("report.sh"),
    )
    .unwrap();
    fs::write(tools.join("collect-diagnostics.sh"), format!("printf '%s\\n' '{CANARIES}'\n")).unwrap();
    let history = fixture(&env, "crash-20260101-000000.txt", format!("Verso crash report - format 1\n{CANARIES}\n"));
    let history_bytes = fs::read(&history).unwrap();
    fs::write(
        env.root.join("verso-redesign/verso-redesign.log"),
        format!(
            "[2026-12-16T10:00:00.000Z ERROR verso::store] saving record: No space left (os error 28) {CANARIES}\n"
        ),
    )
    .unwrap();
    let output = std::process::Command::new("sh")
        .arg(tools.join("report.sh"))
        .arg("report")
        .env("VERSO_STORAGE_ROOT", &env.root)
        .env("VERSO_DATA", env.store.root())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let generated = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim());
    let name = generated.file_name().unwrap().to_str().unwrap();
    let bytes = fs::read(&generated).unwrap();
    assert!(bytes.starts_with(b"Verso problem report - format 3\n"));
    let (status, _, body) = env.req("GET", &url(name), b"");
    assert_eq!(status, 200);
    assert!(String::from_utf8_lossy(&body).contains("cause=disk-full"));
    for canary in CANARIES.split_whitespace() {
        assert!(!String::from_utf8_lossy(&body).contains(canary));
    }
    assert_eq!(fs::read(&generated).unwrap(), bytes);
    // A failed actual builder invocation cannot touch existing history.
    fs::write(env.root.join("blocked"), "not a directory").unwrap();
    let output = std::process::Command::new("sh")
        .arg(tools.join("report.sh"))
        .args(["report", "--output"])
        .arg(env.root.join("blocked/report.txt"))
        .env("VERSO_STORAGE_ROOT", &env.root)
        .env("VERSO_DATA", env.store.root())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read(&generated).unwrap(), bytes);
    assert_eq!(fs::read(&history).unwrap(), history_bytes);
    no_scratch(&env);
}

#[test]
fn report_selection_missing_unreadable_unsupported_and_limits_are_distinct() {
    let env = Env::with_developer(true);
    assert_eq!(env.list("verso-redesign/reports").1["entries"], json!([]));
    assert_eq!(env.req("GET", &url(NAME), b"").0, 404);
    for (name, text, expected) in [
        (NAME, "unknown report - format 9\nraw-secret", 415),
        ("diagnostics.txt", "Verso problem report - format 3\nraw-secret", 415),
        ("mdns.log", "Verso problem report - format 3\nraw-secret", 415),
        ("report-20261216-120000.txt.tmp", "raw-secret", 415),
    ] {
        fixture(&env, name, text);
        let (status, headers, body) = env.req("GET", &url(name), b"");
        assert_eq!(status, expected);
        assert!(!headers.contains("Content-Disposition"));
        assert!(!String::from_utf8_lossy(&body).contains("raw-secret"));
    }
    fixture(&env, NAME, vec![b'a'; 2 * 1024 * 1024 + 1]);
    assert_eq!(env.req("GET", &url(NAME), b"").0, 413);
    fixture(&env, NAME, b"Verso problem report - format 3\n\xff");
    assert_eq!(env.req("GET", &url(NAME), b"").0, 415);
    let source = fixture(&env, NAME, "Verso problem report - format 3\n");
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&source, fs::Permissions::from_mode(0o0)).unwrap();
    assert_eq!(env.req("GET", &url(NAME), b"").0, 500);
    fs::set_permissions(&source, fs::Permissions::from_mode(0o600)).unwrap();
    fs::create_dir_all(source.parent().unwrap().join("nested")).unwrap();
    fs::copy(&source, source.parent().unwrap().join("nested").join(NAME)).unwrap();
    assert_eq!(env.req("GET", &url(&format!("nested/{NAME}")), b"").0, 415);
    let alias = source.with_file_name("crash-20261216-120000.txt");
    std::os::unix::fs::symlink(&source, &alias).unwrap();
    assert_eq!(env.req("GET", &url(alias.file_name().unwrap().to_str().unwrap()), b"").0, 415);
    assert_eq!(env.req("GET", "/api/files/download?path=verso-redesign/data/settings.json", b"").0, 404);
    no_scratch(&env);
}

fn wait_started(started: &AtomicBool) {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !started.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn evict(env: &Env) {
    for _ in 0..32 {
        assert_eq!(
            env.raw("POST /api/login HTTP/1.1\r\nHost: verso.local\r\nX-Verso-Request: 1\r\n", br#"{"code":"4827"}"#).0,
            200
        );
    }
}

#[test]
fn failed_projection_and_auth_expiry_before_headers_leave_no_copy_or_history_change() {
    let env = Env::new();
    let source = fixture(&env, NAME, format!("Verso problem report - format 3\n{CANARIES}\n"));
    let original = fs::read(&source).unwrap();
    let (_, release) = export::intercept(&source, true);
    release.store(true, Ordering::SeqCst);
    let (status, headers, _) = env.req("GET", &url(NAME), b"");
    assert_eq!(status, 500);
    assert!(!headers.contains("Content-Disposition"));
    no_scratch(&env);
    let (started, release) = export::intercept(&source, false);
    std::thread::scope(|scope| {
        let pending = scope.spawn(|| env.req("GET", &url(NAME), b""));
        wait_started(&started);
        evict(&env);
        release.store(true, Ordering::SeqCst);
        assert_eq!(pending.join().unwrap().0, 401);
    });
    assert_eq!(env.req("GET", &url(NAME), b"").0, 401);
    assert_eq!(fs::read(&source).unwrap(), original);
    no_scratch(&env);
}

#[test]
fn stop_during_report_preparation_joins_and_cleans_only_scratch() {
    let mut env = Env::new();
    let source = fixture(&env, NAME, "Verso problem report - format 3\n");
    let (started, release) = export::intercept(&source, false);
    let addr = env.server.addr();
    let cookie = env.cookie.clone();
    let pending = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(addr).unwrap();
        write!(
            stream,
            "GET {} HTTP/1.1\r\nHost: verso.local\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n",
            url(NAME)
        )
        .unwrap();
        let mut out = Vec::new();
        let _ = stream.read_to_end(&mut out);
    });
    wait_started(&started);
    let now = std::time::Instant::now();
    env.server.stop();
    release.store(true, Ordering::SeqCst);
    pending.join().unwrap();
    assert!(now.elapsed() < Duration::from_secs(2));
    assert!(source.is_file());
    no_scratch(&env);
}

#[test]
fn report_stop_after_projector_spawn_terminates_child_without_touching_source() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join(NAME);
    let original = "Verso problem report - format 3\nsynthetic-secret-canary\n";
    fs::write(&source, original).unwrap();
    let mut output = fs::File::create(dir.path().join("owned-scratch")).unwrap();
    let checks = std::cell::Cell::new(0);
    let result = export::project(fs::File::open(&source).unwrap(), &mut output, || {
        checks.set(checks.get() + 1);
        checks.get() >= 4 // first post-spawn Stop check, following snapshot reads
    });
    assert_eq!(result, Err(export::Failure::Stopped));
    assert_eq!(fs::read_to_string(source).unwrap(), original);
}

#[test]
fn interrupted_report_builder_removes_only_its_owned_temporary_file() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("verso-redesign");
    fs::create_dir_all(app.join("reports")).unwrap();
    let history = app.join("reports/crash-20260101-000000.txt");
    fs::write(&history, "historical-owner-report").unwrap();
    let marker = dir.path().join("collecting");
    let collector = dir.path().join("collector.sh");
    fs::write(&collector, format!("touch '{}'\nsleep 1\n", marker.display())).unwrap();
    let mut child = Command::new("sh")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dist/kindle/verso/tools/report.sh"))
        .arg("report")
        .env("VERSO_STORAGE_ROOT", dir.path())
        .env("VERSO_DATA", app.join("data"))
        .env("VERSO_COLLECTOR", collector)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        assert!(std::time::Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        libc::kill(child.id() as i32, libc::SIGTERM);
    }
    assert!(!child.wait().unwrap().success());
    assert_eq!(fs::read_to_string(history).unwrap(), "historical-owner-report");
    assert_eq!(fs::read_dir(app.join("reports")).unwrap().count(), 1);
}
