#!/bin/sh
# Verso problem and crash report builder.
# Plain POSIX sh + BusyBox awk: runs on the Kindle even when Verso cannot start.
#
#   sh report.sh crash <ended-description>
#       Writes <root>/verso-redesign/reports/crash-<date>-<time>.txt (session header,
#       last 300 log lines projected to safe diagnostic events, how Verso ended) without deleting historical reports.
#
#   sh report.sh report [--output FILE]
#       Writes <root>/verso-redesign/reports/report-<date>-<time>.txt (or FILE):
#         0. Sessions: how each started and ended, its timings and frame checks
#         1. Verso version, commit and settings summary (no library folders/book names)
#         2. Update state (installed, previous, trial, last rollback)
#         3. Crash report list + newest crash report
#         4. Tail of verso-redesign.log and verso-redesign.log.old (up to 1,000 lines projected to safe diagnostic events)
#         5. Hardware diagnostics (collect-diagnostics.sh)
#         6. /tmp space and the mDNS responder's log (safe diagnostic events only)
#
# Environment overrides (simulator / tests):
#   VERSO_STORAGE_ROOT  replaces /mnt/us
#   VERSO_DATA          replaces <root>/verso-redesign/data
#   VERSO_COLLECTOR     replaces <tools>/collect-diagnostics.sh
#   VERSO_BOOKS         colon-separated library folders to redact in addition to settings

umask 077
LC_ALL=C
export LC_ALL
PATH="/usr/sbin:/usr/bin:/sbin:/bin:${PATH}"
export PATH

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="${VERSO_STORAGE_ROOT:-/mnt/us}"
APP_DIR="${ROOT}/verso-redesign"
DATA_DIR="${VERSO_DATA:-${APP_DIR}/data}"
REPORTS_DIR="${APP_DIR}/reports"
UPDATE_DIR="${APP_DIR}/update"
LOG="${APP_DIR}/verso-redesign.log"
LOG_OLD="${APP_DIR}/verso-redesign.log.old"
SETTINGS="${DATA_DIR}/settings.json"
INSTALLED="${APP_DIR}/installed.json"
COLLECTOR="${VERSO_COLLECTOR:-${SCRIPT_DIR}/collect-diagnostics.sh}"

# Reject redirected report roots and generated temporary files.
no_links() {
    check="$1"
    while [ -n "${check}" ] && [ "${check}" != / ]; do
        case "${check}" in /tmp | /var) ;; *) [ ! -L "${check}" ] || return 1 ;; esac
        check="${check%/*}"
    done
}
no_links "${REPORTS_DIR}" && no_links "${DATA_DIR}" || exit 1

usage() {
    printf '%s\n' \
        'Usage:' \
        '  sh report.sh crash <ended-description>' \
        '  sh report.sh report [--output FILE]'
}

if ! command -v awk >/dev/null 2>&1; then
    printf '%s\n' 'Cannot build report: awk is required.' >&2
    exit 1
fi

# Prints a unique filename under REPORTS_DIR with prefix $1 (crash or report).
# Suffixes use _02, _03, ... ('_' > '.' in ASCII) so lexicographic and mtime
# ordering both put newer files last.
unique_report_path() {
    prefix=$1
    stamp="$(date '+%Y%m%d-%H%M%S')"
    base="${REPORTS_DIR}/${prefix}-${stamp}"
    # Find the highest existing suffix for this timestamp so rotating out the
    # base file never lets a newer crash reuse an older lexicographical slot.
    max_n=0
    if [ -e "${base}.txt" ]; then
        max_n=1
    fi
    for existing in "${base}"_*.txt; do
        [ -e "${existing}" ] || continue
        suf="${existing#${base}_}"
        suf="${suf%.txt}"
        # Strip leading zeros safely in POSIX sh.
        suf="$(printf '%s' "${suf}" | sed 's/^0*//')"
        case "${suf}" in
            '' | *[!0-9]*) continue ;;
        esac
        if [ "${suf}" -gt "${max_n}" ]; then
            max_n="${suf}"
        fi
    done
    if [ "${max_n}" -eq 0 ]; then
        printf '%s.txt\n' "${base}"
    else
        printf '%s_%02d.txt\n' "${base}" "$((max_n + 1))"
    fi
}

# Extracts configured library folders (one per line) from settings.json,
# VERSO_BOOKS, and default Kindle/root paths.
library_roots() {
    if [ -r "${SETTINGS}" ]; then
        awk '
        function unescape(s,    out, i, c, n) {
            out = ""
            n = length(s)
            for (i = 1; i <= n; i++) {
                c = substr(s, i, 1)
                if (c == "\\" && i < n) {
                    i++
                    c = substr(s, i, 1)
                }
                out = out c
            }
            return out
        }
        { content = content "\n" $0 }
        END {
            # library_folders: [ "...", "..." ]
            rest = content
            if (match(rest, /"library_folders"[ \t\r\n]*:[ \t\r\n]*\[/)) {
                rest = substr(rest, RSTART + RLENGTH)
                # Walk until matching ] outside quotes
                in_str = 0; esc = 0; cur = ""
                n = length(rest)
                for (i = 1; i <= n; i++) {
                    c = substr(rest, i, 1)
                    if (in_str) {
                        if (esc) { cur = cur "\\" c; esc = 0 }
                        else if (c == "\\") { esc = 1 }
                        else if (c == "\"") {
                            p = unescape(cur)
                            if (p != "") print p
                            cur = ""
                            in_str = 0
                        } else { cur = cur c }
                    } else {
                        if (c == "\"") { in_str = 1; cur = "" }
                        else if (c == "]") { break }
                    }
                }
            }
            # Legacy library_folder: "..."
            rest = content
            if (match(rest, /"library_folder"[ \t\r\n]*:[ \t\r\n]*"/)) {
                rest = substr(rest, RSTART + RLENGTH)
                esc = 0; cur = ""
                n = length(rest)
                for (i = 1; i <= n; i++) {
                    c = substr(rest, i, 1)
                    if (esc) { cur = cur "\\" c; esc = 0 }
                    else if (c == "\\") { esc = 1 }
                    else if (c == "\"") {
                        p = unescape(cur)
                        if (p != "") print p
                        break
                    } else { cur = cur c }
                }
            }
        }
        ' "${SETTINGS}" 2>/dev/null
    fi
    if [ -n "${VERSO_BOOKS:-}" ]; then
        printf '%s\n' "${VERSO_BOOKS}" | tr ':' '\n'
    fi
    printf '%s\n' \
        "/mnt/us/documents" \
        "${ROOT}/documents"
}

# Raw logs can contain former credentials, escaped JSON and unknown future data.
# Project diagnostic categories rather than attempting to scrub arbitrary text.
# The originals remain on the device; reports do not export them.
redact_stream() {
    # Each input record keeps an ordered slot. Only event-specific enum/scalar
    # projections cross this boundary, never arbitrary messages or identifiers.
    awk '
    function timestamp(s, t) {
        t=s; sub(/^\[/,"",t)
        if (t ~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9][T ][0-9][0-9]:[0-9][0-9]:[0-9][0-9]/) { match(t,/^[0-9-]+[T ][0-9:]+([.][0-9]+)?Z?/);t=substr(t,1,RLENGTH);gsub(/ /,"T",t);return t }
        return "time-unavailable"
    }
    {
        line=$0; if(length(line)>16384) {printf "record=%d oversized-record-omitted\n",NR;next}
        component="legacy"; severity="unknown"; event="unclassified"; cause="unspecified"; detail="none"; metrics="none"
        if (line ~ / WARN /) severity="WARN"
        if (line ~ / ERROR /) severity="ERROR"
        if (line ~ / INFO /) severity="INFO"
        if (line ~ / DEBUG /) severity="DEBUG"
        if (line ~ /verso::store::position/) component="position"
        else if (line ~ /verso::store/) component="store"
        else if (line ~ /verso::online/) component="online"
        else if (line ~ /verso::sync/) component="sync"
        else if (line ~ /verso::dictionary/) component="dictionary"
        else if (line ~ /verso::library/) component="library"
        else if (line ~ /verso::transfer/) component="transfer"
        else if (line ~ /verso::platform/) component="platform"
        else if (line ~ /verso::screens::reader/) component="reader"
        else if (line ~ /verso::update/) component="update"
        else if (line ~ /launcher:/) component="launcher"
        else if (line ~ /verso::logging/) component="crash"
        if (line ~ /saving position:/) event="position-save"
        else if (line ~ /translation settings|credential/) event="credential-save"
        else if (line ~ /reading|loading|read /) event="read"
        else if (line ~ /saving|writing|write /) event="write"
        else if (line ~ /rename/) event="rename"
        else if (line ~ /fsync|sync_all/) event="durability-barrier"
        if (line ~ /online: translation/) event="translation-request"
        if (line ~ /starting.*thread/) event="worker-start"
        if (line ~ /worker.*failed|book thread stopped/ || (severity ~ /WARN|ERROR/ && line ~ /starting.*thread|start.*thread|starting an online lookup|starting progress sync/)) event="worker-failure"
        if (line ~ /[Tt]imed out|timeout|worker did not/) { event="worker-timeout"; cause="timeout" }
        if (line ~ /Permission denied|os error 13/) cause="permission-denied"
        else if (line ~ /No space left|os error 28|disk full/) cause="disk-full"
        else if (line ~ /Read-only file system|os error 30/) cause="read-only"
        else if (line ~ /os error 2|No such file/) cause="not-found"
        else if (line ~ /os error 5|Input.output error/) cause="io-error"
        else if (line ~ /indeterminate|outcome.*unknown/) cause="indeterminate"
        else if (line ~ /TLS|certificate/) cause="tls-validation"
        else if (line ~ /[Uu]nauthorized|wrong username or password|HTTP 401/) cause="authentication"
        else if (line ~ /HTTP 403|[Ff]orbidden/) cause="authorization"
        else if (line ~ /HTTP 429/) cause="rate-limit"
        else if (line ~ /unreachable|Connection refused|no Wi-Fi|NoConnection/) cause="unreachable"
        if (line ~ /panic:|panicked at/) { component="crash"; event="panic" }
        if (line ~ /^fatal |^Ended: crash/) { component="crash"; event="fatal-signal" }
        if (line ~ /fatal backtrace/) { component="crash"; event="backtrace-start" }
        if (line ~ /event=fatal-signal/) { component="crash"; event="fatal-signal" }
        if (line ~ /SIGSEGV/) detail="SIGSEGV"
        else if (line ~ /SIGBUS/) detail="SIGBUS"
        else if (line ~ /SIGILL/) detail="SIGILL"
        else if (line ~ /SIGFPE/) detail="SIGFPE"
        else if (line ~ /SIGABRT/) detail="SIGABRT"
        if (line ~ /SEGV_MAPERR/) cause="unmapped-address"
        if (line ~ /SEGV_ACCERR/) cause="access-violation"
        if (line ~ /rollback|"reason"/) { component="update"; event="rollback" }
        if (line ~ /"reason":"exit"/) cause="process-exit"
        if (line ~ /rollback.*(failed|failure)/) cause="rollback-failed"
        if (line ~ /trial|Trial/) { component="update"; event="trial" }
        if (line ~ /launched from library/) { component="launcher"; event="launch-library" }
        if (line ~ /starting Verso|=== Verso session/) event="session-start"
        if (line ~ /Verso ended: bye/) event="clean-exit"
        if (line ~ /frame check/) event="frame-check"
        if (line ~ /first frame on screen/) event="first-frame"
        if (line ~ /first touch/) event="first-touch"
        if (line ~ /^--- verso-redesign.log.old/) event="previous-log-boundary"
        if (line ~ /^--- verso-redesign.log ---/) event="current-log-boundary"
        # Scalar diagnostics have event-specific grammars; never copy the rest
        # of a provider error, path, symbol, register dump or arbitrary JSON.
        if (component=="online" && match(line, /(in |after )[0-9]+([.][0-9]+)?(ms|s|µs)/)) {
            metrics=substr(line,RSTART,RLENGTH); sub(/^(in |after )/,"",metrics)
        }
        if (match(line, /[(]os error [0-9]+[)]/)) {
            metrics=substr(line,RSTART,RLENGTH); gsub(/[^0-9]/,"",metrics); metrics="errno:" metrics
        }
        if (line ~ /^  #[0-9]+ (verso|verso-redesign|libc[.]so|libc[.]so[.]6)[+]0x[0-9a-f]+$/) {
            component="crash"; event="module-offset"; metrics=line; sub(/^  #/,"",metrics); gsub(/ /,":",metrics)
        }
        if (line ~ /^version: [0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]* [(][a-f0-9]+(, (static musl|musl|static glibc|glibc|other))?[)]$/) {
            event="application-identity"; metrics=line; sub(/^version: /,"",metrics); gsub(/ /,"_",metrics)
        }
        if (line ~ /^orientation: (Portrait|Landscape|PortraitFlipped|LandscapeFlipped)(, auto-rotate (Off|All|Portrait|Landscape))?$/) {
            event="orientation"; metrics=line; sub(/^orientation: /,"",metrics);gsub(/ /,"_",metrics)
        }
        if (match(line, /perf: first_frame_ms=([0-9]+|-|[0-9]+[.][0-9]+) page_turns=[0-9]+ turn_median_ms=([0-9.]+|-) turn_p95_ms=([0-9.]+|-) peak_rss_kib=([0-9]+|-) failed_refreshes=[0-9]+ sleeps=[0-9]+$/)) {
            event="session-perf"; metrics=substr(line,RSTART+6);gsub(/ /,",",metrics)
        }
        if (match(line, /frame check: [0-9]+/)) { metrics=substr(line,RSTART+13);sub(/[^0-9].*$/,"",metrics) }
        if (line ~ /^screen: [a-zA-Z0-9_-]+ [0-9]+x[0-9]+ @ [0-9]+ dpi$/) {
            event="screen-geometry"; metrics=line;sub(/^screen: [^ ]+ /,"",metrics);gsub(/ /,"_",metrics)
        }
        if (line ~ /fatal signal handler faulted/) { component="crash"; event="nested-signal-failure" }
        if (line ~ /mDNS|mdns/) { component="mdns"; if(event=="unclassified")event="service-event" }
        if (line ~ /mDNS:.*missing/) { event="service-unavailable";cause="not-found" }
        if (line ~ /mDNS:.*couldn.t start|mDNS: the responder didn.t start/) event="service-start-failed"
        if (line ~ /mDNS: restarting|mDNS responder .* exited; will restart/) event="service-restart"
        if (line ~ /mDNS: the responder didn.t stop/) event="service-stop-failed"
        if (line ~ /mDNS: advertising the device name/) event="service-ready"
        if (line ~ /Wi-Fi transfer: port [0-9]+ is in use/) { event="listener-bind-failed";cause="address-in-use" }
        if (line ~ /Wi-Fi transfer: Wi-Fi didn.t turn on/) { event="service-start-failed";cause="unreachable" }
        if (line ~ /Wi-Fi transfer: writing the firewall marker/) event="firewall-marker-write"
        if (line ~ /^(vrd-mdns|verso(-redesign)?-mdns) \[/) {
            component="mdns";event="service-event"
            if(match(line,/\[[ ]*[0-9]+[.][0-9]+s\]/)) {err=metrics;metrics=substr(line,RSTART,RLENGTH);gsub(/[\[\] ]/,"",metrics);metrics="elapsed:" metrics;if(err ~ /^errno:[0-9]+$/)metrics=metrics "," err}
            if(line ~ /no network/) {event="service-unavailable";cause="unreachable"}
            if(line ~ /can.t open the mDNS socket/) event="listener-bind-failed"
            if(line ~ /can.t join the mDNS group/) event="service-group-failed"
            if(line ~ /is taken; trying/) event="service-name-conflict"
            if(line ~ /poll:/) event="service-poll-failed"
            if(line ~ /receive:/) event="service-receive-failed"
            if(line ~ /started for|answering as/) event="service-ready"
            if(match(line,/stopping: (signal|error|the watched process exited); [0-9]+ queries for our name from [0-9]+ address[(]es[)]$/)) {
                stats=substr(line,RSTART);sub(/^stopping: /,"",stats)
                event="service-stop";cause="process-exit"
                if(stats ~ /^signal;/)cause="signal-stop"
                if(stats ~ /^error;/)cause="service-error"
                sub(/^[^;]+; /,"",stats);gsub(/ queries for our name from /,",askers:",stats);sub(/ address[(]es[)]$/,"",stats)
                metrics=metrics ",queries:" stats
            }
        }
        if(line ~ /launcher: finishing an interrupted install/) {event="update-recovery";cause="interrupted-install"}
        if(line ~ /launcher: finishing an interrupted rollback/) {event="update-recovery";cause="interrupted-rollback"}
        if(line ~ /launcher: refusing.*(recovery plan|staged plan|unsafe update state)/) {event="update-recovery-refused";cause="unsafe-plan"}
        if(line ~ /launcher: (couldn.t begin installing|switching the update in failed|couldn.t put the update on trial)/) {event="update-install-failed";cause="install-failed"}
        if(line ~ /launcher: going back failed/) {event="rollback";cause="rollback-failed"}
        if(line ~ /launcher: the last session.*has no end/) {event="session-interrupted";cause="interrupted-session"}
        # The existing launcher captures filtered kernel crash/OOM lines.
        # Preserve the mechanism, never process names, paths or memory text.
        if(line ~ /[Oo]ut of memory|[Kk]illed process [0-9]+/) {component="crash";event="kernel-fault";cause="out-of-memory"}
        else if(line ~ /[Uu]nhandled.*[Aa]lignment|[Aa]lignment (trap|fault)/) {component="crash";event="kernel-fault";cause="alignment-fault"}
        if(match(line,/launcher: the new version hasn.t started after [0-9]+ s; stopping it/)) {
            event="update-start-timeout";cause="timeout";metrics=substr(line,RSTART,RLENGTH);sub(/^.*after /,"",metrics);sub(/ s;.*$/,"s",metrics)
        }
        if (line ~ /cancelled|canceled|Obsolete/) cause="cancelled"
        if (line ~ /unreadable|invalid response|bad response/) cause="invalid-response"
        if (line ~ /QuotaExceeded/) cause="quota"
        if (line ~ /not HTTPS/) cause="insecure-endpoint"
        if (line ~ /HTTP 500/) cause="server-error"
        if (match(line, /Verso ended: (bye|crash|panic|unsupported|exit|restart)( [(](SIGSEGV|SIGABRT|SIGBUS|SIGILL|SIGFPE), code [0-9]+[)]| [(]code [0-9]+[)])? [(]after [0-9]+s, [0-9]+B logged[)]$/)) {
            event="session-end";metrics=substr(line,RSTART+13);gsub(/ /,"_",metrics)
        }
        if (match(line, /frame check [0-9]+[.][0-9]+ s after the (launch|wake) frame/)) {
            metrics=substr(line,RSTART,RLENGTH);gsub(/ /,"_",metrics);event="frame-check"
            if (line ~ /framebuffer intact/) cause="frame-intact"
            if (line ~ /framebuffer OVERWRITTEN/) cause="frame-overwritten"
            if (match(line, /framebuffer OVERWRITTEN in [0-9]+ of [0-9]+ rows, panel rows -?[0-9]+ to -?[0-9]+/)) {
                rows=substr(line,RSTART,RLENGTH);sub(/^framebuffer OVERWRITTEN in /,"",rows);gsub(/ /,"_",rows)
                metrics=metrics ",overwritten=" rows
            }
        }
        if (match(line, /first (touch|frame on screen) [0-9]+([.][0-9]+)?( s|ms|s|µs)/)) {
            metrics=substr(line,RSTART,RLENGTH);gsub(/ /,"_",metrics);event="display-timing"
            if (match(line, / after the (launch|wake) frame/)) {context=substr(line,RSTART,RLENGTH);gsub(/ /,"_",context);metrics=metrics context}
        }
        if (match(line, /first touch: [0-9]+ refresh[(]es[)], largest [0-9]+x[0-9]+/)) {
            metrics=substr(line,RSTART,RLENGTH);gsub(/ /,"_",metrics);event="touch-refresh"
        }
        if (line ~ /first touch: refreshed nothing/) { event="touch-refresh";cause="no-refresh" }
        if (match(line, /(BUS_ADRALN|BUS_ADRERR|BUS_OBJERR|ILL_ILLOPC|ILL_ILLOPN|ILL_ILLADR|ILL_PRVOPC|FPE_INTDIV|FPE_FLTDIV|SI_USER|SI_TKILL)/)) cause=substr(line,RSTART,RLENGTH)
        # Re-project canonical event records field-by-field, never by report
        # version. Unknown enum/metric values fail closed instead of being echoed.
        count=split(line,parts," ")
        if(count==8 && parts[1] ~ /^record=[0-9]+$/ && parts[2] ~ /^time=([0-9T:.Z-]+|time-unavailable)$/) {
            c=parts[3];sub(/^component=/,"",c)
            l=parts[4];sub(/^level=/,"",l)
            e=parts[5];sub(/^event=/,"",e)
            why=parts[6];sub(/^cause=/,"",why)
            sig=parts[7];sub(/^detail=/,"",sig)
            met=parts[8];sub(/^metrics=/,"",met)
            if(c ~ /^(legacy|position|store|online|sync|dictionary|library|transfer|platform|reader|update|launcher|crash|mdns)$/ && l ~ /^(unknown|WARN|ERROR|INFO|DEBUG)$/ && e ~ /^(unclassified|position-save|credential-save|read|write|rename|durability-barrier|translation-request|worker-start|worker-failure|worker-timeout|panic|fatal-signal|kernel-fault|backtrace-start|rollback|trial|launch-library|session-start|clean-exit|frame-check|first-frame|first-touch|previous-log-boundary|current-log-boundary|module-offset|application-identity|orientation|screen-geometry|session-perf|nested-signal-failure|service-event|service-unavailable|service-start-failed|service-restart|service-stop-failed|service-ready|service-group-failed|service-name-conflict|service-poll-failed|service-receive-failed|service-stop|listener-bind-failed|firewall-marker-write|update-recovery|update-recovery-refused|update-install-failed|session-interrupted|update-start-timeout|session-end|display-timing|touch-refresh)$/ && why ~ /^(unspecified|timeout|permission-denied|disk-full|read-only|not-found|io-error|indeterminate|tls-validation|authentication|authorization|rate-limit|unreachable|unmapped-address|access-violation|out-of-memory|alignment-fault|process-exit|rollback-failed|cancelled|invalid-response|server-error|quota|insecure-endpoint|frame-intact|frame-overwritten|no-refresh|address-in-use|signal-stop|service-error|interrupted-install|interrupted-rollback|unsafe-plan|install-failed|interrupted-session|BUS_ADRALN|BUS_ADRERR|BUS_OBJERR|ILL_ILLOPC|ILL_ILLOPN|ILL_ILLADR|ILL_PRVOPC|FPE_INTDIV|FPE_FLTDIV|SI_USER|SI_TKILL)$/ && sig ~ /^(none|SIGSEGV|SIGBUS|SIGILL|SIGFPE|SIGABRT)$/) {
                component=c;severity=l;event=e;cause=why;detail=sig
                if(c=="mdns" && met ~ /^elapsed:[0-9]+[.][0-9]+s(,errno:[0-9]+|,queries:[0-9]+,askers:[0-9]+)?$/)metrics=met
                if(e=="session-perf" && met ~ /^first_frame_ms=([0-9.]+|-),page_turns=[0-9]+,turn_median_ms=([0-9.]+|-),turn_p95_ms=([0-9.]+|-),peak_rss_kib=([0-9]+|-),failed_refreshes=[0-9]+,sleeps=[0-9]+$/)metrics=met
                if(e=="application-identity" && met ~ /^[0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]*_[(][a-f0-9]+(,_(static_musl|musl|static_glibc|glibc|other))?[)]$/)metrics=met
                if(e=="display-timing" && met ~ /^first_(touch|frame_on_screen)_[0-9]+([.][0-9]+)?(_s|ms|s|µs)(_after_the_(launch|wake)_frame)?$/)metrics=met
                if(e=="frame-check" && met ~ /^frame_check_[0-9]+[.][0-9]+_s_after_the_(launch|wake)_frame(,overwritten=[0-9]+_of_[0-9]+_rows,_panel_rows_-?[0-9]+_to_-?[0-9]+)?$/)metrics=met
                if(e=="touch-refresh" && met ~ /^first_touch:_[0-9]+_refresh[(]es[)],_largest_[0-9]+x[0-9]+$/)metrics=met
                if(e=="session-end" && met ~ /^(bye|crash|panic|unsupported|exit|restart)(_[(](SIGSEGV|SIGABRT|SIGBUS|SIGILL|SIGFPE),_code_[0-9]+[)]|_[(]code_[0-9]+[)])?_[(]after_[0-9]+s,_[0-9]+B_logged[)]$/)metrics=met
                if(e=="orientation" && met ~ /^(Portrait|Landscape|PortraitFlipped|LandscapeFlipped)(,_auto-rotate_(Off|All|Portrait|Landscape))?$/)metrics=met
                if(e=="screen-geometry" && met ~ /^[0-9]+x[0-9]+_@_[0-9]+_dpi$/)metrics=met
                if(met ~ /^(none|errno:[0-9]+|[0-9]+([.][0-9]+)?(ms|s|µs)|[0-9]+:(verso|verso-redesign|libc[.]so|libc[.]so[.]6)[+]0x[0-9a-f]+)$/) metrics=met
            }
        }
        printf "record=%d time=%s component=%s level=%s event=%s cause=%s detail=%s metrics=%s\n", NR,(count==8 && parts[2] ~ /^time=[0-9T:.Z-]+$/ ? substr(parts[2],6) : timestamp(line)),component,severity,event,cause,detail,metrics
    }
    END { print "[Raw log and historical report text omitted for credential privacy.]" }
    '
}

# Extracts the last === Verso session === ... === end session === block from
# verso-redesign.log (plus any "session frontlight:" and "session motion sensor:" lines
# logged after it).
extract_session_header() {
    if [ ! -r "${LOG}" ]; then
        printf '%s\n' '[no verso-redesign.log found]'
        return
    fi
    awk '
        /=== Verso session ===/ {
            in_block = 1
            block = $0
            frontlight = ""
            motion = ""
            next
        }
        in_block {
            block = block "\n" $0
            if (/=== end session ===/) {
                in_block = 0
            }
            next
        }
        /session frontlight:/ {
            frontlight = $0
        }
        /session motion sensor:/ {
            motion = $0
        }
        END {
            if (block != "") {
                print block
                if (frontlight != "") print frontlight
                if (motion != "") print motion
            } else {
                print "[no session header found in verso-redesign.log]"
            }
        }
    ' "${LOG}" 2>/dev/null
}

# Extracts the last "version: ..." line from verso-redesign.log (including indented continuation lines).
last_session_version() {
    if [ -r "${LOG}" ]; then
        awk '/^[ \t]*version: / {
            v = $0
            sub(/^[ \t]*version: /, "", v)
        } END { if (v ~ /^[0-9]+[.][0-9]+[.][0-9]+([-a-zA-Z0-9.]*)? [(][a-f0-9]+(, (static musl|musl|static glibc|glibc|other))?[)]$/) print v }' "${LOG}" 2>/dev/null
    fi
}

# Prints a safe summary of settings.json with library_folders, library_folder,
# and hostname omitted.
settings_summary() {
    if [ ! -r "${SETTINGS}" ]; then
        printf '%s\n' '[no settings.json found]'
        return
    fi
    awk '
    { content = content "\n" $0 }
    END {
        # Strip library_folders ([...]) and library_folder ("...") and hostname ("...").
        # Walk character by character at depth 1 of the root JSON object so we
        # never depend on formatting (pretty vs compact) and never leak paths.
        n = length(content)
        i = 1
        while (i <= n && substr(content, i, 1) != "{") i++
        if (i > n) { print "[unreadable settings.json]"; exit }
        i++
        printed = 0
        while (i <= n) {
            # Skip whitespace and commas
            while (i <= n && substr(content, i, 1) ~ /[ \t\r\n,]/) i++
            if (i > n || substr(content, i, 1) == "}") break
            # Read key string
            if (substr(content, i, 1) != "\"") break
            i++
            key = ""; esc = 0
            while (i <= n) {
                c = substr(content, i, 1); i++
                if (esc) { key = key c; esc = 0 }
                else if (c == "\\") { esc = 1 }
                else if (c == "\"") { break }
                else { key = key c }
            }
            while (i <= n && substr(content, i, 1) ~ /[ \t\r\n:]/) i++
            # Read value (balanced {}, [], "", or primitive)
            val_start = i
            c = substr(content, i, 1)
            if (c == "{" || c == "[") {
                open_c = c
                close_c = (c == "{") ? "}" : "]"
                depth = 0; in_s = 0; esc = 0
                while (i <= n) {
                    ch = substr(content, i, 1); i++
                    if (in_s) {
                        if (esc) esc = 0
                        else if (ch == "\\") esc = 1
                        else if (ch == "\"") in_s = 0
                    } else {
                        if (ch == "\"") in_s = 1
                        else if (ch == open_c) depth++
                        else if (ch == close_c) { depth--; if (depth == 0) break }
                    }
                }
            } else if (c == "\"") {
                i++; esc = 0
                while (i <= n) {
                    ch = substr(content, i, 1); i++
                    if (esc) esc = 0
                    else if (ch == "\\") esc = 1
                    else if (ch == "\"") break
                }
            } else {
                while (i <= n && substr(content, i, 1) !~ /[,}\r\n]/) i++
            }
            val = substr(content, val_start, i - val_start)
            gsub(/[ \t\r\n]+/, " ", val)
            sub(/^ /, "", val); sub(/ $/, "", val)
            if (key == "deepl_api_key") {
                if (val != "null" && val != "\"\"") {
                    printf "  %s: <redacted>\n", key
                    printed++
                }
                continue
            }
            if (key == "progress_sync") {
                # The switches and preset only: never the address, username or key.
                shown = ""
                sync_n = split("on check send send_every wifi preset", sync_names, " ")
                for (sync_f = 1; sync_f <= sync_n; sync_f++) {
                    pattern = "(true|false)"
                    if (sync_names[sync_f] == "check" || sync_names[sync_f] == "send") pattern = "\"(automatic|manual)\""
                    if (sync_names[sync_f] == "preset") pattern = "\"(book_orbit|koreader|other)\""
                    if (sync_names[sync_f] == "wifi") pattern = "\"(never|always|battery_10|battery_20|battery_30)\""
                    if (sync_names[sync_f] == "send_every") pattern = "[0-9]+"
                    if (match(val, "\"" sync_names[sync_f] "\" ?: ?" pattern)) {
                        shown = shown (shown == "" ? "" : ", ") substr(val, RSTART, RLENGTH)
                    }
                }
                printf "  %s: {%s} (address, username and key redacted)\n", key, shown
                printed++
                continue
            }
            if (key == "library_folders" || key == "library_folder" || key == "hostname") {
                continue
            }
            safe = 0
            if (key ~ /^(page_flash|daily_reading_goal_mins|text_files_min_kb)$/ && val ~ /^[0-9]+$/) safe = 1
            if (key ~ /^(check_updates|auto_wifi|drawer_enabled|confirm_exit)$/ && val ~ /^(true|false)$/) safe = 1
            if (key == "tap_zones" && val ~ /^"(standard|mirrored|halves)"$/) safe = 1
            if (key == "sleep_show" && val ~ /^"(pictures|cover|nothing)"$/) safe = 1
            if (key == "translate_provider" && val ~ /^"(google|deepl)"$/) safe = 1
            if (safe) { printf "  %s: %s\n", key, val; printed++ }
        }
        if (printed == 0) print "[empty settings.json]"
    }
    ' "${SETTINGS}" 2>/dev/null
}

# Prints a readable summary of installed.json.
installed_summary() {
    if [ ! -r "${INSTALLED}" ]; then
        printf '%s\n' '[no installed.json found]'
        return
    fi
    awk '
        { content = content " " $0 }
        END {
            if (match(content, /"version"[ \t]*:[ \t]*"[^"]*"/)) {
                v = substr(content, RSTART, RLENGTH)
                sub(/^"version"[ \t]*:[ \t]*"/, "", v); sub(/"$/, "", v)
                if (v ~ /^[0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]*$/) printf "Installed version: %s\n", v
                else print "Installed version: unavailable (invalid metadata)"
            }
            if (match(content, /"dev"[ \t]*:[ \t]*(true|false)/)) {
                d = substr(content, RSTART, RLENGTH)
                sub(/^"dev"[ \t]*:[ \t]*/, "", d)
                printf "Dev install: %s\n", d
            }
        }
    ' "${INSTALLED}" 2>/dev/null
}

# Tails up to $1 lines across verso-redesign.log.old and verso-redesign.log combined.
combined_log_tail() {
    limit=$1
    if [ ! -r "${LOG}" ] && [ ! -r "${LOG_OLD}" ]; then
        printf '%s\n' '[no log files found]'
        return
    fi
    cur_lines=0
    if [ -r "${LOG}" ]; then
        cur_lines="$(wc -l <"${LOG}" 2>/dev/null | tr -d ' ')"
        case "${cur_lines}" in '' | *[!0-9]*) cur_lines=0 ;; esac
    fi
    if [ "${cur_lines}" -ge "${limit}" ]; then
        tail -n "${limit}" "${LOG}" 2>/dev/null
    else
        rem=$((limit - cur_lines))
        if [ -r "${LOG_OLD}" ] && [ "${rem}" -gt 0 ]; then
            printf '%s\n' '--- verso-redesign.log.old ---'
            tail -n "${rem}" "${LOG_OLD}" 2>/dev/null
        fi
        if [ -r "${LOG}" ]; then
            printf '%s\n' '--- verso-redesign.log ---'
            cat "${LOG}" 2>/dev/null
        fi
    fi
}

# The lines that tell sessions apart and how each went, from both logs.
session_lines() {
    for f in "${LOG_OLD}" "${LOG}"; do
        [ -r "${f}" ] && grep -E ' launcher: (launched from|the last session|active app|starting Verso|Verso ended)|\] (perf:|first frame on screen|frame check|first touch|(remote|page buttons) [^:]*: ([0-9]+ forward|first |left to ))' "${f}" 2>/dev/null
    done | tail -n 60
}

# Lists crash-*.txt files, newest first.
list_crash_reports() {
    [ -d "${REPORTS_DIR}" ] || return 0
    # Use ls -1t for mtime order; sort ties by name descending via awk if needed.
    # Since filenames have YYYYMMDD-HHMMSS[_NN], reverse lexicographical order
    # matches chronological order reliably even when mtimes are identical.
    (cd "${REPORTS_DIR}" 2>/dev/null && for f in crash-*.txt; do
        [ -f "${f}" ] || continue
        printf '%s\n' "${f}" | awk '/^crash-[0-9]+-[0-9]+(_[0-9]+)?[.]txt$/ {ok=1} END {exit !ok}' || continue
        printf '%s\n' "${f}"
    done) | sort -r
}

# Prints a brief non-PII device/ABI summary (Kindle model code, firmware,
# kernel, libc). Delegates to collect-diagnostics.sh --identity when available.
device_identity() {
    if [ -r "${COLLECTOR}" ] && grep -q -- '--identity' "${COLLECTOR}" 2>/dev/null; then
        sh "${COLLECTOR}" --identity 2>/dev/null && return
    fi
    printf 'Kernel and architecture: %s\n' "$(uname -srm 2>/dev/null || printf '[unavailable]')"
    libc_ver="$(getconf GNU_LIBC_VERSION 2>/dev/null || true)"
    printf 'host libc: %s\n' "${libc_ver:-[unavailable]}"
}

do_crash() {
    ended="$1"
    mkdir -p "${REPORTS_DIR}" || exit 1
    out="$(unique_report_path crash)"
    no_links "${out}" || exit 1
    tmp="$(mktemp "${out}.tmp.XXXXXX")" || exit 1
    trap 'rm -f "${tmp}"' 0
    trap 'exit 1' HUP INT TERM
    {
        printf '%s\n' 'Verso crash report - format 3'
        printf 'Created: %s (log times are UTC)\n' "$(date '+%Y-%m-%d %H:%M:%S %z')"
        printf '%s\n' "Ended: ${ended}" | redact_stream
        installed_summary
        printf '\n== Device identity ==\n'
        device_identity
        printf '\n== Session header ==\n'
        extract_session_header | redact_stream
        printf '\n== Last 300 log lines (safe diagnostic events; raw text omitted) ==\n'
        if [ -r "${LOG}" ]; then
            tail -n 300 "${LOG}" 2>/dev/null | redact_stream
        else
            printf '%s\n' '[no verso-redesign.log found]'
        fi
    } >"${tmp}" && mv -f "${tmp}" "${out}" || {
        rm -f "${tmp}"
        exit 1
    }
    # Preserve historical owner reports; retention/export policy belongs to I4.10.B.
    printf '%s\n' "${out}"
}

do_report() {
    out="$1"
    if [ -z "${out}" ]; then
        mkdir -p "${REPORTS_DIR}" || exit 1
        out="$(unique_report_path report)"
    else
        mkdir -p "$(dirname "${out}")" || exit 1
    fi
    no_links "${out}" || exit 1
    tmp="$(mktemp "${out}.tmp.XXXXXX")" || exit 1
    trap 'rm -f "${tmp}"' 0
    trap 'exit 1' HUP INT TERM
    TAB="$(printf '\t')"
    {
        printf '%s\n' \
            'Verso problem report - format 3' \
            "Created: $(date '+%Y-%m-%d %H:%M:%S %z') (log times are UTC)" \
            'Standard diagnostic report. Raw log and historical report text is omitted; safe diagnostic events and settings are projected.'

        printf '\n== Sessions (newest last) ==\n'
        session_lines | redact_stream

        printf '\n== 1. Verso version and settings ==\n'
        installed_summary
        sess_ver="$(last_session_version)"
        printf 'Last session version: %s\n' "${sess_ver:-unknown}"
        device_identity
        printf 'Settings (library folders and book names omitted):\n'
        settings_summary

        printf '\n== 2. Update state ==\n'
        installed_summary
        if [ -r "${UPDATE_DIR}/previous/plan.txt" ]; then
            prev_ver="$(sed -n "s/^from${TAB}//p" "${UPDATE_DIR}/previous/plan.txt" 2>/dev/null | head -n 1)"
            printf 'Previous version (available to go back): %s\n' "$(printf '%s\n' "${prev_ver}" | awk '/^[0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]*$/ {print;ok=1} END {if(!ok)print "unknown"}')"
        else
            printf '%s\n' 'Previous version: none'
        fi
        if [ -r "${UPDATE_DIR}/trial" ]; then
            printf 'Trial attempts: %s\n' "$(awk '/^[0-9]+$/ {print;ok=1} END {if(!ok)print "unknown"}' "${UPDATE_DIR}/trial" 2>/dev/null)"
        else
            printf '%s\n' 'Trial: none'
        fi
        if [ -r "${UPDATE_DIR}/rollback.json" ]; then
            printf '%s\n' 'Last rollback:'
            # The launcher owns this root-field order. Copy only a validated
            # scalar prefix; log strings and unknown records never bypass projection.
            awk '
              /^\{"format":1,"from":"[0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]*","to":"[0-9]+[.][0-9]+[.][0-9]+[-a-zA-Z0-9.]*","reason":"(exit|hang|install|interrupted|requested)","status":([0-9]+|null),"time":[0-9]+,"log":/ {
                safe=$0;sub(/,"log":.*$/,"",safe);print "Rollback metadata: " safe "}"
              }
            ' "${UPDATE_DIR}/rollback.json"
            awk '{ gsub(/","/, "\",\n\""); print }' "${UPDATE_DIR}/rollback.json" | redact_stream
        else
            printf '%s\n' 'Last rollback: none'
        fi

        printf '\n== 3. Crash reports ==\n'
        crashes="$(list_crash_reports)"
        if [ -z "${crashes}" ]; then
            printf '%s\n' '[none]'
        else
            printf '%s\n' "${crashes}" | while IFS= read -r cf; do
                [ -n "${cf}" ] || continue
                sz="$(wc -c <"${REPORTS_DIR}/${cf}" 2>/dev/null | tr -d ' ')"
                printf '  %s (%s bytes)\n' "${cf}" "${sz:-?}"
            done
            newest="$(printf '%s\n' "${crashes}" | head -n 1)"
            if [ -n "${newest}" ] && [ -r "${REPORTS_DIR}/${newest}" ]; then
                printf '\n--- Newest crash report: %s ---\n' "${newest}"
                # Format 1 cut titles in half, which can't be redacted any more.
                awk '
                    NR == 1 { old = / format 1$/ }
                    { print }
                    old && /^== Last / { print "[left out: written by an earlier version]"; exit }
                ' "${REPORTS_DIR}/${newest}" 2>/dev/null | redact_stream
            fi
        fi

        printf '\n== 4. Logs (up to 1000 lines, safe diagnostic events; raw text omitted) ==\n'
        combined_log_tail 1000 | redact_stream

        printf '\n== 5. Hardware diagnostics ==\n'
        if [ -r "${COLLECTOR}" ]; then
            sh "${COLLECTOR}" 2>/dev/null || printf '%s\n' '[collect-diagnostics.sh failed]'
        else
            printf '[collect-diagnostics.sh not found at %s]\n' "${COLLECTOR}"
        fi

        # A full /tmp stops the mDNS responder.
        printf '\n== 6. /tmp and the mDNS responder ==\n'
        df -k /tmp 2>/dev/null || printf '%s\n' '[df failed]'
        if [ -r /tmp/verso-redesign/mdns.log ]; then
            printf '%s\n' '--- /tmp/verso-redesign/mdns.log (last 40 lines) ---'
            tail -n 40 /tmp/verso-redesign/mdns.log 2>/dev/null |
                redact_stream
        else
            printf '%s\n' '[no /tmp/verso-redesign/mdns.log]'
        fi

        printf '\n== End of problem report ==\n'
    } >"${tmp}" && mv -f "${tmp}" "${out}" || {
        rm -f "${tmp}"
        exit 1
    }
    if [ -d "${APP_DIR}" ]; then
        printf '%s report: created %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" "${out}" >>"${LOG}" 2>/dev/null || true
    fi
    printf '%s\n' "${out}"
}

case "${1:-}" in
    project)
        # Transfer supplies a bounded snapshot of one selected report. Never
        # trust a report header as proof of privacy, including format 3.
        redact_stream
        ;;
    crash)
        shift
        do_crash "${1:-crash}"
        ;;
    report)
        shift
        out_file=""
        if [ "${1:-}" = "--output" ]; then
            out_file="${2:-}"
            [ -n "${out_file}" ] || { usage >&2; exit 2; }
        elif [ -n "${1:-}" ]; then
            usage >&2
            exit 2
        fi
        do_report "${out_file}"
        ;;
    -h|--help)
        usage
        exit 0
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac
