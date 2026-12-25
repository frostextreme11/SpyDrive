# SpyDrive changelog

## 0.7.0

- Select files and folders together with Ctrl+click or Shift+click in list and thumbnail views. Ctrl+A selects the current page, up to 120 items.
- Use Delete or Shift+Delete to submit the selection as one Windows operation. SpyDrive asks once per batch. Windows may show additional prompts.
- Keep browsing, searching and opening files while deletion runs. New scans, index restores and additional deletions wait until the operation finishes.
- Validate selected paths before and after confirmation. Skip duplicate targets and count a selected folder only once when its children are also selected.
- Update sizes and saved indexes for confirmed removals without rescanning. Report partial failures and preserve the folder the user navigated to during deletion.

## 0.6.1

- Fix overlapping square thumbnail rows in scrollable galleries. Add an optional Chromium regression test for 120 cards at four panel widths.

## 0.6.0

- Reopen compressed local scan indexes without starting a scan. Saved indexes are read-only until refreshed. SpyDrive keeps up to four locations with a combined 128 MiB snapshot budget.
- Reuse matching file records while checking directory entries and metadata on refresh. Choose **Scan just this folder** to limit a new scan to one subtree.
- Compare scans in **Growth**. Rank the largest increases and decreases by counting files in their immediate folder, then jump to a folder from the report.
- Switch to square thumbnail cards and preserve the original proportions of photos and video frames.

## 0.5.0

- Preview photos and videos using Windows Shell in Explorer, Large files and Cleanup. Keep sizes visible and load previews near the viewport with bounded concurrency and caching.
- Customize keyboard shortcuts, resolve conflicting bindings and reset keyboard defaults independently of mouse settings.
