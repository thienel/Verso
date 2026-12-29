# Verso Redesign User Guide

[**Install over Wi-Fi in three steps →**](../README.md#on-kindle)

## Contents

| Topic | Jump to |
| --- | --- |
| Setup | [Offline install](#offline-install) · [USB](#connecting-over-usb) · [Installation help](#if-installation-stops) · [Update or uninstall](#manage-redesign) |
| Import | [Original Verso](#import-from-verso-in-redesign) · [KOReader](#import-from-koreader) |
| Library | [Add books](#2-home-and-library) · [Organize](#organize-books) · [Reading stats](#reading-stats) |
| Reading | [Gestures](#3-reading) · [Fonts and layout](#fonts-and-layout) · [Notes](#highlights-and-notes) · [Dictionaries](#dictionaries-and-translation) |
| Connections | [Send books](#send-books-to-redesign) · [Progress sync](#progress-sync) · [Wi-Fi and SSH](#wi-fi-and-ssh) |
| Support | [Display](#5-display-and-support) · [Saving](#saving-problems) · [Report a problem](#problem-reports) |

## 1. Install, launch and uninstall

### Offline install

If Wi-Fi is unavailable or the download fails, follow the
[Kindle prerequisites](../README.md#on-kindle) and copy both files from
[1.0.0-beta.1][release] into `documents/` over USB.

- [Install-Verso-Redesign.sh][installer]
- [verso-redesign-1.0.0-beta.1.zip][zip]

Keep the ZIP unopened and both names unchanged. Eject and unplug.
Tap **Install Verso Redesign** once in the Kindle Library. Wait for
**Installed** and the Library to return, then open **Verso Redesign**.

<details>
<summary>Where else can I put the ZIP?</summary>

The installer checks `documents/` first, then the top level of Kindle
storage beside `documents/`. Only when both locations lack the matching
ZIP does it download one from GitHub. The script stays in `documents/`.

</details>

### Connecting over USB

If Redesign is running, choose **Exit to connect to computer**.
**Keep reading** only charges the Kindle. Open the Kindle drive or its
internal storage to find `documents/`.

### If installation stops

Keep the recovery files. Never unzip the app over an existing installation.

<details>
<summary>The installer is missing from the Kindle Library</summary>

Check for `documents/Install-Verso-Redesign.sh`. Make sure the name ends
in `.sh` and that [Universal Hotfix](https://github.com/KindleModding/Hotfix)
is installed. If you uploaded through Verso, exit File transfer and quit
Verso. If you used USB, eject the Kindle. Wait for the Library to refresh.

</details>

<details>
<summary>Download, ZIP, storage or busy errors</summary>

- **Download failed** — Check Wi-Fi or [install offline](#offline-install).
- **Wrong or damaged ZIP** — Check both ZIP locations. Move suspect files
  to your computer and download a fresh copy from the [same release][release].
  GitHub’s **Source code** archives cannot install the app.
- **Free Kindle storage and retry** — Move backed-up files off the Kindle
  to make room for both the ZIP and the unpacked app.
- **Quit readers and retry** or **Verso busy** — Quit all readers and let
  any other installation finish before retrying.

</details>

<details>
<summary>Installation was interrupted or the reader won’t open</summary>

- **Retry with the same installer** or an interruption — Leave
  `verso-redesign/update/.install/` intact. Run the same installer with its
  matching ZIP or Wi-Fi. Wait for **Installed** and the Library to return.
- **Install failed. Changes undone.** — The installer restored your previous
  files. Check free space and the release files before retrying.
- **Finish pending update first**, **Check previous installation** or
  **Check release and installed version** — Stop. [Ask for help](#problem-reports)
  with the exact message before replacing anything.

</details>

### Manage Redesign

<details>
<summary>Open with KUAL or repeat setup</summary>

Choose **KUAL → Verso Redesign → Start Verso Redesign**.
To return to Welcome, use **Settings → System & support → Run setup again**.
If setup cannot save, choose **Retry saving** before quitting.

</details>

<details>
<summary>Update or go back to a previous version</summary>

In-app updates are disabled. Back up your data, keep `verso-redesign/`
and follow the [new release’s instructions][releases]. Each installer
fetches only its own version and refuses to install an older one.

Check **Settings → System & support → Updates** for the running version.
If **Go back to previous version** is available, it restores the previous
app. Your settings, notes, progress and imports stay as they are.

</details>

<details>
<summary>Uninstall Redesign and keep original Verso</summary>

Quit Redesign and verify your backup. **Deleting `verso-redesign/` also
deletes your Redesign progress, notes, settings and saved imports.**

Over USB, remove only these items if present.

- `documents/Verso Redesign.sh` and `documents/Verso Redesign.sh.sdr/`
- `extensions/verso-redesign/`
- `verso-redesign/`

Keep your books and original Verso’s `verso/`, `extensions/verso/` and
`documents/Verso.sh`.

</details>

### Import from Verso in Redesign

Quit original Verso. Keep the books on your Kindle. Import copies data
once. Reading in either app later won’t update the other.

1. Choose **Import from Verso** during setup, or **Later** to skip it.
   You can return through **Settings → Library & Home → Import from Verso**.
2. Choose **Verso on this device** or a **Saved copy** if asked.
   **Verso found** means matching is underway.
3. Open **View details** to review the preview. Newer local progress wins.
   Choose **Import & restart** to confirm. If the button says **exit**,
   reopen Redesign yourself.
4. Check a familiar book’s position and notes before retiring your backup.

<details>
<summary>Books are missing, saved for later or skipped</summary>

Include the books’ folder in **Settings → Library & Home**. Select only
one copy of each book to avoid ambiguous matches. Preview again.

**Saved for later** keeps records Redesign can’t apply yet. **Save & restart**
can keep a private copy even when there’s nothing new to import. After
updating, preview the dated copy again. It excludes sign-in details and
unreadable records. Keep a separate backup.

**No data found** — Quit Redesign, open and close original Verso, then retry.
**Preview out of date** means nothing changed. **Import interrupted** means
some changes may have been saved. Check storage and preview again.

</details>

### Import from KOReader

- For a newer position when opening a book, enable **Settings → Reading →
  Check KOReader progress**. **Stay here** keeps your current place.
- For multiple books, choose **Settings → Library & Home → Import KOReader
  reading progress**. Review the preview. Items under **Need attention**
  keep their current positions. Cancelling keeps completed imports.
- For highlights and bookmarks, open a book and choose **Reader Menu →
  Notes → Import from KOReader**.

Redesign leaves KOReader’s files alone. Repeating an import won’t duplicate
annotations or restore ones you removed. KOReader positions for `.txt`
files cannot be matched.

[↑ Contents](#contents)

## 2. Home and Library

Copy DRM-free books into `documents/` over USB or [send them over Wi-Fi](#send-books-to-redesign).
Redesign reads EPUB, PDF, FB2, CBZ, CBT, Markdown and plain text. It can’t
open AZW3, KFX, MOBI or DRM-protected books.

From Home, tap the clock, then the gear for **Settings**. Under **Library
& Home**, check the selected folders. Redesign searches subfolders too.
Removing a folder from this list leaves its files and progress intact.

Choose **Library options → Rescan library**. If a book still doesn’t
appear, open **Scan diagnostics**. For short `.txt` books, check **Library
& Home → Text files**. The default minimum is 50 KB.

### Organize books

Tap the Library title to switch from folders to **All books** or group
by author, series, genre or status. Use **Sort** to switch between tiles
and a list. In Search, choose **All books** to look outside the current
folder or group.

Hold a book and choose **Pin to Home**. You can pin up to four books.
**Remove from Home** leaves the book in your Library.

<details>
<summary>Move or delete books safely</summary>

**Moving or deleting a shared book changes the file for every reader.**
A folder marked empty may contain other files. Deleting it removes those too.

Hold a book or folder. For several items, choose **Select**. **Select all**
includes every page of the collection. Choose **Move**, open a destination
folder and tap **Paste here**. For duplicate names, choose **Skip** or
**Keep both**. Cancelling leaves completed moves in place.

</details>

### Reading stats

Open **Reading stats** on Home. Use **Overview → Change goal** to set
your daily target. Tap a date in **Calendar** to review that day.
**Books** includes finished titles. If history is incomplete, totals may
be low. Don’t mark a book finished again to repair a missing history entry.

[↑ Contents](#contents)

## 3. Reading

| Action | Gesture |
| --- | --- |
| Next or previous page | Swipe left or right. Right-to-left books reverse the direction. |
| Light, rotation and settings | Tap the top center or swipe down from the top. |
| Contents, notes, text and layout | Tap the bottom center or swipe up from the bottom. |
| Add or remove a bookmark | Tap the top-right corner or the ribbon in the Reader Menu. |
| Go back after a jump | Choose **Return** in the Reader Menu. |

Change tap zones under **Settings → Reading → Reading controls**.
**Display & interface → Pagination swipe** controls swipes in lists and panels.

### Fonts and layout

Tap the bottom center and choose **Text**. Select a setting, then use
**−** or **+**. Open **Font → Preview & compare** to compare two fonts
with the same text and styles. Add your own `.ttf` or `.otf` files in
`fonts/` at the top of Kindle storage.

Use **Format** for paragraphs and alignment. Open **Layout** for margins,
bar content and the progress line. These choices apply across books.
Page counts may disappear briefly while Redesign lays out the book again.

**Settings → Reading → Page numbers** changes displayed numbers.
**Book** uses supplied labels where available. Jumps still use screen
pages, or document pages for PDFs and comics.

<details>
<summary>Read PDFs and comics</summary>

In **Page view**, use **Page** for the whole page, **Width** to read
in sections or **Columns** to read the left column first. Turn off
**Crop margins** if you want the complete border.

PDFs don’t support text selection, highlighting or dictionary lookup.
Comics turn left to right and have no text search or contents list.

</details>

### Highlights and notes

Hold and drag across a passage. Adjust the handles or choose **Extend**
to continue onto another page. Choose **Highlight** or **Note**.
Tap **Save** above the keyboard to keep a note.

Open **Reader Menu → Notes** to return to a passage or edit an entry.
Choose **Export** in the overflow menu to save Markdown at the path
shown. For several books, use **File transfer → Highlights**.

### Dictionaries and translation

Hold a word to open its dictionary card. To add a local StarDict dictionary,
copy its `.ifo`, `.idx` and `.dict` files together to
`verso-redesign/data/dictionaries/`. In **Settings → Dictionaries &
translation → Dictionaries**, tap **Rescan**. You can also use **Folders →
Add folder** for dictionaries already on the Kindle.

Tap the dictionary name to switch dictionaries or sets. Enable the
dictionaries you want in a new set’s **Lookup order**. In-app dictionary
downloads are disabled.

**Wiki** and **Translate** send selected text to an online provider.
Translation uses Google by default and can fall back to Google if DeepL
is unavailable for a language. Enter a DeepL key on the device under
**Translation provider & key**. The key is stored locally in plain text.

[↑ Contents](#contents)

## 4. Transfer and sync

### Send books to Redesign

For the installer, use [Files in original Verso](../README.md#on-kindle).
For books, use **Books** in Redesign.

Use a trusted Wi-Fi network. File transfer uses unencrypted HTTP.
Keep the QR code and pairing code private.

1. Tap **⇄** on Home or Library.
2. On the same network, scan the QR code or open the displayed address
   and enter the four-digit code.
3. In **Books**, choose a writable folder and upload your files. Wait
   for confirmation even if the progress bar says 100%.
4. Tap **Done**. Sleep and ten minutes of inactivity also end the session.

Use **Books** to delete indexed books and the Kindle Library to move
them. **Files** protects those books and their reading data. Quit
Redesign completely before editing its data over USB.

If the connection drops or a storage warning appears, inspect the
destination before uploading again. A file may already be there.
If uploads are paused, tap **Done** and start a new session.

### Progress sync

Sync starts **Off**. Open **Settings → Reading → Progress sync → Server**.
Choose a server, enter your credentials and tap **Save profile**.
**Test connection** checks the login without uploading your progress.
Use HTTPS. HTTP exposes login details and reading positions. Trust a
redirect only if you recognize the destination.

Turn on Sync and decide separately whether to upload earlier reading.
Use **Sync now** to check the open book. **Stay here** keeps both
positions unchanged. **Go there** opens the remote position. To send
the position you kept, run **Sync now** again and review before **Send**.

Turning Sync off keeps pending work and leaves completed uploads on the
server. To recover a retained position locally, turn Sync off, open the
book and choose **Progress sync → Review retained data**.

### Wi-Fi and SSH

**Settings → Connections → Wi-Fi policy → Automatic Wi-Fi** is on by
default. Online lookups can turn Wi-Fi on. File transfer can start Wi-Fi
even when automatic connections are off. Turning Wi-Fi off stops active
transfer and SSH sessions.

SSH uses key-only login on port 2222. Put public keys in
`verso-redesign/ssh/authorized_keys`. Use the address shown on the device.

[↑ Contents](#contents)

## 5. Display and support

Open the Top Drawer and choose **Orientation**. Selecting a direction
turns off auto-rotate. Auto-rotate requires a supported sensor.

Open **Settings → Display & interface**. Use **Screen refresh** in light
mode or try **Dark mode → Preset → Less ghosting** for dark pages.

For a custom sleep image, put PNG or JPEG files directly in
`verso-redesign/sleep/` and choose **Sleep screen → Pictures**.
Select **Fit** to show the whole image.

### Saving problems

Keep the book open. Tap **Not saved** and choose **Retry saving**.
For a note, **Keep editing** retains the draft in memory. A power loss
can still erase unsaved work. If a settings save has an unknown outcome,
quit and reopen Redesign before editing it again.

<details>
<summary>The desktop simulator won’t open a book</summary>

Wait for any previous Redesign session using the same data folder to
finish saving and exit. Add the book to the Library and rescan. Direct
Open needs a unique matching Library file up to 128 MiB. You can still
open books from the Library. [Run with sample data](../README.md#run-the-desktop-simulator).

</details>

### Problem reports

[Report a bug][issues] with your Kindle model, firmware, exact message
and steps to reproduce it. Include the running version from **Settings →
System & support → Updates**. For installation issues, include the
release and whether you used a ZIP or Wi-Fi.

Issues are public. [Review reports](diagnostics.md) and remove personal
details before sharing. Keep raw logs, books, credentials and saved
imports private. [Report security issues privately](../SECURITY.md).

[↑ Contents](#contents)

[installer]: https://github.com/thienel/Verso/releases/download/v1.0.0-beta.1/Install-Verso-Redesign.sh
[release]: https://github.com/thienel/Verso/releases/tag/v1.0.0-beta.1
[zip]: https://github.com/thienel/Verso/releases/download/v1.0.0-beta.1/verso-redesign-1.0.0-beta.1.zip
[releases]: https://github.com/thienel/Verso/releases
[issues]: https://github.com/thienel/Verso/issues/new/choose
