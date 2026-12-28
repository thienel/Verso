//! Authorization for a Kindle application outside the bootstrap's legacy pins.
//! Cache only public signed bytes, independent of the replaceable slots. The
//! trusted verifier checks them again at every activation, including rollback.
use crate::{MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, MODE_EXEC, Manifest, Platform, identity, stage, verify_manifest};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "latest.json";
const SIGNATURE: &str = "latest.json.minisig";
pub(crate) const PROOFS: &str = "verso-redesign/update/verified";

/// Verified network response. Re-serializing the parsed manifest would lose
/// the exact signed bytes. The verifier has no signing secret or network access.
#[derive(Debug, PartialEq, Eq)]
pub struct SignedRelease {
    manifest: Manifest,
    bytes: Vec<u8>,
    signature: String,
}

impl SignedRelease {
    pub fn verify(bytes: Vec<u8>, signature: String, keys: &[&str], platform: Platform) -> Result<Self, crate::Error> {
        let manifest = verify_manifest(&bytes, &signature, keys, platform)?;
        Ok(Self { manifest, bytes, signature })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// An identical retry is harmless. Refuse a conflict before downloading
    /// archives, even if a later release reuses this image with new metadata.
    pub fn can_retain(&self, root: &Path) -> io::Result<()> {
        self.destination(root).map(|_| ())
    }

    fn destination(&self, root: &Path) -> io::Result<(PathBuf, bool)> {
        let digest = executable(&self.manifest, "app", identity::PREFIX).ok_or(io::ErrorKind::InvalidData)?;
        let parent = root.join(PROOFS);
        let dir = parent.join(digest);
        if !identity::no_symlinks(&dir) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let exists = dir.try_exists()?;
        if exists
            && (read(&dir.join(MANIFEST), MAX_MANIFEST_BYTES)? != self.bytes
                || read(&dir.join(SIGNATURE), MAX_SIGNATURE_BYTES)? != self.signature.as_bytes())
        {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        Ok((dir, exists))
    }

    /// Publish the pair together before publishing the staged plan. Never
    /// overwrite another image's evidence or follow a redirected path.
    pub fn retain(&self, root: &Path) -> io::Result<()> {
        let (dir, exists) = self.destination(root)?;
        let parent = root.join(PROOFS);
        fs::create_dir_all(&parent)?;
        stage::sync_dir(&root.join(stage::UPDATE_DIR))?;
        if !exists {
            let pending = dir.with_extension(format!("pending.{}", std::process::id()));
            fs::create_dir(&pending)?;
            let result = (|| {
                for (name, bytes) in [(MANIFEST, self.bytes.as_slice()), (SIGNATURE, self.signature.as_bytes())] {
                    let mut f = File::create_new(pending.join(name))?;
                    f.write_all(bytes)?;
                    f.sync_all()?;
                }
                stage::sync_dir(&pending)?;
                fs::rename(&pending, &dir)
            })();
            if let Err(error) = result {
                if identity::no_symlinks(&pending) {
                    let _ = fs::remove_file(pending.join(MANIFEST));
                    let _ = fs::remove_file(pending.join(SIGNATURE));
                    let _ = fs::remove_dir(pending);
                }
                return Err(error);
            }
        }
        stage::sync_dir(&parent)
    }
}

fn executable<'a>(manifest: &'a Manifest, id: &str, path: &str) -> Option<&'a str> {
    let component = manifest.component(id)?;
    if !component.required || component.install != identity::PREFIX {
        return None;
    }
    component.files.iter().find(|f| f.path == path && f.mode == MODE_EXEC).map(|f| f.sha256.as_str())
}

/// A reviewer must identify the application separately when signing a
/// Kindle release that could grant execution via the trusted verifier.
#[cfg(feature = "release")]
pub fn signing_review(manifest: &Manifest, approved: Option<&str>) -> bool {
    executable(manifest, "launcher", "tools/vrd-verify").is_none()
        || executable(manifest, "app", identity::PREFIX).is_some_and(|app| Some(app) == approved)
}

/// Match the exact independently provisioned launcher and verifier. A catalog,
/// ordinary signed package or a different bootstrap cannot grant admission.
pub fn targets_bootstrap(manifest: &Manifest, launcher: &str, verifier: &str) -> bool {
    executable(manifest, "launcher", "verso-redesign.sh") == Some(launcher)
        && executable(manifest, "launcher", "tools/vrd-verify") == Some(verifier)
}

fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !identity::no_symlinks(path) || !path.is_file() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

/// The caller supplies the SHA-256 of its private image. Authenticate the
/// receipt from scratch. A new install also has to match the plan's version.
/// A later resource-only update can advance installed.json without changing
/// the executable, so live and recovery admission use its exact digest.
pub fn admits(root: &Path, digest: &str, launcher: &str, verifier: &str, version: &str) -> bool {
    admits_with_keys(root, digest, launcher, verifier, version, &crate::release_keys())
}

/// A full install replaces the inventory. Don't downgrade, overwrite
/// unreadable metadata or silently drop separately installed modules.
/// Dev builds list all staged modules, even unused ones. Their files stay
/// on disk while the first release claims only its required components.
pub fn admits_install(root: &Path, digest: &str, launcher: &str, verifier: &str, version: &str) -> bool {
    let stage = root.join("verso-redesign/update/.install/payload");
    load(&stage, digest, &crate::release_keys()).is_some_and(|m| {
        targets_bootstrap(&m, launcher, verifier) && version == m.version.to_string() && can_replace_inventory(root, &m)
    })
}

fn can_replace_inventory(root: &Path, manifest: &Manifest) -> bool {
    let path = root.join(crate::INSTALLED_PATH);
    if !identity::no_symlinks(&path) {
        return false;
    }
    if matches!(path.try_exists(), Ok(false)) {
        return true;
    }
    let Some(current) = read(&path, MAX_MANIFEST_BYTES).ok().and_then(|b| crate::Installed::parse(&b).ok()) else {
        return false;
    };
    current.version <= manifest.version
        && current.components.iter().all(|old| {
            manifest.component(&old.id).is_some_and(|new| old.install == new.install && (new.required || current.dev))
        })
}

fn admits_with_keys(root: &Path, digest: &str, launcher: &str, verifier: &str, version: &str, keys: &[&str]) -> bool {
    load(root, digest, keys).is_some_and(|m| {
        targets_bootstrap(&m, launcher, verifier) && (version.is_empty() || version == m.version.to_string())
    })
}

fn load(root: &Path, digest: &str, keys: &[&str]) -> Option<Manifest> {
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let dir = root.join(PROOFS).join(digest);
    let bytes = read(&dir.join(MANIFEST), MAX_MANIFEST_BYTES).ok()?;
    let signature = String::from_utf8(read(&dir.join(SIGNATURE), MAX_SIGNATURE_BYTES).ok()?).ok()?;
    let manifest = verify_manifest(&bytes, &signature, keys, Platform::Kindle).ok()?;
    (executable(&manifest, "app", identity::PREFIX)? == digest).then_some(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn offline_install_preserves_unknown_newer_and_optional_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join(crate::INSTALLED_PATH);
        let mut m = Manifest::parse(include_bytes!("../testdata/redesign/admission/latest.json")).unwrap();
        assert!(can_replace_inventory(root, &m));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"unreadable").unwrap();
        assert!(!can_replace_inventory(root, &m));
        let mut old = crate::Installed::from_manifest(&m, &["app", "launcher"], false);
        let save = |old: &crate::Installed| fs::write(&path, serde_json::to_vec(old).unwrap()).unwrap();
        save(&old);
        assert!(can_replace_inventory(root, &m));
        old.version.major += 1;
        save(&old);
        assert!(!can_replace_inventory(root, &m));
        old.version = m.version.clone();
        m.components.iter_mut().find(|c| c.id == "launcher").unwrap().required = false;
        save(&old);
        assert!(!can_replace_inventory(root, &m));
        old.dev = true;
        save(&old);
        assert!(can_replace_inventory(root, &m));
        old.components[0].install = "verso".into();
        save(&old);
        assert!(!can_replace_inventory(root, &m));
    }

    #[test]
    fn signed_images_require_the_reviewed_bootstrap_and_install_version() {
        let key = include_str!("../testdata/redesign/admission/test.pub");
        let release = SignedRelease::verify(
            include_bytes!("../testdata/redesign/admission/latest.json").to_vec(),
            include_str!("../testdata/redesign/admission/latest.json.minisig").into(),
            &[key],
            Platform::Kindle,
        )
        .unwrap();
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let image = crate::sha256_hex(b"app");
        let launcher = crate::sha256_hex(b"launcher");
        let verifier = crate::sha256_hex(b"verifier");
        #[cfg(feature = "release")]
        {
            assert!(!signing_review(release.manifest(), None));
            assert!(!signing_review(release.manifest(), Some(&verifier)));
            assert!(signing_review(release.manifest(), Some(&image)));
        }
        let accepts = |l: &str, v: &str, version: &str| admits_with_keys(dir, &image, l, v, version, &[key]);
        assert!(!accepts(&launcher, &verifier, ""));
        release.can_retain(dir).unwrap();
        assert!(!dir.join(PROOFS).exists());
        release.retain(dir).unwrap();
        assert!(accepts(&launcher, &verifier, "1.0.0-beta.2"));
        assert!(accepts(&launcher, &verifier, ""));
        assert!(!accepts(&launcher, &verifier, "1.0.0-beta.1"));
        assert!(!accepts(&image, &verifier, ""));
        assert!(!accepts(&launcher, &image, ""));
        let path = dir.join(PROOFS).join(&image).join(SIGNATURE);
        fs::write(&path, b"changed").unwrap();
        assert!(!accepts(&launcher, &verifier, ""));
        assert!(release.can_retain(dir).is_err());
        assert!(release.retain(dir).is_err());
        assert_eq!(fs::read(path).unwrap(), b"changed");
    }

    #[test]
    fn a_receipt_is_reverified_and_bound_to_the_candidate_even_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let key = include_str!("../testdata/redesign/test.pub");
        let release = SignedRelease::verify(
            include_bytes!("../testdata/redesign/latest.json").to_vec(),
            include_str!("../testdata/redesign/latest.json.minisig").into(),
            &[key],
            Platform::Kindle,
        )
        .unwrap();
        let digest = executable(release.manifest(), "app", identity::PREFIX).unwrap().to_owned();
        release.retain(root).unwrap();
        release.retain(root).unwrap();
        drop(release);
        let m = load(root, &digest, &[key]).unwrap();
        assert!(!targets_bootstrap(&m, "", ""));
        assert!(load(root, &digest, &[]).is_none());
        assert!(load(root, &digest, &[include_str!("../testdata/redesign/other.pub")]).is_none());
        let dir = root.join(PROOFS).join(&digest);
        let other = "0".repeat(64);
        let renamed = root.join(PROOFS).join(&other);
        fs::rename(&dir, &renamed).unwrap();
        assert!(load(root, &other, &[key]).is_none());
        fs::rename(&renamed, &dir).unwrap();
        let file = dir.join(MANIFEST);
        let original = root.join("original");
        fs::rename(&file, &original).unwrap();
        symlink(&original, &file).unwrap();
        assert!(load(root, &digest, &[key]).is_none());
        fs::remove_file(&file).unwrap();
        fs::write(&file, b"{}").unwrap();
        assert!(load(root, &digest, &[key]).is_none());
        fs::write(&file, vec![0; MAX_MANIFEST_BYTES + 1]).unwrap();
        assert!(load(root, &digest, &[key]).is_none());
    }
}
