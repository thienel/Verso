//! Only reviewed Redesign release keys and the separate catalog key are
//! eligible. An upstream sync may add other public keys to this tree.
use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("keys");
    println!("cargo:rerun-if-changed={}", dir.display());
    // Compare key material, ignoring the untrusted comment in each .pub file.
    let mut seen = std::collections::HashSet::new();
    for name in ["main.pub", "backup.pub"] {
        let path = dir.join(name);
        if path.try_exists().unwrap() {
            let original = fs::read_to_string(path).unwrap();
            seen.insert(original.lines().nth(1).unwrap().trim().to_owned());
        }
    }
    let mut out = String::new();
    for (constant, folder, names) in [
        ("CATALOG_KEYS", dir.clone(), &["catalog"][..]),
        ("RELEASE_KEYS", dir.join("redesign"), &["main", "backup"][..]),
    ] {
        writeln!(out, "pub const {constant}: &[(&str, &str)] = &[").unwrap();
        for name in names {
            let path = folder.join(format!("{name}.pub"));
            if !path.try_exists().unwrap() {
                continue;
            }
            assert!(path.symlink_metadata().unwrap().is_file(), "{} must be a regular file", path.display());
            let key = fs::read_to_string(&path).unwrap();
            assert!(
                key.lines().count() == 2 && minisign_verify::PublicKey::decode(&key).is_ok(),
                "{} must be an Ed25519 minisign public key",
                path.display()
            );
            assert!(
                seen.insert(key.lines().nth(1).unwrap().trim().to_owned()),
                "{} reuses another key",
                path.display()
            );
            writeln!(out, "    ({name:?}, {key:?}),").unwrap();
        }
        out.push_str("];\n");
    }
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("keys.rs"), out).unwrap();
}
