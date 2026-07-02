use std::path::Path;
use std::process::Command;

use assert_cmd::prelude::*;
use predicates::prelude::*;

fn run_git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .expect("git is available");
    assert!(status.success(), "git {:?} failed", args);
}

fn setup_repo(dir: &Path) {
    run_git(dir, &["init", "-q"]);
    run_git(dir, &["config", "user.email", "tester@example.com"]);
    run_git(dir, &["config", "user.name", "Tester"]);
    std::fs::write(dir.join("README.md"), "seed").unwrap();
    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-q", "-m", "chore: seed"]);
    run_git(dir, &["tag", "v1.0.0"]);
    std::fs::write(dir.join("feature.txt"), "x").unwrap();
    run_git(dir, &["add", "."]);
    run_git(dir, &["commit", "-q", "-m", "feat: add a feature"]);
}

#[test]
fn preview_reports_the_next_version() {
    let dir = tempfile::tempdir().unwrap();
    setup_repo(dir.path());

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("preview")
        .assert()
        .success()
        .stdout(predicate::str::contains("1.0.0 -> 1.1.0"))
        .stdout(predicate::str::contains("### Added"));
}

#[test]
fn release_creates_a_tag_and_a_changelog() {
    let dir = tempfile::tempdir().unwrap();
    setup_repo(dir.path());

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("release")
        .assert()
        .success()
        .stdout(predicate::str::contains("Released 1.1.0"));

    let changelog = std::fs::read_to_string(dir.path().join("CHANGELOG.md")).unwrap();
    assert!(changelog.contains("## [1.1.0]"));

    // The tag must now exist.
    let output = Command::new("git")
        .current_dir(dir.path())
        .args(["tag", "--list", "v1.1.0"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "v1.1.0");
}

#[test]
fn preview_uses_the_gitmoji_preset() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    run_git(dir.path(), &["config", "user.email", "tester@example.com"]);
    run_git(dir.path(), &["config", "user.name", "Tester"]);

    std::fs::write(
        dir.path().join("unduler.toml"),
        "[parser]\npreset = \"gitmoji\"\n",
    )
    .unwrap();

    std::fs::write(dir.path().join("README.md"), "seed").unwrap();
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-q", "-m", "🔧 initial setup"]);
    run_git(dir.path(), &["tag", "v1.0.0"]);

    std::fs::write(dir.path().join("feature.txt"), "x").unwrap();
    run_git(dir.path(), &["add", "."]);
    // Pure gitmoji: no conventional type. The ✨ alone must drive the minor bump.
    run_git(dir.path(), &["commit", "-q", "-m", "✨ add a feature"]);

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("preview")
        .assert()
        .success()
        .stdout(predicate::str::contains("1.0.0 -> 1.1.0"))
        .stdout(predicate::str::contains("### Added"));
}

#[test]
fn preview_uses_the_calver_scheme() {
    let dir = tempfile::tempdir().unwrap();
    setup_repo(dir.path());

    std::fs::write(
        dir.path().join("unduler.toml"),
        "[versioning]\nscheme = \"calver\"\n",
    )
    .unwrap();

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("preview")
        .assert()
        .success()
        // The current tag is v1.0.0; the calver next version is dated today.
        .stdout(predicate::str::is_match(r"1\.0\.0 -> \d{4}\.\d{2}\.\d+").unwrap())
        .stdout(predicate::str::contains("### Added"));
}
