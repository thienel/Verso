# ![Verso Redesign](docs/images/redesign/verso-redesign.png)

**Verso Redesign** is an independent fork of [Verso](https://github.com/ShaderCompilation/Verso),
the Rust e-reader for jailbroken Kindles.

**Kindle beta** · `1.0.0-beta.1` · [Download the installer and ZIP](https://github.com/thienel/Verso/releases/tag/v1.0.0-beta.1)

[Desktop simulator](#run-the-desktop-simulator) · [Kindle setup](#on-kindle) · [User guide](docs/user-guide.md)

## Screenshots

Captured in the Paperwhite 5 simulator with sample books and reading data.
Select an image to enlarge it.

### Home and Library

Resume a book from Home or check its place in a series. For larger covers,
open **Settings → Library & Home → Library grid**.

| Now reading | Library grid | Book details |
| :---: | :---: | :---: |
| [![Home shows The Night Ferry at 42% above four recent books][home]][home] | [![Twelve books arranged in a four-column grid with titles and authors][library]][library] | [![Details for The Night Ferry, book two in The Sound, with reading progress and format][details]][details] |

[home]: docs/images/redesign/home.png
[library]: docs/images/redesign/library.png
[details]: docs/images/redesign/book-details.png

### Reading and lookup

Tap the bottom of the page to open the reader menu. Hold a word to look it up
in an installed dictionary, add a note or highlight the passage.

| Reader menu | Dictionary | Dark mode |
| :---: | :---: | :---: |
| [![Reading progress and shortcuts to Contents, Notes, Text and Layout][menu]][menu] | [![The definition of harbour opens over the current page][dictionary]][dictionary] | [![The opening of The Crossing in light text on a black page][dark]][dark] |

[menu]: docs/images/redesign/reader-menu.png
[dictionary]: docs/images/redesign/dictionary.png
[dark]: docs/images/redesign/dark-mode.png

### Typography in landscape

Adjust line spacing with the page in view. Open **Text → Font → Preview & compare**
to try the same passage in two typefaces before choosing one.

| Live preview | Compare fonts |
| :---: | :---: |
| [![Line spacing controls beside the open book][text]][text] | [![Literata and Inter side by side at 15 points][compare]][compare] |

[text]: docs/images/redesign/text.png
[compare]: docs/images/redesign/compare-fonts.png

### Page layout and controls

Choose what appears in the page bars, adjust the margins and set the tap
zones for turning pages. Open **Orientation** from the Top Drawer to rotate
the screen.

| Page layout | Tap zones | Orientation |
| :---: | :---: | :---: |
| [![Page preview with margin guides and a progress line along the bottom][layout]][layout] | [![Tap map for page turns, the bookmark corner and the two menus][controls]][controls] | [![Four page orientations illustrated with rotated text][orientation]][orientation] |

[layout]: docs/images/redesign/page-layout.png
[controls]: docs/images/redesign/reading-controls.png
[orientation]: docs/images/redesign/orientation.png

### Reading statistics

Set a daily goal, check which days you reached it and see how much time you
spent with each book.

| Weekly overview | Calendar | Time by book |
| :---: | :---: | :---: |
| [![Bar chart of a week with four hours and 39 minutes of reading][week]][week] | [![December calendar with days that met the 30-minute goal in black][calendar]][calendar] | [![Reading history with book covers, total time and completion status][history]][history] |

[week]: docs/images/redesign/week.png
[calendar]: docs/images/redesign/calendar.png
[history]: docs/images/redesign/reading-history.png

## On Kindle

Use the [Redesign install guide](docs/user-guide.md#1-install-launch-and-uninstall)
with a matching installer from [this fork’s releases](https://github.com/thienel/Verso/releases).
The guide covers Wi-Fi and offline installation, first launch and removal.
The original Verso website distributes [original Verso](https://verso-reader.app/).

- **Already using Verso?** [Preview your import](docs/user-guide.md#import-from-verso-in-redesign)
  during setup or later in **Settings → Library & Home**. The two apps keep
  separate reading data but can share the same book files.
- **Installation stopped?** Keep the installer and recovery files in place.
  [Find the message you saw](docs/user-guide.md#if-installation-stops) before retrying.

On a Paperwhite 5 we tested a clean install from `documents/` and recovered
an interrupted reinstall using the ZIP at the top level of Kindle storage.
We also verified a small GitHub download over Wi-Fi. The full Wi-Fi install
still needs device testing.

## Run the desktop simulator

Use a Rust toolchain supporting edition 2024 and a native C/C++ toolchain.
From the checkout root, fetch the required submodules and build the app.

```sh
git submodule update --init --depth 1
git -C third_party/FBInk submodule update --init --depth 1 font8x8 i2c-tools
git -C third_party/mupdf submodule update --init --depth 1 thirdparty/jbig2dec thirdparty/openjpeg
cargo build --locked -p verso
```

To start with disposable data and one sample book on macOS or Linux, run

```sh
demo="$(mktemp -d)"
demo="$(cd "$demo" && pwd -P)"
mkdir "$demo/books"
cp crates/verso/tests/fixtures/reader.epub "$demo/books/"
VERSO_DATA="$demo/data" VERSO_BOOKS="$demo/books" target/debug/verso --device pw5
```

For a headless run, append `--screenshot "$demo/start.png" --settle` to the
last command. The `VERSO_BOOKS` override fixes the list of folders for this
run. Omit it when testing the folder picker. See [Contributing](CONTRIBUTING.md)
for device presets, fixture checks and build requirements.

## Where the files go

Redesign keeps its own settings, positions and annotations under
`/mnt/us/verso-redesign/data/` on Kindle. The default Kindle Library uses
`/mnt/us/documents` until you choose folders. Existing selections are preserved.

**Library actions change real files.** Selecting `documents` also includes
books under `documents/epub`. A move or deletion there affects every reader
using those files. For an isolated trial, select only a folder containing
copies. Removing a watched folder in Settings leaves its contents on disk.

File Transfer can upload to writable Library folders. Use **Books** to
delete indexed books. **Files** protects managed books and their associated
records. Close other readers before changing shared books. Keep backups of
books and reading data.

## Device status and feedback

In-app network updates are disabled. Progress sync starts off. On Kindle,
**Settings → System & support → Updates** shows the running version and
build ID. On desktop, run `verso --version`.

[Report a bug, describe your Kindle or suggest a feature](https://github.com/thienel/Verso/issues/new/choose).
Before sharing [diagnostics](docs/user-guide.md#problem-reports), remove
personal details. Keep credentials, books, saved imports and raw logs private.
For security concerns, use the [private reporting channel](SECURITY.md).

## For reviewers

This fork started from Verso 0.4.0 (`141e247a`) and uses the original project’s
reading engine integration and device support. Redesign has its own version
numbers starting with `1.0.0-beta.1`.

The launcher checks the exact executable before starting it. A local build
needs separate review and admission. See the [Kindle installer checks](crates/verso-update/keys/README.md#kindle-first-install).

| Area | Start here |
| --- | --- |
| Shared controls and screen composition | [UI](crates/verso/src/ui) and [screens](crates/verso/src/screens) |
| Book discovery and changes to files | [Library](crates/verso/src/library) and [File Transfer](crates/verso/src/transfer) |
| State and device boundaries | [Storage](crates/verso/src/store), [fork identity](crates/verso-update/src/identity.rs) and [launcher](dist/launcher) |
| Architecture and hardware | [Architecture](docs/architecture.md) and [Kindle notes](docs/kindle-notes.md) |

## License

Verso is licensed under the **GNU Affero General Public License v3.0 or later**
(`AGPL-3.0-or-later`). See [LICENSE](LICENSE).

Third-party libraries, fonts, icons and word-form datasets keep their own
licenses; see [NOTICE.md](NOTICE.md).
