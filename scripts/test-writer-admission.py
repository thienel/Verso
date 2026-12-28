"""Run from the native root with two reviewed macOS release builds and hashes.

No production override. The first two ARM literals in a disposable copy of
shared.sh are translated to host test identities for the lifecycle cases.
The final cases use a fixture EPUB and the desktop first-frame marker.
--pin-only IMAGE SHA256 UNBOUND_IMAGE checks real ARM bytes without executing them.
"""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


if sys.argv[1:2] == ["--pin-only"]:
    image, expected, unbound = sys.argv[2:]
    image, unbound = Path(image).resolve(), Path(unbound).resolve()
    assert sha(image) == expected and sha(unbound) != expected
    shared = Path("dist/launcher/shared.sh").resolve()
    cases = []
    with tempfile.TemporaryDirectory(prefix="verso-pin-", dir=Path(tempfile.gettempdir()).resolve()) as work:
        root = Path(work)
        changed = root / "changed"
        data = bytearray(image.read_bytes())
        data[-1] ^= 1
        changed.write_bytes(data)
        changed.chmod(0o700)
        no_exec = root / "no-exec"
        shutil.copyfile(image, no_exec)
        no_exec.chmod(0o600)
        link = root / "link"
        link.symlink_to(image)
        for name, source, device, allowed in [
            ("exact D7 candidate", image, "Kindle", True),
            ("one changed byte", changed, "Kindle", False),
            ("unbound A2 image", unbound, "Kindle", False),
            ("symlink image", link, "Kindle", False),
            ("nonexecutable image", no_exec, "Kindle", False),
            ("Kindle bytes on Kobo", image, "Kobo", False),
        ]:
            runtime = root / str(len(cases))
            runtime.mkdir()
            result = subprocess.run([
                "/bin/sh", "-c",
                'ROOT="$1"; TMP="$2"; DEVICE="$3"; . "$4"; '
                'pin_image "$5" || exit 1; '
                '[ "$PINNED_DIGEST" = "$6" ] && cmp -s "$VERIFIED" "$5"',
                "pin-test", str(root), str(runtime), device, str(shared),
                str(source), expected,
            ], capture_output=True, text=True)
            assert (result.returncode == 0) == allowed, (name, result)
            cases.append({"case": name, "allowed": allowed, "exit_code": result.returncode})
    print(json.dumps({"cases": cases, "passed": len(cases), "arm_execution": False}, indent=2))
    sys.exit(0)


old, new = map(lambda s: Path(s).resolve(), sys.argv[1:3])
previous, current = sys.argv[3:5]
assert sha(old) == previous and sha(new) == current and current != previous
launcher = Path("dist/launcher/shared.sh").read_text()
for key, digest in (("LEGACY_ARM", previous), ("CURRENT_ARM", current)):
    launcher, count = re.subn("^" + key + "=.*$", key + "=" + digest, launcher, flags=re.M)
    assert count == 1
cases = []


def put(src, dst):
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src, dst)


with tempfile.TemporaryDirectory(prefix="verso-writer-", dir=Path(tempfile.gettempdir()).resolve()) as work:
    root = Path(work)
    app = root / "verso-redesign"
    image = app / "verso-redesign"
    log = app / "verso-redesign.log"
    data = app / "data"
    lock = data / ".writer.lock"
    update = app / "update"
    backup = update / "previous/files/verso-redesign/verso-redesign"
    stage = update / "staged/app/verso-redesign"
    trial = update / "trial"
    plan = update / "previous/plan.txt"
    staged_plan = update / "staged/plan.txt"
    book = data / "books/stable-library-id.json"
    stats = data / "stats/books.json"
    for name in ["verso-redesign/data/books", "verso-redesign/data/stats", "tmp", "storage", "cache", "shelf"]:
        (root / name).mkdir(parents=True)
    lock.touch()
    env = {k: v for k, v in os.environ.items() if not k.startswith("VERSO_")}
    env.update(VERSO_DATA=str(data), VERSO_BOOKS=str(root / "shelf"), VERSO_STORAGE=str(root / "storage"),
               VERSO_CACHE=str(root / "cache"), XDG_DATA_HOME=str(root / "storage"),
               XDG_CACHE_HOME=str(root / "cache"), TMPDIR=str(root / "tmp"), VERSO_LANGUAGE_BENCH="1")
    shell = f"ROOT={root}\nTMP={root}/tmp\nDEVICE=Kindle\n" + launcher + "\ntrap release_lock EXIT\n"

    def switch_plan(source, target):
        return (f"verso-plan\t1\nidentity\tverso-redesign\nversion\t{target}\nfrom\t{source}\n"
                "install\tverso-redesign/update/staged/app/verso-redesign\tverso-redesign/verso-redesign\n"
                "install\tverso-redesign/update/staged/installed.json\tverso-redesign/installed.json\n")

    text = switch_plan("0.1.0", "0.2.0")

    def snapshot():
        return {str(p.relative_to(app)): sha(p) for p in app.rglob("*") if p.is_file() and p != log}

    def reader_files():
        # A normal first frame can populate caches. Check the reader's
        # records and shared files separately from the install snapshot.
        paths = [data / "settings.json", data / "library.json"]
        for folder in (data / "books", data / "stats", data / "annotations",
                       root / "shelf", root / "documents", root / "verso", root / "koreader"):
            paths.extend(folder.rglob("*"))
        return {str(p.relative_to(root)): sha(p) for p in paths if p.is_file()}

    def setup():
        if update.exists():
            shutil.rmtree(update)
        put(new, image)
        put(old, backup)
        plan.write_text(text)
        (backup.parent / "installed.json").write_text("old")
        (app / "installed.json").write_text("new")
        book.write_text('{"position":"/p"}')
        stats.write_text('{"version":1,"books":{},"seeded":true}')
        log.write_text("")

    def run(name, body, success, preserve=True, replace=None):
        before = snapshot()
        reader_before = reader_files()
        script = shell if not replace else shell.replace(*replace)
        result = subprocess.run(["/bin/sh", "-c", script + body], cwd=app, env=env,
                                text=True, capture_output=True, timeout=30)
        after = snapshot()
        assert (result.returncode == 0) == success, (name, result, log.read_text()[-800:])
        reader_after = reader_files()
        assert reader_before == reader_after, (name, reader_before.items() ^ reader_after.items())
        if preserve:
            assert before == after, (name, before, after)
        assert not (root / "UNVERIFIED").exists()
        assert not list((root / "tmp").glob("writer.*"))
        with lock.open("rb") as probe:
            fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
        cases.append(dict(name=name, code=result.returncode, before=before, after=after))

    setup()
    run("shared fd after preflight, after app exit and across restart",
        """prepare || exit 1
        for iteration in 1 2; do
            "$APP_IMAGE" 2>>"$LOG" && exit 2
            run_verso && [ "$RC" = 0 ] || exit 3
            "$APP_IMAGE" 2>>"$LOG" && exit 4
        done
        exit 0""", True)
    assert log.read_text().count("already in use") == 4
    assert log.read_text().count('"books_detected":0') == 2
    run("missing descriptor", '"$APP_IMAGE" --run-writer 9>&-', False)
    run("wrong descriptor", '"$APP_IMAGE" --check-writer 9>>"$TMP/not-the-lock"', False)
    with lock.open("rb") as owner:
        fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
        before = snapshot()
        for args in ([str(new)], ["/bin/sh", "-c", shell + "prepare && go_back requested ''"]):
            exit_code = subprocess.run(args, env=env, cwd=app, capture_output=True, timeout=30).returncode
            assert exit_code != 0 and before == snapshot()
            cases.append(dict(name="contender " + Path(args[0]).name, code=exit_code, before=before, after=snapshot()))
    # Both exact candidates must be read-only before ownership, even with
    # a copied preference file that would trigger the usual archive + chmod.
    settings = data / "settings.json"
    for label, raw in [("copied", b'{"future":true}'), ("malformed", b'{')]:
        settings.write_bytes(raw)
        settings.chmod(0o644)
        modes = {p: p.stat().st_mode for p in [settings, data]}
        run(label + " locked preflight", "prepare", True)
        with lock.open("rb") as owner:
            fcntl.flock(owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
            for candidate in (image, backup):
                before = snapshot()
                code = subprocess.run([str(candidate)], env=env, cwd=app, capture_output=True, timeout=30).returncode
                assert code != 0 and before == snapshot()
                cases.append(dict(name=label + " denied " + str(candidate.relative_to(app)), code=code,
                                  before=before, after=snapshot()))
        book.write_text('{"version":1}')
        run(label + " incompatible preflight", "prepare", False)
        run(label + " incompatible Go back", "go_back requested ''", False)
        assert all(p.stat().st_mode == mode for p, mode in modes.items())
        settings.unlink()
        setup()
    run("corrupt bootstrap binding", "prepare", False, replace=(current, "0" * 64))
    poison = b'#!/bin/sh\ntouch "$VERSO_STORAGE/../UNVERIFIED"\nexit 0\n'
    for name, path, command in [
        ("unknown current", image, "prepare"),
        ("unknown previous", backup, "prepare && go_back requested ''"),
        ("interrupted rollback", backup, "prepare"),
        ("interrupted install", stage, "prepare"),
        ("interrupted cleanup", image, "prepare"),
        ("trial fallback", backup, "prepare"),
    ]:
        setup()
        if name.startswith("interrupted"):
            (update / ("journal-" + name.split()[-1])).touch()
        if name.startswith("trial"):
            trial.write_text("2\n")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(poison)
        path.chmod(0o755)
        run(name, command, False)
        run(name + " repeated", command, False)
    setup()
    (update / "journal-cleanup").touch()
    run("wrong reviewed cleanup image", "prepare", False)
    setup()
    (update / "journal-install").touch()
    trial.write_text("0")
    run("lost intended install image", "prepare", False)
    setup()
    (update/"rollback.json").mkdir()
    run("unwritable rollback receipt", "prepare && go_back requested ''", False)
    setup()
    (update/"journal-rollback").touch()
    image.write_bytes(poison)
    run("explicit rollback does not execute superseded image", "prepare", True, False)
    assert sha(image)==previous
    setup()
    plan.unlink()
    run("missing rollback plan", "prepare && go_back requested ''", False)
    assert "Writer admission refused (missing rollback plan)" in log.read_text()
    setup()
    trial.write_text("bad")
    run("malformed trial metadata", "prepare", False)
    assert "Writer admission refused (invalid trial metadata)" in log.read_text()
    setup()
    (update / "journal-install").touch()
    put(new, stage)
    put(old, image)
    backup.write_bytes(poison)
    run("install recovery with corrupt fallback", "prepare", False)
    setup()
    # A cut after app publication plus loss of the old image must not
    # relabel the installed new binary as the previous one.
    (update / "journal-install").touch()
    put(new, stage)
    backup.unlink()
    run("missing fallback after publication", "prepare", False)
    run("missing fallback after publication repeated", "prepare", False)
    assert "Writer admission refused (lost pre-install image)" in log.read_text()
    # Inject a single read failure for the installed executable. Failure
    # must not count as evidence that the two applications are different.
    run("one failed installed hash during recovery", "prepare", False,
        replace=("image_hash() {", """image_hash() {
    if [ "$1" = "$APP_IMAGE" ] && [ ! -f "$TMP/fault" ]; then
        touch "$TMP/fault"
        return 1
    fi"""))
    assert (root / "tmp/fault").is_file()
    setup()
    (update / "journal-install").touch()
    put(old, image)
    put(new, stage)
    backup.unlink()
    run("recovery before first backup", "prepare", True, False)
    assert sha(image) == current and sha(backup) == previous
    setup()
    # Device entry calls prepare before changing the working directory.
    # Refuse if the build observes a different relative Library root.
    (app / "relative-shelf").mkdir()
    (root / "relative-shelf").symlink_to(root / "shelf")
    run("preflight from the launcher directory", 'cd "$ROOT" && export VERSO_BOOKS=relative-shelf && prepare', True)
    setup()
    backup.unlink()
    run("missing rollback image", "prepare && go_back requested ''", False)
    setup()
    plan.write_text(text + text.splitlines()[-1] + "\n")
    run("duplicate metadata", "prepare", False)
    setup()
    run("legacy manual Go back across builds", "prepare && go_back requested '' && run_verso && [ \"$RC\" = 0 ]", True, False)
    assert sha(image) == previous and not backup.exists() and '"books_detected":0' in log.read_text()
    for reason in ("trial", "rollback", "install", "cleanup"):
        setup()
        if reason == "trial":
            trial.write_text("2\n")
        else:
            (update / ("journal-" + reason)).touch()
        if reason == "cleanup":
            put(old, image)
        if reason == "install":
            put(new, stage)
            put(old, image)
            staged_plan.write_text(text)
            (staged_plan.parent / "installed.json").write_text("new")
            (staged_plan.parent / "staged.json").write_text('{"format":1}')
        run("recover " + reason, "prepare", True, False)
        assert sha(image) == (previous if reason in ("trial", "rollback", "cleanup") else current)
        assert not list(update.glob("journal-*"))
    setup()
    (root / "replacement").write_bytes(poison)
    run("replace installed slot between admission and execution",
        """prepare && cp "$ROOT/replacement" "$APP_IMAGE" &&
        "$VERIFIED" --run-writer >>"$LOG" && ! run_verso""", True, False)
    assert '"books_detected":0' in log.read_text()
    setup()
    stream = "9d7348db704e47acb8686d899d125e62"
    event = dict(id=stream+":1", book_id="stable-library-id", sequence=1, kind="finish", occurred_at=1797465600,
                 utc_offset_minutes=420, local_day="2026-12-17", undoes=None)
    pending = dict(version=1, finished=True, status_at=event["occurred_at"], finish_protocol=dict(
        version=1, stream_id=stream, next_sequence=2, current_finish=event["id"], pending=[event]))
    v2 = dict(version=2, seeded=True, books={"stable-library-id":dict(title="Title", authors="Author", finished=True,
              finished_dates=["2026-12-17"], legacy_finished_dates=[],
              finish_stream=dict(stream_id=stream, last_sequence=1, events=[event]))})
    for name, state, history in [("BookState v1", pending, None), ("Books v2", None, v2),
                                 ("mixed", pending, v2), ("future book", {"version":8}, None),
                                 ("future ledger", None, {"version":9}), ("malformed", None, None)]:
        setup()
        if state:
            book.write_text(json.dumps(state))
        if history:
            stats.write_text(json.dumps(history))
        if not state and not history:
            book.write_text("{")
        trial.write_text("2\n")
        run(name, "prepare", False)
        run(name + " rollback", "go_back requested ''", False)
        run(name + " direct", '"$APP_IMAGE"', False)
    setup()
    run("offline repair and retry", "prepare && run_verso && [ \"$RC\" = 0 ]", True)

    # Let the earlier reader index a real EPUB before measuring preservation.
    # Both the simulator and the launcher must see the same installed.json.
    setup()
    shutil.rmtree(update)
    put(old, image)
    original = '{"format":1,"version":"0.4.0","dev":true,"components":[]}'
    (app / "installed.json").write_text(original)
    env.update(VERSO_STORAGE_ROOT=str(root), HOME=str(root / "storage"), VERSO_SIM_SIZE="600x800",
               VERSO_SIM_DPI="167", VERSO_SIM_BATTERY="83")
    source = root / "shelf/journey.epub"
    put(Path("crates/verso/tests/fixtures/library2.epub"), source)
    settings.write_text('{"page_flash":4}')
    baseline = subprocess.run([str(old), "--screenshot", "/dev/null", "--settle"], cwd=app,
                              env=dict(env, VERSO_LANGUAGE_BENCH="0"), capture_output=True, timeout=30)
    assert baseline.returncode == 0, baseline.stderr[-800:]
    index = json.loads((data / "library.json").read_text())
    assert index["scan_complete"] and len(index["books"]) == 1
    assert index["books"][0]["fingerprint"] == sha(source)
    book_id = index["books"][0]["id"]
    book = book.rename(data / "books" / f"{book_id}.json")
    for path, contents in [
        (data / "annotations" / f"book-{book_id}.json", '{"version":1,"records":["a1"],"sources":[]}'),
        (data / "annotations/a1.json", json.dumps(dict(
            version=1, id="a1", book=book_id, fingerprint=sha(source), range=dict(start="/p", end="/p[2]"),
            quotation="Read again", created="2026-12-17", chapter="One", note="Saved before the switch"))),
        (root / "documents/shared.epub", "shared book"),
        (root / "verso/data/settings.json", "stock settings"),
        (root / "koreader/settings.reader.lua", "other reader settings"),
    ]:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents)

    def stage_beta():
        put(new, stage)
        staged_plan.write_text(switch_plan("0.4.0", "1.0.0-beta.1"))
        (staged_plan.parent / "installed.json").write_text('{"format":1,"version":"1.0.0-beta.1","components":[]}')
        (staged_plan.parent / "staged.json").write_text('{"format":1}')

    # Both native images run the read-only language probe, which exits
    # successfully before the normal UI can publish its started marker.
    stage_beta()
    run("unbound staged app before backup", "prepare", False, replace=(current, "0" * 64))
    assert "missing or unreviewed executable" in log.read_text()
    run("stage compatible beta", "prepare", True, False)
    assert sha(image) == current and sha(backup) == previous and trial.read_text().strip() == "0"
    assert not stage.exists() and not list(update.glob("journal-*"))

    # Keep progress recorded after the switch. A launcher unable to
    # authenticate the fallback must leave both slots for the next try.
    book.write_text('{"position":"/p[5]","progress":5200}')
    log.write_text("")
    run("unbound fallback keeps the pending trial", 'prepare && run_loop && [ "$RC" = 1 ]',
        True, False, replace=(previous, "0" * 64))
    assert "missing or unreviewed executable" in log.read_text()
    assert sha(image) == current and sha(backup) == previous and trial.read_text().strip() == "1"
    assert not (update / "rollback.json").exists() and not list(update.glob("journal-*"))
    run("clean exit without started marker restores previous reader",
        'prepare && run_loop && [ "$RC" = 0 ]', True, False)
    assert log.read_text().count('"books_detected":') == 3
    assert sha(image) == previous and (app / "installed.json").read_text() == original
    assert not backup.exists() and not trial.exists() and not list(update.glob("journal-*"))
    receipt = json.loads((update / "rollback.json").read_text())
    assert (receipt["reason"], receipt["status"], receipt["from"], receipt["to"]) == (
        "exit", 0, "1.0.0-beta.1", "0.4.0")
    run("restart after beta rollback", 'prepare && run_verso && [ "$RC" = 0 ]', True)

    # Retry with real first frames. Only add the desktop output argument
    # to the private launcher copy. Never write the started marker here.
    env.pop("VERSO_LANGUAGE_BENCH")
    spawn = '"$VERIFIED" --run-writer >>'
    assert shell.count(spawn) == 1
    headless = (spawn, '"$VERIFIED" --run-writer --screenshot "$TMP/frame.png" >>')

    def frame(name, expected, command="prepare"):
        png = root / "tmp/frame.png"
        png.unlink(missing_ok=True)
        run(name, command + ' && run_loop && [ "$RC" = 0 ] && [ -f "$STARTED" ]',
            True, preserve=False, replace=headless)
        assert png.read_bytes().startswith(b"\x89PNG") and sha(image) == expected
        assert not trial.exists() and not list(update.glob("journal-*"))

    stage_beta()
    frame("beta first frame confirms trial", current)
    assert sha(backup) == previous and not (update / "rollback.json").exists()
    frame("confirmed beta restarts", current)
    frame("requested rollback shows previous reader", previous, "prepare && go_back requested ''")
    assert not backup.exists() and json.loads((update / "rollback.json").read_text())["reason"] == "requested"
    frame("previous reader restarts", previous)
print(json.dumps(dict(previous=previous, current=current, passed=len(cases), cases=cases), indent=2))
