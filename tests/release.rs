//! REQ-017 : le workflow de release et le README sont lus comme du texte.

use std::fs;

fn lire(chemin: &str) -> String {
    let base = env!("CARGO_MANIFEST_DIR");
    fs::read_to_string(format!("{base}/{chemin}")).unwrap_or_else(|e| panic!("{chemin} : {e}"))
}

#[test]
fn req017_ac1_declenche_par_tag_v() {
    let w = lire(".github/workflows/release.yml");
    assert!(w.contains("tags:"));
    assert!(w.contains("'v*'"));
    assert!(w.contains("contents: write"));
}

#[test]
fn req017_ac2_build_musl_locked() {
    let w = lire(".github/workflows/release.yml");
    assert!(w.contains("x86_64-unknown-linux-musl"));
    assert!(w.contains("musl-tools"));
    assert!(w.contains("musl-gcc"));
    assert!(w.contains("cargo build --locked --release --target x86_64-unknown-linux-musl"));
}

#[test]
fn req017_ac3_archive_et_release() {
    let w = lire(".github/workflows/release.yml");
    assert!(w.contains("gwt-fork-linter-${GITHUB_REF_NAME}-x86_64-linux.tar.gz"));
    assert!(w.contains("README.md"));
    assert!(w.contains("gh release create \"$GITHUB_REF_NAME\""));
    assert!(w.contains("GH_TOKEN: ${{ github.token }}"));
}

#[test]
fn req017_ac4_readme_installation_et_publication() {
    let r = lire("README.md");
    assert!(r.contains("Releases"));
    assert!(r.contains("tar xzf"));
    assert!(r.contains("PATH"));
    assert!(r.contains("cargo install --path ."));
    assert!(r.contains("Publier une version"));
    assert!(r.contains("git tag v"));
}

#[test]
fn req017_ac5_somme_de_controle() {
    let w = lire(".github/workflows/release.yml");
    assert!(w.contains("sha256sum"));
    assert!(w.contains("gwt-fork-linter-${GITHUB_REF_NAME}-x86_64-linux.tar.gz.sha256"));
    let r = lire("README.md");
    assert!(r.contains("sha256sum -c"));
}
