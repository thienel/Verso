# Verso Redesign verification keys

The app and the release checker share an explicit list of public keys.
Only `redesign/main.pub` and `redesign/backup.pub` in this directory can
authorize Redesign releases. Both are currently absent. A build with no
fork keys cannot verify a public release. The network switch remains off.

The original `main.pub` and `backup.pub` belong to upstream. They remain
here for comparison when updating from upstream. Only `catalog.pub`
authorizes the inherited dictionary catalog. Additional files are ignored.
Keep all secret keys, passwords and backups outside every checkout.
