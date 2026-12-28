#!/usr/bin/env bash
# Packages test Kindle and Kobo releases from the builds already in target/
# (as CI's build job leaves them) and checks what package.sh produced:
# - the licenses component is in each manifest, so OTA updates install
#   verso/licenses/ too, and in each first-install zip;
# - the two releases fit in one GitHub Release (scripts/release-assets.sh);
# - the five Kindle binaries and the four Kobo ones, as staged, pass
#   stage.sh's ELF guard, and the guard refuses a binary built for this
#   computer.
#
#   scripts/test-package.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
W="$(mktemp -d "${TMPDIR:-/tmp}/verso-package-test.XXXXXX")"
W="$(cd "$W" && pwd -P)"
trap 'rm -rf "$W"' EXIT
fail() {
    echo "test-package.sh: FAIL: $*" >&2
    exit 1
}

printf 'Test package.\n' >"$W/notes.txt"
scripts/package.sh --allow-dirty --no-build --notes "$W/notes.txt" --out "$W/out" >"$W/package.log" 2>&1 ||
    { cat "$W/package.log" >&2; fail "package.sh failed"; }
scripts/package.sh --allow-dirty --no-build --kobo --notes "$W/notes.txt" --out "$W/out" >"$W/package.log" 2>&1 ||
    { cat "$W/package.log" >&2; fail "package.sh --kobo failed"; }

# Exercise the shipped hooks and assembled launcher, with synthetic records on
# pretend storage. No ARM program or device command runs on the host.
python3 -I - "$W" "$ROOT" <<'PY' || fail "fork artifact isolation failed"
import hashlib, json, os, pathlib, shutil, subprocess, sys, tarfile, zipfile
w, repo = map(pathlib.Path, sys.argv[1:])
out = w / 'out'
owned = lambda p: (p.startswith('verso-redesign/') or p.startswith('extensions/verso-redesign/')
                   or p == 'documents/Verso Redesign.sh')
stock = ['verso/data/settings.json', 'verso/ssh/authorized_keys', 'verso/cache/keep',
         'extensions/verso/menu.json', 'documents/Verso.sh']
def seed(root):
    for p in stock:
        path = root / p
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b'stock sentinel')
def stock_ok(root):
    assert all((root / p).read_bytes() == b'stock sentinel' for p in stock)
first, = out.glob('verso-redesign-*.zip')
with zipfile.ZipFile(first) as z:
    assert all(owned(p) for p in z.namelist() if not p.endswith('/'))
    assembled = subprocess.check_output(['bash', 'scripts/stage.sh', '--launcher', 'kindle'], cwd=repo)
    assert z.read('verso-redesign/verso-redesign.sh') == assembled
    root = w / 'zip-storage'
    seed(root)
    z.extractall(root)
    stock_ok(root)
    installed = json.loads(z.read('verso-redesign/installed.json'))
    for c in installed['components']:
        assert all(owned(c['install'] + '/' + f) for f in c['files'])
version = json.loads((out / 'latest.json').read_text())['version']
assert installed['version'] == version
if '-' in version:
    assert not list(out.glob('*.kpkg')), 'KPM cannot represent prereleases'
    print('ok: prerelease ZIP preserves the complete version and no KPM package was emitted')
    sys.exit(0)
kpkg, = out.glob('*.kpkg')
pkg = w / 'kpkg'
with tarfile.open(kpkg) as tar:
    tar.extractall(pkg, filter='data')
meta = json.loads((pkg / 'manifest.json').read_text())
assert (meta['id'], meta['name']) == ('verso-redesign', 'Verso Redesign')
assert meta['version'] == [int(part) for part in version.split('.')]
listing = pkg / 'files.txt'
original = listing.read_text()
assert all(owned(p) for p in original.splitlines())
fake = w / 'fake'
fake.mkdir()
(fake / 'pidof').write_text('#!/bin/sh\nexit 1\n')
(fake / 'pidof').chmod(0o755)
root = w / 'kpm-storage'
seed(root)
preserved = ['data/settings.json', 'ssh/authorized_keys', 'books/copied.epub']
for p in preserved:
    path = root / 'verso-redesign' / p
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b'synthetic fork record')
env = dict(os.environ, VERSO_STORAGE_ROOT=str(root), VERSO_LAUNCHER_BIN=str(fake))
def hook(name, success):
    r = subprocess.run(['sh', str(pkg / name)], env=env, cwd=pkg, capture_output=True)
    assert (r.returncode == 0) == success, (name, r.stdout, r.stderr)
    stock_ok(root)
hook('install.sh', True)
assert (root / 'verso-redesign/verso-redesign').is_file()
for forbidden in ['verso/data/settings.json', 'verso-redesign/.. /verso/data/settings.json']:
    for name in ['install.sh', 'uninstall.sh']:
        listing.write_text(original + forbidden + '\n')
        hook(name, False)
listing.write_text(original)
# Reject an existing generated-temp link before cp could follow it.
temp = root / 'verso-redesign/.verso-redesign.kpm-tmp'
temp.symlink_to(root / stock[0])
hook('install.sh', False)
temp.unlink()
# A redirected destination folder is rejected in the complete preflight.
fonts = root / 'verso-redesign/fonts'
fonts.rename(root / 'saved-fonts')
fonts.symlink_to(root / 'verso', target_is_directory=True)
hook('install.sh', False)
hook('uninstall.sh', False)
fonts.unlink()
(root / 'saved-fonts').rename(fonts)
hook('uninstall.sh', True)
assert not (root / 'verso-redesign/verso-redesign').exists()
assert all((root / 'verso-redesign' / p).read_bytes() == b'synthetic fork record' for p in preserved)
print('ok: actual ZIP/KPM identity, launcher bytes, install/uninstall, stock sentinels, data retention and symlink refusal')
PY

python3 -I - "$W/out" <<'PY' || fail "licenses are not packaged as expected"
import glob, json, sys, zipfile

want = {
    "GPL-2.0.txt", "GPL-3.0.txt", "FreeType-FTL.txt", "FriBidi-LGPL-2.1.txt", "plutovg-FTL.txt", "LunaSVG-LICENSE.txt",
    "Inter-LICENSE.txt", "NotoSans-LICENSE.txt", "MuPDF-URW-OFL.txt", "WordNet-LICENSE.txt",
    "Lucide-LICENSE.txt",
}
# (release folder, first-install zip, where the zip puts the components)
for out, zip_glob, root in [
    (sys.argv[1], "verso-redesign-*[0-9].zip", ""),
    (f"{sys.argv[1]}/kobo", "verso-redesign-*-kobo.zip", ".adds/"),
]:
    manifest = json.load(open(f"{out}/latest.json"))
    comp = {c["id"]: c for c in manifest["components"]}.get("licenses")
    if comp is None:
        sys.exit(f"{out}/latest.json has no licenses component")
    if not comp["required"] or comp["install"] != "verso-redesign/licenses":
        sys.exit(f"{out} licenses component: required={comp['required']} install={comp['install']!r}")
    files = {f["path"] for f in comp["files"]}
    if want - files:
        sys.exit(f"{out} licenses component lacks {sorted(want - files)}")
    (first,) = glob.glob(f"{out}/{zip_glob}")
    names = set(zipfile.ZipFile(first).namelist())
    missing = sorted(f for f in files if f"{root}verso-redesign/licenses/{f}" not in names)
    if missing:
        sys.exit(f"{first} lacks {root}verso-redesign/licenses/{missing}")
    print(f"ok: {len(files)} license files in {out}/latest.json and the first-install zip")
PY

scripts/release-assets.sh flat "$W/out" "$W/assets" || fail "the Kindle and Kobo releases don't fit one GitHub Release"
echo "ok: the Kindle and Kobo releases fit one GitHub Release"

S=target/package/redesign-stage
scripts/stage.sh --check-elf "$S/app/verso-redesign" "$S/tools/vrd-mdns" "$S/tools/vrd-titlebar" \
    "$S/tools/vrd-dropbear" "$S/tools/vrd-sftp" || fail "a staged Kindle binary fails the ELF guard"
echo "ok: the five staged Kindle binaries pass the ELF guard"
K=target/package/redesign-stage-kobo
scripts/stage.sh --check-elf "$K/app/verso-redesign" "$K/tools/vrd-mdns" "$K/tools/vrd-dropbear" "$K/tools/vrd-sftp" ||
    fail "a staged Kobo binary fails the ELF guard"
echo "ok: the four staged Kobo binaries pass the ELF guard"
if out="$(scripts/stage.sh --check-elf target/debug/verso-release 2>&1)"; then
    fail "the ELF guard accepted a binary built for this computer"
fi
# Rejected for being the wrong kind of binary, not for being missing.
# Linux's host binary is ELF64; macOS's is Mach-O, rejected by readelf itself.
grep -Eq "expected ELF32 binary|Not an ELF file - it has the wrong magic bytes" <<<"$out" ||
    fail "the ELF guard failed for another reason: $out"
echo "ok: the ELF guard refuses a host binary"
