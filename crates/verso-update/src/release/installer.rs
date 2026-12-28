//! Finalize a Kindle install only after signing. The provisional ZIP from
//! pack predates the signature, so never read it or publish it as this pair.
use super::{
    ComponentSpec, Installed, MODE_FILE, Manifest, Platform, Version, collect_install_entries, sha256_hex,
    verified_assets, write_zip, zip_name,
};
use crate::{admission, identity};
use anyhow::{Context, Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const SCRIPT: &str = "Install Verso Redesign.sh";
const TEMPLATE: &str = include_str!("../../../../dist/kindle/installer.sh.in");
const BOOTSTRAP: &str = include_str!("../../../../dist/launcher/shared.sh");
const COMPONENTS: &str = include_str!("../../../../dist/components.json");
const APP: &str = "verso-redesign/verso-redesign";
const LAUNCHER: &str = "verso-redesign/verso-redesign.sh";
const VERIFY: &str = "verso-redesign/tools/vrd-verify";
const PIN: &str = "verso-redesign/tools/vrd-pin";
type Entries = BTreeMap<String, (Vec<u8>, u32)>;

pub fn build(release: &Path, stage: &Path, version: &Version, out: &Path) -> Result<()> {
    let keys = crate::release_keys();
    ensure!(keys.len() == 2, "installer requires both Redesign release keys");
    let (manifest, bytes, signature) =
        verified_assets(release, &release.join("latest.json.minisig"), &keys, Platform::Kindle)?;
    ensure!(&manifest.version == version, "unexpected signed version");
    let approved = std::env::var("VERSO_REDESIGN_REVIEWED_APP_SHA256").ok();
    let mut entries = payload(stage, &manifest, approved.as_deref(), BOOTSTRAP)?;
    let assembled = include_str!("../../../../dist/kindle/verso/verso.sh").replace("# @include shared.sh\n", BOOTSTRAP);
    ensure!(entries[LAUNCHER].0 == assembled.as_bytes(), "launcher differs from the reviewed checkout");
    ensure!(
        entries["documents/Verso Redesign.sh"].0
            == include_bytes!("../../../../dist/kindle/documents/Verso.sh").as_slice(),
        "Library entry differs from the reviewed checkout"
    );
    let proof = format!("{}/{}", admission::PROOFS, sha256_hex(&entries[APP].0));
    entries.insert(format!("{proof}/latest.json"), (bytes, MODE_FILE));
    entries.insert(format!("{proof}/latest.json.minisig"), (signature.into_bytes(), MODE_FILE));
    write_pair(out, version, &entries)
}

// A signing key alone cannot expand the installer's write set to user files.
// In particular, only the bundled reading resources live below data/.
fn allowed(component: &str, file: &str) -> bool {
    match component {
        "app" => matches!(file, "verso-redesign" | "LICENSE" | "NOTICE.md"),
        "launcher" => matches!(
            file,
            "verso-redesign.sh"
                | "tools/report.sh"
                | "tools/collect-diagnostics.sh"
                | "tools/vrd-pin"
                | "tools/vrd-verify"
        ),
        "scriptlet" => file == "Verso Redesign.sh",
        "kual" => matches!(file, "config.xml" | "menu.json"),
        "tools" => matches!(
            file,
            "vrd-mdns" | "vrd-titlebar" | "vrd-dropbear" | "vrd-sftp" | "LICENSE-dropbear" | "LICENCE-openssh"
        ),
        "crengine-data" => matches!(file, "epub.css" | "html5.css") || file.starts_with("hyph/"),
        "fonts" => file.starts_with("Literata-") && !file.contains('/'),
        "licenses" => true,
        _ => false,
    }
}

fn payload(stage: &Path, manifest: &Manifest, approved: Option<&str>, reviewed: &str) -> Result<Entries> {
    let specs: Vec<ComponentSpec> = serde_json::from_str(COMPONENTS)?;
    let mut required = Vec::new();
    let mut paths = BTreeSet::new();
    for c in manifest.components.iter().filter(|c| c.required) {
        ensure!(
            specs.iter().any(|s| s.required && s.id == c.id && s.install == c.install),
            "unexpected installer component {}",
            c.id
        );
        required.push(c.id.as_str());
        for file in &c.files {
            let path = format!("{}/{}", c.install, file.path);
            ensure!(
                identity::owns(&path) && allowed(&c.id, &file.path) && paths.insert(path.to_lowercase()),
                "unexpected or duplicate installer destination {path}"
            );
        }
    }
    ensure!(required.len() == specs.iter().filter(|s| s.required).count(), "incomplete installer");
    ensure!(admission::signing_review(manifest, approved), "check VERSO_REDESIGN_REVIEWED_APP_SHA256");
    let installed = Installed::from_manifest(manifest, &required, false);
    let entries = collect_install_entries(stage, manifest, &installed)?;
    for path in [
        APP,
        LAUNCHER,
        PIN,
        VERIFY,
        "documents/Verso Redesign.sh",
        "extensions/verso-redesign/menu.json",
        "extensions/verso-redesign/config.xml",
    ] {
        ensure!(entries.contains_key(path), "missing {path}");
    }
    ensure!(
        admission::targets_bootstrap(manifest, &sha256_hex(&entries[LAUNCHER].0), &sha256_hex(&entries[VERIFY].0)),
        "missing executable bootstrap"
    );
    let launcher = std::str::from_utf8(&entries[LAUNCHER].0)?;
    for (prefix, path) in [("RELEASE_VERIFIER_SHA256=", VERIFY), ("PIN_TOOL_SHA256=", PIN)] {
        let pin = format!("{prefix}{}", sha256_hex(&entries[path].0));
        for source in [reviewed, launcher] {
            let mut lines = source.lines().filter(|l| l.starts_with(prefix));
            ensure!(lines.next() == Some(pin.as_str()) && lines.next().is_none(), "unreviewed {path}");
        }
    }
    Ok(entries)
}

fn write_pair(out: &Path, version: &Version, entries: &Entries) -> Result<()> {
    // Never replace an existing pair, a staging tree or the signed release.
    fs::create_dir(out).with_context(|| format!("need a fresh output directory {}", out.display()))?;
    let zip = out.join(zip_name(version));
    let result = (|| -> Result<()> {
        write_zip(entries, &zip)?;
        let bytes = fs::read(&zip)?;
        let mut kib = bytes.len().div_ceil(1024) + 8192;
        let mut files = String::new();
        for (path, (data, _)) in entries {
            kib += data.len().div_ceil(1024) + 32;
            files.push_str(&format!("{}  {path}\n", sha256_hex(data)));
        }
        // Insert paths last, as literal data in a quoted here-document.
        let library = std::str::from_utf8(&entries["documents/Verso Redesign.sh"].0)?;
        let icon = library
            .lines()
            .take(6)
            .find(|line| line.starts_with("# Icon: data:image/png;base64,"))
            .context("missing Library icon")?;
        let script = TEMPLATE
            .replace("# @ICON@", icon)
            .replace("@VERSION@", &version.to_string())
            .replace("@ZIP@", &sha256_hex(&bytes))
            .replace("@APP@", &sha256_hex(&entries[APP].0))
            .replace("@LAUNCHER@", &sha256_hex(&entries[LAUNCHER].0))
            .replace("@VERIFY@", &sha256_hex(&entries[VERIFY].0))
            .replace("@KIB@", &kib.to_string())
            .replace("@TMP_KIB@", &((entries[APP].0.len() + entries[VERIFY].0.len()).div_ceil(1024) + 2048).to_string())
            .replace("@FILES@\n", &files);
        fs::write(out.join(SCRIPT), script)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(out.join(SCRIPT));
        let _ = fs::remove_file(zip);
        let _ = fs::remove_dir(out);
    }
    result
}

#[cfg(test)]
mod tests;
