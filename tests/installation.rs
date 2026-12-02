//! REQ-018 : `install.sh` testé sans réseau, sur une fausse release en `file://`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAG: &str = "v9.9.9";

fn lire(chemin: &str) -> String {
    let base = env!("CARGO_MANIFEST_DIR");
    fs::read_to_string(format!("{base}/{chemin}")).unwrap_or_else(|e| panic!("{chemin} : {e}"))
}

fn dossier(nom: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("installation-{nom}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn lancer(prog: &str, args: &[&str], cwd: &Path) {
    let s = Command::new(prog)
        .args(args)
        .current_dir(cwd)
        .status()
        .unwrap();
    assert!(s.success(), "{prog} {args:?}");
}

fn script_executable(chemin: &Path, contenu: &str) {
    fs::write(chemin, contenu).unwrap();
    fs::set_permissions(chemin, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Fausse release dans `<d>/site/releases/download/v9.9.9/`.
fn fausse_release(d: &Path) -> PathBuf {
    let site = d.join("site");
    let rel = site.join("releases/download").join(TAG);
    let nom = format!("gwt-fork-linter-{TAG}-x86_64-linux");
    let src = d.join("src").join(&nom);
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(&rel).unwrap();
    script_executable(&src.join("gwt-fork-linter"), "#!/bin/sh\necho faux\n");
    fs::write(src.join("README.md"), "faux readme\n").unwrap();
    let archive = format!("{nom}.tar.gz");
    lancer(
        "tar",
        &["czf", rel.join(&archive).to_str().unwrap(), &nom],
        &d.join("src"),
    );
    let out = Command::new("sha256sum")
        .arg(&archive)
        .current_dir(&rel)
        .output()
        .unwrap();
    fs::write(rel.join(format!("{archive}.sha256")), out.stdout).unwrap();
    site
}

fn installer(
    d: &Path,
    site: &Path,
    path: Option<&str>,
    extra: &[(&str, &str)],
) -> (Output, PathBuf) {
    let bin = d.join("bin");
    let script = format!("{}/install.sh", env!("CARGO_MANIFEST_DIR"));
    let mut c = Command::new("/bin/sh");
    c.arg(script)
        .env("GWT_FORK_LINTER_URL", format!("file://{}", site.display()))
        .env("GWT_FORK_LINTER_VERSION", TAG)
        .env("GWT_FORK_LINTER_INSTALL_DIR", &bin)
        .env("TMPDIR", d);
    if let Some(p) = path {
        c.env("PATH", p);
    }
    for (k, v) in extra {
        c.env(k, v);
    }
    (c.output().unwrap(), bin)
}

fn chemin_normal() -> String {
    std::env::var("PATH").unwrap()
}

#[test]
fn req018_ac2_ac5_installe_et_signale_le_path() {
    let d = dossier("ok");
    let site = fausse_release(&d);
    let (o, bin) = installer(&d, &site, None, &[]);
    let err = String::from_utf8_lossy(&o.stderr);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "{err}{out}");
    let cible = bin.join("gwt-fork-linter");
    let mode = fs::metadata(&cible).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);
    assert!(
        out.contains(&format!(
            "gwt-fork-linter {TAG} installé dans {}",
            cible.display()
        )),
        "{out}"
    );
    // AC-018-5 : le dossier n'est pas dans le PATH, avertissement sans échec.
    let tout = format!("{out}{err}");
    assert!(tout.contains("PATH"), "{tout}");
    // Dans le PATH : pas d'avertissement.
    let d2 = dossier("ok-path");
    let site2 = fausse_release(&d2);
    let p = format!("{}:{}", d2.join("bin").display(), chemin_normal());
    let (o2, _) = installer(&d2, &site2, Some(&p), &[]);
    assert!(o2.status.success());
    let t2 = format!(
        "{}{}",
        String::from_utf8_lossy(&o2.stdout),
        String::from_utf8_lossy(&o2.stderr)
    );
    assert!(!t2.contains("n'est pas dans le PATH"), "{t2}");
}

#[test]
fn req018_ac3_somme_alteree() {
    let d = dossier("somme");
    let site = fausse_release(&d);
    let rel = site.join("releases/download").join(TAG);
    let f = rel.join(format!("gwt-fork-linter-{TAG}-x86_64-linux.tar.gz.sha256"));
    let s = fs::read_to_string(&f).unwrap();
    fs::write(
        &f,
        format!("{}{}", if s.starts_with('0') { "1" } else { "0" }, &s[1..]),
    )
    .unwrap();
    let (o, bin) = installer(&d, &site, None, &[]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("erreur :"));
    assert!(!bin.join("gwt-fork-linter").exists());
}

#[test]
fn req018_ac4_systeme_non_supporte() {
    let d = dossier("uname");
    let site = fausse_release(&d);
    let faux = d.join("faux");
    fs::create_dir_all(&faux).unwrap();
    script_executable(
        &faux.join("uname"),
        "#!/bin/sh\ncase \"$1\" in -s) echo Linux;; *) echo aarch64;; esac\n",
    );
    let p = format!("{}:{}", faux.display(), chemin_normal());
    let (o, bin) = installer(&d, &site, Some(&p), &[]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("erreur :") && err.contains("aarch64"), "{err}");
    assert!(!bin.join("gwt-fork-linter").exists());
}

#[test]
fn req018_ac4_curl_absent() {
    let d = dossier("curl");
    let site = fausse_release(&d);
    let faux = d.join("faux");
    fs::create_dir_all(&faux).unwrap();
    script_executable(
        &faux.join("uname"),
        "#!/bin/sh\ncase \"$1\" in -s) echo Linux;; *) echo x86_64;; esac\n",
    );
    let (o, bin) = installer(&d, &site, Some(faux.to_str().unwrap()), &[]);
    assert!(!o.status.success());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("erreur :") && err.contains("curl"), "{err}");
    assert!(!bin.join("gwt-fork-linter").exists());
}

#[test]
fn req018_ac1_ac6_script_et_readme() {
    let base = env!("CARGO_MANIFEST_DIR");
    let s = Command::new("sh")
        .args(["-n", &format!("{base}/install.sh")])
        .status()
        .unwrap();
    assert!(s.success());
    let script = lire("install.sh");
    assert!(script.starts_with("#!/bin/sh"));
    assert!(script.contains("releases/latest"));
    let r = lire("README.md");
    assert!(r.contains(
        "curl -fsSL https://raw.githubusercontent.com/tixplop/gwt-linter/master/install.sh | sh"
    ));
    assert!(r.contains("GWT_FORK_LINTER_VERSION"));
    assert!(r.contains("GWT_FORK_LINTER_INSTALL_DIR"));
}
