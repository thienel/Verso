# Verso Redesign verification keys

The app and the release checker share an explicit list of public keys.
Only `redesign/main.pub` and `redesign/backup.pub` in this directory can
authorize Redesign releases. The first Kindle beta trusts main key
`DF8658496EB0A2DE` and backup key `E1AC4D1C5CB79BB5`. A build with no
fork keys cannot verify a public release. The network switch remains off.

The original `main.pub` and `backup.pub` belong to upstream. They remain
here for comparison when updating from upstream. Only `catalog.pub`
authorizes the inherited dictionary catalog. Additional files are ignored.
Keep all secret keys, passwords and backups outside every checkout.

## Owner setup before public OTA

Use two independent, passphrase-protected Ed25519 key pairs. With
[Minisign 2.x](https://jedisct1.github.io/minisign/), select Ed25519
explicitly when creating a key (`-G -E`) for the current Rust verifier.
The owner creates each key outside the checkout and reviews its public
file before adding it here. Never use a fixture key in a public build.

Keep the primary secret at `~/.minisign/verso-redesign-main.key` on the
signing machine and a separate encrypted copy offline. Keep the recovery
key offline, with its passphrase stored separately. Before distributing a
build, verify a disposable signed sample with each public key, including
a restore from backup. Keep a record of which public keys each installed
version trusts. If the main key is lost, use the trusted backup to sign a
build that replaces it. Losing both requires a manual installation.

## Local verification

`scripts/sign-release.sh VERSION [PACKAGE_DIR]` defaults to
`target/package/redesign/VERSION/` and includes its optional `kobo/` folder.
The script validates both inputs before invoking Minisign. Each platform
has a separate prompt. For a recovery signing session only, set
`VERSO_REDESIGN_SIGNING_KEY` to the external recovery key path.
The script checks the new signatures with the built-in keys before replacing
the old files. Replacement is per file. After an interruption, verify both
folders again.

Use `verso-release verify --release DIR --version VERSION` and add
`--kobo` for the Kobo directory. Supplying `--key` tests an explicit key
instead of the built-in trust list. A successful check covers the OTA
manifest and the component archives it names. First-install ZIP and KPM
files, launcher admission and device recovery need separate checks.

## Kindle application admission

Network updates are still off. The [launcher](../../../dist/launcher/shared.sh)
pins the offline verifier alongside the legacy image allowlist. It can admit
a new application only with signed evidence for the exact application,
launcher and verifier. Writing an inventory alone cannot authorize an app.

The following steps describe the separate bootstrap review required before
a public OTA trial.

1. Review both public keys and the standalone verifier. Build the latter
   with `cargo zigbuild --locked --release -p verso-update --bin verso-verify
   --no-default-features --target armv7-unknown-linux-musleabihf`. Check
   its ELF and record the independently reviewed SHA-256 in
   `RELEASE_VERIFIER_SHA256` in the trusted launcher. Preserve that exact
   verifier for subsequent releases. The release staging script checks it
   before including it as `tools/vrd-verify`. Rebuilding the verifier or
   changing its keys requires a separate bootstrap review and installation.
2. Review the exact application image, including writer compatibility and
   recovery. For a release containing the verifier, supply that approved
   digest as `VERSO_REDESIGN_REVIEWED_APP_SHA256` to the local signing
   preflight. Obtain it from the review record. The signing key holder
   authorizes execution for this bootstrap by signing the manifest. Treat
   control of either signing key as authority to issue code.
3. A first install needs an independently admitted image or the exact
   signed `latest.json` and `latest.json.minisig` for its executable under
   `verso-redesign/update/verified/<app-sha256>/`. These are public evidence.
   The unsigned ZIP and KPM from `pack` only verify layout and inventory.
   Use the [post-signing step](#kindle-first-install) for the Kindle ZIP.
   A development or incomplete install needs a full offline installation.
4. An eligible app update retains the signed pair before publishing its plan.
   The verifier matches the signed hashes of the app, launcher and verifier,
   and the planned version for an install. It repeats verification on restart
   and rollback. A data-only update may advance the inventory version without
   changing the app. Preserve evidence for all recoverable images. A conflicting
   pair requires manual review. The launcher still checks the writer lock and
   storage compatibility independently before switching.

The launcher's exported bootstrap hashes are only an early compatibility
hint. A missing, replaced or redirected verifier fails admission, as do
an unrecognized signing key, platform, image or bootstrap. Component plans
cannot update the bootstrap or the evidence directory. This protects the
application switch under the existing trusted-launcher assumption. It
does not protect against replacement of the trusted launcher itself.

## Kindle first install

This local step remains gated on the two owner keys, the reviewed verifier
and the reviewed application above. Preserve the exact stage used to build
the signed Kindle release. From the repository root, with the independently
approved digest in `VERSO_REDESIGN_REVIEWED_APP_SHA256`, run

```sh
version=1.0.0-beta.1
cargo run --locked -p verso-update --bin verso-release -- installer \
    --release "target/package/redesign/$version" \
    --stage target/package/redesign-stage --version "$version" \
    --out "target/package/installer-$version"
```

The output directory must be new. The tool verifies the signed bytes and
archives, matches the staged files to the manifest and checks the launcher
and Library script against the checkout. It rebuilds the ZIP with the exact
signed evidence, then embeds the ZIP name, size, digest and file list in
`Install Verso Redesign.sh`. Keep the two outputs together. The script is
trusted executable code. Its checksum check only binds the ZIP to that
script. Validate the script independently through the release channel.

The inherited publishing commands do not select these outputs. Keep them
disabled. Online installation requires the **finalized** ZIP on
`thienel/Verso` under the matching tag `v<version>`. The earlier ZIP from
`pack` has the same name and lacks the signed evidence. Check downloaded
bytes and filenames against the reviewed pair before directing readers to
the release. KPM delivery requires separate review.

### Device checks before distribution

With a verified backup and permission to test, copy `Install Verso Redesign.sh`
to `documents/`. Quit Verso, Redesign and KOReader. Check each source separately.

- **Offline** — Copy `verso-redesign-<version>.zip` to `documents/` or the top
  of Kindle storage. The installer prefers a matching copy in `documents/`.
  If a local ZIP with that name is damaged and neither copy matches, replace
  it with the reviewed ZIP. The installer leaves local copies in place.
- **Wi-Fi** — After the finalized ZIP is available on GitHub, leave both
  locations free of that ZIP and connect to Wi-Fi. The installer uses the
  firmware's curl and certificate store. If the download fails, check the
  connection or use the offline method. It never enables Wi-Fi. This step
  is independent of in-app updates.

On a Kindle with SH_Integration, open **Install Verso Redesign** once.
After **Installed**, check that the Kindle returns to the Library without
a tap. Wait for the **Verso Redesign** cover to appear, then open it.
Check USB and stock Verso File Transfer separately, including Library
indexing. For a fresh installation without
SH_Integration, the finalized ZIP also has the storage-root layout for
manual extraction. Manual extraction bypasses the installer's safeguards.

The script requires at least 20% battery, storage for a ZIP copy and
extraction, and temporary space for executable copies. It refuses pending
updates, conflicting evidence, unsafe paths and a newer or unreadable
inventory. Installed optional modules on a release need separate handling.
Development files outside the required set stay in place. Check the Library
and optional resources after moving from a development build.

On an ordinary write error the installer attempts to restore the previous
files. After an interruption, leave `verso-redesign/update/.install/` in
place and rerun the same script. It obtains and verifies the ZIP again
and finishes forward. A different or unrecognized transaction needs manual review.
Confirm startup and data before removing any installer files. Keep the
separate `documents/Verso Redesign.sh` launcher. Installation grants no
permission to import original Verso data.
