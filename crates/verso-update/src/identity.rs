//! Development fork identity and destination policy. Wire formats, component
//! hashes and signature trust remain upstream-compatible; authorization does not.
use std::path::{Component, Path};

pub const PREFIX: &str = "verso-redesign";
pub const DISPLAY: &str = "Verso Redesign";
pub const RUNTIME: &str = "/tmp/verso-redesign";

/// No development binary may fetch or apply official releases or catalogs.
/// Unit fixtures exercise the existing crypto/recovery machinery separately.
pub const NETWORK_UPDATES: bool = false;

/// A file owned by the fork, relative to the platform install anchor.
pub fn owns(path: &str) -> bool {
    crate::is_safe_path(path)
        && path.split('/').all(unambiguous)
        && (path.starts_with("verso-redesign/")
            || path.starts_with("extensions/verso-redesign/")
            || matches!(path, "documents/Verso Redesign.sh" | "nm/verso-redesign" | "kfmon/config/verso-redesign.ini"))
}

// FAT trims trailing dots/spaces and accepts short-name aliases. Local update
// plans must not use an alternative spelling to leave their lexical namespace.
fn unambiguous(part: &str) -> bool {
    !part.ends_with(['.', ' ']) && !part.contains('~')
}

/// Refuse any existing symlink in a writable path, including its ancestors.
/// This keeps a copied install from redirecting writes into stock storage.
pub fn no_symlinks(path: &Path) -> bool {
    path.ancestors().all(|p| {
        (cfg!(target_os = "macos") && matches!(p.to_str(), Some("/tmp" | "/var")))
            || !std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// Development overrides must never resolve into stock state or libraries.
pub fn writable(path: &Path) -> bool {
    let folded = path.to_string_lossy().to_ascii_lowercase();
    let folded = Path::new(&folded);
    !path.components().any(|c| {
        matches!(c, Component::ParentDir)
            || matches!(c, Component::Normal(s) if {
                let part = s.to_string_lossy();
                !unambiguous(&part) || ["verso", "verso-cache", "verso-simulator"].iter().any(|name| part.eq_ignore_ascii_case(name))
            })
    }) && !folded.starts_with("/mnt/us/documents")
        && !folded.starts_with("/mnt/us/koreader")
        && no_symlinks(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_and_redirected_destinations_are_refused() {
        for p in [
            "verso/data/x",
            "documents/Verso.sh",
            "extensions/verso/menu.json",
            "verso-redesign/../verso/x",
            "verso-redesign/.. /verso/x",
            "verso-redesign/fonts./x",
            "verso-redesign/FONTS~1/x",
        ] {
            assert!(!owns(p), "{p}");
        }
        for p in ["verso-redesign/data/x", "documents/Verso Redesign.sh", "extensions/verso-redesign/menu.json"] {
            assert!(owns(p), "{p}");
        }
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("alias");
        std::os::unix::fs::symlink(dir.path(), &link).unwrap();
        assert!(!writable(&link.join("data/new")));
        assert!(!writable(Path::new("/mnt/us/verso/data")));
        assert!(!writable(Path::new("/mnt/us/Verso/data")));
        assert!(!writable(Path::new("/mnt/us/verso./data")));
        assert!(!writable(Path::new("/mnt/us/documents/book.epub")));
        assert!(!writable(Path::new("/mnt/us/Documents/book.epub")));
        assert!(writable(&dir.path().join("verso-redesign/data")));
        assert!(!std::hint::black_box(NETWORK_UPDATES));
    }
}
