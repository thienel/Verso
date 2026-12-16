# Diagnostic reports and optional local context

Use **Settings → System & support → Create problem report**, the existing Drawer
Report action, or **KUAL → Verso → Create problem report** when the app cannot start.
Crashes also create reports. Copy the resulting standard report over USB and attach
it using your existing bug-report workflow. There is no additional privacy-review
wizard or required raw-log review for an ordinary standard report.

Standard reports keep bounded ordered events, timestamps, session/performance and
hardware information, storage/network/worker causes and crash/recovery context.
They omit arbitrary log payloads and private settings. A standard report is the
starting point; the optional procedure below is for an unusual explanation, panic
detail or module/symbol that the standard projection cannot represent.

## Find existing files over USB

Connect the Kindle using its existing USB-storage workflow. The computer's mounted
Kindle volume corresponds to `/mnt/us` on the device. Mount names vary: use the
volume actually shown by your computer, not an assumed name. MTP-only devices may
not expose a POSIX pathname (see the existing [USB guide](user-guide.md#1-install-launch-and-uninstall)).
For those, use the existing computer file-transfer workflow to copy only the chosen
source file directly into a confirmed private local folder, never a shared/web/cloud
folder, then select/review the excerpt there. That private source copy is not the
export. The shell example below does not establish physical MTP/editor acceptance.
If private access cannot be ensured, stop; do not broaden access to proceed.
Do not start/restart
Verso repeatedly before collecting a recent failure: that can rotate the logs.

| File relative to the Kindle volume | Redesign | Original Verso |
| --- | --- | --- |
| Standard and historical reports | `verso-redesign/reports/` | `verso/reports/` |
| Current raw application/launcher log | `verso-redesign/verso-redesign.log` | `verso/verso.log` |
| Previous raw log, if it exists | `verso-redesign/verso-redesign.log.old` | `verso/verso.log.old` |
| Last rollback record, if it exists | `verso-redesign/update/rollback.json` | `verso/update/rollback.json` |

Read only files relevant to the failure. Raw logs, old reports and rollback `log`
entries may contain current **and former** credentials, reading titles, paths,
addresses, headers, SSH material or arbitrary dependency messages. Never attach
them in full merely because they have a report header. Do not include settings,
credential archives or SSH private files in a diagnostic selection.

The launcher rotates a current log larger than 262,144 bytes at a subsequent
launch, replacing the single `.old` file. This is not a complete archive or a hard
size cap during a running session. R01 report creation no longer removes historical
crash reports; older files can therefore accumulate. The rollback record describes
the last rollback, not every update. Missing/overwritten evidence cannot be
reconstructed by this procedure. `/tmp/verso-redesign/mdns.log` is runtime storage,
not a USB-visible file; a standard problem report projects safe events from its last 40 lines when
available. Reboot can lose it. USB review does not recover arbitrary `/tmp`, RAM or
past versions. No new SSH provisioning or access is required or claimed.

## Optional selected-context review on the computer

Use an existing local plain-text editor. Keep drafts in a private, local,
non-synchronized folder; disable cloud/AI integrations, plugins, modelines, editor
history, swap/backup/autosave copies and automatic sending for this review. Do not
copy a whole sensitive source into a shared folder to make it easier to edit.
Disconnect networking during the exceptional review if practical. Nothing here
uploads or attaches anything automatically.

The following reproducible example uses the computer's existing POSIX shell,
`sed`, `mktemp`, `chmod`, `cat`, `cmp` and Vim. It was exercised with macOS tools;
it installs nothing and runs no command on the Kindle. On another computer, the
same selection/edit/preview/explicit-save steps can use an already installed editor
and a folder whose access is restricted to your account. If equivalent private
storage/editor controls are unavailable, stop and use the standard report; do not
claim that computer's exceptional workflow is verified or expose data to proceed.

1. Set the source and a small relevant line range. This example chooses the previous
   Redesign log; use the table above for the current log, a particular historical
   report or rollback record. Inspect the source locally in a read-only editor to
   find the incident time and nearby causes; do not send the source to a web tool.
   Use **positive line numbers**, with `last` at least `first`. A one-line rollback
   JSON record may contain more than the incident: discard unrelated fields in
   the review rather than sharing that whole record.

   ```sh
   usb_root='/Volumes/Kindle'       # replace with the actual mounted volume
   app_name='verso-redesign'       # original Verso: verso
   app_dir="$usb_root/$app_name"
   source="$app_dir/$app_name.log.old"
   first=40
   last=70
   ```

2. Create a private workspace on the computer's **local POSIX filesystem**, outside
   the Kindle volume, web/Transfer roots and synchronized/shared folders. The normal
   OS temporary directory is used here; check its location first. This is a selected
   draft, not a copy of an entire historical file. Stop if any command fails.

   <!-- diagnostic-step: prepare -->
   ```sh
   umask 077
   review_dir=$(mktemp -d "${TMPDIR:-/tmp}/verso-review.XXXXXXXX") || exit 1
   chmod 700 "$review_dir" || exit 1
   candidate="$review_dir/selected.txt"
   preview="$review_dir/preview.txt"
   approved="$review_dir/approved-context.txt"
   ```

   <!-- diagnostic-step: select -->
   ```sh
   test -f "$source" && test ! -L "$source" && test -r "$source" || exit 1
   case "$first:$last" in *[!0-9:]*|:*|*:) exit 1 ;; esac
   test "$first" -gt 0 && test "$last" -ge "$first" || exit 1
   (set -C; sed -n "${first},${last}p" "$source" > "$candidate") || exit 1
   test -s "$candidate" || exit 1
   ```

3. Edit **only the selected draft**, never the original source. This existing Vim
   invocation disables startup configuration, plugins, modelines, history, swap and
   backup files. If you use another editor, apply the same local privacy controls.

   <!-- diagnostic-step: edit -->
   ```sh
   vim -N -n -u NONE -U NONE -i NONE --noplugin --cmd 'set nomodeline nobackup nowritebackup noswapfile' "$candidate"
   ```

   Keep the explanation, panic detail, module/symbol and nearby ordering needed to
   understand the failure. Remove unrelated history, usernames/addresses, URL
   userinfo/query tokens, authentication headers, reading information and private
   keys. Check current and former/replaced secrets, including short values,
   escaped/encoded forms and Unicode. A known-current-secret search is insufficient.
   For mixed lines, replace the sensitive portion with `[removed]`; if uncertain,
   omit the line and describe the failure in your own words. Automated searching
   or redaction is best effort; arbitrary text is never guaranteed secret-free.

4. Freeze a separate private preview of the edited bytes. Review both its readable
   text and escaped rendering (which exposes control characters). Vim's `-R` view
   does not need to write anything; quit with `:q`. If any edit is needed, discard
   only this preview, edit the draft and make a new preview. Do not export the draft
   after reviewing a different version.

   <!-- diagnostic-step: freeze -->
   ```sh
   (set -C; cat "$candidate" > "$preview") || exit 1
   chmod 400 "$preview" || exit 1
   ```

   <!-- diagnostic-step: preview -->
   ```sh
   vim -N -n -u NONE -U NONE -i NONE --noplugin --cmd 'set nomodeline nobackup nowritebackup noswapfile' -R "$preview"
   LC_ALL=C sed -n l "$preview"
   ```

5. **Only after approving that exact preview**, explicitly create the export below.
   It stays in the same private folder. The no-clobber check refuses an existing
   export, and `cmp` checks that the export equals the preview byte for byte. Only
   use the named export if the entire block succeeds. On failure, keep any partial
   file private and do not attach it; retry in a new private workspace.

   <!-- diagnostic-step: export -->
   ```sh
   (set -C; cat "$preview" > "$approved") || exit 1
   cmp -s "$preview" "$approved" || exit 1
   printf 'Approved local export: %s\n' "$approved"
   ```

6. Attach **only `approved-context.txt`** using your existing explicit support
   workflow, together with the useful standard report. Never attach the workspace
   folder or the selected draft. Do not use a public link for unreviewed material.

7. **Cancel** by closing the editor and not running the export block. Nothing is
   transmitted. Drafts can still contain secrets; keep the workspace private, or
   explicitly remove only the draft/preview/export files you created when finished.
   Never delete or edit the original diagnostic files as part of this procedure.
   A failed selection is not permission to export a whole source instead.

## Storage and retrieval limits

Report retention is currently owner-controlled, without automatic pruning. Frequent
crashes and repeated problem reports can consume meaningful space and make the
report list slower. Check storage through the existing system/computer workflow;
do not repeatedly generate reports when storage is nearly full. This procedure
does not delete owner history or promise unlimited storage. Capacity/housekeeping
policy remains owner-controlled, with I5 long-running/storage acceptance. No automatic
deletion policy is introduced.

**Wi-Fi transfer → Files → Reports** offers a diagnostic-event copy of one
selected top-level problem/crash report (formats 1–3). Every input, including
format 3, is re-projected through the report owner; a recognized header grants
no trust. The original stays byte-for-byte unchanged. This bounded copy omits
unrecognized explanations and original settings/hardware/attachment detail
that the projector cannot verify. It is not complete diagnostic-content parity.

Unknown formats, optional diagnostic attachments and raw runtime/mDNS logs
require the USB/offline review procedure above. Original reports outside the
fork remain I5.2.A discovery work. No raw-log HTTP access is reinstated.
