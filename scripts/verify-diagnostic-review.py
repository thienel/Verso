#!/usr/bin/env python3
"""Exercise the documented local review with synthetic data, not a user helper.

Uses existing shell/Vim tools. The fixture's explicit human-review decisions are
replayed as Vim Ex edits; this is not a general secret detector or redactor.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "docs/diagnostics.md"


def step(name):
    match = re.search(
        rf"<!-- diagnostic-step: {name} -->\s*```sh\n(.*?)\n\s*```",
        DOC.read_text(), re.S,
    )
    assert match, name
    return "\n".join(line.removeprefix("   ") for line in match[1].splitlines())


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    safe = (
        "unknown cause: queue ownership epoch mismatch; retry after rebuilding queue\n"
        "  #8 libvendor-unrecognized.so+0x0123 vendor::retry_epoch\n"
        "panic: assertion failed: staged_count == active_count at vendor/storage.rs:88\n"
    )
    sensitive = (
        'Current credential: synthetic-current-key\n'
        'Former credential: synthetic-replaced-key\n'
        'Short credential: x\n'
        'Escaped credential: {"key":"q\\\"u\\u96ea"}\n'
        'Unicode credential: 秘密🌿\n'
        'Unknown setting: synthetic-future-secret\n'
        'Reading info: Private-Book-Title by Private-Author\n'
        'Authorization: Bearer synthetic-header https://user:token@private.invalid\n'
    )
    cases = []
    with tempfile.TemporaryDirectory(prefix="diagnostic-review-", dir=Path(tempfile.gettempdir()).resolve()) as tmp:
        base = Path(tmp)
        mounted = base / "USB/verso-redesign"
        mounted.mkdir(parents=True)
        source = mounted / "verso-redesign.log.old"
        original = ("older unrelated history\n" + safe + sensitive + "later unrelated history\n").encode()
        source.write_bytes(original)
        for name in ["approve", "cancel", "missing-source", "existing-export"]:
            case = base / name
            case.mkdir(mode=0o700)
            edits = case / "explicit-fixture-review.vim"
            # Three causal lines were deliberately selected for sharing by the
            # fixture reviewer. Remove every other selected line, not just a
            # currently stored secret. Real users review their own content.
            edits.write_text("4,$delete\nwrite\nquit\n")
            env = {**os.environ, "TMPDIR": str(case), "source": str(source), "first": "2", "last": "12"}
            if name == "missing-source":
                env["source"] = str(case / "missing.log")
            edit = step("edit").replace(' "$candidate"', f' -es -S "{edits}" "$candidate"')
            preview = step("preview").replace(' -R "$preview"', ' -es -c "quit" -R "$preview"')
            commands = [step("prepare"), step("select")]
            if name != "missing-source":
                commands += [edit, step("freeze"), preview]
            if name == "existing-export":
                commands.append('printf "previous-approved-export\\n" > "$approved"')
            if name in ["approve", "existing-export", "missing-source"]:
                commands.append(step("export"))
            result = subprocess.run(["sh"], input="\n".join(commands), text=True, env=env,
                                    capture_output=True, timeout=15)
            workspace, = case.glob("verso-review.*")
            approved = workspace / "approved-context.txt"
            assert source.read_bytes() == original, "historical source changed"
            assert workspace.stat().st_mode & 0o777 == 0o700
            if name == "approve":
                assert result.returncode == 0, result.stderr
                assert approved.read_bytes() == safe.encode()
                assert (workspace / "preview.txt").read_bytes() == approved.read_bytes()
                assert approved.stat().st_mode & 0o777 == 0o600
                assert (workspace / "selected.txt").stat().st_mode & 0o777 == 0o600
                assert (workspace / "preview.txt").stat().st_mode & 0o777 == 0o400
                assert result.stdout.split("Approved local export:")[0].replace("\\\n", "") == "".join(
                    line + "$\n" for line in safe.splitlines()
                ), "escaped preview differs from intended content"
                assert set(p.name for p in workspace.iterdir()) == {
                    "selected.txt", "preview.txt", "approved-context.txt"
                }, "unexpected editor backup/history/swap file"
                (args.output / "preview.txt").write_bytes(approved.read_bytes())
                (args.output / "approved-context.txt").write_bytes(approved.read_bytes())
            elif name == "cancel":
                assert result.returncode == 0 and not approved.exists()
            elif name == "existing-export":
                assert result.returncode != 0
                assert approved.read_bytes() == b"previous-approved-export\n", "existing export overwritten"
            else:
                assert result.returncode != 0 and not approved.exists()
                assert not (workspace / "preview.txt").exists()
            cases.append({"case": name, "pass": True, "source_unchanged": True,
                          "automatic_transmission": False})
    receipt = {
        "procedure_sha256": sha(DOC.read_bytes()),
        "fixture_source_sha256": sha(original),
        "cases": cases,
        "reviewed_content_sha256": sha(safe.encode()),
        "retained_diagnostic_value": ["unrecognized causal explanation", "unknown module/symbol", "panic detail"],
        "protected_fixture_data": ["unselected historical context", "current/former/short/escaped/Unicode secrets",
                                   "unknown settings", "reading data", "URL/authentication header"],
        "runtime": subprocess.check_output(["vim", "--version"], text=True).splitlines()[0],
        "scope": "Actual documented shell blocks and Vim flags; headless Ex replays explicit fixture review choices. No automated arbitrary-text redaction claim.",
        "limits": "Existing local POSIX computer tooling tested. No physical USB, Windows editor or firmware recovery acceptance; no user logs read, no network command invoked.",
    }
    (args.output / "local-review.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print("PASS: approve/cancel/missing-source/no-clobber; exact preview/export; historical source unchanged")


if __name__ == "__main__":
    main()
