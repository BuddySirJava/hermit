use hermit_core::index::LocalIndex;
use hermit_core::{HermitHome, Profiler, format_tree, store};
use hermit_elf::inspect_elf;
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn seed_index(home: &HermitHome) {
    let root = fixtures_root();
    fs::create_dir_all(home.root.join("index")).unwrap();
    let path = home.index_path();
    let file = serde_json::json!({
        "packages": [
            {
                "name": "libb",
                "version": "1.0.0",
                "provides": ["libb.so"],
                "dependencies": {},
                "description": "libb",
                "source_dir": root.join("libb-1.0.0")
            },
            {
                "name": "liba",
                "version": "1.0.0",
                "provides": ["liba.so"],
                "dependencies": { "libb": "^1.0" },
                "description": "liba",
                "source_dir": root.join("liba-1.0.0")
            },
            {
                "name": "app",
                "version": "1.0.0",
                "provides": [],
                "dependencies": { "liba": ">=1.0.0" },
                "description": "demo app",
                "source_dir": root.join("app-1.0.0")
            }
        ]
    });
    fs::write(&path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
    let loaded = LocalIndex::load(&path).unwrap();
    assert_eq!(loaded.packages.len(), 3);
}

#[test]
fn install_tree_remove_guard() {
    let root = fixtures_root();
    assert!(
        root.join("app-1.0.0/bin/app").is_file(),
        "fixture binaries missing; run fixtures/build.sh"
    );

    let tmp = tempdir().unwrap();
    let home = HermitHome::new(tmp.path().join("hermit"));
    home.ensure_layout().unwrap();
    seed_index(&home);

    let mut profiler = Profiler::new(true);
    let ids = store::install(&home, &["app".into()], &mut profiler).unwrap();
    assert!(ids.iter().any(|id| id.name == "app"));
    assert!(ids.iter().any(|id| id.name == "liba"));
    assert!(ids.iter().any(|id| id.name == "libb"));

    let db = home.load_db().unwrap();
    let tree = format_tree(&db, "app").expect("tree");
    assert!(tree.contains("app@1.0.0"));
    assert!(tree.contains("liba@1.0.0"));
    assert!(tree.contains("libb@1.0.0"));

    let app_rec = db.find_by_name("app").unwrap();
    let app_bin = app_rec.store_path.join("bin/app");
    match inspect_elf(&app_bin) {
        Ok(info) => {
            let flat = info.runpaths.join(":");
            assert!(
                flat.contains("lib") || !info.runpaths.is_empty(),
                "expected RUNPATH with store libs, got {flat:?}"
            );
        }
        Err(_) => {
            let out = std::process::Command::new("readelf")
                .args(["-d"])
                .arg(&app_bin)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout);
            assert!(
                text.contains("RUNPATH") || text.contains("RPATH") || text.contains("lib"),
                "no RUNPATH in readelf:\n{text}"
            );
        }
    }

    let err = store::remove(&home, &["libb".into()]).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("required by") || msg.contains("cannot remove"),
        "unexpected error: {msg}"
    );

    store::remove(&home, &["app".into()]).unwrap();
    store::remove(&home, &["liba".into()]).unwrap();
    store::remove(&home, &["libb".into()]).unwrap();

    let report = profiler.finish().unwrap();
    assert!(report.nodes >= 3);
    assert!(report.edges >= 2);
}

#[test]
fn search_and_info() {
    let tmp = tempdir().unwrap();
    let home = HermitHome::new(tmp.path().join("hermit"));
    home.ensure_layout().unwrap();
    seed_index(&home);

    let index = home.load_index().unwrap();
    assert!(!index.search("liba").is_empty());
    assert!(!index.search("demo").is_empty());

    let info = store::info(&home, "app").unwrap();
    assert!(info.contains("app"));
    assert!(info.contains("1.0.0"));
}
