#!/usr/bin/env bash
# Deterministic Linux process verification. Never run against host service roots.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -s) != Linux ]]; then
  echo 'UNEXECUTED: requires Linux with unprivileged user/mount/PID/network namespaces.' >&2
  exit 77
fi
if [[ ${1:-} == --inside ]]; then
  # unshare has already isolated mounts/PIDs/network; no firewall flags are used.
  [[ $(readlink /proc/self/ns/pid) != "$I51C_OUTER_PID_NS" ]]
  [[ $(readlink /proc/self/ns/mnt) != "$I51C_OUTER_MNT_NS" ]]
  [[ $(readlink /proc/self/ns/net) != "$I51C_OUTER_NET_NS" ]]
  mount --make-rprivate /
  mount -t tmpfs tmpfs /tmp
  mount -t tmpfs tmpfs /mnt
  mkdir -p /tmp/verso-redesign /mnt/us/verso-redesign/bin
  printf 'private namespaces\n' > /tmp/verso-redesign/.i51c-isolated
  cp "$2" /mnt/us/verso-redesign/bin/vrd-mdns
  cp "$3" /mnt/us/verso-redesign/bin/verso-redesign
  export XDG_DATA_HOME=/mnt/us/verso-redesign
  /mnt/us/verso-redesign/bin/verso-redesign --exact platform::mdns::linux_integration::isolated_responder_ownership_and_cleanup --ignored --nocapture --test-threads=1
  exit
fi
case "$PWD/" in /tmp/*|/mnt/*) echo 'Use a Linux checkout outside /tmp and /mnt (private mounts hide them).' >&2; exit 77;; esac
command -v unshare >/dev/null
command -v mount >/dev/null
cargo build -p verso-mdns --locked
cargo test -p verso-mdns --locked
manifest=$(mktemp)
trap 'rm -f "$manifest"' EXIT
cargo test -p verso --locked --no-run --message-format=json > "$manifest"
fixture=$(python3 - "$manifest" <<'PY'
import json,sys
for line in open(sys.argv[1]):
    obj=json.loads(line)
    if obj.get('reason')=='compiler-artifact' and obj.get('target',{}).get('name')=='verso' and obj.get('profile',{}).get('test') and obj.get('executable'):
        print(obj['executable']); break
else: raise SystemExit('missing verso test executable')
PY
)
export I51C_OUTER_PID_NS=$(readlink /proc/self/ns/pid)
export I51C_OUTER_MNT_NS=$(readlink /proc/self/ns/mnt)
export I51C_OUTER_NET_NS=$(readlink /proc/self/ns/net)
unshare --user --map-root-user --mount --pid --fork --net --mount-proc \
  bash scripts/verify-i51-mdns-linux.sh --inside "$PWD/target/debug/verso-mdns" "$fixture"
