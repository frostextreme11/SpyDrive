use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::atomic::AtomicBool};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU8, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::System::Threading::*;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn stamp(m: &fs::Metadata) -> u64 {
    m.last_write_time().saturating_sub(116444736000000000) / 10000000
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Safety {
    Protected,
    Caution,
    Conditional,
    Unknown,
    Safe,
}
use Safety::*;

pub fn classify(path: &Path, dir: bool, attrs: u32, modified: u64, protected: bool) -> Safety {
    if protected || attrs & 4 != 0 {
        return Protected;
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let parent = path.parent().unwrap_or(Path::new(""));
    if matches!(
        name.as_str(),
        "pagefile.sys"
            | "swapfile.sys"
            | "hiberfil.sys"
            | "bootmgr"
            | "system volume information"
            | "$recycle.bin"
            | "windowsapps"
    ) || name.ends_with(".sys")
    {
        return Protected;
    }
    if attrs & 1024 != 0 {
        return Caution;
    }
    if dir {
        if matches!(
            name.as_str(),
            "users"
                | "documents"
                | "downloads"
                | "desktop"
                | "pictures"
                | "videos"
                | "music"
                | "appdata"
                | "onedrive"
                | ".git"
                | "programdata"
        ) {
            return Caution;
        }
        if (name == "node_modules" && parent.join("package.json").is_file())
            || (name == "target" && parent.join("Cargo.toml").is_file())
        {
            return Conditional;
        }
    }
    if !dir
        && (name.starts_with("thumbcache_") || name.starts_with("iconcache_"))
        && name.ends_with(".db")
        && parent
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(r"\appdata\local\microsoft\windows\explorer")
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            if parent.as_os_str().eq_ignore_ascii_case(
                Path::new(&local)
                    .join(r"Microsoft\Windows\Explorer")
                    .as_os_str(),
            ) && attrs & 1 == 0
                && modified > 0
                && modified + 604800 < now()
            {
                return Safe;
            }
        }
        return Conditional;
    }
    if matches!(
        name.as_str(),
        "temp" | "npm-cache" | "code cache" | "gpucache" | "__pycache__"
    ) || name.ends_with(".tmp")
        || (name == "cache" && parent.ends_with("Default"))
    {
        return Conditional;
    }
    if !dir
        && matches!(
            name.rsplit('.').next(),
            Some(
                "doc"
                    | "docx"
                    | "pdf"
                    | "xlsx"
                    | "txt"
                    | "mp4"
                    | "jpg"
                    | "png"
                    | "zip"
                    | "rar"
                    | "vhdx"
                    | "exe"
                    | "dll"
                    | "db"
                    | "bak"
                    | "pst"
            )
        )
    {
        return Caution;
    }
    Unknown
}

pub fn system(path: &Path) -> bool {
    let first = path
        .components()
        .nth(2)
        .map(|s| s.as_os_str().to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        first.as_str(),
        "windows"
            | "program files"
            | "program files (x86)"
            | "boot"
            | "recovery"
            | "efi"
            | "system volume information"
            | "$recycle.bin"
            | "programdata"
    ) || ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|p| path.starts_with(p))
}
pub fn valid(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || !matches!(path.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_)))
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Pilih folder lokal dengan huruf drive.".into());
    }
    for p in path.ancestors() {
        let m = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
        if m.file_attributes() & 1024 != 0 {
            return Err("Tautan dan reparse point dilewati.".into());
        }
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Node {
    pub name: Box<str>,
    pub parent: u32,
    pub size: u64,
    pub modified: u64,
    pub dir: bool,
    pub safety: Safety,
    pub first: u32,
    pub end: u32,
    pub partial: bool,
    pub started: bool,
    pub done: bool,
    pub ignored: bool,
    pub removed: bool,
    pub attrs: u32,
    pub files: u32,
}
impl Node {
    pub(crate) fn new(name: Box<str>, parent: u32, m: &fs::Metadata, safety: Safety) -> Self {
        Self {
            name,
            parent,
            size: if m.is_dir() { 0 } else { m.len() },
            modified: stamp(m),
            dir: m.is_dir(),
            safety,
            first: 0,
            end: 0,
            partial: false,
            started: !m.is_dir(),
            done: !m.is_dir(),
            ignored: false,
            removed: false,
            attrs: m.file_attributes(),
            files: (!m.is_dir()) as u32,
        }
    }
}
pub struct Index {
    pub nodes: Vec<Node>,
    pub ignored: HashSet<PathBuf>,
    pub omitted: usize,
    pub skipped: u64,
}
impl Index {
    pub fn path(&self, mut i: u32) -> PathBuf {
        let mut components = vec![];
        while i > 0 {
            let n = &self.nodes[i as usize];
            components.push(n.name.as_ref());
            i = n.parent;
        }
        let mut p = PathBuf::from(self.nodes[0].name.as_ref());
        p.extend(components.into_iter().rev());
        p
    }
    pub fn children(&self, i: u32) -> std::ops::Range<u32> {
        let n = &self.nodes[i as usize];
        n.first..n.end
    }
    // Roll back only this branch. Descendants remain addressable by queued IDs,
    // but never participate in global results or future I/O.
    fn omit(&mut self, id: u32) {
        self.detach(id, false)
    }
    // Keep numeric IDs stable for every other item. Never reuse a removed ID.
    pub fn deleted(&mut self, id: u32, parent_modified: Option<u64>) {
        let parent = self.nodes[id as usize].parent as usize;
        self.detach(id, true);
        if let Some(time) = parent_modified {
            self.nodes[parent].modified = time;
        }
    }
    pub(crate) fn detach(&mut self, id: u32, removed: bool) {
        let n = &self.nodes[id as usize];
        if id == 0 || n.ignored || n.removed {
            return;
        }
        let (mut parent, size, files) = (n.parent, n.size, n.files);
        loop {
            let p = &mut self.nodes[parent as usize];
            p.size -= size;
            p.files -= files;
            p.partial |= !removed;
            if parent == 0 {
                break;
            }
            parent = p.parent;
        }
        let mut dirs = vec![id];
        while let Some(k) = dirs.pop() {
            let n = &mut self.nodes[k as usize];
            n.ignored = !removed;
            n.removed = removed;
            n.done = true;
            n.partial = true;
            n.size = 0;
            n.files = 0;
            self.omitted += 1;
            for child in n.first..n.end {
                let x = &mut self.nodes[child as usize];
                if x.ignored || x.removed {
                    continue;
                }
                if x.dir {
                    dirs.push(child)
                } else {
                    x.ignored = !removed;
                    x.removed = removed;
                    self.omitted += 1;
                }
            }
        }
    }
    fn skip(&mut self, i: usize) {
        self.skipped += 1;
        self.accumulate(i, 0, 0, true)
    }
    // Fold a directory batch into every ancestor without counting a subtree twice.
    fn accumulate(&mut self, mut i: usize, bytes: u64, files: u32, partial: bool) {
        loop {
            let n = &mut self.nodes[i];
            n.size += bytes;
            n.files += files;
            n.partial |= partial;
            if i == 0 {
                break;
            }
            i = n.parent as usize;
        }
    }
    pub fn locate(&self, path: &Path) -> Option<u32> {
        let suffix = path.strip_prefix(self.nodes[0].name.as_ref()).ok()?;
        let mut id = 0;
        for part in suffix.iter() {
            id = self.children(id).find(|&k| {
                let n = &self.nodes[k as usize];
                !n.removed && n.dir && part == std::ffi::OsStr::new(n.name.as_ref())
            })?;
        }
        Some(id)
    }
}

#[derive(Clone, Serialize, Default)]
pub struct Progress {
    pub count: usize,
    pub bytes: u64,
    pub skipped: u64,
    pub elapsed: u64,
    pub folder: String,
}
// Only the directory open in the UI is mirrored. No second drive index.
pub struct Preview {
    pub index: Index,
    pub path: PathBuf,
    folders: std::collections::HashMap<Box<str>, usize>,
    source: Option<u32>,
    cache: Option<(Query, Vec<u32>)>,
}
impl Preview {
    pub fn open(path: &Path) -> Result<Self, String> {
        let index = walk(path, &Control::default(), true, None)?;
        let folders = index
            .nodes
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, n)| n.dir)
            .map(|(i, n)| (n.name.clone(), i))
            .collect();
        Ok(Self {
            index,
            path: path.to_owned(),
            folders,
            source: None,
            cache: None,
        })
    }
    pub fn listing(&mut self, query: Query) -> (&Index, &[u32]) {
        if !matches!(&self.cache,Some((q,_)) if *q==query) {
            let ids = self.index.filter(&query);
            self.cache = Some((query, ids));
        }
        (&self.index, &self.cache.as_ref().unwrap().1)
    }
    pub fn sync(&mut self, db: &Index) {
        let Some(id) = self.source.or_else(|| db.locate(&self.path)) else {
            return;
        };
        self.source = Some(id);
        let root = &db.nodes[id as usize];
        self.index.nodes[0].size = root.size;
        let mut changed = false;
        for k in db.children(id) {
            let n = &db.nodes[k as usize];
            if !n.dir {
                continue;
            }
            if let Some(&j) = self.folders.get(&n.name) {
                let target = &mut self.index.nodes[j];
                changed |= target.size != n.size || target.files != n.files;
                target.size = n.size;
                target.files = n.files;
                target.partial = n.partial;
                target.started = n.started;
                target.done = n.done;
                target.ignored = n.ignored;
            }
        }
        if changed
            && self
                .cache
                .as_ref()
                .is_some_and(|(q, _)| q.min != 0 || matches!(q.order.as_str(), "size" | "files"))
        {
            self.cache = None;
        }
    }
}
#[derive(Default)]
struct Exclusions {
    session: Option<(String, PathBuf)>,
    pending: Vec<PathBuf>,
}
#[derive(Default)]
pub struct Control {
    exclusions: Mutex<Exclusions>,
    dirty: AtomicBool,
    #[cfg(test)]
    pub on_batch: Option<fn(&Control, &Path, usize)>,
    pub mode: AtomicU8,
    pub state: AtomicU8,
    pub progress: Mutex<Progress>,
    pub preview: Mutex<Option<Preview>>,
}
impl Control {
    pub fn begin(&self, token: String, root: PathBuf) {
        let mut ex = self.exclusions.lock().unwrap();
        *ex = Exclusions {
            session: Some((token, root)),
            pending: vec![],
        };
        self.dirty.store(false, Ordering::Release);
    }
    pub fn close(&self) {
        self.exclusions.lock().unwrap().session = None
    }
    pub fn ignore(&self, token: &str, paths: Vec<PathBuf>) -> Result<(), String> {
        let mut ex = self.exclusions.lock().unwrap();
        let (_, root) = ex
            .session
            .as_ref()
            .filter(|(key, _)| key == token)
            .ok_or("Pemindaian ini sudah berakhir.")?;
        if paths.is_empty()
            || paths.iter().any(|p| {
                p == root
                    || !p.starts_with(root)
                    || p.components()
                        .any(|part| matches!(part, std::path::Component::ParentDir))
            })
        {
            return Err("Pilih subfolder di dalam lokasi pemindaian.".into());
        }
        ex.pending.extend(paths);
        self.dirty.store(true, Ordering::Release);
        Ok(())
    }
    pub(crate) fn apply(&self, db: &mut Index) {
        if !self.dirty.load(Ordering::Acquire) {
            return;
        }
        let paths = {
            let mut ex = self.exclusions.lock().unwrap();
            self.dirty.store(false, Ordering::Release);
            std::mem::take(&mut ex.pending)
        };
        for path in paths {
            if path.ancestors().any(|p| db.ignored.contains(p)) {
                continue;
            }
            db.ignored.retain(|p| !p.starts_with(&path));
            if let Some(id) = db.locate(&path) {
                db.omit(id)
            }
            db.ignored.insert(path);
        }
        let mut progress = self.progress.lock().unwrap();
        progress.bytes = db.nodes[0].size;
        progress.count = db.nodes.len() - 1 - db.omitted;
        drop(progress);
        self.publish(db);
    }
    fn publish(&self, db: &Index) {
        if let Ok(mut guard) = self.preview.try_lock() {
            if let Some(p) = guard.as_mut() {
                p.sync(db)
            }
        }
    }
    fn check(&self, db: &mut Index) -> Result<(), String> {
        loop {
            self.apply(db);
            match self.state.load(Ordering::Relaxed) {
                1 => {
                    self.publish(db);
                    thread::sleep(Duration::from_millis(200))
                }
                2 => return Err("Pemindaian dibatalkan".into()),
                _ => return Ok(()),
            }
        }
    }
}
#[cfg(test)]
pub fn scan(root: &Path, c: &Control) -> Result<Index, String> {
    walk(root, c, false, None)
}
pub(crate) fn walk(
    root: &Path,
    c: &Control,
    shallow: bool,
    mut prior: Option<&mut crate::snapshots::Baseline>,
) -> Result<Index, String> {
    valid(root)?;
    let meta = fs::metadata(root).map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err("Pilih folder.".into());
    }
    let mut db = Index {
        ignored: HashSet::new(),
        omitted: 0,
        nodes: vec![Node::new(
            root.to_str().ok_or("Nama folder tidak didukung")?.into(),
            0,
            &meta,
            if system(root) { Protected } else { Caution },
        )],
        skipped: 0,
    };
    let mut stack = vec![(0u32, false)];
    let start = Instant::now();
    let mut report = start;
    let mut slice = start;
    let mut steps = 0usize;
    let mut background = false;
    while let Some((id, closing)) = stack.pop() {
        c.check(&mut db)?;
        let i = id as usize;
        if db.nodes[i].ignored {
            continue;
        }
        if closing {
            db.nodes[i].done = true;
            continue;
        }
        db.nodes[i].started = true;
        stack.push((id, true));
        let (mut batch_bytes, mut batch_files) = (0u64, 0u32);
        let path = db.path(id);
        if !db.ignored.is_empty() && db.ignored.contains(&path) {
            db.omit(id);
            continue;
        }
        let mut previous = prior.as_deref_mut().and_then(|b| b.entries(&path));
        let protected = db.nodes[i].safety == Protected
            && (system(&path)
                || path
                    .components()
                    .any(|s| s.as_os_str().eq_ignore_ascii_case("WindowsApps")));
        if fs::symlink_metadata(&path).map_or(true, |m| m.file_attributes() & 1024 != 0) {
            db.skip(i);
            continue;
        }
        let entries = match fs::read_dir(&path) {
            Ok(v) => v,
            Err(e) if i == 0 => return Err(e.to_string()),
            Err(_) => {
                db.skip(i);
                continue;
            }
        };
        db.nodes[i].first = db.nodes.len() as u32;
        db.nodes[i].end = db.nodes[i].first;
        for item in entries {
            steps += 1;
            if !shallow && steps % 128 == 1 {
                db.accumulate(i, batch_bytes, batch_files, false);
                (batch_bytes, batch_files) = (0, 0);
                db.nodes[i].end = db.nodes.len() as u32;
                #[cfg(test)]
                if let Some(hook) = c.on_batch {
                    hook(c, &path, steps)
                }
                c.check(&mut db)?;
                if db.nodes[i].ignored {
                    break;
                }
                let mode = c.mode.load(Ordering::Relaxed);
                if background != (mode != 2) {
                    unsafe {
                        let _ = SetThreadPriority(
                            GetCurrentThread(),
                            if background {
                                THREAD_MODE_BACKGROUND_END
                            } else {
                                THREAD_MODE_BACKGROUND_BEGIN
                            },
                        );
                    }
                    background = mode != 2;
                }
                if mode != 2
                    && slice.elapsed() >= Duration::from_millis(if mode == 0 { 4 } else { 22 })
                {
                    thread::sleep(Duration::from_millis(if mode == 0 { 14 } else { 2 }));
                    slice = Instant::now();
                }
                if report.elapsed().as_millis() >= 200 {
                    c.publish(&db);
                    *c.progress.lock().unwrap() = Progress {
                        count: db.nodes.len() - 1 - db.omitted,
                        bytes: db.nodes[0].size,
                        skipped: db.skipped,
                        elapsed: start.elapsed().as_secs(),
                        folder: path.display().to_string(),
                    };
                    report = Instant::now();
                }
            }
            let Ok(e) = item else {
                db.skip(i);
                continue;
            };
            let Ok(m) = e.metadata() else {
                db.skip(i);
                continue;
            };
            if m.file_attributes() & 1024 != 0 {
                db.skip(i);
                continue;
            }
            let Ok(name) = e.file_name().into_string() else {
                db.skip(i);
                continue;
            };
            if name.ends_with([' ', '.']) {
                db.skip(i);
                continue;
            }
            // Match only verified direct entries. Always enumerate subdirectories:
            // editing a file in place need not change any ancestor's timestamp.
            if let Some(old) = previous.as_mut().and_then(|rows| rows.matching(&name)) {
                if !m.is_dir()
                    && !old.dir
                    && old.size == m.len()
                    && old.modified == stamp(&m)
                    && old.attrs == m.file_attributes()
                    && !name
                        .as_bytes()
                        .last_chunk::<3>()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(b".db"))
                    && (!protected || old.safety == Protected)
                {
                    batch_bytes += old.size;
                    batch_files += 1;
                    let reused = Node {
                        name: std::mem::take(&mut old.name),
                        parent: id,
                        ..*old
                    };
                    db.nodes.push(reused);
                    continue;
                }
            }
            let safety = if protected || (id == 0 && m.is_dir() && system(&path.join(&name))) {
                Protected
            } else {
                classify(
                    &path.join(&name),
                    m.is_dir(),
                    m.file_attributes(),
                    stamp(&m),
                    false,
                )
            };
            if m.is_dir() {
                if !shallow {
                    stack.push((db.nodes.len() as u32, false))
                }
            } else {
                batch_bytes += m.len();
                batch_files += 1;
            }
            db.nodes.push(Node::new(name.into(), id, &m, safety));
        }
        db.nodes[i].end = db.nodes.len() as u32;
        db.accumulate(i, batch_bytes, batch_files, false);
        if !shallow && report.elapsed().as_millis() >= 200 {
            c.publish(&db);
            *c.progress.lock().unwrap() = Progress {
                count: db.nodes.len() - 1 - db.omitted,
                bytes: db.nodes[0].size,
                skipped: db.skipped,
                elapsed: start.elapsed().as_secs(),
                folder: path.display().to_string(),
            };
            report = Instant::now();
        }
    }
    c.check(&mut db)?;
    if !shallow {
        // Close admission before draining the final accepted batch.
        c.close();
        c.apply(&mut db);
        c.publish(&db);
    }
    Ok(db)
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub parent: u32,
    pub view: String,
    pub term: String,
    pub safety: String,
    pub min: u64,
    pub order: String,
    pub desc: bool,
    pub hidden: bool,
}

impl Index {
    pub fn filter(&self, q: &Query) -> Vec<u32> {
        let term = q.term.trim().to_lowercase();
        let terms: Vec<&str> = term.split_whitespace().collect();
        let range = if q.view == "explore" && term.is_empty() {
            self.children(q.parent)
        } else {
            1..self.nodes.len() as u32
        };
        let mut ids: Vec<u32> = range
            .filter(|&i| {
                let n = &self.nodes[i as usize];
                if n.removed
                    || (n.ignored
                        && (q.view != "explore"
                            || !term.is_empty()
                            || self.nodes[n.parent as usize].ignored))
                    || n.size < q.min
                    || (!q.hidden && n.attrs & 2 != 0)
                    || (q.view == "large" && n.dir)
                    || (q.view == "clean" && !matches!(n.safety, Safe | Conditional))
                    || (!q.safety.is_empty() && format!("{:?}", n.safety) != q.safety)
                {
                    return false;
                }
                if terms.is_empty() {
                    return true;
                }
                let name = n.name.to_lowercase();
                terms.iter().all(|&s| {
                    if let Some(ext) = s.strip_prefix("ext:").or_else(|| s.strip_prefix("*.")) {
                        return !n.dir
                            && name
                                .rsplit_once('.')
                                .is_some_and(|(_, x)| ext.split(',').any(|e| e == x));
                    }
                    if let Some(path) = s.strip_prefix("path:") {
                        return self.path(i).to_string_lossy().to_lowercase().contains(path);
                    }
                    name.contains(s.trim_matches('*'))
                })
            })
            .collect();
        let cmp = |a: &u32, b: &u32| {
            let (x, y) = (&self.nodes[*a as usize], &self.nodes[*b as usize]);
            let ord = match q.order.as_str() {
                "name" => x.name.cmp(&y.name),
                "modified" => x.modified.cmp(&y.modified),
                "files" => x.files.cmp(&y.files),
                _ => x.size.cmp(&y.size),
            };
            (if q.desc { ord.reverse() } else { ord }).then(a.cmp(b))
        };
        ids.sort_unstable_by(cmp);
        ids
    }
}
