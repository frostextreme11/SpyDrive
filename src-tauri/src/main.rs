#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod index;
mod snapshots;
use snapshots::{Baseline, Report, Store};
mod thumbnails;
use index::*;
use serde::Serialize;
use std::os::windows::fs::MetadataExt;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::Instant,
};
use tauri::{Manager, State};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Storage::FileSystem::*,
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};
type Result<T> = std::result::Result<T, String>;
#[derive(Default)]
struct App {
    data: Mutex<Option<Session>>,
    control: Arc<Control>,
    generation: AtomicU64,
    action: Mutex<()>,
    restored: AtomicU64,
    scanning: std::sync::atomic::AtomicBool,
}
struct Session {
    generation: u64,
    index: Index,
    cache: Option<(Query, Vec<u32>)>,
}
#[derive(Serialize)]
struct Drive {
    path: String,
    label: String,
    total: u64,
    free: u64,
}
#[tauri::command]
async fn drives() -> Vec<Drive> {
    tauri::async_runtime::spawn_blocking(|| unsafe {
        let mask = GetLogicalDrives();
        (0..26)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let path = format!("{}:\\", (b'A' + i) as char);
                let wide = HSTRING::from(&path);
                if !matches!(GetDriveTypeW(&wide), 2 | 3) {
                    return None;
                }
                let (mut total, mut free) = (0, 0);
                GetDiskFreeSpaceExW(&wide, None, Some(&mut total), Some(&mut free)).ok()?;
                let mut label = [0u16; 261];
                let _ = GetVolumeInformationW(&wide, Some(&mut label), None, None, None, None);
                let label = String::from_utf16_lossy(
                    &label[..label.iter().position(|&x| x == 0).unwrap_or(0)],
                );
                Some(Drive {
                    path,
                    label,
                    total,
                    free,
                })
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}
#[tauri::command]
async fn pick() -> Option<String> {
    rfd::AsyncFileDialog::new()
        .pick_folder()
        .await?
        .path()
        .to_str()
        .map(str::to_string)
}
#[tauri::command]
fn control(app: State<App>, mode: u8, state: u8) {
    app.control.mode.store(mode.min(2), Ordering::Relaxed);
    app.control.state.store(state.min(2), Ordering::Relaxed);
}
#[tauri::command]
fn progress(app: State<App>) -> Progress {
    app.control.progress.lock().unwrap().clone()
}
#[tauri::command]
fn ignore_folders(app: State<App>, token: String, paths: Vec<PathBuf>) -> Result<()> {
    app.control.ignore(&token, paths)
}
#[derive(Serialize)]
struct Summary {
    time: u64,
    saved: bool,
    cached: bool,
    report: Report,
    ignored: Vec<PathBuf>,
    generation: u64,
    root: String,
    files: u32,
    folders: usize,
    bytes: u64,
    skipped: u64,
    ms: u64,
    top: Vec<(String, u64)>,
}
#[tauri::command]
async fn start(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    root: String,
    mode: u8,
    token: String,
) -> Result<Summary> {
    let gen = {
        let _lock = app
            .action
            .try_lock()
            .map_err(|_| "Operasi sedang berlangsung")?;
        if app.scanning.swap(true, Ordering::SeqCst) {
            return Err("Pemindaian masih berjalan".into());
        }
        app.control.begin(token, PathBuf::from(&root));
        *app.control.preview.lock().unwrap() = None;
        let g = app.generation.fetch_add(1, Ordering::SeqCst) + 1;
        app.control.mode.store(mode.min(2), Ordering::Relaxed);
        app.control.state.store(0, Ordering::Relaxed);
        *app.control.progress.lock().unwrap() = Progress::default();
        g
    };
    struct Finish<'a>(&'a std::sync::atomic::AtomicBool, &'a Control);
    impl Drop for Finish<'_> {
        fn drop(&mut self) {
            self.1.close();
            self.0.store(false, Ordering::SeqCst)
        }
    }
    let _finish = Finish(&app.scanning, &app.control);
    let c = app.control.clone();
    let previous = app.data.lock().unwrap().take();
    let path = PathBuf::from(&root);
    let t = Instant::now();
    let dir = handle.path().app_local_data_dir().ok();
    let (index, time, saved, report) = tauri::async_runtime::spawn_blocking(move || {
        drop(previous);
        thread::spawn(move || -> Result<_> {
            valid(&path)?;
            use windows::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
                THREAD_MODE_BACKGROUND_END,
            };
            let low_priority = c.mode.load(Ordering::Relaxed) != 2;
            if low_priority {
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
                }
            }
            let mut store = dir.and_then(|d| Store::open(&d));
            let mut prior = store
                .as_ref()
                .and_then(|s| s.load(&path, true))
                .map(Baseline::new);
            if low_priority {
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_END);
                }
            }
            let index = walk(&path, &c, false, prior.as_mut())?;
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let report = prior
                .filter(|_| index.ignored.is_empty())
                .map(|b| b.compare(&index))
                .unwrap_or_default();
            let saved = store
                .as_mut()
                .and_then(|s| s.save(&path, &index, time, &report))
                .is_some();
            Ok((index, time, saved, report))
        })
        .join()
        .map_err(|_| "Scanner berhenti")?
    })
    .await
    .map_err(|e| e.to_string())??;
    install(&app, gen, index, time, saved, false, report, t)
}

#[tauri::command]
async fn saved_scans(handle: tauri::AppHandle) -> Result<Vec<snapshots::Saved>> {
    let dir = handle
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        Store::open(&dir)
            .and_then(|s| s.list().ok())
            .ok_or_else(|| "Indeks lokal tidak tersedia.".into())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn clear_scans(handle: tauri::AppHandle, app: State<'_, App>) -> Result<()> {
    let _lock = app
        .action
        .try_lock()
        .map_err(|_| "Operasi sedang berlangsung")?;
    if app.scanning.load(Ordering::SeqCst) {
        return Err("Pemindaian masih berjalan".into());
    }
    let dir = handle
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    Store::open(&dir)
        .and_then(|s| s.clear().ok())
        .ok_or("Indeks lokal tidak tersedia.")?;
    if app.restored.swap(0, Ordering::SeqCst) != 0 {
        app.data.lock().unwrap().take();
    }
    Ok(())
}
#[tauri::command]
async fn restore_scan(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    root: PathBuf,
) -> Result<Summary> {
    let t = Instant::now();
    let dir = handle
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    let initial = app.generation.load(Ordering::SeqCst);
    let snapshot = tauri::async_runtime::spawn_blocking(move || snapshots::restore(&dir, &root))
        .await
        .map_err(|e| e.to_string())??;
    let _lock = app
        .action
        .try_lock()
        .map_err(|_| "Operasi sedang berlangsung")?;
    if app.scanning.load(Ordering::SeqCst) || initial != app.generation.load(Ordering::SeqCst) {
        return Err("Pemindaian digantikan".into());
    }
    let gen = app.generation.fetch_add(1, Ordering::SeqCst) + 1;
    install(
        &app,
        gen,
        snapshot.index,
        snapshot.time,
        true,
        true,
        snapshot.report,
        t,
    )
}

fn install(
    app: &App,
    gen: u64,
    index: Index,
    time: u64,
    saved: bool,
    cached: bool,
    report: Report,
    t: Instant,
) -> Result<Summary> {
    let root = index.nodes[0].name.to_string();
    let n = &index.nodes[0];
    let mut top: Vec<_> = index
        .children(0)
        .map(|i| &index.nodes[i as usize])
        .filter(|n| !n.ignored && !n.removed)
        .collect();
    top.sort_unstable_by_key(|n| std::cmp::Reverse(n.size));
    let summary = Summary {
        time,
        saved,
        cached,
        report,
        generation: gen,
        root,
        files: n.files,
        folders: index.nodes.len() - 1 - n.files as usize - index.omitted,
        ignored: index.ignored.iter().cloned().collect(),
        bytes: n.size,
        skipped: index.skipped,
        ms: t.elapsed().as_millis() as u64,
        top: top
            .into_iter()
            .take(50)
            .map(|v| (v.name.to_string(), v.size))
            .collect(),
    };
    let mut db = app.data.lock().unwrap();
    if gen != app.generation.load(Ordering::SeqCst) {
        return Err("Pemindaian digantikan".into());
    }
    app.restored
        .store(if cached { gen } else { 0 }, Ordering::SeqCst);
    *db = Some(Session {
        generation: gen,
        index,
        cache: None,
    });
    Ok(summary)
}
#[derive(Serialize)]
struct Row {
    id: u32,
    parent: u32,
    name: String,
    path: String,
    dir: bool,
    size: u64,
    modified: u64,
    safety: Safety,
    partial: bool,
    started: bool,
    done: bool,
    ignored: bool,
    files: u32,
}
impl Index {
    fn row(&self, id: u32) -> Row {
        let n = &self.nodes[id as usize];
        Row {
            id,
            parent: n.parent,
            name: n.name.to_string(),
            path: self.path(id).display().to_string(),
            dir: n.dir,
            size: n.size,
            modified: n.modified,
            safety: n.safety,
            partial: n.partial,
            started: n.started,
            done: n.done,
            ignored: n.ignored,
            files: n.files,
        }
    }
}
#[derive(Serialize)]
struct Page {
    rows: Vec<Row>,
    total: usize,
    crumbs: Vec<(String, String)>,
    skipped: u64,
    max: u64,
}
#[tauri::command]
async fn page(
    app: State<'_, App>,
    generation: u64,
    mut query: Query,
    offset: usize,
    location: String,
    reload: bool,
) -> Result<Page> {
    if generation == 0 {
        let control = app.control.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let mut guard = control.preview.lock().unwrap();
            let path = Path::new(&location);
            if reload || guard.as_ref().is_none_or(|p| p.path != path) {
                *guard = Some(Preview::open(path)?);
            }
            query.parent = 0;
            let (idx, ids) = guard.as_mut().unwrap().listing(query);
            let mut crumbs: Vec<_> = path
                .ancestors()
                .map(|p| {
                    (
                        p.display().to_string(),
                        p.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| p.display().to_string()),
                    )
                })
                .collect();
            crumbs.reverse();
            Ok(Page {
                rows: ids
                    .iter()
                    .skip(offset)
                    .take(120)
                    .map(|&i| idx.row(i))
                    .collect(),
                total: ids.len(),
                crumbs,
                skipped: idx.skipped,
                max: idx.nodes[0].size,
            })
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    let mut guard = app.data.lock().unwrap();
    let s = guard
        .as_mut()
        .filter(|s| s.generation == generation)
        .ok_or("Indeks sudah berubah")?;
    let idx = &s.index;
    query.parent = idx
        .locate(Path::new(&location))
        .ok_or("Lokasi tidak ada dalam indeks. Kembali ke drive atau pindai ulang.")?;
    if query.parent as usize >= idx.nodes.len() {
        return Err("Folder tidak ditemukan".into());
    }
    let mut id = query.parent;
    let mut crumbs = vec![];
    loop {
        let n = &idx.nodes[id as usize];
        crumbs.push((idx.path(id).display().to_string(), n.name.to_string()));
        if id == 0 {
            break;
        }
        id = n.parent
    }
    crumbs.reverse();
    if !matches!(&s.cache,Some((q,_)) if *q==query) {
        let ids = idx.filter(&query);
        s.cache = Some((query.clone(), ids));
    }
    let ids = &s.cache.as_ref().unwrap().1;
    let rows = ids
        .iter()
        .skip(offset)
        .take(120)
        .map(|&i| idx.row(i))
        .collect();
    Ok(Page {
        rows,
        total: ids.len(),
        skipped: idx.skipped,
        crumbs,
        max: idx.nodes[query.parent as usize].size,
    })
}

fn verify(path: &Path, n: &Node, delete: bool) -> Result<()> {
    valid(path)?;
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if m.is_dir() != n.dir
        || m.file_attributes() != n.attrs
        || stamp(&m) != n.modified
        || (!n.dir && m.len() != n.size)
    {
        return Err("Item berubah. Pindai ulang sebelum melanjutkan.".into());
    }
    if delete
        && (n.safety == Safety::Protected
            || system(path)
            || n.partial
            || classify(path, n.dir, m.file_attributes(), stamp(&m), false) == Safety::Protected)
    {
        return Err("Item terlindungi atau pemindaian tidak lengkap.".into());
    }
    Ok(())
}
fn shell(target: &str) -> Result<()> {
    unsafe {
        let result = ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if result.0 as isize <= 32 {
            return Err("Windows tidak dapat membuka item ini.".into());
        }
    }
    Ok(())
}
// Submit one Shell operation for the whole selection, on a dedicated STA.
fn remove(paths: &[PathBuf], permanent: bool) -> Result<()> {
    #[cfg(test)]
    for path in paths {
        let relative = path.strip_prefix(std::env::temp_dir()).unwrap();
        assert!(permanent && relative.components().count() == 2);
        assert!(relative
            .iter()
            .next()
            .unwrap()
            .to_string_lossy()
            .starts_with(&format!("spy-test-{}-", std::process::id())));
        assert!(matches!(
            path.file_name().unwrap().to_str(),
            Some("sample.bin" | "sub" | "other.bin" | "another")
        ));
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = (|| -> windows::core::Result<bool> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let flags = if permanent {
                FOF_WANTNUKEWARNING
            } else {
                FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING
            };
            #[cfg(test)]
            let flags = FOF_NO_UI | (flags & FOF_ALLOWUNDO);
            op.SetOperationFlags(flags)?;
            for path in paths {
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
                op.DeleteItem(&item, None)?;
            }
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        })();
        CoUninitialize();
        if !result.map_err(|e| e.to_string())? {
            return Err("Item belum dihapus atau operasi dibatalkan.".into());
        }
    }
    Ok(())
}
#[tauri::command]
async fn resolve_folder(input: String) -> Result<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = PathBuf::from(input.trim().trim_matches('"').replace('/', r"\"));
        valid(&path)?;
        let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_dir() {
            return Err("Pilih folder.".into());
        }
        let absolute = path.canonicalize().map_err(|e| e.to_string())?;
        let text = absolute.to_str().ok_or("Nama folder tidak didukung")?;
        let result = text.strip_prefix(r"\\?\").unwrap_or(text);
        valid(Path::new(result))?;
        Ok(result.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Totals {
    bytes: u64,
    files: u32,
    folders: usize,
}
impl Session {
    fn deleted(&mut self, items: impl IntoIterator<Item = (u32, Option<u64>)>) -> Totals {
        self.cache = None;
        for (id, modified) in items {
            self.index.deleted(id, modified);
        }
        self.totals()
    }
    fn totals(&self) -> Totals {
        let index = &self.index;
        let n = &index.nodes[0];
        Totals {
            bytes: n.size,
            files: n.files,
            folders: index.nodes.len() - 1 - index.omitted - n.files as usize,
        }
    }
}
#[derive(serde::Deserialize)]
struct Selection {
    id: u32,
    expected: PathBuf,
}
struct Target {
    id: u32,
    path: PathBuf,
    node: Node,
}

fn lookup(db: &Index, id: u32, expected: &Path) -> Result<Target> {
    let node = db
        .nodes
        .get(id as usize)
        .filter(|n| id != 0 && !n.removed)
        .ok_or("Item tidak tersedia")?;
    let path = db.path(id);
    if path.as_os_str() != expected.as_os_str() {
        return Err("Pilihan berubah. Pilih ulang item.".into());
    }
    Ok(Target {
        id,
        path,
        node: node.clone(),
    })
}

fn plan_delete(app: &App, generation: u64, items: Vec<Selection>) -> Result<Vec<Target>> {
    if generation == 0 || app.scanning.load(Ordering::SeqCst) {
        return Err("Tunggu pemindaian selesai sebelum menghapus.".into());
    }
    if generation == app.restored.load(Ordering::SeqCst) {
        return Err("Perbarui indeks sebelum menghapus.".into());
    }
    if items.is_empty() || items.len() > 120 {
        return Err("Pilihan tidak valid.".into());
    }
    let guard = app.data.lock().unwrap();
    let db = &guard
        .as_ref()
        .filter(|s| s.generation == generation)
        .ok_or("Indeks berubah")?
        .index;
    let mut targets = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for item in items {
        let target = lookup(db, item.id, &item.expected)?;
        let n = &target.node;
        if n.ignored || n.partial || !n.done || n.safety == Safety::Protected {
            return Err("Item terlindungi atau pemindaian tidak lengkap.".into());
        }
        if ids.insert(item.id) {
            targets.push(target);
        }
    }
    // Search and Cleanup may show the same subtree at multiple depths.
    targets.retain(|t| {
        let mut parent = t.node.parent;
        while parent != 0 {
            if ids.contains(&parent) {
                return false;
            }
            parent = db.nodes[parent as usize].parent;
        }
        true
    });
    Ok(targets)
}

fn confirm_delete(targets: &[Target], permanent: bool, english: bool) -> bool {
    let title = match (permanent, english) {
        (true, true) => "Permanently delete without using the Recycle Bin?",
        (true, false) => "Hapus permanen tanpa Recycle Bin?",
        (false, true) => "Move to the Recycle Bin?",
        (false, false) => "Pindahkan ke Recycle Bin?",
    };
    let warning = match (permanent, english) {
        (true, true) => "This cannot be undone.",
        (true, false) => "Tindakan ini tidak dapat dibatalkan.",
        (false, true) => "If Windows offers permanent deletion, cancel to keep the items.",
        (false, false) => {
            "Jika Windows menawarkan hapus permanen, pilih Batal untuk mempertahankan file."
        }
    };
    let files: u64 = targets.iter().map(|v| v.node.files as u64).sum();
    let bytes: u64 = targets.iter().map(|v| v.node.size).sum();
    let mut lines = targets
        .iter()
        .take(8)
        .map(|t| t.path.display().to_string())
        .collect::<Vec<_>>();
    if targets.len() > lines.len() {
        lines.push(format!(
            "+ {} {}",
            targets.len() - lines.len(),
            if english { "more" } else { "lainnya" }
        ));
    }
    let count = targets.len();
    let totals = if english {
        format!("Items  {count}    Files  {files}    Bytes  {bytes}")
    } else {
        format!("{count} item    {files} file    {bytes} byte")
    };
    let msg = format!("{totals}\n{warning}\n\n{}", lines.join("\n"));
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(msg)
        .set_level(rfd::MessageLevel::Warning)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

#[derive(Serialize)]
struct Deleted {
    totals: Totals,
    removed: Vec<PathBuf>,
    failed: Vec<PathBuf>,
}

// The action lock serializes writers. Readers use only data, which is unlocked
// throughout validation, confirmation, Windows I/O and snapshot persistence.
fn delete_batch(
    app: &App,
    generation: u64,
    items: Vec<Selection>,
    permanent: bool,
    confirm: impl FnOnce(&[Target]) -> bool,
    execute: impl FnOnce(&[PathBuf], bool) -> Result<()>,
) -> Result<Option<Deleted>> {
    let _writer = app
        .action
        .try_lock()
        .map_err(|_| "Tunggu operasi sebelumnya")?;
    let targets = plan_delete(app, generation, items)?;
    for t in &targets {
        verify(&t.path, &t.node, true)?;
    }
    if !confirm(&targets) {
        return Ok(None);
    }
    for t in &targets {
        verify(&t.path, &t.node, true)?;
    }
    let paths = targets.iter().map(|t| t.path.clone()).collect::<Vec<_>>();
    let outcome = execute(&paths, permanent);
    // The Shell can cancel partway through. Never remove an unconfirmed entry
    // from the index, including when Windows denies access to its metadata.
    let (gone, remaining): (Vec<_>, Vec<_>) = targets.into_iter().partition(|t| {
        fs::symlink_metadata(&t.path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    });
    if gone.is_empty() {
        outcome?;
        return Err("Item belum dihapus atau operasi dibatalkan.".into());
    }
    let mut parent_times = std::collections::HashMap::new();
    for t in &gone {
        if let Some(parent) = t.path.parent() {
            parent_times
                .entry(t.node.parent)
                .or_insert_with(|| fs::symlink_metadata(parent).ok().map(|m| stamp(&m)));
        }
    }
    let mut guard = app.data.lock().unwrap();
    let session = guard
        .as_mut()
        .filter(|s| s.generation == generation)
        .ok_or("Indeks berubah")?;
    let totals = session.deleted(
        gone.iter()
            .map(|t| (t.id, parent_times.get(&t.node.parent).copied().flatten())),
    );
    drop(guard);
    Ok(Some(Deleted {
        totals,
        removed: gone.into_iter().map(|t| t.path).collect(),
        failed: remaining.into_iter().map(|t| t.path).collect(),
    }))
}

#[tauri::command]
async fn delete_items(
    handle: tauri::AppHandle,
    generation: u64,
    items: Vec<Selection>,
    permanent: bool,
    english: bool,
) -> Result<Option<Deleted>> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let deleted = delete_batch(
            &app,
            generation,
            items,
            permanent,
            |targets| confirm_delete(targets, permanent, english),
            |paths, permanent| {
                thread::scope(|scope| {
                    scope
                        .spawn(|| remove(paths, permanent))
                        .join()
                        .map_err(|_| "Operasi Windows gagal")?
                })
            },
        )?;
        if let Some(result) = &deleted {
            if let Some(store) = handle
                .path()
                .app_local_data_dir()
                .ok()
                .and_then(|p| Store::open(&p))
            {
                let _ = store.record_removals(&result.removed);
            }
        }
        Ok(deleted)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn action(
    app: State<'_, App>,
    generation: u64,
    id: u32,
    kind: String,
    expected: PathBuf,
) -> Result<()> {
    let Target { path, node: n, .. } = if generation == 0 {
        let preview = app.control.preview.lock().unwrap();
        lookup(
            &preview.as_ref().ok_or("Folder sudah berubah")?.index,
            id,
            &expected,
        )?
    } else {
        let guard = app.data.lock().unwrap();
        lookup(
            &guard
                .as_ref()
                .filter(|s| s.generation == generation)
                .ok_or("Indeks berubah")?
                .index,
            id,
            &expected,
        )?
    };
    let name = path.to_str().ok_or("Path tidak valid")?;
    if kind == "google" {
        let encoded = n
            .name
            .as_bytes()
            .iter()
            .map(|b| format!("%{b:02X}"))
            .collect::<String>();
        shell(&format!(
            "https://www.google.com/search?q=Windows+is+it+safe+to+delete+%22{encoded}%22"
        ))?;
        return Ok(());
    }
    verify(&path, &n, false)?;
    match kind.as_str() {
        "open" => shell(name)?,
        "reveal" => {
            std::process::Command::new(
                std::env::var_os("SystemRoot")
                    .map(PathBuf::from)
                    .ok_or("Windows tidak ditemukan")?
                    .join("explorer.exe"),
            )
            .arg("/select,")
            .arg(name)
            .spawn()
            .map_err(|e| e.to_string())?;
        }
        _ => return Err("Operasi tidak dikenal".into()),
    }
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            saved_scans,
            restore_scan,
            clear_scans,
            drives,
            pick,
            control,
            progress,
            start,
            page,
            action,
            delete_items,
            ignore_folders,
            resolve_folder,
            thumbnails::thumbnail
        ])
        .run(tauri::generate_context!())
        .expect("SpyDrive");
}

#[cfg(test)]
mod tests;
