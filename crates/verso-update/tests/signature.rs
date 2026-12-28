//! Signature checks against fixtures signed with the minisign tool (see
//! testdata/README.md).
use verso_update::{Error, Platform, Version, trusted_comment, verify_catalog};

/// The Kindle's check, as most tests here use it.
fn verify_manifest(manifest: &[u8], signature: &str, keys: &[&str]) -> Result<verso_update::Manifest, Error> {
    verso_update::verify_manifest(manifest, signature, keys, Platform::Kindle)
}

const MANIFEST: &[u8] = include_bytes!("../testdata/redesign/latest.json");
const SIG: &str = include_str!("../testdata/redesign/latest.json.minisig");
const SIG_OTHER: &str = include_str!("../testdata/redesign/latest.json.other.minisig");
const SIG_COMMENT: &str = include_str!("../testdata/redesign/latest.json.comment.minisig");
const ORIGINAL: &[u8] = include_bytes!("../testdata/latest.json");
const ORIGINAL_KEY: &str = include_str!("../testdata/test.pub");
const SIG_LEGACY: &str = include_str!("../testdata/latest.json.legacy.minisig");
const TEST_KEY: &str = include_str!("../testdata/redesign/test.pub");
const OTHER_KEY: &str = include_str!("../testdata/redesign/other.pub");
const CATALOG: &[u8] = include_bytes!("../testdata/catalog.json");
const CATALOG_SIG: &str = include_str!("../testdata/catalog.json.minisig");
const CATALOG_SIG_RELEASE: &str = include_str!("../testdata/catalog.json.release.minisig");
const SIG_CATALOG_KEY: &str = include_str!("../testdata/latest.json.catalog.minisig");
const CATALOG_KEY: &str = include_str!("../testdata/catalog.pub");

#[test]
fn good_signature() {
    let m = verify_manifest(MANIFEST, SIG, &[TEST_KEY]).unwrap();
    assert_eq!(m.version.to_string(), "0.3.0");
    assert_eq!(m.components.len(), 2);
    // A bare base64 key works as well as a .pub file.
    let bare = TEST_KEY.lines().nth(1).unwrap();
    verify_manifest(MANIFEST, SIG, &[bare]).unwrap();
}

#[test]
fn backup_key() {
    // Either built-in key may sign, in any order.
    verify_manifest(MANIFEST, SIG_OTHER, &[TEST_KEY, OTHER_KEY]).unwrap();
    verify_manifest(MANIFEST, SIG, &[OTHER_KEY, TEST_KEY]).unwrap();
}

#[test]
fn wrong_key() {
    assert_eq!(verify_manifest(MANIFEST, SIG, &[OTHER_KEY]), Err(Error::UnknownKey));
    assert_eq!(verify_manifest(MANIFEST, SIG_OTHER, &[TEST_KEY]), Err(Error::UnknownKey));
    assert_eq!(verify_manifest(MANIFEST, SIG, &[]), Err(Error::NoKeys));
    assert_eq!(verify_manifest(MANIFEST, SIG, &["not a key"]), Err(Error::BadKey));
}

#[test]
fn tampered_manifest() {
    let text = std::str::from_utf8(MANIFEST).unwrap();
    for tampered in [
        text.replace("Faster page turns.", "Faster page turns!"),
        text.replace("\"0.3.0\"", "\"0.4.0\""),
        // Even whitespace: the signature covers the raw bytes.
        text.replacen("\n", "\n ", 1),
        format!("{text}\n"),
    ] {
        assert_eq!(verify_manifest(tampered.as_bytes(), SIG, &[TEST_KEY]), Err(Error::BadSignature));
    }
}

#[test]
fn tampered_signature() {
    // The trusted comment is covered by the global signature.
    let relabelled =
        SIG.replace("trusted comment: verso-redesign 0.3.0 kindle", "trusted comment: verso-redesign 0.9.0 kindle");
    assert_eq!(verify_manifest(MANIFEST, &relabelled, &[TEST_KEY]), Err(Error::BadSignature));
    assert_eq!(verify_manifest(MANIFEST, "garbage", &[TEST_KEY]), Err(Error::BadSignatureFile));
    let mut lines: Vec<String> = SIG.lines().map(str::to_string).collect();
    lines[1] = lines[1].replacen('A', "B", 1);
    assert!(verify_manifest(MANIFEST, &lines.join("\n"), &[TEST_KEY]).is_err());
}

#[test]
fn trusted_comment_must_name_the_version() {
    // A genuine signature whose comment names another release: an old
    // manifest relabelled as new, or the other way round.
    assert_eq!(
        verify_manifest(MANIFEST, SIG_COMMENT, &[TEST_KEY]),
        Err(Error::TrustedComment {
            expected: "verso-redesign 0.3.0 kindle".into(),
            found: "verso-redesign 0.2.0 kindle".into()
        })
    );
}

#[test]
fn trusted_comment_names_the_platform() {
    let v: Version = "0.3.0".parse().unwrap();
    assert_eq!(trusted_comment(&v, Platform::Kindle), "verso-redesign 0.3.0 kindle");
    assert_eq!(trusted_comment(&v, Platform::Kobo), "verso-redesign 0.3.0 kobo");
    // So a Kindle manifest served at kobo/ is refused by a Kobo.
    assert_eq!(
        verso_update::verify_manifest(MANIFEST, SIG, &[TEST_KEY], Platform::Kobo),
        Err(Error::TrustedComment {
            expected: "verso-redesign 0.3.0 kobo".into(),
            found: "verso-redesign 0.3.0 kindle".into()
        })
    );
}

#[test]
fn legacy_signatures_are_refused() {
    assert_eq!(verify_manifest(ORIGINAL, SIG_LEGACY, &[ORIGINAL_KEY]), Err(Error::BadSignature));
}

#[test]
fn catalog_signature() {
    let c = verify_catalog(CATALOG, CATALOG_SIG, &[CATALOG_KEY]).unwrap();
    assert_eq!(c.generated, "2026-12-01");
    assert!(c.pack("en-wordnet").is_some());
    let tampered = std::str::from_utf8(CATALOG).unwrap().replacen("\"download\": 1", "\"download\": 2", 1);
    assert_eq!(verify_catalog(tampered.as_bytes(), CATALOG_SIG, &[CATALOG_KEY]), Err(Error::BadSignature));
}

#[test]
fn catalog_and_release_keys_dont_cross() {
    // The catalog signed with a release key.
    assert_eq!(verify_catalog(CATALOG, CATALOG_SIG_RELEASE, &[CATALOG_KEY]), Err(Error::UnknownKey));
    // A manifest signed with the catalog key.
    assert_eq!(verify_manifest(ORIGINAL, SIG_CATALOG_KEY, &[ORIGINAL_KEY, OTHER_KEY]), Err(Error::UnknownKey));
    // Even under a key that signs both, neither file passes as the other.
    assert!(verify_catalog(MANIFEST, SIG, &[TEST_KEY]).is_err());
    assert!(verify_manifest(CATALOG, CATALOG_SIG_RELEASE, &[ORIGINAL_KEY]).is_err());
}

#[test]
fn signing_key_alone_cannot_admit_upstream_comments_or_foreign_paths() {
    let upstream = include_str!("../testdata/redesign/latest.json.upstream.minisig");
    assert!(matches!(verify_manifest(MANIFEST, upstream, &[TEST_KEY]), Err(Error::TrustedComment { .. })));
    let foreign = include_str!("../testdata/redesign/foreign.minisig");
    assert!(matches!(verify_manifest(ORIGINAL, foreign, &[TEST_KEY]), Err(Error::Manifest(_))));
    for key in [
        TEST_KEY,
        OTHER_KEY,
        ORIGINAL_KEY,
        CATALOG_KEY,
        include_str!("../keys/main.pub"),
        include_str!("../keys/backup.pub"),
    ] {
        assert!(!verso_update::release_keys().iter().any(|k| k.lines().nth(1) == key.lines().nth(1)));
    }
}
