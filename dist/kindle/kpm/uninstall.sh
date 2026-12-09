#!/bin/sh
# KPM uninstall hook (called with no args on full uninstall, or "upgrade"
# before the new version's install.sh upgrade). Runs relative to the unpacked
# KPM package folder.
#
# Removes Verso's installed app, launcher, KUAL and scriptlet files while
# preserving user data under verso/data/ (books state, highlights, settings,
# dictionaries), verso/ssh/, verso/sleep/ and verso/reports/. A full
# uninstall also clears the folders the app manages, with files that updates
# and Downloads added since this package. Never removes the unpacked KPM
# package folder itself (./); KPM deletes it after this script returns 0.
# Refuses while Verso runs.
#
# For tests only: VERSO_STORAGE_ROOT replaces /mnt/us and VERSO_LAUNCHER_BIN
# holds fake Kindle commands.
set -eu

if [ -n "${VERSO_LAUNCHER_BIN:-}" ]; then
    PATH="${VERSO_LAUNCHER_BIN}:${PATH}"
    pidof() { "${VERSO_LAUNCHER_BIN}/pidof" "$@"; }
fi
if pidof verso-redesign >/dev/null 2>&1; then
    echo "verso uninstall: Verso is running; close it and try again" >&2
    exit 1
fi

ROOT="${VERSO_STORAGE_ROOT:-/mnt/us}"
PKG_DIR="$(cd "$(dirname "$0")" && pwd)"
MODE="${1:-}"
LIST="${PKG_DIR}/files.txt"
PAYLOAD="${PKG_DIR}/payload"

# Fork destinations are an authorization boundary, not only path syntax.
owned_path() {
    case "$1" in *'~'* | *./* | *. | *' '/* | *' ') return 1 ;; esac
    case "$1" in
        '' | /* | *'//'* | .. | ../* | */.. | */../* | . | ./* | */. | */./*) return 1 ;;
    esac
    case "$1" in
        verso-redesign/* | extensions/verso-redesign/* | 'documents/Verso Redesign.sh' | nm/verso-redesign | kfmon/config/verso-redesign.ini) return 0 ;;
    esac
    return 1
}
no_links() {
    link_path="$1"
    while [ -n "${link_path}" ] && [ "${link_path}" != / ]; do
        [ ! -L "${link_path}" ] || return 1
        link_path="${link_path%/*}"
    done
}

is_safe_rel() {
    case "$1" in
        "" | /* | .. | ../* | */.. | */../* | . | ./* | */. | */./*) return 1 ;;
    esac
    owned_path "$1" && no_links "${ROOT}/$1"
}

prune_parents() {
    dir="$1"
    while [ -n "${dir}" ] &&
        [ "${dir}" != "${ROOT}" ] &&
        [ "${dir}" != "${ROOT}/documents" ] &&
        [ "${dir}" != "${ROOT}/extensions" ]; do
        rmdir "${dir}" 2>/dev/null || break
        next="${dir%/*}"
        [ "${next}" != "${dir}" ] || break
        dir="${next}"
    done
}

no_links "${ROOT}/verso-redesign" && no_links "${ROOT}/extensions/verso-redesign" && no_links "${ROOT}/documents" || exit 1
if [ -f "${LIST}" ]; then
    while IFS= read -r rel; do
        [ -n "${rel}" ] || continue
        is_safe_rel "${rel}" && no_links "${PAYLOAD}/${rel}" || { echo "refusing foreign or redirected package path: ${rel}" >&2; exit 1; }
    done <"${LIST}"
fi

if [ "${MODE}" = "upgrade" ]; then
    echo "Preparing Verso upgrade in ${ROOT}"
else
    echo "Uninstalling Verso from ${ROOT} (preserving verso/data/, ssh/, sleep/ and reports/)"
fi

if [ -f "${LIST}" ]; then
    while IFS= read -r rel; do
        [ -n "${rel}" ] || continue
        is_safe_rel "${rel}" || continue
        dst="${ROOT}/${rel}"
        if [ "${rel}" = "documents/Verso Redesign.sh" ]; then
            if [ -f "${dst}" ]; then
                if grep -q '^# Name: Verso Redesign$' "${dst}" 2>/dev/null ||
                    { [ -f "${PAYLOAD}/${rel}" ] && cmp -s "${dst}" "${PAYLOAD}/${rel}" 2>/dev/null; }; then
                    rm -f "${dst}"
                fi
            fi
        else
            rm -f "${dst}"
        fi
        prune_parents "${dst%/*}"
    done <"${LIST}"
fi

if [ "${MODE}" != "upgrade" ]; then
    if [ ! -e "${ROOT}/documents/Verso Redesign.sh" ]; then
        rm -rf "${ROOT}/documents/Verso Redesign.sh.sdr"
    fi
    rm -f "${ROOT}/verso-redesign/installed.json" "${ROOT}/verso-redesign/verso-redesign.log" "${ROOT}/verso-redesign/verso-redesign.log.old" \
        "${ROOT}/verso-redesign/running"
    rm -rf "${ROOT}/verso-redesign/update" "${ROOT}/verso-redesign/cache"
    # App-managed folders (dist/components.json, dictionary packs, licenses).
    for dir in bin tools fonts wordforms data/cre dictionaries licenses; do
        rm -rf "${ROOT:?}/verso-redesign/${dir}"
    done
    rmdir "${ROOT}/extensions/verso-redesign" 2>/dev/null || true
    rmdir "${ROOT}/verso-redesign/data" 2>/dev/null || true
    rmdir "${ROOT}/verso-redesign" 2>/dev/null || true
fi

exit 0
