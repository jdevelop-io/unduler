//! Git fixtures shared by the adapter tests. Compiled only for tests.
// This is a shared test-fixture library; not all helpers are consumed by all test modules.
#![allow(dead_code)]

use std::path::Path;

pub fn signature() -> git2::Signature<'static> {
    git2::Signature::now("Tester", "tester@example.com").unwrap()
}

pub fn init_repo(path: &Path) -> git2::Repository {
    git2::Repository::init(path).unwrap()
}

/// Create an empty commit (no file change) on HEAD, returning its object id.
pub fn commit_empty(repo: &git2::Repository, message: &str) -> git2::Oid {
    let tree_id = {
        let mut index = repo.index().unwrap();
        index.write_tree().unwrap()
    };
    let tree = repo.find_tree(tree_id).unwrap();
    let sig = signature();
    let parent = repo
        .head()
        .ok()
        .and_then(|h| h.target())
        .map(|oid| repo.find_commit(oid).unwrap());
    let parents: Vec<&git2::Commit> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
        .unwrap()
}

/// Write and commit a single file, returning the new commit id.
pub fn commit_file(
    repo: &git2::Repository,
    path: &str,
    content: &str,
    message: &str,
) -> git2::Oid {
    let workdir = repo.workdir().unwrap();
    std::fs::write(workdir.join(path), content).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(path)).unwrap();
    index.write().unwrap();
    let tree_id = index.write_tree().unwrap();
    let tree = repo.find_tree(tree_id).unwrap();
    let sig = signature();
    let parent = repo
        .head()
        .ok()
        .and_then(|h| h.target())
        .map(|oid| repo.find_commit(oid).unwrap());
    let parents: Vec<&git2::Commit> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
        .unwrap()
}

/// Create a lightweight tag pointing at `oid`.
pub fn tag(repo: &git2::Repository, name: &str, oid: git2::Oid) {
    let object = repo.find_object(oid, None).unwrap();
    repo.tag_lightweight(name, &object, false).unwrap();
}
