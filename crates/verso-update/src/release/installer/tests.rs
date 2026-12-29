//! Run the generated script against a disposable storage tree. Only the
//! test rewrites firmware paths. No test environment switches ship.
use super::*;
use crate::release::{PackOptions, ZipLayout, pack};
use std::{
    os::unix::fs::{PermissionsExt, symlink},
    process::{Command, Output},
};

const LIBRARY_ENTRY: &str = include_str!("../../../../../dist/kindle/documents/Verso.sh");
const TEST_APP: &str = r#"#!/bin/sh
[ "$1" = --check-writer ] && [ -d data ] && echo writer-locked
"#;
const TEST_VERIFIER: &str = r#"#!/bin/sh
dir="$2/verso-redesign/update/.install/payload/verso-redesign/update/verified/$3"
[ $# = 6 ] && [ "$1" = --install ] && [ "$6" = 1.0.0-beta.1 ] && [ "$(cat "$dir/latest.json")" = manifest ] &&
    [ "$(cat "$dir/latest.json.minisig")" = signature ]
"#;
const PROTECTED: &[&str] = &[
    "verso/data/settings.json",
    "verso/verso",
    "documents/Verso.sh",
    "documents/epub/book.epub",
    "extensions/verso/menu.json",
    "koreader/settings.reader.lua",
    "verso-redesign/data/settings.json",
    "verso-redesign/data/books/notes.json",
    "verso-redesign/data/statistics.json",
    "verso-redesign/data/cre/custom.css",
    "verso-redesign/fonts/My font.ttf",
    "verso-redesign/update/verified/other/latest.json",
];

fn put(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn fixture(dir: &Path) -> (Manifest, String) {
    let specs: Vec<ComponentSpec> = serde_json::from_str(COMPONENTS).unwrap();
    let stage = dir.join("stage");
    // Make even a half ZIP larger than a buffered head(1) write on Linux.
    let sample: String = (0..1024u32).map(|i| sha256_hex(&i.to_le_bytes())).collect();
    let launcher = format!(
        "RELEASE_VERIFIER_SHA256={}\nPIN_TOOL_SHA256={}\n",
        sha256_hex(TEST_VERIFIER.as_bytes()),
        sha256_hex(b"pin")
    );
    for (path, text) in [
        ("app/verso-redesign", TEST_APP),
        ("launcher/verso-redesign.sh", launcher.as_str()),
        ("launcher/tools/vrd-pin", "pin"),
        ("launcher/tools/vrd-verify", TEST_VERIFIER),
        ("tools/vrd-mdns", "helper"),
        ("scriptlet/Verso Redesign.sh", LIBRARY_ENTRY),
        ("kual/menu.json", "menu"),
        ("kual/config.xml", "config"),
        ("fonts/Literata-Regular.ttf", "font"),
        ("licenses/license $(echo bad).txt", sample.as_str()),
        ("crengine-data/epub.css", "stylesheet"),
    ] {
        put(&stage.join(path), text);
    }
    let specs: Vec<_> = specs.into_iter().filter(|s| s.required).collect();
    let manifest = pack(&PackOptions {
        specs: &specs,
        stage: &stage,
        out: &dir.join("release"),
        version: "1.0.0-beta.1".parse().unwrap(),
        released: "2026-12-01".into(),
        notes: "Test".into(),
        kpm: None,
        zip: ZipLayout::Kindle,
    })
    .unwrap();
    (manifest, launcher)
}

#[test]
fn only_reviewed_images_and_distributed_destinations_enter_the_pair() {
    let dir = tempfile::tempdir().unwrap();
    let (manifest, launcher) = fixture(dir.path());
    let stage = dir.path().join("stage");
    let approved = sha256_hex(TEST_APP.as_bytes());
    let check = |m, hash, source| payload(&stage, m, hash, source);
    assert!(check(&manifest, None, &launcher).is_err());
    assert!(check(&manifest, Some(&approved), "RELEASE_VERIFIER_SHA256=").is_err());
    let mut redirected = manifest.clone();
    redirected.components.iter_mut().find(|c| c.id == "crengine-data").unwrap().install = "verso-redesign/data".into();
    assert!(check(&redirected, Some(&approved), &launcher).is_err());
    assert!(!allowed("launcher", "data/.writer.lock"));
    assert!(!allowed("scriptlet", "Verso.sh"));
    assert!(!allowed("app", "data/settings.json"));
    assert!(check(&manifest, Some(&approved), &launcher).is_ok());
    put(&stage.join("app/verso-redesign"), "changed");
    assert!(check(&manifest, Some(&approved), &launcher).is_err());
}

struct Device {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    script: String,
    zip: std::path::PathBuf,
    entries: Entries,
}

impl Device {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let (manifest, launcher) = fixture(&base);
        let app_hash = sha256_hex(TEST_APP.as_bytes());
        let mut entries = payload(&base.join("stage"), &manifest, Some(&app_hash), &launcher).unwrap();
        let proof = format!("{}/{app_hash}", admission::PROOFS);
        entries.insert(format!("{proof}/latest.json"), (b"manifest\n".to_vec(), MODE_FILE));
        entries.insert(format!("{proof}/latest.json.minisig"), (b"signature\n".to_vec(), MODE_FILE));
        let root = base.join("storage");
        fs::create_dir(&root).unwrap();
        let docs = root.join("documents");
        write_pair(&docs, &manifest.version, &entries).unwrap();
        assert_eq!(fs::read_dir(&docs).unwrap().count(), 2);
        assert!(write_pair(&docs, &manifest.version, &entries).is_err());
        let zip = docs.join(zip_name(&manifest.version));
        let private = root.join("tmp");
        fs::create_dir(&private).unwrap();
        let bin = root.join("bin");
        // Enter through the Library parent. SH_Integration is still active
        // while it waits, including when the worker reports an error.
        for (name, body) in [
            (
                "lipc-get-prop",
                r#"case "$2" in
    activeApp)
        if [ -f left ]; then
            rm left
            echo com.lab126.KPPMainApp
        elif [ -f app ]; then
            cat app
        else
            echo com.notmarek.shell_integration.launcher
        fi ;;
    state) if [ -f asleep ]; then echo screenSaver; else echo active; fi ;;
    battLevel) if [ -f low ]; then echo 19; else echo 80; fi ;;
    enable) if [ -f wifi ]; then echo 1; else echo 0; fi ;;
esac"#,
            ),
            ("pidof", "[ \"$1\" = sh_integration_launcher ]"),
            ("setsid", "exec \"$@\""),
            ("sleep", "echo wait \"$1\" >> display"),
            ("sync", "exit 0"),
            // Never consult the host network, even on a missing-ZIP regression.
            ("curl", "echo called >> network; exit 1"),
            ("eips", "exit 0"),
        ] {
            put(&bin.join(name), &format!("#!/bin/sh\n{body}\n"));
        }
        if cfg!(target_os = "macos") {
            put(&bin.join("sha256sum"), "#!/bin/sh\nexec /usr/bin/shasum -a 256 \"$@\"\n");
        }
        let script = fs::read_to_string(docs.join(SCRIPT))
            .unwrap()
            .replace("/sys/class/graphics/fb0/virtual_size", "virtual_size")
            .replace("ROOT=/mnt/us", &format!("ROOT='{}'", root.display()))
            .replace("TMP=/tmp/verso-redesign", "TMP=\"$ROOT/tmp\"")
            .replace("PATH=/usr/sbin:", &format!("PATH='{}':/usr/sbin:", bin.display()));
        for path in PROTECTED {
            put(&root.join(path), path);
        }
        Self { _temp: temp, root, script, zip, entries }
    }

    fn online() -> Self {
        let device = Self::new();
        let root = &device.root;
        fs::rename(&device.zip, root.join("asset")).unwrap();
        put(&root.join("wifi"), "");
        put(&root.join("bin/sleep"), "#!/bin/sh\nif [ \"$1\" = 1 ]; then /bin/sleep 0.02; fi\n");
        put(
            &root.join("bin/curl"),
            r#"#!/bin/sh
echo "$*" >> network
case "$(cat response 2>/dev/null)" in
    offline) exit 6 ;;
    interrupted) cat asset; exit 18 ;;
    short) head -c 512 asset ;;
    large) cat asset; echo excess ;;
    corrupt) wc -c <asset | awk '{for (i=0;i<$1;i++) printf "x"}' ;;
    drained) touch low; cat asset ;;
    slow)
        half=$(( $(wc -c <asset) / 2 ))
        head -c "$half" asset
        # Wait for the first in-flight frame instead of racing the UI.
        n=0
        while ! grep -Fq 'GitHub  [#' display; do
            n=$((n + 1))
            [ "$n" -lt 150 ] || exit 28
            /bin/sleep 0.02
        done
        tail -c "+$((half + 1))" asset ;;
    *) cat asset ;;
esac
"#,
        );
        device
    }

    fn run(&self) -> Output {
        let path = self.root.join("documents").join(SCRIPT);
        put(&path, &self.script);
        let output = Command::new("/bin/sh").arg(&path).current_dir(&self.root).env_clear().output().unwrap();
        for path in PROTECTED {
            assert_eq!(fs::read_to_string(self.root.join(path)).unwrap(), *path);
        }
        output
    }

    fn install(&self) {
        let original = fs::read(&self.zip).ok();
        let output = self.run();
        assert!(output.status.success(), "{output:?}");
        for (path, (bytes, _)) in &self.entries {
            assert_eq!(&fs::read(self.root.join(path)).unwrap(), bytes, "{path}");
        }
        assert!(!self.root.join("verso-redesign/update/.install").exists());
        assert!(!self.root.join("tmp/verso-launcher.lock").exists());
        assert_eq!(fs::read(&self.zip).ok(), original);
        assert!(self.root.join("documents").join(SCRIPT).exists());
    }
}

#[test]
fn fresh_install_reinstall_and_conflicting_receipt() {
    fn cover(script: &str) -> &str {
        script.lines().take(6).find_map(|line| line.strip_prefix("# Icon: data:image/png;base64,iVBOR")).unwrap()
    }
    let device = Device::new();
    // SH_Integration reads only the first six lines. Both entries can be on screen together.
    assert_ne!(cover(&device.script), cover(LIBRARY_ENTRY));
    device.install();
    device.install();
    let proof = device.root.join(admission::PROOFS).join(sha256_hex(TEST_APP.as_bytes())).join("latest.json");
    fs::remove_file(&proof).unwrap();
    assert!(!device.run().status.success());
    assert!(!proof.exists());
    put(&proof, "older proof");
    assert!(!device.run().status.success());
    assert_eq!(fs::read_to_string(proof).unwrap(), "older proof");
}

#[test]
fn prefer_documents_then_root_and_leave_both_local_copies_alone() {
    let device = Device::new();
    put(&device.root.join("wifi"), "");
    let root_zip = device.root.join(device.zip.file_name().unwrap());
    let good = fs::read(&device.zip).unwrap();
    let mut bad = good.clone();
    bad[0] ^= 1;
    fs::write(&root_zip, &good).unwrap();
    put(&device.root.join("bin/cp"), "#!/bin/sh\necho \"$1\" >> copies\nexec /bin/cp \"$@\"\n");
    device.install();
    let copies = fs::read_to_string(device.root.join("copies")).unwrap();
    assert_eq!(copies.lines().next().unwrap(), device.zip.to_str().unwrap());

    for bytes in [&bad[..], b"short"] {
        fs::write(&device.zip, bytes).unwrap();
        device.install();
    }
    fs::remove_file(&device.zip).unwrap();
    device.install();
    assert_eq!(fs::read(&root_zip).unwrap(), good);
    fs::write(&root_zip, &bad).unwrap();
    assert!(!device.run().status.success());
    fs::remove_file(&root_zip).unwrap();
    symlink(&device.zip, root_zip).unwrap();
    assert!(!device.run().status.success());
    assert!(!device.root.join("network").exists());
}

#[test]
fn missing_local_pair_downloads_only_the_pinned_release_and_shows_progress() {
    let device = Device::online();
    let root = &device.root;
    put(&root.join("bin/eips_v2"), "#!/bin/sh\necho \"$*\" >> display\n");
    put(&root.join("response"), "slow");
    device.install();
    let size = fs::metadata(root.join("asset")).unwrap().len();
    let url = "https://github.com/thienel/Verso/releases/download/v1.0.0-beta.1/verso-redesign-1.0.0-beta.1.zip";
    let request = fs::read_to_string(root.join("network")).unwrap();
    assert_eq!(request.lines().count(), 1);
    assert!(request.starts_with("-q --silent --fail --location --max-redirs 4 "));
    assert!(request.contains("--proto =https --proto-redir =https --interface if!wlan0 "));
    assert!(request.contains("--connect-timeout 12 --max-time 180 "));
    assert!(request.ends_with(&format!("--max-filesize {size} {url}\n")));
    let trace = fs::read_to_string(root.join("display")).unwrap();
    assert!(trace.contains("Downloading ZIP") && trace.contains("GitHub  [..........]   0%"));
    assert!(trace.contains("GitHub  [##########] 100%"));
    assert!((3..=11).contains(&trace.matches("GitHub  [").count()), "{trace}");
    assert!(trace.contains("Checking ZIP") && trace.contains("Checking signature"));
    assert!(trace.ends_with("Returning to Library...\n"));
    assert!(!root.join(device.zip.file_name().unwrap()).exists());
}

#[test]
fn failed_downloads_leave_the_installed_reader_intact_and_allow_retry() {
    let device = Device::online();
    let root = &device.root;
    put(&root.join(APP), "working app");
    put(&root.join(LAUNCHER), "working launcher");
    put(&root.join("bin/df"), "#!/bin/sh\necho 'disk 1 1 0 100% /'\n");
    assert!(!device.run().status.success());
    assert!(!root.join("network").exists());
    fs::remove_file(root.join("bin/df")).unwrap();
    for response in ["offline", "interrupted", "short", "large", "corrupt", "drained"] {
        put(&root.join("response"), response);
        assert!(!device.run().status.success(), "{response}");
        assert_eq!(fs::read_to_string(root.join(APP)).unwrap(), "working app");
        assert_eq!(fs::read_to_string(root.join(LAUNCHER)).unwrap(), "working launcher");
        assert!(!root.join("verso-redesign/update/.install").exists());
        assert!(fs::read_dir(root.join("tmp")).unwrap().next().is_none());
    }
    assert_eq!(fs::read_to_string(root.join("network")).unwrap().lines().count(), 6);
    fs::remove_file(root.join("response")).unwrap();
    fs::remove_file(root.join("low")).unwrap();
    device.install();
}

#[test]
fn library_parent_waits_for_the_last_install_frame_and_cleanup() {
    let device = Device::new();
    let root = &device.root;
    let screen = root.join("display");
    let recorder = "#!/bin/sh\necho \"$*\" >> display\n";
    put(&root.join("bin/eips_v2"), recorder);
    put(&root.join("app"), "app://tech.hackerdude.shell_integration.launcher");
    put(&root.join("bin/lipc-set-prop"), recorder);
    put(&root.join("virtual_size"), "1236,1648\n");
    device.install();
    let trace = fs::read_to_string(&screen).unwrap();
    let rows: Vec<_> = trace.lines().collect();
    assert_eq!(rows[0], "clear");
    assert!(rows[1].starts_with("text --scale 8 ") && rows[1].ends_with("Verso Redesign"));
    for (i, row) in rows[3..11].iter().enumerate() {
        let y = (i + 4) * 96;
        assert!(row.starts_with(&format!("text --scale 6 -x 96 -y {y} {}/8  ", i + 1)), "{row}");
    }
    assert_eq!(rows[11], "clear");
    assert!(rows[12].ends_with("Installed") && rows[13].ends_with("Returning to Library..."));
    assert_eq!(&rows[14..], ["wait 2"]);
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);

    // A second tap must not clear the active installer's screen.
    fs::write(&screen, "").unwrap();
    let lock = root.join("tmp/verso-launcher.lock");
    put(&lock, &std::process::id().to_string());
    assert!(!device.run().status.success());
    assert!(!fs::read_to_string(&screen).unwrap().contains("clear"));
    fs::remove_file(lock).unwrap();

    fs::remove_file(&device.zip).unwrap();
    let trace_before = fs::read_to_string(&screen).unwrap();
    assert!(!device.run().status.success());
    let trace = fs::read_to_string(&screen).unwrap();
    let failed = &trace[trace_before.len()..];
    assert!(failed.contains("Install stopped") && failed.contains("Wi-Fi") && failed.contains("matching ZIP"));
    assert!(!root.join("network").exists());
    assert!(!failed.contains("2/8") && !failed.contains("Installed"));
    assert!(failed.ends_with("wait 6\n"));
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
}

#[test]
fn leaving_the_scriptlet_stops_drawing_but_not_installation() {
    let device = Device::new();
    let root = &device.root;
    for marker in ["left", "asleep"] {
        fs::write(root.join("display"), "").unwrap();
        put(
            &root.join("bin/eips_v2"),
            &format!("#!/bin/sh\necho \"$*\" >> display\ncase \"$*\" in *'Checking Kindle') touch {marker} ;; esac\n"),
        );
        device.install();
        let trace = fs::read_to_string(root.join("display")).unwrap();
        assert!(trace.ends_with("1/8  Checking Kindle\n"), "{marker}: {trace}");
    }
}

#[test]
fn display_failure_falls_back_to_classic_rows_or_stdout() {
    let device = Device::new();
    let bin = device.root.join("bin");
    put(&bin.join("eips_v2"), "#!/bin/sh\nexit 1\n");
    put(&bin.join("eips"), "#!/bin/sh\necho \"$*\" >> classic\n");
    device.install();
    let trace = fs::read_to_string(device.root.join("classic")).unwrap();
    assert!(trace.starts_with("-c\n3 2 Verso Redesign\n"));
    assert!(trace.contains("3 22 8/8  Saving changes\n-c\n3 2 Installed"));
    put(&bin.join("eips"), "#!/bin/sh\nexit 1\n");
    // Run the private copy directly to inspect its otherwise redirected stdout.
    let worker = device.root.join("tmp/verso-launcher-12345.sh");
    put(&worker, &device.script);
    let output = Command::new("/bin/sh")
        .arg(worker)
        .arg(std::process::id().to_string())
        .current_dir(&device.root)
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().ends_with("Installed.\n"));
}

#[test]
fn reject_unsafe_inputs_before_replacing_a_development_build() {
    let mut device = Device::new();
    let root = &device.root;
    put(&root.join(LAUNCHER), "dev");
    let lock = root.join("tmp/verso-launcher.lock");
    let pid = std::process::id().to_string();
    put(&lock, &pid);
    assert!(!device.run().status.success());
    assert_eq!(fs::read_to_string(&lock).unwrap(), pid);
    fs::remove_file(lock).unwrap();
    for (file, body) in
        [("lipc-get-prop", "echo 19"), ("pidof", "[ \"$1\" = verso ]"), ("df", "echo 'disk 1 1 0 100% /'")]
    {
        let command = root.join("bin").join(file);
        let original = fs::read(&command).ok();
        put(&command, &format!("#!/bin/sh\n{body}\n"));
        assert!(!device.run().status.success(), "{file}");
        if let Some(old) = original { fs::write(command, old).unwrap() } else { fs::remove_file(command).unwrap() }
    }
    for state in ["journal-install", "previous", "download", "trial", ".install/owner"] {
        let path = root.join("verso-redesign/update").join(state);
        put(&path, "unfinished");
        assert!(!device.run().status.success(), "{state}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "unfinished");
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(root.join("verso-redesign/update/.install")).unwrap();
    let link = root.join("verso-redesign/bin");
    symlink(root.join("verso"), &link).unwrap();
    assert!(!device.run().status.success());
    assert!(!root.join("verso/vrd-mdns").exists());
    fs::remove_file(link).unwrap();
    let good = fs::read(&device.zip).unwrap();
    fs::remove_file(&device.zip).unwrap();
    assert!(!device.run().status.success());
    fs::write(&device.zip, b"broken").unwrap();
    assert!(!device.run().status.success());
    fs::write(&device.zip, good).unwrap();
    let original = device.script.clone();
    device.script = original.replace("1.0.0-beta.1' ||", "1.0.0-beta.2' ||");
    assert!(!device.run().status.success());
    device.script = original.replace("--check-writer", "--invalid");
    assert!(!device.run().status.success());
    device.script = original;
    assert_eq!(fs::read_to_string(root.join(LAUNCHER)).unwrap(), "dev");
    device.install();
}

#[test]
fn failed_move_rolls_back_and_a_killed_install_can_resume() {
    let device = Device::new();
    let root = &device.root;
    for path in [APP, LAUNCHER, "documents/Verso Redesign.sh", "verso-redesign/installed.json"] {
        put(&root.join(path), "dev");
    }
    let shim = root.join("bin/mv");
    for failure in ["exit 1", "kill -9 \"$PPID\"; exit 1"] {
        put(
            &shim,
            &format!(
                "#!/bin/sh\ncase \"$*\" in */payload/verso-redesign/verso-redesign\\ *) {failure} ;; esac\nexec /bin/mv \"$@\"\n"
            ),
        );
        assert!(!device.run().status.success());
        if failure == "exit 1" {
            for path in [APP, LAUNCHER, "documents/Verso Redesign.sh", "verso-redesign/installed.json"] {
                assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "dev");
            }
            assert!(!root.join("verso-redesign/data/cre/epub.css").exists());
        } else {
            assert!(!root.join(LAUNCHER).exists());
            assert!(root.join("verso-redesign/update/.install/old").is_dir());
        }
    }
    fs::remove_file(shim).unwrap();
    // A failed network retry must leave the interrupted install's backups available.
    put(&root.join("wifi"), "");
    fs::rename(&device.zip, root.join("offline")).unwrap();
    assert!(!device.run().status.success());
    assert!(root.join("network").exists());
    let work = root.join("verso-redesign/update/.install");
    assert_eq!(fs::read_to_string(work.join("old").join(LAUNCHER)).unwrap(), "dev");
    assert!(!work.join("archive.zip").exists());
    fs::rename(root.join("offline"), &device.zip).unwrap();
    device.install();
}
