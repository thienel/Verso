#!/usr/bin/env bash
# beta VERSION DIR prints release notes for a reviewed installer pair.
# flat PACKAGE DEST and split DIR exercise the legacy archive layout in
# package tests. Those archives are not the signed Kindle installer pair.
set -euo pipefail

die() {
    echo "release-assets.sh: $*" >&2
    exit 1
}

# is_kobo NAME: the asset belongs to the Kobo's release.
is_kobo() {
    case "$1" in
    kobo-* | *-kobo.zip) return 0 ;;
    *) return 1 ;;
    esac
}

flat() {
    local pkg="$1" dest="$2" path f
    [ -f "$pkg/latest.json" ] || die "$pkg has no latest.json"
    mkdir -p "$dest"
    [ -z "$(ls -A "$dest")" ] || die "$dest isn't empty"
    for path in "$pkg"/*; do
        f="${path##*/}"
        if [ -d "$path" ]; then
            [ "$f" = kobo ] || die "$path: the only folder a release has is kobo/"
            continue
        fi
        ! is_kobo "$f" || die "$path: a Kobo name outside kobo/"
        cp "$path" "$dest/$f"
    done
    [ -d "$pkg/kobo" ] || return 0
    [ -f "$pkg/kobo/latest.json" ] || die "$pkg/kobo has no latest.json"
    for path in "$pkg/kobo"/*; do
        f="${path##*/}"
        [ -f "$path" ] || die "$path: kobo/ holds only files"
        case "$f" in latest.json | latest.json.minisig) f="kobo-$f" ;; esac
        is_kobo "$f" || die "$path would take a Kindle asset's name (Kobo files are kobo-* or *-kobo.zip)"
        cp "$path" "$dest/$f"
    done
}

split() {
    local dir="$1" path f
    for path in "$dir"/*; do
        f="${path##*/}"
        [ -f "$path" ] && is_kobo "$f" || continue
        case "$f" in kobo-latest.json | kobo-latest.json.minisig) f="${f#kobo-}" ;; esac
        mkdir -p "$dir/kobo"
        mv "$path" "$dir/kobo/$f"
    done
    [ ! -d "$dir/kobo" ] || [ -f "$dir/kobo/latest.json" ] || die "$dir has Kobo files but no kobo-latest.json"
}

# Compare both exact asset names and bytes. A provisional package ZIP has
# the same name as the installer ZIP but lacks its verification files.
beta() {
    local version="$1" dir="$2" notes installer=Install-Verso-Redesign.sh zip actual file
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+-beta\.[1-9][0-9]*$ ]] || die "expected a beta version"
    notes="$(cd "$(dirname "$0")/../dist/release-notes" && pwd)/$version"
    [[ -s $notes.github.md && -s $notes.sha256 ]] || die "no reviewed beta for $version"
    zip="verso-redesign-$version.zip"
    [[ -d $dir && ! -L $dir ]] || die "expected a pair directory"
    shopt -s nullglob dotglob
    local entries=("$dir"/*)
    [[ ${#entries[@]} -eq 2 ]] || die "expected exactly the installer and ZIP"
    for file in "${entries[@]}"; do
        [[ -f $file && ! -L $file ]] || die "expected regular files"
        case "${file##*/}" in
            "$installer"|"$zip") ;;
            *) die "unexpected asset name" ;;
        esac
    done
    actual=$(cd -- "$dir" && shasum -a 256 "$installer" "$zip") || die "cannot read beta assets"
    printf '%s\n' "$actual" | cmp -s "$notes.sha256" - || die "installer or ZIP differs from review"
    cat "$notes.github.md"
    printf '\n## SHA-256\n\n```text\n%s\n```\n' "$actual"
}

case "${1:-}" in
beta) [ $# -eq 3 ] || die "usage: $0 beta VERSION DIR"; beta "$2" "$3" ;;
flat) [ $# -eq 3 ] || die "usage: $0 flat PACKAGE DEST"; flat "$2" "$3" ;;
split) [ $# -eq 2 ] || die "usage: $0 split DIR"; split "$2" ;;
*) echo "usage: $0 beta VERSION DIR | flat PACKAGE DEST | split DIR" >&2; exit 2 ;;
esac
