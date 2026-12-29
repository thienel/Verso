# Contributing to Verso Redesign

Thanks for your interest in Verso. This guide covers building the simulator and
Kindle binaries, running checks, our testing and verification approach and
commit conventions.

Before making architectural changes, read [docs/architecture.md](docs/architecture.md)
and [docs/kindle-notes.md](docs/kindle-notes.md). For user-facing behaviour, see
[docs/user-guide.md](docs/user-guide.md).

## Redesign branches and automation

The default branch is `redesign`. The fork keeps `master` at the original
Verso v0.4.0 baseline. Start with a fresh clone and follow the setup below.

```sh
git clone https://github.com/thienel/Verso.git
cd Verso
git branch --show-current
```

If your clone predates the history cleanup, keep a private copy of any
unpublished work. Clone into a new directory, then review and reapply only
the changes you need. Merging an old branch or pushing old refs can bring
removed files back into the public history.

CI is configured for pull requests and pushes to `redesign`, `master`
and `integration/upstream/**`. Documentation-only changes usually skip CI.
To check the current Redesign branch manually, select **Actions → CI →
Run workflow** and choose `redesign`, or run this from your clone:

```sh
gh workflow run ci.yml --repo thienel/Verso --ref redesign
```

Manual runs check the desktop build and launcher with read-only repository
permissions. The Kindle and Kobo job runs only on pushes to `master`.

Only the CI workflow is active in this tree. The upstream release, update
mirror, dictionary publisher and site hook are retained in
[`.github/upstream-workflows/`](.github/upstream-workflows/) for reference.
The inherited `release.sh` and `release-all.sh` commands stop without
tagging, signing or publishing. Keep network updates disabled.

### Review the Kindle beta

Use the output of `verso-release installer` after verifying the signed
release. The ZIP from `pack` has the same name but lacks the files used to
verify an installation. Keep the installer ZIP and a copy of the script
named `Install-Verso-Redesign.sh` in a directory by themselves.

```sh
scripts/release-assets.sh beta 1.0.0-beta.1 /path/to/pair
```

This local check prints the GitHub release text only when both filenames
and SHA-256 digests match the review in [dist/release-notes](dist/release-notes/).
It does not sign or publish anything. The `flat` and `split` commands are
for legacy package tests. Review each new pair separately and keep the
signed release’s `.txt` notes unchanged.

Run `scripts/test-release.sh` before pushing upstream changes. It checks
for restored publisher filenames and identical copies under other names.
Review workflow changes before pushing, since a CI check runs only after
GitHub receives the change. Check repository permissions, secrets and
workflows on other branches separately.

---

## 1. Setup

The desktop simulator needs only a recent Rust toolchain (`edition = "2024"`)
and git submodules. Cross-compiling for the Kindle additionally uses **Zig**
(as the ARM C/C++ compiler and linker) and `cargo-zigbuild`:

```sh
# Fetch submodules (FBInk, crengine + deps, MuPDF, libwebp, Hunspell, Dropbear,
# OpenSSH). Not --recursive: of the nested ones, only these four are used.
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg

# Kindle cross-compile prerequisites (only needed for ARM builds)
rustup target add armv7-unknown-linux-musleabihf
cargo install cargo-zigbuild
cargo install bindgen-cli   # only if regenerating FBInk bindings
```

Install Zig (e.g. from [ziglang.org](https://ziglang.org/download/) or your
package manager) and make sure `zig` is on `PATH`.

On macOS, the simulator builds with Apple's C/C++ tools from Xcode or its
Command Line Tools and links libc++. It does not need system copies of the
vendored book-engine libraries.

The optional launcher tests need `setsid` and GNU file-tool semantics on the
host. On macOS, install `util-linux`, `coreutils` and `gnu-sed` with Homebrew,
and add their `bin`/`libexec/gnubin` folders to the test command's `PATH`.
The fake-command folder supplies GNU `stat` and `sed` after the launcher's
device PATH reset. Linux remains the authority for cases that inspect live
`/proc` processes; a macOS fake-device run does not replace that verification.

---

## 2. Common commands

| Command | What it does |
| --- | --- |
| `cargo sim` | Build and run the desktop simulator (defaults to Paperwhite 6). |
| `scripts/sim.sh` | The same, with flags for the model, colour preview and start screen (`--help`). |
| `cargo test` | Run workspace unit and integration tests. |
| `cargo test -p verso <filter>` | Run targeted tests while iterating. |
| `cargo kindle-build` | Static release build for Kindles (`verso`, `verso-mdns`, `verso-titlebar`). |
| `cargo clippy --all-targets` | Lint the desktop build (also check `--no-default-features --features kindle` for Kindle code). |
| `cargo fmt --check` | Check formatting against `rustfmt.toml`. |
| `scripts/test-launcher.sh` | Power-loss and rollback test suite for `verso.sh` using fake Kindle commands. |
| `scripts/build-wordforms.sh` | Build `target/wordforms/ru.vwf` from OpenCorpora and run its quality check. |
| `scripts/build-ssh.sh` | Build static ARM `dropbear` and `sftp-server` for the Kindle. |
| `scripts/deploy.sh [--no-run]` | Disabled in this fork, including with `--no-run`. |
| `scripts/gen-fbink-bindings.sh` | Regenerate `crates/fbink-sys/src/bindings.rs` after updating FBInk. |

Aliases (`sim`, `kindle-build`) live in `.cargo/config.toml`.

### Using the simulator

Use the [sample book and temporary data directory](README.md#run-the-desktop-simulator)
or set `VERSO_BOOKS` to a folder containing copies. Use a separate temporary
directory outside the checkout for state. The storage guard reserves path
components named `verso` for the original app, including on desktop.

- **Window controls:** left mouse acts as touch; `Q`/`Esc` quits; `S` simulates
  sleep/wake; `V` toggles refresh-mode tinting (red `Fast`, blue `Ui`, green
  `Page`, orange `Full`); `P` saves a screenshot to `screenshots/`; `PgUp`/
  `PgDn` trigger hardware page-turn buttons; `C` toggles the Kaleido 3 color
  preview on `colorsoft`.
- **Device presets:** `--device basic-167|basic-300|pw5|pw6|oasis3|colorsoft|scribe`
  (or `VERSO_SIM_DEVICE`). `scripts/sim.sh` wraps this: `--help` lists its
  flags, `-l` the models, and `-k`/`-g`/`-s` pick the Kaleido preview, start
  screen and window scale.
- **Headless screenshots:** `--screenshot out.png` renders at device size
  without opening a window and accepts scripted `--screen`, `--tap`,
  `--long-press`, `--hold-drag`, `--press`, `--swipe`, `--key`, `--text` and
  `--edit` steps (see the top of `crates/verso/src/main.rs`).
- **Useful env vars:** `VERSO_DATA` (state folder), `VERSO_FONT_DIRS`
  (`:`-separated), `VERSO_WORDFORMS`, `VERSO_SIM_BATTERY` (`82` or `82+`),
  `VERSO_SIM_SCALE`, `VERSO_SIM_KALEIDO=1`, `VERSO_UPDATE_URL`,
  `VERSO_UPDATE_KEY` (simulator-only minisign `.pub`), `VERSO_LAUNCHER_PROTOCOL=2`.

### Focused checks

From the repository root, run these scenarios against disposable files.
They exercise native folder management, Books upload and deletion, and the
visibility and protection of managed files in Files.

```sh
cargo test --locked -p verso -- \
  external_library_management_follows_enrollment_and_preserves_other_readers \
  final_host_configured_documents_and_added_folder_roundtrip_preserves_neighbors \
  scoped_files_follow_library_changes_without_exposing_siblings_or_mutating_books
```

For a Page Layout check, build the desktop app as above and use Python 3 with
Pillow installed. Use a fresh temporary directory for each set of outputs.

```sh
out="$(mktemp -d)"
out="$(cd "$out" && pwd -P)"
python3 scripts/verify-ppw5-b4-shared.py --binary target/debug/verso --out "$out"
```

The check compares the full portrait page against
`scripts/fixtures/page-layout-portrait.png` and checks the three landscape
selections and a numeric change. Inspect differences before replacing a
fixture. Keep generated images, state and receipts outside version control.
Other historical capture scripts may depend on a separate design checkout
or an earlier UI. The commands above work from the native checkout alone.

### Testing on a Kindle

Device access and installation need explicit authorization. The launcher
admits specific executable builds. Preserve those checks and use disposable
books for operations that change files. See the [fork storage notes](README.md#where-the-files-go)
before testing. Upstream deployment instructions and packages target the original app.

---

## 3. Code and documentation guidelines

- **Never edit files inside `third_party/`.** Submodules stay unmodified; fix
  library bugs at build time on a copy, as `CRENGINE_FIXES` in
  `crates/crengine-sys/build.rs` does.
- **Respect cross-module invariants.** In particular: only `verso-book` touches
  crengine, and only presented pages enter `verso-position`. See [docs/architecture.md](docs/architecture.md#6-cross-module-rules).
- **Keep public docs small and accurate:**
  - Cross-module design and invariants → `docs/architecture.md` (~400 lines).
  - Module internals → that module's `//!` doc comment.
  - Non-obvious "don't change this" reasons → a comment right at the code.
  - User-visible behaviour → `docs/user-guide.md` (~400 lines).
  - Kindle hardware/firmware facts → `docs/kindle-notes.md` (~200 lines).
  - Don't grow a doc past its budget without trimming or merging older detail.
- **Licenses:** Verso is `AGPL-3.0-or-later` ([LICENSE](LICENSE)). Any new
  vendored code, font, icon or dataset must be license-compatible and recorded
  in [NOTICE.md](NOTICE.md).

### UI changes

Run `cargo ui-check` from the repository root for a focused pass over shared
widgets, navigation, panels, Settings and representative screen layouts.
The [alias](.cargo/config.toml) selects existing Rust tests that also run
in the full suite. Add new panel states to the [shared fit sweep](crates/verso/src/screens/fit_tests.rs)
and run the feature's own tests for behaviour specific to its host.

Start with the smallest existing component that owns the interaction. When
[porting upstream work](#review-upstream-releases), identify the new behaviour
and its state owner first. Connect it to the same controls used by neighbouring
screens. Keep any device or document exception close to its caller and cover
it with a test.

| Change | Where to start |
|---|---|
| Add a preference | Define a stable row ID, a `Row` and its event in a [Settings page](crates/verso/src/screens/settings/dark_mode.rs). The [page host](crates/verso/src/screens/settings/screen.rs) handles layout, dividers, focus and paging. Check its search entry and capability conditions. |
| Build a custom Settings page | Use [`shell::theme` and `shell::content`](crates/verso/src/screens/settings/shell.rs) with the same viewport. [`Header::child`](crates/verso/src/screens/navigation.rs) gives Back one level and Close to the entry screen. The Settings root reserves Search beside Close. |
| Inset a panel | Use [`Theme::content_column`](crates/verso/src/ui/theme.rs) for the reference margins and `content_width` to measure text before placement. Keep the full panel for dismissal and gestures. |
| Divide a strip of controls | Use [`Rect::columns` or `Rect::rows`](crates/verso/src/ui/layout.rs) for fixed groups. For a variable count, use `column` or `row` by index. Both paths give leftover pixels to the first cells. |
| Open a panel | Use [`Sheet`](crates/verso/src/ui/widgets/sheet.rs) for placement and dismissal. Reuse [`DrawCx`](crates/verso/src/ui/widget.rs) for black exposed edges or popup outlines. Keep interior dividers lighter. |
| Lay out measured rows | Pass the current page’s indices and heights to [`Rect::measured_rows`](crates/verso/src/ui/layout.rs). Use the same rectangles for drawing and touch. Let the host decide how to report an oversized record. |
| Page a list | Use [`Pager::on_body_gesture`](crates/verso/src/ui/widgets/pager.rs) for simple lists or [`Pages`](crates/verso/src/screens/paged_list.rs) for in-memory collections with a page counter. Keep the page for preference edits or the first visible row for history. Let one owner handle taps, swipes and page keys. |
| Place an action | Reserve the whole touch target first. [`Button::place_in`](crates/verso/src/ui/widgets/button.rs) centres the visible button at the theme’s form or dialog height. Use `place_with_hit` when the visual needs an explicit offset. |
| Handle a single action | Use [`Press::clicked`](crates/verso/src/ui/widget.rs) when releasing after a hold should still activate the control. Use `on_gesture` for a distinct hold action or drag. |
| Edit a value | Use [`Keyboard::content_bottom`](crates/verso/src/ui/widgets/keyboard.rs) so Cancel and Save sit above the visible keyboard and return to the footer when it hides. Keep submit on the keyboard for Search and Go to page. |

Place controls once per layout. Use the same rectangles for drawing and
hit-testing. Round shared edges once. Keep each touch target at least
7 × 7 mm after clipping, even when its icon is smaller.

Choose [theme roles and metrics](crates/verso/src/ui/theme.rs) by purpose.

- Use `control_target()` for a reference touch target and `trailing_target(row)`
  for a square switch slot. Use `space(Space::Related)` between related controls.
  A cover or diagram with the same dimensions has its own sizing rules.
- Measure and draw with the same text style. Use `reference_text(role)` for
  fractional reference sizes. Keep `text(role)` for point sizes or layouts
  that already round to whole pixels. Switching can change line breaks.
- Use `EventCx::with_theme` to keep feedback and redraw requests attached
  to the host. Use `DrawCx::with_theme` to inherit its battery indicator or
  `content_with_theme` when the surrounding shell owns the indicator. Both
  append refresh hints directly to the frame. Keep a separate buffer when
  the host needs to filter or discard hints.

For a paged panel, reserve the header and footer before fitting whole rows.
Keep the panel height and swipe area stable on a short final page. Respect
the configured swipe axes, including in unused list space. Preserve dedicated
gestures on reader pages and the Home carousel.

Compare the interaction with an existing screen that serves the same purpose.
Check what a reader can predict before a tap and what feedback remains afterwards.

- Show what readers need to decide or do next. Keep warnings that affect
  the decision visible before confirmation. Put technical explanations
  and secondary counts in a details view when readers may need them.
- Pair a value with a chevron when it opens a picker. Use visible choices
  for immediate alternatives and a switch for an independent on/off setting.
- Use the same service name on entry points, the destination screen and the
  companion web page. Keep shorter tile labels and earlier search terms.
- Keep font samples readable side by side. Use `font_row_ink` to mark the
  current choice and reserve inversion for the duration of a press.
- Use the same validation for enabling Save and handling submit. Test
  whitespace and clearing a previously valid value. Some optional fields
  intentionally accept an empty value.
- Keep a permanent-deletion warning separate from a name that can be shortened.
  Check the longest warning and all consequence rows together.
- Check why a list is empty. Keep an unavailable service distinguishable
  from an unsuccessful search even with the keyboard open.
- Center a settled empty result in the remaining list area with
  `feedback::empty`. Give a next step when one is available. Use
  `Section::empty` for a whole Settings page. Keep loading and error
  feedback distinct.
- Anchor a bottom action and its guidance together above the inset or pager.
  Change the number of fields and confirm that the group stays reachable.

Before-and-after captures help spot regressions. When reviewing a shared
change, also check every host against the intended interaction. Extend the nearest
[layout test](crates/verso/src/ui/fit.rs) using `touch_screens()` and
`check_targets`. Exercise the empty state, long labels, returning from the
last page and rotation with a selection. For a visual change, include the
device profile and state with the simulator captures. For a redraw
optimisation, compare the same inputs before and after and identify the
measurement platform.

---

## 4. Verification policy

Keep verification focused and fast:

- **One test per rule**, at the lowest level that demonstrates it. Before
  adding a test, check what regression it catches that no existing test covers;
  prefer extending an existing table or scenario over duplicating setup.
- **Targeted tests while working** (`cargo test -p verso <module>`), then the
  full suite (`cargo test`), `cargo clippy` and `cargo fmt --check` once before
  committing. Documentation-only changes need no builds or code checks.
- **Simulator captures** only for new or changed UI, in one orientation unless
  portrait and landscape layouts differ. The `scripts/capture-*.py` scripts
  share `scripts/sim.py` (isolated state, one simulator run, tap positions);
  extend the closest one.
- **On-device checks** only for what actually needs hardware: touch feel, e-ink
  refresh/ghosting, Kindle integration (`powerd`, USB, launcher) and
  performance on paths with a latency or memory target. Measure only when
  touching a performance-sensitive path.
- **Keep tooling compact:** extend existing shared scripts rather than adding
  large one-off scripts.

---

## 5. Commit style

- Keep each commit a self-contained logical unit (one completed feature phase,
  one bug fix or one standalone docs update). Keep unrelated changes out.
- Write a short, clear imperative one-line summary, followed by a brief body
  explaining what changed and why (plus key measurements when relevant).
- Never rewrite shared history or bump `third_party/` submodule pointers
  unintentionally.

## Local verification scripts

Desktop verification uses disposable books and settings. Named runs share
`target/verification/work/` by default. Set `VERSO_EVIDENCE_ROOT` to
redirect verification output and scratch files together. Use a dedicated
directory since rerunning a scene can replace its previous files. Individual
output options such as `VERSO_TRANSFER_EVIDENCE` still take precedence.
Temporary directories use the system temp directory with links resolved.

Historical comparisons that read frozen screenshots or specifications need
`VERSO_DESIGN_ROOT` pointing to a local reference checkout. Keep that input
separate from the output directory. The Transfer browser tests load
Playwright from the local Node environment or from that checkout if set.
Some older scenarios also need fixtures from an earlier run.

## Review upstream releases

Use a separate fetch remote for the original project. For a fresh clone,
run these once. If `upstream` exists, check both URLs with `git remote -v`
before reusing it. The local push URL prevents accidental pushes through
this remote name.

```sh
git remote add --no-tags -t master upstream https://github.com/ShaderCompilation/Verso.git
git remote set-url --push upstream file:///dev/null
```

Fetch a release into a dedicated ref so fork tags remain independent.
Verify the resolved commit against the intended upstream release before
reviewing it. The first reviewed snapshot, v0.6.0, resolves to
`a5980758228df40c68941e8637e15f48c34ae198`.

```sh
tag=v0.6.0
ref="refs/remotes/upstream/releases/$tag"
git fetch --no-tags --no-write-fetch-head --no-recurse-submodules upstream "refs/tags/$tag:$ref"
git rev-parse --verify "$ref^{commit}"
python3 scripts/upstream-report.py "$ref" --fork redesign
```

The report reads committed snapshots with local history. Its base is Verso
v0.4.0 (`141e247a`). It lists release notes, recorded partial adaptations,
path overlap by area and commit subjects. For the next release, repeat the
fetch with its tag and add `--since refs/remotes/upstream/releases/v0.6.0`
to review just that upstream interval. The fork comparison still starts
at the common base. Keep a cumulative review for previously deferred work.

- **shared** means both trees changed the path and the results differ.
  Review these first. **same** includes paths deleted on both sides.
  **upstream** means a differing path untouched by the fork since the base.
  Renames count as removal and addition. Check dependencies, moved code
  and later reversions even when there is no overlap.
- Use a branch such as `integration/upstream/v0.6.0` off `redesign`.
  Inspect each candidate with `git show`. Port a small coherent change at
  a time. Review reader and UI behavior, storage compatibility, installation
  identity, launcher recovery and network consent separately. Leave the
  archived publishers and upstream signing credentials out of the fork.
- Record source and destination commit IDs and the exact scope in
  `ADAPTATIONS` in [the report script](scripts/upstream-report.py). A
  recorded port is historical evidence, not proof of full feature parity.
  Run `python3 scripts/test-upstream-report.py`, focused feature tests and
  the usual workspace checks before integration.
