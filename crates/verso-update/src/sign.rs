//! Signatures: `latest.json` and the dictionary catalog are signed with
//! minisign, and Verso checks them against the public keys built into the
//! binary. Releases and the catalog have separate keys, so the catalog key CI
//! holds can never sign code.
use crate::{Catalog, Error, Manifest, Version};
use minisign_verify::{PublicKey, Signature};

// The explicit release and catalog key lists written by build.rs.
include!(concat!(env!("OUT_DIR"), "/keys.rs"));

/// The minisign public keys (the contents of `.pub` files) this build trusts:
/// the main release key and the offline backup key.
pub fn release_keys() -> Vec<&'static str> {
    RELEASE_KEYS.iter().map(|(_, key)| *key).collect()
}

/// The names of the built-in keys (`main`, `backup`), for messages.
pub fn release_key_names() -> Vec<&'static str> {
    RELEASE_KEYS.iter().map(|(name, _)| *name).collect()
}

/// The key the dictionary catalog is signed with (`keys/catalog.pub`), if
/// this build has one.
pub fn catalog_keys() -> Vec<&'static str> {
    CATALOG_KEYS.iter().map(|(_, key)| *key).collect()
}

/// The device a release is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Kindle,
    Kobo,
}

/// Bind the signed bytes to the fork, exact version and target platform.
pub fn trusted_comment(version: &Version, platform: Platform) -> String {
    let target = match platform {
        Platform::Kindle => "kindle",
        Platform::Kobo => "kobo",
    };
    format!("{} {version} {target}", crate::identity::PREFIX)
}

/// Checks `signature` (the text of `latest.json.minisig`) over the raw
/// manifest bytes with `keys` (`.pub` file contents or bare base64 keys), and
/// only then parses and validates the manifest, which must be `platform`'s.
pub fn verify_manifest(manifest: &[u8], signature: &str, keys: &[&str], platform: Platform) -> Result<Manifest, Error> {
    if signature.len() > crate::MAX_SIGNATURE_BYTES {
        return Err(Error::BadSignatureFile);
    }
    if manifest.len() > crate::MAX_MANIFEST_BYTES {
        return Err(Error::Manifest("release manifest is too large".into()));
    }
    let signature = check_signature(manifest, signature, keys)?;
    let parsed = Manifest::parse(manifest)?;
    let expected = trusted_comment(&parsed.version, platform);
    if signature.trusted_comment() != expected {
        return Err(Error::TrustedComment { expected, found: signature.trusted_comment().to_string() });
    }
    parsed.validate_release(platform)?;
    Ok(parsed)
}

/// The trusted comment the catalog's signature must carry. Unlike a
/// release's, it can't name a version, so neither file passes as the other
/// even under a key that signs both.
pub fn catalog_trusted_comment(catalog: &Catalog) -> String {
    format!("verso-dictionaries {}", catalog.generated)
}

/// Checks the catalog's signature (`catalog.json.minisig`) with `keys`
/// (pass [`catalog_keys`]), then parses and validates it.
pub fn verify_catalog(catalog: &[u8], signature: &str, keys: &[&str]) -> Result<Catalog, Error> {
    let signature = check_signature(catalog, signature, keys)?;
    let parsed = Catalog::parse(catalog)?;
    let expected = catalog_trusted_comment(&parsed);
    if signature.trusted_comment() != expected {
        return Err(Error::TrustedComment { expected, found: signature.trusted_comment().to_string() });
    }
    Ok(parsed)
}

/// A minisign signature over the raw bytes by one of `keys`.
fn check_signature(bytes: &[u8], signature: &str, keys: &[&str]) -> Result<Signature, Error> {
    if keys.is_empty() {
        return Err(Error::NoKeys);
    }
    let signature = Signature::decode(signature).map_err(|_| Error::BadSignatureFile)?;
    for key in keys {
        let key = PublicKey::decode(key).or_else(|_| PublicKey::from_base64(key.trim())).map_err(|_| Error::BadKey)?;
        match key.verify(bytes, &signature, false) {
            Ok(()) => return Ok(signature),
            Err(minisign_verify::Error::UnexpectedKeyId) => continue,
            Err(_) => return Err(Error::BadSignature),
        }
    }
    Err(Error::UnknownKey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_keys_parse() {
        for (name, key) in RELEASE_KEYS.iter().chain(CATALOG_KEYS) {
            assert!(PublicKey::decode(key).is_ok(), "keys/{name}.pub isn't a minisign public key");
        }
    }

    #[test]
    fn catalog_key_is_never_a_release_key() {
        assert!(CATALOG_KEYS.len() <= 1);
        // The key line of a .pub file (after its untrusted comment).
        let line = |key: &str| key.lines().last().unwrap_or_default().trim().to_owned();
        for (_, key) in CATALOG_KEYS {
            assert!(RELEASE_KEYS.iter().all(|(_, r)| line(r) != line(key)));
        }
        assert!(!release_key_names().contains(&"catalog"));
    }
}
