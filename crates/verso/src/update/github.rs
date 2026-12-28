//! Discover published Redesign releases on GitHub. The listing only selects
//! a tag. A signed manifest is still required before recording an offer.
use super::{CheckError, FetchError, PLATFORM, Version};
use serde::Deserialize;
use verso_update::Platform;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const API: &str = "https://api.github.com/repos/thienel/Verso/releases";
// The releases endpoint embeds the release notes and metadata for every asset.
// Bound both the memory per page and the number of requests on a Kindle.
const PER_PAGE: usize = 10;
const MAX_PAGES: usize = 20;
const PAGE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub(super) fn for_build(version: &Version) -> Self {
        if version.pre.is_empty() { Self::Stable } else { Self::Beta }
    }

    pub(super) fn accepts(self, version: &Version) -> bool {
        match version.pre.as_slice() {
            [] => true,
            [kind, n] if self == Self::Beta && matches!(kind.as_str(), "beta" | "rc") => {
                n.parse::<u64>().is_ok_and(|n| n > 0)
            }
            _ => false,
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
}

fn manifest_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Kindle => "latest.json",
        Platform::Kobo => "kobo-latest.json",
    }
}

/// Never follow an asset URL supplied by a list response. The folder is
/// fixed for the manifest, its signature and all relative component names.
pub(super) fn manifest_url(version: &Version) -> String {
    format!("{REPOSITORY}/releases/download/v{version}/{}", manifest_name(PLATFORM))
}

impl Release {
    fn candidate(&self, channel: Channel, platform: Platform) -> Option<Version> {
        if self.draft {
            return None;
        }
        let version: Version = self.tag_name.strip_prefix('v')?.parse().ok()?;
        let is_preview = !version.pre.is_empty();
        if self.prerelease != is_preview || !channel.accepts(&version) {
            return None;
        }
        let uploaded = |name: &str| self.assets.iter().any(|asset| asset.name == name && asset.state == "uploaded");
        let name = manifest_name(platform);
        (uploaded(name) && uploaded(&format!("{name}.minisig"))).then_some(version)
    }
}

/// The list need not be in semantic version order. A partial
/// listing must not supersede a previously verified offer.
pub(super) fn latest(
    channel: Channel,
    platform: Platform,
    mut get: impl FnMut(&str, u64) -> Result<Vec<u8>, CheckError>,
) -> Result<Option<Version>, CheckError> {
    let mut best = None;
    for page in 1..=MAX_PAGES {
        let url = format!("{API}?per_page={PER_PAGE}&page={page}");
        let bytes = get(&url, PAGE_BYTES)?;
        let releases: Vec<Release> = serde_json::from_slice(&bytes)
            .map_err(|_| CheckError::Fetch(FetchError::Other("invalid GitHub release list".into())))?;
        let count = releases.len();
        if count > PER_PAGE {
            return Err(CheckError::Fetch(FetchError::Other("oversized GitHub release page".into())));
        }
        best = best.max(releases.iter().filter_map(|r| r.candidate(channel, platform)).max());
        if count < PER_PAGE {
            return Ok(best);
        }
    }
    Err(CheckError::Fetch(FetchError::Other("incomplete GitHub release list".into())))
}

/// A redirect, replaced tag or metadata error must not mix versions.
/// Only the packaged flat asset names can be resolved under the release.
pub(super) fn matches(manifest: &super::Manifest, version: &Version, platform: Platform) -> bool {
    let name = match platform {
        Platform::Kindle => verso_update::archive_name,
        Platform::Kobo => verso_update::kobo_archive_name,
    };
    &manifest.version == version && manifest.components.iter().all(|c| c.archive.url == name(&c.id, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Channel::{Beta, Stable};
    use serde_json::{Value, json};

    fn published(tag: &str) -> Value {
        json!({
            "tag_name":tag, "draft":false, "prerelease":tag.contains('-'),
            "assets":[
                {"name":"latest.json","state":"uploaded"},
                {"name":"latest.json.minisig","state":"uploaded"}
            ]
        })
    }

    fn pick(channel: Channel, entries: &[Value]) -> Option<String> {
        latest(channel, Platform::Kindle, |_, _| Ok(serde_json::to_vec(entries).unwrap()))
            .unwrap()
            .map(|v| v.to_string())
    }

    #[test]
    fn beta_only_then_rc_then_stable() {
        let mut list = vec![published("v1.0.0-beta.10"), published("v1.0.0-beta.2")];
        assert_eq!(pick(Stable, &list), None);
        assert_eq!(pick(Beta, &list).as_deref(), Some("1.0.0-beta.10"));
        list.push(published("v1.0.0-rc.1"));
        assert_eq!(pick(Beta, &list).as_deref(), Some("1.0.0-rc.1"));
        list.push(published("v1.0.0"));
        assert_eq!(pick(Beta, &list).as_deref(), Some("1.0.0"));
        list.push(published("v1.1.0-beta.1"));
        assert_eq!(pick(Beta, &list).as_deref(), Some("1.1.0-beta.1"));
        assert_eq!(pick(Stable, &list).as_deref(), Some("1.0.0"));
    }

    #[test]
    fn ignores_drafts_flag_mismatches_other_tags_and_unfinished_uploads() {
        let mut ignored =
            vec![published("v2.0.0"), published("v2.0.1"), published("v2.0.2-beta.1"), published("v2.0.3")];
        ignored[0]["draft"] = json!(true);
        ignored[1]["prerelease"] = json!(true);
        ignored[2]["prerelease"] = json!(false);
        ignored[3]["assets"][1]["state"] = json!("starter");
        ignored.extend(["1.0.0", "vv2.0.0", "v1.0.0-beta.0", "v1.0.0-beta.01", "v1.0.0-nightly"].map(published));
        assert_eq!(pick(Beta, &ignored), None);
        assert_eq!(pick(Stable, &ignored), None);
    }

    #[test]
    fn later_pages_can_change_the_result_and_failures_discard_partial_lists() {
        let first = serde_json::to_vec(&vec![published("v1.0.0"); PER_PAGE]).unwrap();
        let mut requests = Vec::new();
        let best = latest(Stable, Platform::Kindle, |url, limit| {
            requests.push(url.to_owned());
            assert_eq!(limit, PAGE_BYTES);
            Ok(if requests.len() == 1 { first.clone() } else { serde_json::to_vec(&[published("v1.0.1")]).unwrap() })
        })
        .unwrap();
        assert_eq!(best, Some(Version::new(1, 0, 1)));
        assert_eq!(
            requests,
            [
                "https://api.github.com/repos/thienel/Verso/releases?per_page=10&page=1",
                "https://api.github.com/repos/thienel/Verso/releases?per_page=10&page=2",
            ]
        );
        for bad in [Ok(b"{".to_vec()), Err(CheckError::Fetch(FetchError::Status(403))), Ok(first.clone())] {
            let mut count = 0;
            let result = latest(Stable, Platform::Kindle, |_, _| {
                count += 1;
                if count == 1 { Ok(first.clone()) } else { bad.clone() }
            });
            assert!(result.is_err());
            assert!(count <= MAX_PAGES);
        }
    }

    #[test]
    fn each_platform_requires_its_own_uploaded_pair() {
        let mut entry = published("v1.2.3");
        entry["assets"][0]["name"] = json!("kobo-latest.json");
        entry["assets"][1]["name"] = json!("kobo-latest.json.minisig");
        let release: Release = serde_json::from_value(entry).unwrap();
        assert_eq!(release.candidate(Stable, Platform::Kindle), None);
        assert_eq!(release.candidate(Stable, Platform::Kobo), Some(Version::new(1, 2, 3)));
    }
}
