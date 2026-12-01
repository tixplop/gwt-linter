#![allow(non_snake_case)]

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(name: &str, fork: Option<PathBuf>, prep: impl FnOnce(&PathBuf)) -> Output {
    let dir: PathBuf = std::env::temp_dir().join(format!("fork-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    prep(&dir);
    let fork = fork.unwrap_or_else(|| dir.join("fork"));
    Command::new(env!("CARGO_BIN_EXE_gwt-fork-linter"))
        .arg("--fork")
        .arg(fork)
        .arg("--cache-dir")
        .arg(dir.join("cache"))
        .current_dir(&dir)
        .output()
        .unwrap()
}

fn verifie_erreur(o: &Output) {
    assert_eq!(o.status.code(), Some(2));
    assert!(!o.stderr.is_empty());
}

#[test]
fn REQ001_AC6_fork_absent_vide_sans_java() {
    verifie_erreur(&run("absent", None, |_| {}));
    verifie_erreur(&run("vide", None, |d| {
        std::fs::create_dir_all(d.join("fork")).unwrap();
    }));
    verifie_erreur(&run("sans-java", None, |d| {
        std::fs::create_dir_all(d.join("fork/a")).unwrap();
        std::fs::write(d.join("fork/a/M.gwt.xml"), "<module/>").unwrap();
        std::fs::write(d.join("fork/a/notes.txt"), "x").unwrap();
    }));
}

#[test]
fn REQ001_AC6_fork_valide_dossier_et_jar() {
    let mini = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini-fork");
    let o = run("valide", Some(mini.clone()), |_| {});
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let mut jar = PathBuf::new();
    let o = run("jar", Some(PathBuf::from("fork.jar")), |d| {
        use std::io::Write;
        jar = d.join("fork.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&jar).unwrap());
        z.start_file(
            "java/lang/String.java",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        z.write_all(b"package java.lang; public class String {}")
            .unwrap();
        z.finish().unwrap();
    });
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}
