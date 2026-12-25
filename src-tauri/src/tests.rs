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
    remove(std::slice::from_ref(&path), true).unwrap();
    assert!(!path.exists());
    assert!(fixture.0.join("sub/Video.MP4").is_file());
}
#[test]
#[ignore]
fn benchmark_million_entries() {
    let f = Fixture::new();
    let mut db = indexed(&f.0);
    let meta = fs::metadata(f.0.join("sample.bin")).unwrap();
    db.nodes.truncate(1);
    db.nodes[0].first = 1;
    db.nodes[0].end = 1_000_001;
    db.nodes[0].files = 1_000_000;
    db.nodes[0].size = 0;
    for i in 0..1_000_000u64 {
        let mut n = Node::new(
            format!("example-file-{i:07}.bin").into(),
            0,
            &meta,
            Safety::Unknown,
        );
        n.size = (i * 123457) % 1_000_000;
        db.nodes[0].size += n.size;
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
    let tmp = Fixture::new();
    let mut store = Store::open(&tmp.0).unwrap();
    let t = Instant::now();
    store.save(&f.0, &db, 123, &Report::default()).unwrap();
    println!("1M snapshot write {:?}", t.elapsed());
    let t = Instant::now();
    let saved = store.load(&f.0, false).unwrap();
    assert_eq!(saved.index.nodes.len(), db.nodes.len());
    println!("1M snapshot load {:?}", t.elapsed());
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
    let totals = session.deleted([(id, None)]);
    assert_eq!((totals.bytes, totals.files, totals.folders), (45, 1, 0));
    assert!(!session.index.nodes[0].partial);
    assert_eq!(session.generation, 42);
    assert!(session.cache.is_none());
    assert_eq!(session.index.filter(&query), vec![kept]);
    assert!(session.index.locate(&sub).is_none());
    assert!(session.index.locate(&nested).is_none());
    assert_eq!(session.deleted([(id, None)]).bytes, 45);
}
#[test]
fn delete_child_then_parent_updates_all_counts() {
    let f = Fixture::new();
    let sub = f.0.join("sub");
    let mut index = indexed(&f.0);
    let parent = index.locate(&sub).unwrap();
    let child = index.children(parent).next().unwrap();
    fs::remove_file(sub.join("Video.MP4")).unwrap();
    index.deleted(child, Some(stamp(&fs::metadata(&sub).unwrap())));
    assert_eq!(index.nodes[parent as usize].files, 0);
    verify(&sub, &index.nodes[parent as usize], true).unwrap();
    fs::remove_dir(&sub).unwrap();
    index.deleted(parent, None);
    assert_eq!(
        (index.omitted, index.nodes[0].files, index.nodes[0].size),
        (2, 1, 45)
    );
}

#[test]
fn native_photo_thumbnail() {
    let fixture = Fixture::new();
    let path = fixture.0.join("wide.png");
    let mut encoder = png::Encoder::new(fs::File::create(&path).unwrap(), 640, 360);
    encoder.set_color(png::ColorType::Rgb);
    let mut w = encoder.write_header().unwrap();
    w.write_image_data(&vec![128; 640 * 360 * 3]).unwrap();
    w.finish().unwrap();
    let bytes = thumbnails::render(&path).expect("Windows PNG preview");
    assert!(bytes.starts_with(b"\x89PNG"));
    let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    assert!(width <= 320 && width > height);
}
#[test]
fn native_video_thumbnail_when_available() {
    if std::env::var_os("SPYDRIVE_TEST_VIDEO").is_none() {
        return;
    }
    let fixture = Fixture::new();
    let path = fixture.0.join("movie.mp4");
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=10",
            "-t",
            "3",
            "-c:v",
            "libx264",
            "-threads",
            "2",
        ])
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(thumbnails::render(&path)
        .expect("Windows MP4 preview")
        .starts_with(b"\x89PNG"));
}

#[test]
fn snapshot_roundtrip_update_and_remove() {
    let fixture = Fixture::new();
    let tmp = Fixture::new();
    let root = &fixture.0;
    let original = indexed(root);
    let mut store = Store::open(&tmp.0).unwrap();
    store
        .save(root, &original, 777, &Report::default())
        .unwrap();
    drop(store);
    let snap = snapshots::restore(&tmp.0, root).unwrap();
    assert_eq!(snap.time, 777);
    assert_eq!(snap.index.nodes[0].size, 1093);
    let mut old = Baseline::new(snap);
    fs::write(root.join("sub/Video.MP4"), [0; 3000]).unwrap();
    let next = walk(root, &Control::default(), false, Some(&mut old)).unwrap();
    assert_eq!(next.nodes[0].size, 3045);
    let report = old.compare(&next);
    assert_eq!(report.compared_at, 777);
    assert_eq!(report.reused, 1);
    assert_eq!(report.changes.len(), 1);
    let growth = &report.changes[0];
    assert_eq!(growth.path, root.join("sub"));
    assert_eq!((growth.before, growth.after), (1048, 3000));
    let mut store = Store::open(&tmp.0).unwrap();
    store.save(root, &next, 999, &report).unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    assert_eq!(
        store.load(root, false).unwrap().report.changes[0].after,
        3000
    );
    store
        .record_removals(&[root.join("sub/Video.MP4")])
        .unwrap();
    assert_eq!(store.list().unwrap().len(), 1);
    let restored = store.load(root, false).unwrap();
    assert_eq!(restored.index.nodes[0].size, 45);
    assert_eq!(restored.index.nodes[0].files, 1);
    assert_eq!(store.load(root, true).unwrap().index.nodes[0].size, 3045);
    store.save(root, &next, 1001, &report).unwrap();
    assert_eq!(store.load(root, false).unwrap().index.nodes[0].size, 3045);
    store.clear().unwrap();
    assert!(store.load(root, true).is_none());
}
#[test]
fn snapshot_eviction_and_exclusions() {
    let tmp = Fixture::new();
    let mut store = Store::open(&tmp.0).unwrap();
    let roots: Vec<_> = (0..5).map(|_| Fixture::new()).collect();
    for (time, f) in roots.iter().enumerate() {
        store
            .save(&f.0, &indexed(&f.0), time as u64, &Report::default())
            .unwrap();
    }
    assert_eq!(store.list().unwrap().len(), 4);
    assert!(store.load(&roots[0].0, false).is_none());
    let root = &roots[4].0;
    let mut partial = indexed(root);
    partial.ignored.insert(root.join("sub"));
    assert!(store.save(root, &partial, 10, &Report::default()).is_none());
    let before = store.load(root, false).unwrap();
    assert_eq!(before.time, 4);
    let old = Baseline::new(before);
    fs::rename(root.join("sub"), root.join("renamed")).unwrap();
    let report = old.compare(&indexed(root));
    assert_eq!(report.changes.len(), 2);
    assert!(report
        .changes
        .iter()
        .any(|c| !c.exists && c.before == 1048 && c.after == 0));
    assert!(report
        .changes
        .iter()
        .any(|c| c.exists && c.after == 1048 && c.before == 0));
}

#[test]
fn refresh_with_new_file_reuses_unchanged_neighbors() {
    let f = Fixture::new();
    let original = snapshots::Snapshot {
        index: indexed(&f.0),
        time: 1,
        report: Report::default(),
    };
    fs::write(f.0.join("a-new.bin"), [1; 256]).unwrap();
    let mut old = Baseline::new(original);
    let next = walk(&f.0, &Control::default(), false, Some(&mut old)).unwrap();
    assert_eq!(next.nodes[0].size, 1349);
    let report = old.compare(&next);
    assert_eq!(report.reused, 2);
    assert_eq!(report.changes.len(), 1);
    assert_eq!(report.changes[0].after, 301);
}

fn batch_app(root: &Path) -> App {
    let app = App::default();
    *app.data.lock().unwrap() = Some(Session {
        generation: 3,
        index: indexed(root),
        cache: None,
    });
    app
}
fn selections(app: &App) -> Vec<Selection> {
    let guard = app.data.lock().unwrap();
    let db = &guard.as_ref().unwrap().index;
    (1..db.nodes.len() as u32)
        .map(|id| Selection {
            id,
            expected: db.path(id),
        })
        .collect()
}
#[test]
fn mixed_batch_deduplicates_and_allows_readers() {
    let f = Fixture::new();
    fs::write(f.0.join("other.bin"), [3; 10]).unwrap();
    fs::create_dir(f.0.join("another")).unwrap();
    let app = batch_app(&f.0);
    let mut items = selections(&app);
    items.push(Selection {
        id: items[0].id,
        expected: items[0].expected.clone(),
    });
    let result = delete_batch(
        &app,
        3,
        items,
        true,
        |targets| {
            assert_eq!(targets.len(), 4);
            assert!(app.data.try_lock().is_ok());
            true
        },
        |paths, permanent| {
            assert!(app.action.try_lock().is_err());
            thread::scope(|scope| {
                scope
                    .spawn(|| {
                        let guard = app.data.try_lock().expect("browser must remain available");
                        let db = &guard.as_ref().unwrap().index;
                        assert_eq!(
                            db.locate(&f.0.join("sub"))
                                .map(|id| db.nodes[id as usize].files),
                            Some(1)
                        );
                    })
                    .join()
                    .unwrap();
            });
            remove(paths, permanent)
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.removed.len(), 4);
    assert!(result.failed.is_empty());
    assert_eq!(
        (
            result.totals.bytes,
            result.totals.files,
            result.totals.folders
        ),
        (0, 0, 0)
    );
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
}

#[test]
fn partial_failure_updates_only_confirmed_removals() {
    let f = Fixture::new();
    let app = batch_app(&f.0);
    let result = delete_batch(
        &app,
        3,
        selections(&app),
        false,
        |_| true,
        |_, permanent| {
            assert!(!permanent);
            fs::remove_file(f.0.join("sample.bin")).unwrap();
            Err("cancelled".into())
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.removed, vec![f.0.join("sample.bin")]);
    assert_eq!(result.failed, vec![f.0.join("sub")]);
    assert_eq!(
        (
            result.totals.bytes,
            result.totals.files,
            result.totals.folders
        ),
        (1048, 1, 1)
    );
}

#[test]
fn invalid_or_cancelled_batch_never_executes() {
    let f = Fixture::new();
    let app = batch_app(&f.0);
    assert!(delete_batch(
        &app,
        3,
        selections(&app),
        true,
        |_| false,
        |_, _| unreachable!()
    )
    .unwrap()
    .is_none());
    assert!(plan_delete(&app, 2, selections(&app)).is_err());
    let mut invalid = selections(&app);
    invalid[0].expected = f.0.join("wrong");
    assert!(plan_delete(&app, 3, invalid).is_err());
    app.restored.store(3, Ordering::SeqCst);
    assert!(plan_delete(&app, 3, selections(&app)).is_err());
    app.restored.store(0, Ordering::SeqCst);
    assert!(delete_batch(
        &app,
        3,
        selections(&app),
        true,
        |_| {
            fs::write(f.0.join("sample.bin"), [0; 100]).unwrap();
            true
        },
        |_, _| unreachable!()
    )
    .is_err());
    assert!(f.0.join("sub/Video.MP4").exists());
    fs::write(f.0.join("protected.sys"), [0; 3]).unwrap();
    let app = batch_app(&f.0);
    assert!(plan_delete(&app, 3, selections(&app)).is_err());
}
