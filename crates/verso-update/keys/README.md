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
