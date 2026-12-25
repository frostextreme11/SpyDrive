# SpyDrive

A Windows disk usage explorer built with Rust, Tauri 2, React, and TypeScript. Find large files, compare folder sizes, and keep browsing while the scanner works. The interface is available in English and Bahasa Indonesia.

See the [changelog](CHANGELOG.md) for the latest features and fixes.

## Run SpyDrive

On **Windows 10 or 11 x64**, open `SpyDrive.exe` if you have a build. The app uses Microsoft Edge WebView2. If you downloaded the source from GitHub, follow [Build from source](#build-from-source) to create the executable.

1. Open **Pengaturan** at the bottom of the sidebar and select **English** under **Bahasa / Language**. The choice is saved on this device.
2. Choose **Scan drive** on the overview or **Scan folder** to limit the scan to one directory. Click a drive in the sidebar to browse it without starting a scan.
3. Double-click a folder to explore it. During a scan you can pause, resume, cancel, or browse another drive. **View** returns to the scan root.
4. After the scan, open **Large files** to see ranked files with full paths. Click a column heading to sort, or narrow the results by size and safety status.

Only one recursive scan runs at a time. **Balanced** uses a background thread with short breaks. **Eco** takes longer breaks, and **Turbo** removes the artificial delays.

### Read the results

| Display | Meaning |
| --- | --- |
| Pending | The scanner has not reached this folder. |
| Blue size with ≥ | A running total that can still grow. |
| Size with ≥ after completion | At least one entry was skipped or excluded. |
| Ignored | The folder and its contents are excluded from this scan. |
| Not scanned | You are browsing outside the current scan. |

Sizes count logical bytes at each visible file path. Hard links can be counted more than once. Compression, sparse files, system data, and access restrictions can make these totals differ from the space Windows reports as used. SpyDrive skips reparse points and does not follow junctions into other directories.

### Skip a slow folder

Right-click a folder and select **Ignore for this scan**. To exclude multiple folders, use the checkboxes or Ctrl+click, then choose **Ignore N folders**. The scanner checks for requests between directories and in batches of 128 entries. It subtracts any bytes already counted in those branches. The next scan starts with no exclusions.

### Search and compare

Search covers the current folder during quick browsing and the entire active index after scanning. Combine terms with spaces.

| Query | Matches |
| --- | --- |
| `*.zip` | ZIP archives |
| `ext:mp4,mkv` | Either video extension |
| `path:Downloads backup` | Names containing “backup” under paths containing “Downloads” |

**Treemap** shows the relative sizes of up to 24 items per page. **Cleanup** lists candidates for manual review. Folder and child entries can overlap, so adding the rows may overstate potential savings.

### Reopen a scan and find growth

1. Run a scan without manually excluding folders. After restarting SpyDrive, select **Open index** under **Saved index** on the overview or History page. Startup loads the list of available indexes. Opening one loads its saved sizes without starting another scan.
2. Check the timestamp. A saved index is read-only. Choose **Update index** to check the current files before deleting anything. SpyDrive visits directories and checks file metadata even when the directory timestamp is unchanged. It reuses matching file records where possible. This still involves disk reads across the selected location.
3. Open **Growth** after scanning the same location again. Compare the latest result with the preceding saved scan. Filter by **Increased** or **Decreased** and select a folder to open it. The report lists up to 20 changes in each direction. Each file counts only in its immediate folder. Renames and moves can appear as a decrease in one location and an increase in another. Skipped items can affect the comparison.
4. To inspect a smaller area, right-click a directory in Explorer and choose **Scan just this folder**. This creates a separate scan for that directory. It leaves other branches of the drive alone.

**Storage and privacy** — SpyDrive keeps one compressed index per location for up to four locations, with a combined limit of 128 MiB of compressed snapshots. SQLite overhead, temporary writes, and deletion records use additional space. Scans with more than three million entries or manual exclusions remain available in the current session. Canceling a scan or ignoring folders preserves the previous saved index.

The database at `%LOCALAPPDATA%\app.spydrive.desktop\scans-v1.sqlite` contains local file and folder metadata, including names, paths, sizes, modification times and safety labels. It contains no media previews or file contents. Treat these paths as private. SpyDrive records deletions made inside the app so reopened results reflect them. The original scan remains the baseline for the next comparison.

**History** keeps up to 24 summaries, including the scanned path and the 50 largest immediate children. Use **Clear history** to remove the summaries and saved indexes. Scans made before version 0.6 appear only as summaries.

## Browse photos and videos

Use the grid button beside the filters or press **Ctrl+G** to switch between list and thumbnail views. Explorer, Large files and Cleanup share this preference across sessions. Square tiles preserve the original aspect ratio of photos and video frames. The top-right label shows the size, even when a preview is unavailable. The safety badge, context menu, sorting and folder exclusions work in both views.

- Try `ext:jpg,jpeg,png,heic` for pictures or `ext:mp4,mov,mkv` for videos. Combine the search with a minimum size to find large recordings.
- Previews use the installed Windows Shell thumbnail providers. A video shows a still frame. If the format is unsupported, a preview is unavailable or a file is offline, the card keeps its icon.
- The frontend requests previews near the viewport, allows two requests at a time and caches up to 72 images in memory. Windows may also maintain its own thumbnail cache. List view makes no preview requests.

## Navigation and shortcuts

Click an empty part of the address bar to select the full directory path. Copy it or paste a local drive path such as `D:\Projects` and press Enter. Escape returns to breadcrumbs.

| Shortcut | Action |
| --- | --- |
| Backspace or Alt+Left | Go back, or go up if there is no earlier location |
| Alt+Right | Go forward |
| Alt+Up | Open the parent folder |
| Ctrl+L, Alt+D, or F4 | Select the folder address |
| Ctrl+F or F3 | Focus search |
| Ctrl+G | Switch between list and thumbnail views |
| Ctrl+click | Add or remove an item from the selection |
| Shift+click | Select a range from the last clicked item |
| Ctrl+A | Select all items on the current page after scanning |
| Escape | Close the active menu or clear the selection |
| Up or Down | Move between rows on the current page |
| Left or Right | Move between cards in thumbnail view |
| Enter | Open the selected item or navigate to the typed address |
| Ctrl+C | Copy the selected path or the highlighted text in an input |
| F5 | Refresh a quick listing or rescan the indexed location |
| Delete | Request removal through the Recycle Bin |
| Shift+Delete | Request permanent deletion |

In **Settings → Keyboard shortcuts**, click a shortcut to replace it or **+** to add a second binding. Press the new combination, or Escape to cancel. The app reports conflicts. Remove a binding with **×** before assigning it elsewhere. **Reset keyboard shortcuts** restores the table above and preserves your mouse choices. Some system shortcuts are reserved by Windows or WebView2.

In **Settings → Mouse buttons**, assign Back, Forward, Parent folder, Edit address, or Search. Mouse 4 and 5 default to Back and Forward. Mouse 3 is the middle button and is unassigned by default. Choose **Add binding** to capture an extra button. If your mouse driver does not expose it to WebView2, map it to F13–F24 or Ctrl+Shift+letter in the manufacturer's software, then capture that shortcut. Bindings are local to SpyDrive.

## Deletion and privacy

Select files and folders together in Explorer, Large files or Cleanup. List and thumbnail views support the same controls. Use **Delete** for the Recycle Bin or **Shift+Delete** for permanent removal. Right-click a selected item to act on the group. Selection is limited to the current page (up to 120 items). Deselect any protected, ignored or incomplete entries before proceeding.

SpyDrive asks once for the batch and shows up to eight paths in the confirmation. Windows may ask for additional confirmation. When a folder and its descendants are selected together, SpyDrive submits only the parent folder. The entire folder is affected, including contents hidden by a filter.

While Windows processes the batch, you can browse other folders and drives, open files and use search. Wait for the batch to finish before starting a new scan, restoring a different index or deleting another group. If an operation stops partway through, SpyDrive updates the index for entries confirmed gone. Rescan a partially deleted folder to verify its remaining contents.

- Safety badges use local rules. Even a low-risk label is an estimate. Verify the contents and keep backups. SpyDrive blocks deletion in quick browsing, during scans, and for protected or incomplete entries.
- Check the path in the confirmation dialog. If Windows cannot recycle the item and offers permanent deletion, cancel to keep it. Shift+Delete bypasses the Recycle Bin.
- After a successful deletion, SpyDrive updates the active index, ancestor sizes, and counts in place. It keeps the current view and does not start a full scan. Historical summaries remain snapshots. Files in the Recycle Bin may still occupy disk space.
- Changes made outside SpyDrive are not monitored. Rescan to pick them up.
- **Search Google** opens your browser after confirmation and sends the selected name without its parent directory. Names can still contain private information.

## Build from source

Use Windows x64, [Node.js](https://nodejs.org/) 24 with npm, [Rust stable](https://rustup.rs/) with the MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK, and [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

```powershell
git clone https://github.com/frostextreme11/SpyDrive.git
Set-Location SpyDrive
npm.cmd ci
npm.cmd run release
```

The release executable is written to `src-tauri\target\release\spydrive.exe`. For development, run `npm.cmd run desktop`.

### Test a change

```powershell
npm.cmd run test:live
cargo test --release --manifest-path src-tauri/Cargo.toml
```

The first command builds the frontend and exercises the production bundle with a simulated Tauri bridge. Run it before Rust tests on a fresh checkout so the embedded assets exist. Rust tests use temporary fixtures, including a permanent-delete test restricted to a generated sample file.

For the optional thumbnail layout test, set `$env:CHROME_PATH` to the full path of `chrome.exe` before running `npm.cmd run test:live`. Headless Chrome checks 120 cards at four panel widths in both the live scanner and Large files. The test checks square dimensions and spacing between every pair of adjacent rows.

Set `$env:SPYDRIVE_TEST_VIDEO = "1"` before running the Rust tests to exercise a generated MP4 preview. This optional test needs FFmpeg with libx264 on PATH and a Windows video thumbnail provider. The app itself does not require FFmpeg.

To include the dependency scan and synthetic one-million-entry benchmark, run `cargo test --release --manifest-path src-tauri/Cargo.toml -- --include-ignored --nocapture`.

### Project layout

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/index.rs` | Scan traversal, live totals, exclusions, filtering, and safety rules |
| `src-tauri/src/snapshots.rs` | Compressed indexes, local deletion records and folder growth comparisons |
| `src-tauri/src/main.rs` | Windows operations, scan sessions, and Tauri commands |
| `src/main.tsx` | Drive overview, scan controls, and history |
| `src/Thumbnail.tsx`, `src-tauri/src/thumbnails.rs` | Visible-item queue, preview cache and Windows Shell image extraction |
| `src/Explorer.tsx` | File table, address bar, navigation, and treemap |
| `src/Preferences.tsx`, `src/language.ts` | Input bindings and translations |

When reporting a bug, include the Windows version, scan mode, and reproduction steps. Redact personal paths and file names from screenshots and logs.

## License

[MIT](LICENSE) © 2026 frostextreme11.
