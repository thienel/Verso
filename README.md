# ![Verso Redesign](docs/images/redesign/verso-redesign.png)

**Verso Redesign** is an independent fork of [Verso](https://github.com/ShaderCompilation/Verso),
the Rust e-reader for jailbroken Kindles.

[**Install on Kindle**](#on-kindle) · [Screenshots](#screenshots) · [User guide](docs/user-guide.md) · [Desktop simulator](#run-the-desktop-simulator)

## On Kindle

You need a jailbroken Kindle with [Universal Hotfix](https://github.com/KindleModding/Hotfix),
Wi-Fi and at least **20% battery**. Back up your books and any `verso/`
and `verso-redesign/` folders, including hidden files.

**1. [Download Install-Verso-Redesign.sh][installer]** · [1.0.0-beta.1][release]

This is the only file you need. The installer downloads and verifies the app over Wi-Fi.

**2. Put the script in `documents/`.** Keep the filename as downloaded.

- **File transfer in original Verso** — Tap **⇄** on Home or Library.
  On the same trusted Wi-Fi network, scan the QR code or open the address
  shown on the Kindle and enter the pairing code. In the browser, open
  **Files → Everything → documents**. Select **Choose files** and upload
  the script. Wait for confirmation, then tap **Done** on the Kindle and quit Verso.
- **Over USB** — Copy the script to `Kindle → documents`, then eject and unplug.

**3. Quit all readers and check that the Kindle is on Wi-Fi.** In the Kindle Library,
tap **Install Verso Redesign** once. Stay unplugged until **Installed** appears
and the Library returns. Open **Verso Redesign** and tap **Start setup**.

| Tap once to install | Open to read |
| :---: | :---: |
| <img src="docs/images/redesign/installer.png" width="94" alt="Black cover with a download arrow and INSTALL"> | <img src="docs/images/redesign/launcher.png" width="94" alt="White Verso Redesign cover"> |
| **Install Verso Redesign** | **Verso Redesign** |

[Install offline](docs/user-guide.md#offline-install) · [Installation help](docs/user-guide.md#if-installation-stops) · [Import from Verso](docs/user-guide.md#import-from-verso-in-redesign)

<details>
<summary>Can I keep original Verso? Which files can I remove?</summary>

Yes. Each app saves its own progress. **Moving or deleting a shared book
affects both apps.** To try Redesign safely, select only a folder of copies.

Once Redesign opens, you can remove `Install-Verso-Redesign.sh`.
Keep `Verso Redesign.sh` to open the reader.

</details>

[installer]: https://github.com/thienel/Verso/releases/download/v1.0.0-beta.1/Install-Verso-Redesign.sh
[release]: https://github.com/thienel/Verso/releases/tag/v1.0.0-beta.1

## Screenshots

Captured in the Paperwhite 5 simulator with sample books and reading data.
Select an image to enlarge it.

### Home and Library

Resume a book from Home or check its place in a series. For larger covers,
open **Settings → Library & Home → Library grid**.

<p align="center">
  <a href="docs/images/redesign/home.png"><img src="docs/images/redesign/home.png" width="32%" title="Now reading" alt="Home shows The Night Ferry at 42% above four recent books"></a>
  <a href="docs/images/redesign/library.png"><img src="docs/images/redesign/library.png" width="32%" title="Library grid" alt="Twelve books arranged in a four-column grid with titles and authors"></a>
  <a href="docs/images/redesign/book-details.png"><img src="docs/images/redesign/book-details.png" width="32%" title="Book details" alt="Details for The Night Ferry, book two in The Sound, with reading progress and format"></a>
</p>

<details>
<summary><strong>Reading and lookup</strong></summary>

Tap the bottom of the page to open the reader menu. Hold a word to look it up
in an installed dictionary, add a note or highlight the passage.

<p align="center">
  <a href="docs/images/redesign/reader-menu.png"><img src="docs/images/redesign/reader-menu.png" width="32%" title="Reader menu" alt="Reading progress and shortcuts to Contents, Notes, Text and Layout"></a>
  <a href="docs/images/redesign/dictionary.png"><img src="docs/images/redesign/dictionary.png" width="32%" title="Dictionary" alt="The definition of harbour opens over the current page"></a>
  <a href="docs/images/redesign/dark-mode.png"><img src="docs/images/redesign/dark-mode.png" width="32%" title="Dark mode" alt="The opening of The Crossing in light text on a black page"></a>
</p>

</details>

<details>
<summary><strong>Typography in landscape</strong></summary>

Adjust line spacing with the page in view. Open **Text → Font → Preview & compare**
to try the same passage in two typefaces before choosing one.

<p align="center">
  <a href="docs/images/redesign/text.png"><img src="docs/images/redesign/text.png" width="49%" title="Live preview" alt="Line spacing controls beside the open book"></a>
  <a href="docs/images/redesign/compare-fonts.png"><img src="docs/images/redesign/compare-fonts.png" width="49%" title="Compare fonts" alt="Literata and Inter side by side at 15 points"></a>
</p>

</details>

<details>
<summary><strong>Page layout and controls</strong></summary>

Choose what appears in the page bars, adjust the margins and set the tap
zones for turning pages. Open **Orientation** from the Top Drawer to rotate
the screen.

<p align="center">
  <a href="docs/images/redesign/page-layout.png"><img src="docs/images/redesign/page-layout.png" width="32%" title="Page layout" alt="Page preview with margin guides and a progress line along the bottom"></a>
  <a href="docs/images/redesign/reading-controls.png"><img src="docs/images/redesign/reading-controls.png" width="32%" title="Tap zones" alt="Tap map for page turns, the bookmark corner and the two menus"></a>
  <a href="docs/images/redesign/orientation.png"><img src="docs/images/redesign/orientation.png" width="32%" title="Orientation" alt="Four page orientations illustrated with rotated text"></a>
</p>

</details>

<details>
<summary><strong>Reading statistics</strong></summary>

Set a daily goal, check which days you reached it and see how much time you
spent with each book.

<p align="center">
  <a href="docs/images/redesign/week.png"><img src="docs/images/redesign/week.png" width="32%" title="Weekly overview" alt="Bar chart of a week with four hours and 39 minutes of reading"></a>
  <a href="docs/images/redesign/calendar.png"><img src="docs/images/redesign/calendar.png" width="32%" title="Calendar" alt="December calendar with days that met the 30-minute goal in black"></a>
  <a href="docs/images/redesign/reading-history.png"><img src="docs/images/redesign/reading-history.png" width="32%" title="Time by book" alt="Reading history with book covers, total time and completion status"></a>
</p>

</details>

## Run the desktop simulator

<details>
<summary>Build and run with a sample book</summary>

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

</details>

## Where the files go

<details>
<summary>Kindle folders and shared books</summary>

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

</details>

## Device status and feedback

In-app network updates are disabled. Progress sync starts off. On Kindle,
**Settings → System & support → Updates** shows the running version and
build ID. On desktop, run `verso --version`.

[Report a bug, describe your Kindle or suggest a feature](https://github.com/thienel/Verso/issues/new/choose).
Before sharing [diagnostics](docs/user-guide.md#problem-reports), remove
personal details. Keep credentials, books, saved imports and raw logs private.
For security concerns, use the [private reporting channel](SECURITY.md).

## For reviewers

<details>
<summary>Fork history and source map</summary>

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

</details>

## License

Verso is licensed under the **GNU Affero General Public License v3.0 or later**
(`AGPL-3.0-or-later`). See [LICENSE](LICENSE).

Third-party libraries, fonts, icons and word-form datasets keep their own
licenses; see [NOTICE.md](NOTICE.md).
