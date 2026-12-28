#!/usr/bin/env bash
# Locally sign the Redesign OTA manifests after checking every component.
# Usage: scripts/sign-release.sh [VERSION] [PACKAGE_DIR]
# Set VERSO_REDESIGN_SIGNING_KEY to use a separate offline backup key.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
die() { echo "sign-release.sh: $*" >&2; exit 1; }
[ "$#" -le 2 ] || die "usage: $0 [VERSION] [PACKAGE_DIR]"
VERSION="${1:-$(cargo pkgid -p verso | sed 's/.*[#@]//')}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-(beta|rc)\.[1-9][0-9]*)?$ ]] || die "invalid Redesign release version"
OUT="${2:-target/package/redesign/$VERSION}"
KEY="${VERSO_REDESIGN_SIGNING_KEY:-$HOME/.minisign/verso-redesign-main.key}"
[ -d "$OUT" ] && [ ! -L "$OUT" ] || die "expected a package folder at $OUT"
[ ! -L "$OUT/kobo" ] || die "kobo must be a package folder"
DIRS=("$OUT")
if [ -d "$OUT/kobo" ]; then
    DIRS+=("$OUT/kobo")
fi

cargo build --release --locked --quiet -p verso-update --bin verso-release
TOOL=target/release/verso-release
run_tool() {
    local d="$1"; shift
    if [ "$d" = "$OUT/kobo" ]; then set -- "$@" --kobo; fi
    "$TOOL" "$@" --release "$d" --version "$VERSION"
}
# Finish all checks before prompting. Only the built-in fork keys can authorize
# the result. An explicit verification key from a fixture cannot override them.
comments=()
for d in "${DIRS[@]}"; do
    sig="$d/latest.json.minisig"
    if [ -L "$sig" ] || { [ -e "$sig" ] && [ ! -f "$sig" ]; }; then
        die "unexpected signature destination in $d"
    fi
    comment="$(run_tool "$d" trusted-comment)"
    comments+=("$comment")
done

command -v minisign >/dev/null || die "minisign is required"
[ -f "$KEY" ] || die "Redesign signing key missing"
KEY="$(realpath "$KEY")"
case "$KEY" in
    "$(pwd -P)"/*) die "keep the signing key outside the checkout" ;;
esac

# Let minisign handle the passphrase. Each platform has its own signed comment.
# Keep previous signatures in place if any signature or archive fails to verify.
pending="$(mktemp -d "$OUT/.sign.XXXXXXXX")"
trap 'rm -f "$pending/0.minisig" "$pending/1.minisig"; rmdir "$pending"' EXIT
for i in "${!DIRS[@]}"; do
    d="${DIRS[$i]}"
    minisign -S -s "$KEY" -t "${comments[$i]}" -m "$d/latest.json" -x "$pending/$i.minisig"
done
for i in "${!DIRS[@]}"; do
    d="${DIRS[$i]}"
    run_tool "$d" verify --signature "$pending/$i.minisig"
done
for i in "${!DIRS[@]}"; do
    mv -f "$pending/$i.minisig" "${DIRS[$i]}/latest.json.minisig"
done
