#!/bin/sh
# Name: Test Wi-Fi Download
# Author: Verso Redesign
# DontUseFBInk
# Icon: data:image/png;base64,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

# One-off Library test of the first-install transport. No installed reader,
# credentials or shell access required. Never run or unpack the response.
set -u
umask 077
PATH=/usr/sbin:/usr/bin:/sbin:/bin
export PATH
ROOT=/mnt/us
TMP=/tmp/verso-redesign
URL=https://github.com/cli/cli/releases/download/v2.74.2/gh_2.74.2_checksums.txt
SIZE=1950
SHA=e6e6acefcf69c32c3f607ea170bd1170160c445d626a54e50834ca2ec2d4de24

# Stop painting permanently if SH_Integration yields the foreground.
display=none
active() {
    app=$(lipc-get-prop com.lab126.appmgrd activeApp 2>/dev/null) || return 1
    case "${app#app://}" in
        com.notmarek.shell_integration.launcher|tech.hackerdude.shell_integration.launcher) ;;
        *) return 1 ;;
    esac
    [ "$(lipc-get-prop com.lab126.powerd state 2>/dev/null)" = active ]
}
line() {
    printf '%s\n' "$2"
    [ "$display" != none ] || return 0
    active || { display=none; return 0; }
    case "$display" in
        scaled) eips_v2 text --scale "$scale" -x $((16 * scale)) -y $(((16 + $1 * 16) * scale)) "$2" >/dev/null 2>&1 || : ;;
        classic) eips 3 $((2 + 2 * $1)) "$2" >/dev/null 2>&1 || : ;;
    esac
}
report=
work=
cleanup() {
    [ -n "$work" ] || return 0
    rm -f "$work/transfer" "$work/status" && rmdir "$work" || return 1
    work=
}
finish() {
    trap - EXIT HUP INT TERM
    result=$1
    detail=$2
    if ! cleanup; then
        result=FAIL
        detail="Cleanup failed"
    fi
    if [ -n "$report" ] && printf 'result=%s\ndetail=%s\n' "$result" "$detail" >>"$report"; then
        saved="Report saved on Kindle"
    else
        saved="Could not save report"
        result=FAIL
    fi
    line 6 "$result"
    line 7 "$detail"
    line 8 "$saved"
    line 10 "Returning to Library..."
    if [ "$display" != none ]; then sleep 7; fi
    [ "$result" = PASS ] && exit 0
    exit 1
}
fail() { finish FAIL "$1"; }
log() { printf '%s\n' "$1" >>"$report" || fail "Report write error"; }

# Give appmgrd the same startup window as the installer.
if ! active && pidof sh_integration_launcher >/dev/null; then sleep 1; fi
if active; then
    if eips_v2 clear >/dev/null 2>&1; then
        display=scaled
        scale=3
        if [ -r /sys/class/graphics/fb0/virtual_size ]; then
            IFS=, read -r width height </sys/class/graphics/fb0/virtual_size || :
            case "${width:-}" in
                1[0-1][0-9][0-9]) scale=5 ;;
                1[2-9][0-9][0-9]|2[0-9][0-9][0-9]) scale=6 ;;
            esac
        fi
    elif eips -c >/dev/null 2>&1; then
        display=classic
    fi
fi
line 0 "Wi-Fi download test"
[ -d "$ROOT/documents" ] && [ ! -L "$ROOT" ] || fail "Check Kindle storage"
folder=$(mktemp -d "$ROOT/verso-redesign-wifi.XXXXXX") || fail "Check Kindle storage"
report="$folder/result.log"
trap cleanup EXIT
trap 'fail "Interrupted"' HUP INT TERM
log "test=github-release-wifi-v1"
line 1 "1/4  Checking Wi-Fi"
for tool in curl env head tail wc sha256sum; do
    command -v "$tool" >/dev/null || fail "Missing $tool"
done
version=$(env -i PATH="$PATH" curl -q --version 2>/dev/null | head -n 1)
version=${version#curl }
version=${version%% *}
case "$version" in ''|*[!0-9.]*) version=unknown ;; esac
log "curl_version=$version"
case "$(lipc-get-prop com.lab126.wifid enable 2>/dev/null)" in
    1) log "wifi=enabled" ;;
    0) fail "Turn on Wi-Fi and retry" ;;
    *) fail "Wi-Fi state unavailable" ;;
esac
if [ -L /tmp ]; then
    [ "$(readlink /tmp)" = /var/tmp ] && [ ! -L /var ] && [ ! -L /var/tmp ] || fail "Check temporary storage"
fi
[ ! -L "$TMP" ] && mkdir -p "$TMP" || fail "Check temporary storage"
work=$(mktemp -d "$TMP/wifi.XXXXXX") || fail "Check temporary storage"

line 2 "2/4  GitHub HTTPS"
# Use the installer flags and byte cap. Append only the status and redirect
# count to the stream. Never log response headers, locations or error text.
(
    env -i PATH="$PATH" curl -q --silent --fail --location --max-redirs 4 \
        --proto '=https' --proto-redir '=https' --interface 'if!wlan0' \
        --connect-timeout 12 --max-time 180 --speed-limit 1024 --speed-time 25 \
        --max-filesize "$SIZE" --write-out '\n%{http_code} %{num_redirects}\n' "$URL"
    printf '%s\n' "$?" >"$work/status"
) | head -c "$((SIZE + 8))" >"$work/transfer" || fail "Download write error"
read -r code <"$work/status" || fail "Transfer interrupted"
log "curl_exit=$code"
status=$(tail -n 1 "$work/transfer")
case "$status" in
    [0-9][0-9][0-9]' '[0-4])
        log "http=${status% *}"
        log "redirects=${status#* }" ;;
esac
case "$code" in
    0) ;;
    2|4|48) fail "Check curl support" ;;
    6) fail "GitHub DNS failed" ;;
    7|28) fail "Check Wi-Fi and retry" ;;
    35|51|60|77) fail "Check TLS and clock" ;;
    45) fail "Wi-Fi interface error" ;;
    *) fail "Download error $code" ;;
esac
line 3 "3/4  Checking redirect"
case "$status" in '200 '[1-4]) ;; *) fail "Unexpected HTTP reply" ;; esac
line 4 "4/4  Verifying file"
# The write-out suffix is seven bytes. Reject excess data even if the
# first SIZE bytes match. Older curl cannot cap an unknown-length body.
[ "$(wc -c <"$work/transfer")" -eq "$((SIZE + 7))" ] || fail "Wrong download size"
actual=$(head -c "$SIZE" "$work/transfer" | sha256sum) || fail "Cannot verify file"
[ "${actual%% *}" = "$SHA" ] || fail "File check failed"
log "verified_bytes=$SIZE"
finish PASS "GitHub download verified"
