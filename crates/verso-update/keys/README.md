# Verso Redesign verification keys

The app and the release checker share an explicit list of public keys.
Only `redesign/main.pub` and `redesign/backup.pub` in this directory can
authorize Redesign releases. Both are currently absent. A build with no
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

Network updates are still off. The source has no verifier pin and trusts
only the previously reviewed Kindle images. Compiling an ARM binary,
installing a public key or writing an inventory cannot authorize a new app.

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
   Current unsigned ZIP and KPM fixtures only verify layout and inventory.
   Delivery of this evidence with a trusted first install still needs a
   separate check before distribution. A development or incomplete install
   needs a full offline installation.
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
