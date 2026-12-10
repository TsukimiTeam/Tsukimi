use std::{fs, path::Path};
use tsukimi_framework::ProjectRoot;

#[test]
fn chinese_project_atomic_write_checks_hash_and_does_not_create_files() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("月见 测试目录");
    let config = project.join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("设置.yaml"), "内容: 旧\n").unwrap();
    let root = ProjectRoot::open(&project).unwrap();
    assert_eq!(
        root.identity(),
        ProjectRoot::open(&project).unwrap().identity()
    );
    assert_eq!(root.list("", 1).unwrap()[0].name, "config");
    let initial = root.read("config/设置.yaml", 1024).unwrap();
    assert_eq!(initial.content, "内容: 旧\n");
    let replaced = root
        .atomic_write(
            "config/设置.yaml",
            &initial.sha256,
            "内容: 月见\n".as_bytes(),
        )
        .unwrap();
    assert_ne!(initial.sha256, replaced.sha256);
    assert_eq!(
        fs::read_to_string(config.join("设置.yaml")).unwrap(),
        "内容: 月见\n"
    );
    assert_eq!(
        root.atomic_write("config/设置.yaml", &initial.sha256, b"old")
            .unwrap_err()
            .code,
        "FILE_CONFLICT"
    );
    assert_eq!(
        root.atomic_write("config/new.yaml", &initial.sha256, b"new")
            .unwrap_err()
            .code,
        "NOT_FOUND"
    );
    assert_eq!(root.list("config", 1).unwrap().len(), 1);
    if cfg!(windows) {
        let alias = project.with_file_name("月见 测试目录");
        assert_eq!(
            root.identity(),
            ProjectRoot::open(&alias).unwrap().identity()
        );
    }
}

#[test]
fn rejects_traversal_devices_alternate_streams_and_hard_links() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("project");
    fs::create_dir(&project).unwrap();
    fs::write(temp.path().join("outside.txt"), "not project data").unwrap();
    fs::hard_link(temp.path().join("outside.txt"), project.join("inside.txt")).unwrap();
    let root = ProjectRoot::open(&project).unwrap();
    for path in [
        "../outside.txt",
        "./inside.txt",
        "C:/outside.txt",
        "inside.txt:secret",
        "NUL.txt",
        "config\\thing",
        "inside.txt.",
        "/inside.txt",
        "a//b",
    ] {
        assert_eq!(
            root.read(path, 4096).unwrap_err().code,
            "UNSAFE_PATH",
            "{path}"
        );
    }
    assert_eq!(
        root.read("inside.txt", 4096).unwrap_err().code,
        "UNSAFE_PATH"
    );
    assert_eq!(
        ProjectRoot::open(Path::new("relative")).unwrap_err().code,
        "UNSAFE_PATH"
    );
    assert_eq!(
        fs::read_to_string(temp.path().join("outside.txt")).unwrap(),
        "not project data"
    );
}

#[test]
fn bounded_metadata_does_not_return_partial_results() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("a.txt"), "123456").unwrap();
    fs::write(temp.path().join("b.txt"), [0xff]).unwrap();
    let root = ProjectRoot::open(temp.path()).unwrap();
    assert_eq!(root.read("a.txt", 5).unwrap_err().code, "FILE_TOO_LARGE");
    assert_eq!(root.read("b.txt", 10).unwrap_err().code, "INVALID_UTF8");
    assert!(root.list("", 1).is_err());
    assert_eq!(root.list("", 2).unwrap().len(), 2);
}
