#!/usr/bin/env python3
"""Review a local upstream snapshot without fetching, merging or changing refs."""

import argparse
from collections import defaultdict
import os
import subprocess

BASE = "141e247a2cd8bed6d2260cfac90ed0e9a99e8100"  # Verso v0.4.0

# Selected changes only. One upstream commit may cover more than the named fix.
ADAPTATIONS = [
    ("c9cc97b4c9e34baafc0474493549dba6f4d1d55f", "118d6032c52d04319b4e4573260c67eabf425f97",
     "HTTP request head deadline and Stop"),
    ("51045e7b75604a91fa325e9c2deb4dba40be7388", "1313b3dd6e864ed083d07af22e371c58de00584e",
     "Cancel highlights archive generation"),
    ("b28778ceed579961880d8437c6f341b89e3b25cf", "2593ebfa2ad0cc68399f77a74bc86a8b90e99230",
     "Dictionary install sync and scoped rollback"),
    ("06f87887c00aba8dfc4859564a845799c7b422c2", "354cc1f47eb398f09f447e27edacf216d1f9b570",
     "KOReader sync login proof"),
    ("3e698bd29a8aa59c052441e800ee30e80c0763bd", "354cc1f47eb398f09f447e27edacf216d1f9b570",
     "Credentialed POST redirect handling"),
]


def git(*args):
    data = subprocess.check_output(
        ["git", "--no-pager", *args], env={**os.environ, "GIT_NO_LAZY_FETCH": "1"}
    )
    return data.decode("utf-8", errors="surrogateescape")


def resolve(ref):
    return git("rev-parse", "--verify", "--end-of-options", ref + "^{commit}").strip()


def paths(left, right):
    names = git("diff", "--no-ext-diff", "--no-textconv", "--no-renames",
                "--ignore-submodules=none", "--name-only", "-z", left, right, "--")
    return set(names.split("\0")) - {""}


def area(path):
    if path.startswith((".github/", "scripts/", "dist/", "keys/", "crates/verso-update/")):
        return "Launcher, builds and distribution"
    if path.startswith("crates/verso/src/"):
        module = path.split("/")[3].split(".")[0]
        if module in {"screens", "ui", "gfx", "i18n", "page_layout"}:
            return "Screens and UI"
        if module in {"store", "library", "stats", "annotations", "koreader", "dictionary"}:
            return "Storage, metadata and compatibility"
        if module in {"sync", "transfer", "net", "online", "opds", "calibre"}:
            return "Network and services"
        if module in {"platform", "app", "main", "lock", "update"}:
            return "Runtime and updates"
    return "Other paths"


def report(base, target, fork, since):
    for start, end in ((base, fork), (base, since), (since, target)):
        git("merge-base", "--is-ancestor", start, end)
    upstream = paths(since, target)
    local = paths(base, fork)
    same = upstream - paths(fork, target)
    shared = (upstream & local) - same
    commits = git("log", "--no-show-signature", "--format=%H %s", since + ".." + target).splitlines()
    sources = {line[:40] for line in commits}
    history = set(git("rev-list", fork).splitlines())

    print(f"Base      {base}\nSince     {since}\nUpstream  {target}\nRedesign  {fork}")
    print(f"Upstream commits: {len(commits)} | changed paths: {len(upstream)}")
    print(f"Shared and different: {len(shared)} | same result: {len(same)}"
          f" | upstream only: {len(upstream - local - same)}")
    print("Path overlap signals review priority. It does not establish a merge conflict.")
    print("\nRecorded partial adaptations in this history (check for later changes)")
    for source, dest, scope in ADAPTATIONS:
        if source in sources and dest in history:
            print(f"  {source[:12]} -> {dest[:12]}  {scope}")

    notes = git("ls-tree", "-rz", "--name-only", target, "--", "dist/release-notes/")
    for name in sorted(upstream.intersection(notes.split("\0"))):
        if name.endswith(".txt"):
            print(f"\nUpstream notes: {name}")
            print(git("show", target + ":" + name).rstrip())

    groups = defaultdict(list)
    for name in sorted(upstream):
        status = "shared" if name in shared else "same" if name in same else "upstream"
        groups[area(name)].append(f"  {status:8} {name!r}")
    for key in sorted(groups):
        print(f"\n{key} ({len(groups[key])})")
        print("\n".join(groups[key]))
    print("\nUpstream commit subjects")
    for line in commits:
        print(line[:12], line[41:])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", help="locally available upstream commit or release")
    parser.add_argument("--base", default=BASE, help="common ancestor (default: v0.4.0)")
    parser.add_argument("--since", help="previous upstream snapshot (default: base)")
    parser.add_argument("--fork", default="HEAD", help="committed fork snapshot")
    args = parser.parse_args()
    try:
        base = resolve(args.base)
        report(base, resolve(args.target), resolve(args.fork),
               resolve(args.since) if args.since else base)
    except subprocess.CalledProcessError as error:
        if "merge-base" in error.cmd and error.returncode == 1:
            parser.error("expected --base ≤ --fork and --base ≤ --since ≤ target in Git history")
        parser.error("Git failed. Check the local refs and available history.")
