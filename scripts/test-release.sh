#!/usr/bin/env bash
# Checks scripts/release.sh's channel guard with a fake gh that records its
# calls and fails (nothing is published): a pre-release version publishes
# only with --prerelease, and --prerelease only a pre-release version. Then
# checks scripts/release-assets.sh: a Kindle and a Kobo release share one flat
# asset list with the Kindle's names unchanged, and split restores the
# package layout the update mirror serves. Last, verso-release's trusted
# comments: the Kobo's names the platform, so a Kindle manifest fails its check.
#
#   scripts/test-release.sh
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
printf '#!/bin/sh\necho "gh $*" >>"%s/gh.log"\nexit 1\n' "$W" >"$W/bin/gh"
chmod +x "$W/bin/gh"
FAILED=0

# expect NAME OUTPUT-PATTERN GH-CALLED(yes|no) ARGS...
expect() {
    local name="$1" pattern="$2" called="$3" out
    shift 3
    rm -f "$W/gh.log"
    if out="$(PATH="$W/bin:$PATH" "$ROOT/scripts/release.sh" "$@" 2>&1)"; then
        echo "FAIL $name: release.sh succeeded"; FAILED=1; return
    fi
    if ! grep -q -- "$pattern" <<<"$out"; then
        echo "FAIL $name: expected '$pattern' in: $out"; FAILED=1; return
    fi
    if [ "$called" = no ] && [ -e "$W/gh.log" ]; then
        echo "FAIL $name: gh was called: $(cat "$W/gh.log")"; FAILED=1; return
    fi
    if [ "$called" = yes ] && [ ! -e "$W/gh.log" ]; then
        echo "FAIL $name: stopped before gh: $out"; FAILED=1; return
    fi
    echo "ok   $name"
}

expect "publish refuses a pre-release" "is a pre-release version" no publish 0.3.0-beta.1
expect "publish-local refuses a pre-release" "is a pre-release version" no publish-local 0.3.0-rc.2
expect "--prerelease refuses a release" "is not a pre-release version" no publish --prerelease 0.3.0
expect "--prerelease publishes a pre-release" "gh is not logged in" yes publish --prerelease 0.3.0-beta.1
expect "publish takes a release" "gh is not logged in" yes publish-local 0.3.0
expect "tag takes no --prerelease" "usage" no tag --prerelease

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
check "the release text has a Kobo line with a Kobo release" \
    sh -c '"$1" body "$2" "$3" | grep -qx "Kobo (.*): verso-redesign-0.3.0-kobo.zip"' - "$ASSETS" "$P/latest.json" "$P"
rm -r "$P/kobo"
check "and none without" sh -c '! "$1" body "$2" "$3" | grep -q Kobo' - "$ASSETS" "$P/latest.json" "$P"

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
