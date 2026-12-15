#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod index;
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
use tauri::State;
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
async fn start(app: State<'_, App>, root: String, mode: u8, token: String) -> Result<Summary> {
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
    let index = tauri::async_runtime::spawn_blocking(move || {
        drop(previous);
        thread::spawn(move || scan(&path, &c))
            .join()
            .map_err(|_| "Scanner berhenti")?
    })
    .await
    .map_err(|e| e.to_string())??;
    let n = &index.nodes[0];
    let mut top: Vec<_> = index
        .children(0)
        .map(|i| &index.nodes[i as usize])
        .filter(|n| !n.ignored)
        .collect();
    top.sort_unstable_by_key(|n| std::cmp::Reverse(n.size));
    let summary = Summary {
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
fn remove(path: &Path, permanent: bool) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let result = (|| -> windows::core::Result<bool> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            let flags = if permanent {
                FOF_WANTNUKEWARNING
            } else {
                FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING
            };
            #[cfg(test)]
            let flags = {
                // Only the temporary fixture created by the test may bypass shell UI.
                assert!(permanent && path.starts_with(std::env::temp_dir()));
                assert_eq!(path.file_name().unwrap(), "sample.bin");
                FOF_NO_UI | (flags & FOF_ALLOWUNDO)
            };
            op.SetOperationFlags(flags)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        })();
        CoUninitialize();
        if !result.map_err(|e| e.to_string())? || path.try_exists().unwrap_or(true) {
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
    fn deleted(&mut self, id: u32) -> Totals {
        self.cache = None;
        let index = &mut self.index;
        index.deleted(id);
        let n = &index.nodes[0];
        Totals {
            bytes: n.size,
            files: n.files,
            folders: index.nodes.len() - 1 - index.omitted - n.files as usize,
        }
    }
}
#[tauri::command]
async fn action(
    app: State<'_, App>,
    generation: u64,
    id: u32,
    kind: String,
    expected: String,
    english: bool,
) -> Result<Option<Totals>> {
    let _lock = app
        .action
        .try_lock()
        .map_err(|_| "Tunggu operasi sebelumnya")?;
    let mut guard = app.data.lock().unwrap();
    let preview;
    let db = if generation == 0 {
        if !matches!(kind.as_str(), "open" | "reveal" | "google") {
            return Err("Tunggu pemindaian selesai sebelum menghapus.".into());
        }
        preview = app.control.preview.lock().unwrap();
        &preview.as_ref().ok_or("Folder sudah berubah")?.index
    } else {
        if app.scanning.load(Ordering::SeqCst) && matches!(kind.as_str(), "trash" | "permanent") {
            return Err("Pemindaian sedang berjalan".into());
        }
        &guard
            .as_ref()
            .filter(|s| s.generation == generation)
            .ok_or("Indeks berubah")?
            .index
    };
    let n = db
        .nodes
        .get(id as usize)
        .filter(|n| id != 0 && !n.removed)
        .ok_or("Item tidak tersedia")?;
    if n.ignored && generation != 0 && matches!(kind.as_str(), "trash" | "permanent") {
        return Err("Folder diabaikan.".into());
    }
    let path = db.path(id);
    let name = path.to_str().ok_or("Path tidak valid")?;
    if name != expected {
        return Err("Pilihan berubah. Pilih ulang item.".into());
    }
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
        return Ok(None);
    }
    let delete = matches!(kind.as_str(), "trash" | "permanent");
    verify(&path, n, delete)?;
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
        "trash" | "permanent" => {
            let permanent = kind == "permanent";
            let title = if english {
                if permanent {
                    "Permanently delete without using the Recycle Bin?"
                } else {
                    "Move to the Recycle Bin?"
                }
            } else if permanent {
                "Hapus permanen tanpa Recycle Bin?"
            } else {
                "Pindahkan ke Recycle Bin?"
            };
            let msg = if english {
                format!(
                    "{}\n\nFiles  {}    Bytes  {}\n\n{}",
                    name,
                    n.files,
                    n.size,
                    if permanent {
                        "This cannot be undone."
                    } else {
                        "If Windows offers permanent deletion, cancel to keep the item."
                    }
                )
            } else {
                format!(
                    "{}\n\n{} file • {} byte\n\n{}",
                    name,
                    n.files,
                    n.size,
                    if permanent {
                        "Tindakan ini tidak dapat dibatalkan."
                    } else {
                        "Jika Windows menawarkan hapus permanen, pilih Batal untuk mempertahankan file."
                    }
                )
            };
            if rfd::MessageDialog::new()
                .set_title(title)
                .set_description(msg)
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
            {
                return Ok(None);
            }
            verify(&path, n, true)?;
            thread::spawn(move || remove(&path, permanent))
                .join()
                .map_err(|_| "Operasi Windows gagal")??;
            return Ok(Some(guard.as_mut().ok_or("Indeks berubah")?.deleted(id)));
        }
        _ => return Err("Operasi tidak dikenal".into()),
    }
    Ok(None)
}
fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            drives,
            pick,
            control,
            progress,
            start,
            page,
            action,
            ignore_folders,
            resolve_folder
        ])
        .run(tauri::generate_context!())
        .expect("SpyDrive");
}

#[cfg(test)]
mod tests;
