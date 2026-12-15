# SpyDrive

A Windows disk usage explorer built with Rust, Tauri 2, React, and TypeScript. Find large files, compare folder sizes, and keep browsing while the scanner works. The interface is available in English and Bahasa Indonesia.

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

**History** keeps up to 24 local scan summaries, including the scanned path and the 50 largest immediate children. It compares matching names in scans of the same location without manual exclusions. The full index lives in memory and is lost when you quit. Use **Clear history** to remove the saved summaries.

## Navigation and shortcuts

Click an empty part of the address bar to select the full directory path. Copy it or paste a local drive path such as `D:\Projects` and press Enter. Escape returns to breadcrumbs.

| Shortcut | Action |
| --- | --- |
| Backspace or Alt+Left | Go back, or go up if there is no earlier location |
| Alt+Right | Go forward |
| Alt+Up | Open the parent folder |
| Ctrl+L, Alt+D, or F4 | Select the folder address |
| Ctrl+F or F3 | Focus search |
| Up or Down | Select a result on the current page |
| Enter | Open the selected item or navigate to the typed address |
| Ctrl+C | Copy the selected path or the highlighted text in an input |
| F5 | Refresh a quick listing or rescan the indexed location |
| Delete | Request removal through the Recycle Bin |
| Shift+Delete | Request permanent deletion |

In **Settings → Mouse buttons**, assign Back, Forward, Parent folder, Edit address, or Search. Mouse 4 and 5 default to Back and Forward. Mouse 3 is the middle button and is unassigned by default. Choose **Add binding** to capture an extra button. If your mouse driver does not expose it to WebView2, map it to F13–F24 or Ctrl+Shift+letter in the manufacturer's software, then capture that shortcut. Bindings are local to SpyDrive.

## Deletion and privacy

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

To include the dependency scan and synthetic one-million-entry benchmark, run `cargo test --release --manifest-path src-tauri/Cargo.toml -- --include-ignored --nocapture`.

### Project layout

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/index.rs` | Scan traversal, live totals, exclusions, filtering, and safety rules |
| `src-tauri/src/main.rs` | Windows operations, scan sessions, and Tauri commands |
| `src/main.tsx` | Drive overview, scan controls, and history |
| `src/Explorer.tsx` | File table, address bar, navigation, and treemap |
| `src/Preferences.tsx`, `src/language.ts` | Input bindings and translations |

When reporting a bug, include the Windows version, scan mode, and reproduction steps. Redact personal paths and file names from screenshots and logs.

## License

[MIT](LICENSE) © 2026 frostextreme11.
