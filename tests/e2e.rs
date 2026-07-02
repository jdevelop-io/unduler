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
