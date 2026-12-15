use super::*;
use std::sync::atomic::AtomicUsize;
static COUNT: AtomicUsize = AtomicUsize::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "spy-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/Video.MP4"), [1; 1048]).unwrap();
        fs::write(root.join("sample.bin"), [2; 45]).unwrap();
        Self(root)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn indexed(path: &Path) -> Index {
    let c = Control::default();
    c.mode.store(2, Ordering::Relaxed);
    scan(path, &c).unwrap()
}
#[test]
fn nested_and_search() {
    let fixture = Fixture::new();
    let db = indexed(&fixture.0);
    assert_eq!(db.nodes[0].size, 1093);
    assert_eq!(db.nodes[0].files, 2);
    let mut q = Query {
        parent: 0,
        view: "explore".into(),
        term: "".into(),
        safety: "".into(),
        min: 0,
        order: "size".into(),
        desc: true,
        hidden: true,
    };
    let ids = db.filter(&q);
    assert_eq!(ids.len(), 2);
    assert!(db.nodes[ids[0] as usize].dir);
    q.view = "large".into();
    q.min = 500;
    let found = db.filter(&q);
    assert_eq!(found.len(), 1);
    assert_eq!(db.path(found[0]), fixture.0.join("sub/Video.MP4"));
    q.term = "ext:mp4 path:sub".into();
    assert_eq!(db.filter(&q), found);
    q.safety = "Unknown".into();
    assert!(db.filter(&q).is_empty());
}
#[test]
fn cancel() {
    let fixture = Fixture::new();
    let c = Control::default();
    c.state.store(2, Ordering::Relaxed);
    assert!(scan(&fixture.0, &c).is_err());
}
#[test]
fn badges() {
    assert!(system(Path::new(r"C:\Windows\System32")));
    assert_eq!(
        classify(Path::new(r"D:\stuff\cache"), true, 0, 0, false),
        Safety::Unknown
    );
    assert_eq!(
        classify(Path::new(r"D:\pagefile.sys"), false, 0, 0, false),
        Safety::Protected
    );
    let f = Fixture::new();
    let p = f.0.join("target");
    assert_eq!(classify(&p, true, 0, 0, false), Safety::Unknown);
    fs::write(f.0.join("Cargo.toml"), []).unwrap();
    assert_eq!(classify(&p, true, 0, 0, false), Safety::Conditional);
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join(r"Microsoft\Windows\Explorer\thumbcache_32.db");
    assert_eq!(classify(&p, false, 0, 1, false), Safety::Safe);
    assert_ne!(classify(&p, false, 0, now(), false), Safety::Safe);
}
#[test]
fn stale_and_protected() {
    let f = Fixture::new();
    let p = f.0.join("sample.bin");
    let mut db = indexed(&f.0);
    let n = db
        .nodes
        .iter_mut()
        .find(|n| n.name.as_ref() == "sample.bin")
        .unwrap();
    verify(&p, n, true).unwrap();
    n.safety = Safety::Protected;
    assert!(verify(&p, n, true).is_err());
    n.safety = Safety::Unknown;
    fs::write(&p, [9; 100]).unwrap();
    assert!(verify(&p, n, true).is_err());
}
#[test]
#[ignore]
fn benchmark_project_dependencies() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("node_modules");
    let c = Control::default();
    c.mode.store(1, Ordering::Relaxed);
    let t = Instant::now();
    let db = scan(&root, &c).unwrap();
    println!(
        "{} nodes / {:?} / {} bytes per Node",
        db.nodes.len(),
        t.elapsed(),
        std::mem::size_of::<Node>()
    );
    let t = Instant::now();
    let ids = db.filter(&Query {
        parent: 0,
        view: "large".into(),
        term: "ext:js".into(),
        safety: "".into(),
        min: 0,
        order: "size".into(),
        desc: true,
        hidden: true,
    });
    println!("{} results in {:?}", ids.len(), t.elapsed())
}

#[test]
fn permanent_delete_temporary_fixture_only() {
    let fixture = Fixture::new();
    let path = fixture.0.join("sample.bin");
    let db = indexed(&fixture.0);
    let n = db
        .nodes
        .iter()
        .find(|n| n.name.as_ref() == "sample.bin")
        .unwrap();
    verify(&path, n, true).unwrap();
    remove(&path, true).unwrap();
    assert!(!path.exists());
    assert!(fixture.0.join("sub/Video.MP4").is_file());
}
#[test]
#[ignore]
fn benchmark_million_entries() {
    let f = Fixture::new();
    let mut db = indexed(&f.0);
    let meta = fs::metadata(f.0.join("sample.bin")).unwrap();
    for i in 0..1_000_000u64 {
        let mut n = Node::new(
            format!("example-file-{i:07}.bin").into(),
            0,
            &meta,
            Safety::Unknown,
        );
        n.size = (i * 123457) % 1_000_000;
        db.nodes.push(n);
    }
    let mut query = Query {
        parent: 0,
        view: "large".into(),
        term: "".into(),
        safety: "".into(),
        min: 0,
        order: "size".into(),
        desc: true,
        hidden: true,
    };
    let t = Instant::now();
    let ids = db.filter(&query);
    println!("1M sort by size {:?}", t.elapsed());
    assert!(ids
        .windows(2)
        .all(|w| db.nodes[w[0] as usize].size >= db.nodes[w[1] as usize].size));
    query.term = "example-file-0001".into();
    let t = Instant::now();
    let ids = db.filter(&query);
    println!("1M name search + sort {:?}", t.elapsed());
    assert_eq!(ids.len(), 1000);
}

#[test]
fn live_listing_shows_pending_partial_and_finished() {
    let f = Fixture::new();
    let mut preview = Preview::open(&f.0).unwrap();
    let mut db = indexed(&f.0);
    let sub = db.locate(&f.0.join("sub")).unwrap();
    let visible = preview.index.locate(&f.0.join("sub")).unwrap() as usize;
    assert!(!preview.index.nodes[visible].started);
    assert_eq!(preview.index.nodes.len(), 3);
    db.nodes[sub as usize].size = 500;
    db.nodes[sub as usize].done = false;
    preview.sync(&db);
    assert_eq!(preview.index.nodes[visible].size, 500);
    assert!(preview.index.nodes[visible].started && !preview.index.nodes[visible].done);
    db.nodes[sub as usize].done = true;
    db.nodes[sub as usize].size = 1048;
    preview.sync(&db);
    assert_eq!(preview.index.nodes[visible].size, 1048);
    assert!(preview.index.nodes[visible].done);
    let other = Fixture::new();
    let mut independent = Preview::open(&other.0).unwrap();
    independent.sync(&db);
    assert!(!independent
        .index
        .nodes
        .iter()
        .any(|n| n.dir && n.name.as_ref() == "sub" && n.started));
}
#[test]
fn live_ancestor_totals_across_batches() {
    let f = Fixture::new();
    fs::create_dir(f.0.join("sub/deep")).unwrap();
    for i in 0..300 {
        fs::write(f.0.join(format!("sub/deep/{i}.dat")), [0; 5]).unwrap()
    }
    let c = Control::default();
    *c.preview.lock().unwrap() = Some(Preview::open(&f.0).unwrap());
    let db = scan(&f.0, &c).unwrap();
    assert_eq!((db.nodes[0].size, db.nodes[0].files), (2593, 302));
    let guard = c.preview.lock().unwrap();
    let idx = &guard.as_ref().unwrap().index;
    let sub = &idx.nodes[idx.locate(&f.0.join("sub")).unwrap() as usize];
    assert_eq!((sub.size, sub.files, sub.done), (2548, 301, true));
}

#[test]
fn ignore_multiple_before_visit_and_reset() {
    let f = Fixture::new();
    let one = f.0.join("sub");
    let two = f.0.join("other");
    fs::create_dir(&two).unwrap();
    fs::write(two.join("skip.txt"), [1; 500]).unwrap();
    fs::create_dir(f.0.join("sub2")).unwrap();
    fs::write(f.0.join("sub2/keep.txt"), [1; 30]).unwrap();
    let c = Control::default();
    c.begin("first".into(), f.0.clone());
    assert!(c.ignore("first", vec![f.0.clone()]).is_err());
    assert!(c.ignore("first", vec![f.0.join("../other")]).is_err());
    assert!(c
        .ignore("first", vec![f.0.parent().unwrap().join("outside")])
        .is_err());
    c.ignore("first", vec![one.clone(), two.clone()]).unwrap();
    let db = scan(&f.0, &c).unwrap();
    assert_eq!(
        (db.nodes[0].size, db.nodes[0].files, db.omitted),
        (75, 2, 2)
    );
    assert!(db.nodes[0].partial);
    assert!(db
        .nodes
        .iter()
        .all(|n| n.name.as_ref() != "skip.txt" && n.name.as_ref() != "Video.MP4"));
    assert!(c.ignore("first", vec![one.clone()]).is_err());
    c.begin("second".into(), f.0.clone());
    assert!(c.ignore("first", vec![one]).is_err());
    let db = scan(&f.0, &c).unwrap();
    assert_eq!(
        (db.nodes[0].size, db.nodes[0].files, db.omitted),
        (1623, 4, 0)
    );
}
#[test]
fn ignore_active_parent_rolls_back_once() {
    let f = Fixture::new();
    let sub = f.0.join("sub");
    let deep = sub.join("deep");
    fs::create_dir(&deep).unwrap();
    fs::write(deep.join("victim.bin"), [1; 300]).unwrap();
    let mut db = indexed(&f.0);
    let active = db.locate(&deep).unwrap() as usize;
    db.nodes[active].done = false;
    let c = Control::default();
    c.begin("a".into(), f.0.clone());
    c.ignore("a", vec![deep.clone()]).unwrap();
    c.apply(&mut db);
    assert_eq!(db.nodes[0].size, 1093);
    c.ignore("a", vec![sub.clone(), deep, sub.clone()]).unwrap();
    c.apply(&mut db);
    assert_eq!(
        (db.nodes[0].size, db.nodes[0].files, db.omitted),
        (45, 1, 4)
    );
    assert_eq!(db.ignored.len(), 1);
    assert!(db.nodes[active].ignored);
    let q = Query {
        parent: 0,
        view: "large".into(),
        term: "".into(),
        safety: "".into(),
        min: 0,
        order: "size".into(),
        desc: true,
        hidden: true,
    };
    assert_eq!(db.filter(&q).len(), 1);
    assert_eq!(c.progress.lock().unwrap().bytes, 45);
    assert!(sub.join("Video.MP4").is_file());
}
#[test]
fn ignore_while_paused_and_resume() {
    let f = Fixture::new();
    let c = Control::default();
    c.begin("pause".into(), f.0.clone());
    c.state.store(1, Ordering::Relaxed);
    thread::scope(|scope| {
        let worker = scope.spawn(|| scan(&f.0, &c).unwrap());
        c.ignore("pause", vec![f.0.join("sub")]).unwrap();
        c.state.store(0, Ordering::Relaxed);
        let db = worker.join().unwrap();
        assert_eq!((db.nodes[0].size, db.nodes[0].files), (45, 1));
    });
}

#[test]
fn stop_mid_directory_and_continue_without_reading_the_rest() {
    let f = Fixture::new();
    let sub = f.0.join("sub");
    for i in 0..300 {
        fs::write(sub.join(format!("{i}.bin")), [1; 5]).unwrap()
    }
    let mut c = Control::default();
    c.begin("live".into(), f.0.clone());
    c.on_batch = Some(|control, path, step| {
        if step == 129 && path.ends_with("sub") {
            control.ignore("live", vec![path.to_owned()]).unwrap()
        }
    });
    let db = scan(&f.0, &c).unwrap();
    let id = db.locate(&sub).unwrap();
    assert!(db.nodes[id as usize].ignored);
    assert!((1..150).contains(&db.children(id).len()));
    assert_eq!((db.nodes[0].size, db.nodes[0].files), (45, 1));
    assert_eq!(db.nodes.len() - 1 - db.omitted, 1);
    assert_eq!(fs::read_dir(&sub).unwrap().count(), 301);
}

#[test]
fn deleted_subtree_keeps_session_and_unrelated_ids() {
    let f = Fixture::new();
    let sub = f.0.join("sub");
    let nested = sub.join("nested");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("inner.txt"), [1; 8]).unwrap();
    let index = indexed(&f.0);
    let id = index.locate(&sub).unwrap();
    let query = Query {
        parent: 0,
        view: "large".into(),
        term: "".into(),
        safety: "".into(),
        min: 0,
        order: "size".into(),
        desc: true,
        hidden: true,
    };
    let ids = index.filter(&query);
    let kept = ids[1];
    assert_eq!(index.path(kept), f.0.join("sample.bin"));
    let mut session = Session {
        generation: 42,
        index,
        cache: Some((query.clone(), ids)),
    };
    fs::remove_dir_all(&sub).unwrap();
    let totals = session.deleted(id);
    assert_eq!((totals.bytes, totals.files, totals.folders), (45, 1, 0));
    assert!(!session.index.nodes[0].partial);
    assert_eq!(session.generation, 42);
    assert!(session.cache.is_none());
    assert_eq!(session.index.filter(&query), vec![kept]);
    assert!(session.index.locate(&sub).is_none());
    assert!(session.index.locate(&nested).is_none());
    assert_eq!(session.deleted(id).bytes, 45);
}
#[test]
fn delete_child_then_parent_updates_all_counts() {
    let f = Fixture::new();
    let sub = f.0.join("sub");
    let mut index = indexed(&f.0);
    let parent = index.locate(&sub).unwrap();
    let child = index.children(parent).next().unwrap();
    fs::remove_file(sub.join("Video.MP4")).unwrap();
    index.deleted(child);
    assert_eq!(index.nodes[parent as usize].files, 0);
    verify(&sub, &index.nodes[parent as usize], true).unwrap();
    fs::remove_dir(&sub).unwrap();
    index.deleted(parent);
    assert_eq!(
        (index.omitted, index.nodes[0].files, index.nodes[0].size),
        (2, 1, 45)
    );
}
