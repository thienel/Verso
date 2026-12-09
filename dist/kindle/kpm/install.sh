#!/bin/sh
# KPM install hook (called with no args on fresh install, or "upgrade" on
# upgrade). Runs relative to the unpacked KPM package folder.
#
# Copies every file listed in files.txt from ./payload/ into the Kindle's
# storage root, writing verso/installed.json last and ensuring
# verso/update/hand-install is present so verso-redesign.sh clears stale OTA state.
# Pre-existing user data under verso/data/ and keys under verso/ssh/ are left
# untouched. Refuses while Verso runs: it would replace files in use.
#
# For tests only: VERSO_STORAGE_ROOT replaces /mnt/us and VERSO_LAUNCHER_BIN
# holds fake Kindle commands.
set -eu

if [ -n "${VERSO_LAUNCHER_BIN:-}" ]; then
    PATH="${VERSO_LAUNCHER_BIN}:${PATH}"
    pidof() { "${VERSO_LAUNCHER_BIN}/pidof" "$@"; }
fi
if pidof verso-redesign >/dev/null 2>&1; then
    echo "verso install: Verso is running; close it and try again" >&2
    exit 1
fi

ROOT="${VERSO_STORAGE_ROOT:-/mnt/us}"
PKG_DIR="$(cd "$(dirname "$0")" && pwd)"
MODE="${1:-install}"
LIST="${PKG_DIR}/files.txt"
PAYLOAD="${PKG_DIR}/payload"

if [ ! -f "${LIST}" ] || [ ! -d "${PAYLOAD}" ]; then
    echo "verso install: package payload is incomplete" >&2
    exit 1
fi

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

install_one() {
    rel="$1"
    if ! is_safe_rel "${rel}"; then
        echo "verso install: refusing unsafe path: ${rel}" >&2
        exit 1
    fi
    src="${PAYLOAD}/${rel}"
    dst="${ROOT}/${rel}"
    if [ ! -f "${src}" ]; then
        echo "verso install: missing payload file: ${rel}" >&2
        exit 1
    fi
    mkdir -p "${dst%/*}"
    # A dotfile in the same folder: the library doesn't list it, and the
    # rename stays inside documents/'s encryption policy (kindle-notes.md).
    tmp="${dst%/*}/.${dst##*/}.kpm-tmp"
    no_links "${tmp}" || { echo "refusing redirected package temp: ${tmp}" >&2; exit 1; }
    cp -f "${src}" "${tmp}"
    if [ -x "${src}" ]; then
        chmod 755 "${tmp}" 2>/dev/null || true
    else
        chmod 644 "${tmp}" 2>/dev/null || true
    fi
    mv -f "${tmp}" "${dst}"
}

no_links "${ROOT}/verso-redesign" && no_links "${ROOT}/extensions/verso-redesign" && no_links "${ROOT}/documents" || exit 1
if [ -f "${LIST}" ]; then
    while IFS= read -r rel; do
        [ -n "${rel}" ] || continue
        is_safe_rel "${rel}" && no_links "${PAYLOAD}/${rel}" || { echo "refusing foreign or redirected package path: ${rel}" >&2; exit 1; }
    done <"${LIST}"
fi

if [ "${MODE}" = "upgrade" ]; then
    echo "Upgrading Verso in ${ROOT}"
else
    echo "Installing Verso into ${ROOT}"
fi

HAS_INSTALLED_JSON=0
while IFS= read -r rel; do
    [ -n "${rel}" ] || continue
    if [ "${rel}" = "verso-redesign/installed.json" ]; then
        HAS_INSTALLED_JSON=1
        continue
    fi
    install_one "${rel}"
done <"${LIST}"

# Ensure hand-install marker is present so verso-redesign.sh resets any stale OTA state.
if [ ! -f "${ROOT}/verso-redesign/update/hand-install" ]; then
    mkdir -p "${ROOT}/verso-redesign/update"
    : >"${ROOT}/verso-redesign/update/hand-install"
fi

# Write installed.json last, after everything else is on disk, so it never
# describes a partial install.
sync
if [ "${HAS_INSTALLED_JSON}" = 1 ]; then
    install_one "verso-redesign/installed.json"
    sync
fi

echo "Verso installed."
exit 0
