#!/usr/bin/env bash
# Check that inherited publishers stay disabled, verify the local beta
# review with disposable assets and exercise legacy layout and signatures.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

# An upstream update can restore a publisher or copy it under another name.
# Check the checkout locally as well as in CI. This cannot stop a trigger
# that GitHub has already received.
for workflow in "$ROOT"/.github/workflows/*.{yml,yaml}; do
    [[ -f "$workflow" ]] || continue
    filename=${workflow##*/}
    for publisher in dictionaries release site updates-mirror; do
        if [[ ${filename%.*} == "$publisher" ]] ||
            cmp -s "$workflow" "$ROOT/.github/upstream-workflows/$publisher.yml"; then
            echo "FAIL $filename restores the upstream $publisher workflow" >&2
            exit 1
        fi
    done
done
echo "ok   upstream publishers stay outside active workflows"

W="$(mktemp -d "${TMPDIR:-/tmp}/verso-release-test.XXXXXX")" || exit 1 # an empty $W would put the fake gh in /bin
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/bin"
for cmd in gh git cargo minisign; do
    printf '#!/bin/sh\necho "$0" >>"%s/called"\nexit 1\n' "$W" >"$W/bin/$cmd"
    chmod +x "$W/bin/$cmd"
done
FAILED=0

disabled() {
    local script="$1" out
    shift
    rm -f "$W/called"
    if out="$(PATH="$W/bin:$PATH" "$ROOT/scripts/$script" "$@" 2>&1)" ||
        [[ $out != *"Automatic publishing is disabled"* || -e "$W/called" ]]; then
        echo "FAIL $script $* did not stop safely"
        FAILED=1
        return
    fi
    echo "ok   blocked $script $*"
}
disabled release-all.sh
disabled release.sh tag
for action in publish publish-local; do
    disabled release.sh "$action" 1.0.0
    disabled release.sh "$action" --prerelease 1.0.0-beta.1
done

ASSETS="$ROOT/scripts/release-assets.sh"
# check NAME COMMAND...: the command succeeds.
check() {
    local name="$1"
    shift
    if "$@"; then echo "ok   $name"; else echo "FAIL $name"; FAILED=1; fi
}
P="$W/pkg"
mkdir -p "$P/kobo"
for f in latest.json latest.json.minisig app-0.3.0.tar.gz verso-redesign-0.3.0.zip verso-redesign-0.3.0.kpkg \
    kobo/latest.json kobo/latest.json.minisig kobo/kobo-app-0.3.0.tar.gz kobo/verso-redesign-0.3.0-kobo.zip; do
    echo "$f" >"$P/$f"
done
"$ASSETS" flat "$P" "$W/flat" >/dev/null 2>&1 || { echo "FAIL flat"; FAILED=1; }
check "flat keeps the Kindle's names and renames the Kobo manifest" \
    test "$(cd "$W/flat" && ls | tr '\n' ' ')" = "app-0.3.0.tar.gz kobo-app-0.3.0.tar.gz kobo-latest.json kobo-latest.json.minisig latest.json latest.json.minisig verso-redesign-0.3.0-kobo.zip verso-redesign-0.3.0.kpkg verso-redesign-0.3.0.zip "
check "kobo-latest.json is the Kobo's manifest" cmp -s "$W/flat/kobo-latest.json" "$P/kobo/latest.json"
"$ASSETS" split "$W/flat" >/dev/null 2>&1 || { echo "FAIL split"; FAILED=1; }
check "split restores the package layout" diff -r "$P" "$W/flat"
mkdir -p "$W/clash/kobo"
cp "$P/latest.json" "$W/clash/"
cp "$P/kobo/latest.json" "$P/kobo/kobo-app-0.3.0.tar.gz" "$W/clash/kobo/"
cp "$P/app-0.3.0.tar.gz" "$W/clash/kobo/"
check "flat refuses a Kobo file with a Kindle name" \
    sh -c '! "$1" flat "$2" "$3" 2>/dev/null' - "$ASSETS" "$W/clash" "$W/clash-flat"

# Use a separate checkout layout so the positive case cannot approve a
# real release. Reject every mismatch before printing any release text.
review="$W/review/scripts/release-assets.sh"
notes="$W/review/dist/release-notes"
assets="$W/test pair"
v=1.0.0-beta.1
script=Install-Verso-Redesign.sh
zip="verso-redesign-$v.zip"
mkdir -p "$notes" "$assets" "$W/review/scripts"
cp "$ASSETS" "$review"
echo "test release" >"$notes/$v.github.md"
echo "script" >"$assets/$script"
echo "installer ZIP" >"$assets/$zip"
(cd "$assets" && shasum -a 256 "$script" "$zip") >"$notes/$v.sha256" || exit 1
check "beta prints notes and both verified asset names and digests" \
    sh -c '"$1" beta "$2" "$3" >"$4" && grep -qx "test release" "$4" && grep -Fxf "$5" "$4" | cmp -s "$5" -' \
    - "$review" "$v" "$assets" "$W/output" "$notes/$v.sha256"
refused() {
    ! "$review" "$@" >"$W/output" 2>/dev/null && [[ ! -s $W/output ]]
}
check "legacy release text is unavailable" refused body "$notes/$v.github.md" "$P"
check "a stable channel is refused" refused beta 1.0.0 "$assets"
check "an unreviewed version is refused" refused beta 1.0.0-beta.2 "$assets"
touch "$assets/.hidden"
check "extra files are refused" refused beta "$v" "$assets"
rm "$assets/.hidden"
mv "$assets/$script" "$W/original"
check "a missing installer is refused" refused beta "$v" "$assets"
ln -s "$W/original" "$assets/$script"
check "linked assets are refused" refused beta "$v" "$assets"
rm "$assets/$script"
cp "$W/original" "$assets/Install Verso Redesign.sh"
check "a misnamed script is refused" refused beta "$v" "$assets"
mv "$assets/Install Verso Redesign.sh" "$assets/$script"
echo "stale" >>"$assets/$script"
check "an older installer is refused" refused beta "$v" "$assets"
cp "$W/original" "$assets/$script"
echo "provisional ZIP" >"$assets/$zip"
check "a different ZIP with the right name is refused" refused beta "$v" "$assets"

# The test fixture: a 0.3.0 release signed for the Kindle with test.pub.
(cd "$ROOT" && cargo build --locked --quiet -p verso-update --bin verso-release) || { echo "FAIL build verso-release"; exit 1; }
TOOL="$ROOT/target/debug/verso-release"
FIX="$ROOT/crates/verso-update/testdata/redesign"
check "the Kindle's trusted comment names the version" \
    test "$("$TOOL" trusted-comment --manifest "$FIX/latest.json")" = "verso-redesign 0.3.0 kindle"
check "Kindle archives cannot be signed for Kobo" \
    sh -c '! "$1" trusted-comment --manifest "$2" --kobo >/dev/null 2>&1' - "$TOOL" "$FIX/latest.json"
mkdir -p "$W/kobo"
sed 's/"url": "/&kobo-/g' "$FIX/latest.json" >"$W/kobo/latest.json"
cp "$FIX/kobo-latest.json.minisig" "$W/kobo/latest.json.minisig"
cp "$FIX/app-0.3.0.tar.gz" "$W/kobo/kobo-app-0.3.0.tar.gz"
cp "$FIX/../fonts-0.3.0.tar.gz" "$W/kobo/kobo-fonts-0.3.0.tar.gz"
check "the Kobo's trusted comment names the platform too" \
    test "$("$TOOL" trusted-comment --manifest "$W/kobo/latest.json" --kobo)" = "verso-redesign 0.3.0 kobo"
check "a signed Kobo package verifies with its own archive names" \
    "$TOOL" verify --release "$W/kobo" --kobo --key "$FIX/test.pub"
mkdir -p "$W/signed"
cp "$FIX"/latest.json "$FIX"/latest.json.minisig "$FIX"/app-0.3.0.tar.gz "$FIX"/../fonts-0.3.0.tar.gz "$W/signed/"
check "the built-in key list never trusts fixture signatures" \
    sh -c '! "$1" verify --release "$2" >/dev/null 2>&1' - "$TOOL" "$W/signed"
check "installer rejects a caller-supplied trust key before creating output" \
    sh -c '"$1" installer --release "$2" --stage "$2" --version 0.3.0 --key "$3" --out "$4" 2>&1 |
        grep -q "built-in Redesign keys" && test ! -e "$4"' - "$TOOL" "$W/signed" "$FIX/test.pub" "$W/pair"
check "a Kindle release verifies as one" \
    sh -c '"$1" verify --release "$2" --key "$3" >/dev/null' - "$TOOL" "$W/signed" "$FIX/test.pub"
check "and not as a Kobo release" \
    sh -c '"$1" verify --release "$2" --kobo --key "$3" 2>&1 | grep -q "verso-redesign 0.3.0 kobo"' - "$TOOL" "$W/signed" "$FIX/test.pub"
check "a valid signature for another tag is refused" \
    sh -c '"$1" verify --release "$2" --version 0.3.0-beta.1 --key "$3" 2>&1 | grep -q "expected version"' - "$TOOL" "$W/signed" "$FIX/test.pub"
check "a pending signature can be checked before replacing the old one" \
    "$TOOL" verify --release "$W/signed" --version 0.3.0 --signature "$FIX/latest.json.other.minisig" --key "$FIX/other.pub"
check "signing preflight requires the requested version" \
    sh -c '"$1" trusted-comment --release "$2" --version 0.3.1 2>&1 | grep -q "expected version"' - "$TOOL" "$W/signed"
printf x >>"$W/signed/fonts-0.3.0.tar.gz"
check "signing preflight checks the bytes of optional modules" \
    sh -c '"$1" trusted-comment --release "$2" --version 0.3.0 2>&1 | grep -q "size"' - "$TOOL" "$W/signed"
exit "$FAILED"
