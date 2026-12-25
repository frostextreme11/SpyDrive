use crate::{index::*, Result};
use bincode::Options;
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
};
use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};

const LIMIT: usize = 128 * 1024 * 1024;
const MAX_NODES: usize = 3_000_000;
const UNAVAILABLE: &str = "Indeks tidak tersedia. Pindai lokasi ini lagi.";

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub compared_at: u64,
    pub previous_bytes: u64,
    pub incomplete: bool,
    pub reused: usize,
    pub changes: Vec<Change>,
}

#[derive(Serialize, Deserialize)]
pub struct Change {
    pub path: PathBuf,
    pub before: u64,
    pub after: u64,
    pub exists: bool,
}

#[derive(Serialize)]
pub struct Saved {
    root: String,
    time: u64,
    bytes: u64,
}

pub struct Snapshot {
    pub index: Index,
    pub time: u64,
    pub report: Report,
}

// A drive letter can be reassigned to another disk between launches.
fn identity(root: &Path) -> Option<String> {
    let file = File::options()
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(root)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info).ok()?;
    }
    Some(format!(
        "{}-{}-{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}

pub struct Store(Connection);
impl Store {
    pub fn open(dir: &Path) -> Option<Self> {
        fs::create_dir_all(dir).ok()?;
        let db = Connection::open(dir.join("scans-v1.sqlite")).ok()?;
        db.execute_batch(
            "PRAGMA auto_vacuum = FULL;
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS scans (
            root TEXT PRIMARY KEY COLLATE NOCASE, volume TEXT NOT NULL,
            time INTEGER NOT NULL, data BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS removals (
            root TEXT COLLATE NOCASE REFERENCES scans(root) ON DELETE CASCADE,
            path TEXT NOT NULL, PRIMARY KEY(root,path));",
        )
        .ok()?;
        Some(Self(db))
    }
    pub fn list(&self) -> rusqlite::Result<Vec<Saved>> {
        let mut stmt = self
            .0
            .prepare("SELECT root,time,length(data) FROM scans ORDER BY time DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Saved {
                root: r.get(0)?,
                time: r.get(1)?,
                bytes: r.get(2)?,
            })
        })?;
        rows.collect()
    }
    pub fn clear(&self) -> rusqlite::Result<usize> {
        self.0.execute("DELETE FROM scans", [])
    }
    // Keep the original baseline for Growth. Apply small removal records only
    // when browsing, avoiding a multi-megabyte snapshot rewrite per deletion.
    pub fn record_removals(&self, paths: &[PathBuf]) -> rusqlite::Result<()> {
        let tx = self.0.unchecked_transaction()?;
        for saved in self.list()? {
            for path in paths {
                let root = Path::new(&saved.root);
                if root
                    .ancestors()
                    .any(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
                {
                    tx.execute("DELETE FROM scans WHERE root=?", [&saved.root])?;
                    break;
                } else if let Some(parent) = path
                    .ancestors()
                    .find(|p| p.as_os_str().eq_ignore_ascii_case(&saved.root))
                {
                    if let Ok(suffix) = path.strip_prefix(parent) {
                        tx.execute(
                            "INSERT OR IGNORE INTO removals(root,path) VALUES(?,?)",
                            params![saved.root, suffix.to_string_lossy()],
                        )?;
                    }
                }
            }
        }
        tx.commit()
    }
    pub fn load(&self, root: &Path, for_update: bool) -> Option<Snapshot> {
        let (time, data): (u64, Vec<u8>) = self
            .0
            .query_row(
                "SELECT time,data FROM scans WHERE root=? AND volume=? AND length(data)<=?",
                params![root.to_str()?, identity(root)?, LIMIT],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        let mut reader = BufReader::new(ZlibDecoder::new(data.as_slice()));
        let (nodes, skipped, report): (Vec<Node>, u64, Report) = bincode::DefaultOptions::new()
            .with_limit(512 * 1024 * 1024)
            .deserialize_from(&mut reader)
            .ok()?;
        if reader.read(&mut [0u8; 1]).ok()? != 0 {
            return None;
        }
        let first = nodes.first()?;
        if first.files as usize >= nodes.len() {
            return None;
        }
        if !first.dir || first.name.as_ref() != root.to_str()? || nodes.len() > MAX_NODES {
            return None;
        }
        for (i, n) in nodes.iter().enumerate() {
            if n.removed
                || n.ignored
                || n.first > n.end
                || n.end as usize > nodes.len()
                || (!n.dir && (n.first != n.end || n.files != 1))
                || (i != 0
                    && !nodes
                        .get(n.parent as usize)
                        .is_some_and(|p| (p.first..p.end).contains(&(i as u32))))
                || (i != 0
                    && (n.parent as usize >= i
                        || !nodes[n.parent as usize].dir
                        || n.name.is_empty()
                        || n.name.contains(['\\', '/', ':', '\0'])
                        || n.name.ends_with(['.', ' '])))
            {
                return None;
            }
            let (mut bytes, mut files) = (0u64, 0u32);
            for child in n.first..n.end {
                let item = &nodes[child as usize];
                bytes = bytes.checked_add(item.size)?;
                files = files.checked_add(item.files)?;
                if child as usize <= i || nodes[child as usize].parent as usize != i {
                    return None;
                }
            }
            if n.dir && (n.size != bytes || n.files != files) {
                return None;
            }
        }
        let mut index = Index {
            nodes,
            skipped,
            ignored: Default::default(),
            omitted: 0,
        };
        let mut report = report;
        if !for_update {
            let mut stmt = self
                .0
                .prepare("SELECT path FROM removals WHERE root=?")
                .ok()?;
            let removed = stmt
                .query_map([root.to_str()?], |r| r.get::<_, String>(0))
                .ok()?;
            for row in removed {
                let path = root.join(row.ok()?);
                if let Some(parent) = index.locate(path.parent()?) {
                    let name = path.file_name()?;
                    if let Some(id) = index.children(parent).find(|&i| {
                        name == std::ffi::OsStr::new(index.nodes[i as usize].name.as_ref())
                    }) {
                        index.detach(id, true);
                        report = Report::default();
                    }
                }
            }
        }
        Some(Snapshot {
            time,
            report,
            index,
        })
    }
    pub fn save(&mut self, root: &Path, index: &Index, time: u64, report: &Report) -> Option<()> {
        if !index.ignored.is_empty() || index.omitted != 0 || index.nodes.len() > MAX_NODES {
            return None;
        }
        let mut buf =
            BufWriter::with_capacity(65536, ZlibEncoder::new(Vec::new(), Compression::fast()));
        bincode::DefaultOptions::new()
            .serialize_into(&mut buf, &(&index.nodes, index.skipped, report))
            .ok()?;
        buf.flush().ok()?;
        let data = buf.into_inner().ok()?.finish().ok()?;
        if data.len() > LIMIT {
            return None;
        }
        let tx = self.0.transaction().ok()?;
        tx.execute(
            "INSERT OR REPLACE INTO scans(root,volume,time,data) VALUES(?,?,?,?)",
            params![root.to_str()?, identity(root)?, time, data],
        )
        .ok()?;
        tx.execute("DELETE FROM scans WHERE root IN (
            SELECT root FROM (SELECT root, row_number() OVER win AS pos, sum(length(data)) OVER win AS total
            FROM scans WINDOW win AS (ORDER BY time DESC, rowid DESC)) WHERE pos>4 OR total>?)",[LIMIT]).ok()?;
        tx.commit().ok()
    }
}

// Count files in their immediate folder only, so one large download doesn't
// appear in every ancestor. An inaccessible subtree can make comparisons partial.
fn folders(index: &Index) -> impl Iterator<Item = (PathBuf, (u32, u64))> + '_ {
    index
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.dir)
        .map(|(i, n)| {
            let sub: u64 = index
                .children(i as u32)
                .map(|k| &index.nodes[k as usize])
                .filter(|x| x.dir)
                .map(|x| x.size)
                .sum();
            (index.path(i as u32), (i as u32, n.size.saturating_sub(sub)))
        })
}

// NTFS often preserves listing order. Recover from small insertions and
// removals without a second hash table for every file on the drive.
pub struct Entries<'a> {
    rows: &'a mut [Node],
    cursor: usize,
}
impl Entries<'_> {
    pub fn matching(&mut self, name: &str) -> Option<&mut Node> {
        let next = self.rows[self.cursor..]
            .iter()
            .take(8)
            .position(|n| n.name.as_ref() == name)?;
        self.cursor += next + 1;
        self.rows.get_mut(self.cursor - 1)
    }
}

pub struct Baseline {
    old: Snapshot,
    folders: HashMap<PathBuf, (u32, u64)>,
}
impl Baseline {
    pub fn new(old: Snapshot) -> Self {
        Self {
            folders: folders(&old.index).collect(),
            old,
        }
    }
    pub fn entries(&mut self, path: &Path) -> Option<Entries<'_>> {
        let (id, _) = *self.folders.get(path)?;
        let range = self.old.index.children(id);
        Some(Entries {
            rows: &mut self.old.index.nodes[range.start as usize..range.end as usize],
            cursor: 0,
        })
    }
    pub fn compare(mut self, current: &Index) -> Report {
        let mut changes = Vec::new();
        for (path, (_, after)) in folders(current) {
            let before = self.folders.remove(&path).map_or(0, |(_, size)| size);
            if before != after {
                changes.push(Change {
                    path,
                    before,
                    after,
                    exists: true,
                });
            }
        }
        for (path, (_, before)) in self.folders {
            if before > 0 {
                changes.push(Change {
                    path,
                    before,
                    after: 0,
                    exists: false,
                });
            }
        }
        changes.sort_unstable_by_key(|c| std::cmp::Reverse(c.before.abs_diff(c.after)));
        let mut counts = [0, 0];
        changes.retain(|c| {
            let count = &mut counts[(c.after > c.before) as usize];
            *count += 1;
            *count <= 20
        });
        Report {
            compared_at: self.old.time,
            previous_bytes: self.old.index.nodes[0].size,
            incomplete: current.skipped > 0 || self.old.index.skipped > 0,
            reused: self
                .old
                .index
                .nodes
                .iter()
                .filter(|n| n.name.is_empty())
                .count(),
            changes,
        }
    }
}
pub fn restore(dir: &Path, root: &Path) -> Result<Snapshot> {
    valid(root)?;
    Store::open(dir)
        .and_then(|s| s.load(root, false))
        .ok_or_else(|| UNAVAILABLE.into())
}
