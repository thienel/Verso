# Verso Redesign

An independent interface redesign of [Verso](https://github.com/ShaderCompilation/Verso),
the Rust e-reader for jailbroken Kindles. This fork started from Verso 0.4.0
(`141e247a`). The original project provides the reading engine integration,
device support and the foundation of the application.

**Development preview.** Redesign has its own version numbers, starting
with `1.0.0-beta.1`. Public distribution is pending. You can
[try the desktop simulator](#run-the-desktop-simulator) now.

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

On a Paperwhite 5 we tested installation from a local ZIP and verified a
small GitHub release download over Wi-Fi. Installing the full ZIP over Wi-Fi
and recovering from an interrupted installation still need device testing.

## What to try

- **Home and Library.** Browse books by folder, inspect series and reading
  progress, then try **Settings → Library & Home → Library grid**. Compare
  larger covers with a denser shelf in both orientations.
- **Reading.** Open the reader menu, move between chapters and jump back.
  Compare fonts with the same sample text. In Page layout, try the margin
  guides in portrait and landscape.
- **Top Drawer and Settings.** Change orientation, try a nested setting and
  compare Back with Close. Available controls depend on the device.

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

See [how to report a problem](docs/user-guide.md#problem-reports) for the
steps to include and how to share a diagnostic copy. Keep credentials,
books, saved imports and raw logs private. For security concerns, read the
[security policy](SECURITY.md).

## For reviewers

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
