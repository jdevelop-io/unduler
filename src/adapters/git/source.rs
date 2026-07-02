use std::path::PathBuf;

use crate::adapters::git::tags::latest_version_tag;
use crate::domain::commit::Commit;
use crate::domain::error::DomainError;
use crate::domain::package::Package;
use crate::domain::ports::CommitSource;

/// Lists commits from git, from the last version tag to HEAD.
pub struct GitCommitSource {
    repo_path: PathBuf,
    tag_prefix: String,
}

impl GitCommitSource {
    pub fn new(repo_path: PathBuf, tag_prefix: String) -> Self {
        Self { repo_path, tag_prefix }
    }
}

fn changed_paths(
    repo: &git2::Repository,
    commit: &git2::Commit,
) -> Result<Vec<String>, DomainError> {
    let tree = commit.tree().map_err(|e| DomainError::Git(e.to_string()))?;
    let parent_tree = match commit.parent(0) {
        Ok(parent) => Some(parent.tree().map_err(|e| DomainError::Git(e.to_string()))?),
        Err(_) => None,
    };
    let diff = repo
        .diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None)
        .map_err(|e| DomainError::Git(e.to_string()))?;

    let mut paths = Vec::new();
    diff.foreach(
        &mut |delta, _| {
            if let Some(path) = delta.new_file().path() {
                paths.push(path.to_string_lossy().to_string());
            }
            true
        },
        None,
        None,
        None,
    )
    .map_err(|e| DomainError::Git(e.to_string()))?;
    Ok(paths)
}

fn to_domain_commit(
    repo: &git2::Repository,
    commit: &git2::Commit,
) -> Result<Commit, DomainError> {
    Ok(Commit {
        hash: commit.id().to_string(),
        message: commit.message().unwrap_or("").to_string(),
        author: commit.author().name().unwrap_or("").to_string(),
        date: commit.time().seconds().to_string(),
        changed_paths: changed_paths(repo, commit)?,
    })
}

impl CommitSource for GitCommitSource {
    fn commits_since_release(&self, _package: &Package) -> Result<Vec<Commit>, DomainError> {
        let repo = git2::Repository::open(&self.repo_path)
            .map_err(|e| DomainError::Git(e.to_string()))?;

        let baseline = latest_version_tag(&repo, &self.tag_prefix)?;

        let mut revwalk = repo.revwalk().map_err(|e| DomainError::Git(e.to_string()))?;
        revwalk.push_head().map_err(|e| DomainError::Git(e.to_string()))?;
        if let Some((tag_name, _)) = &baseline {
            let object = repo
                .revparse_single(tag_name)
                .map_err(|e| DomainError::Git(e.to_string()))?;
            let commit = object
                .peel_to_commit()
                .map_err(|e| DomainError::Git(e.to_string()))?;
            revwalk
                .hide(commit.id())
                .map_err(|e| DomainError::Git(e.to_string()))?;
        }

        let mut commits = Vec::new();
        for oid in revwalk {
            let oid = oid.map_err(|e| DomainError::Git(e.to_string()))?;
            let commit = repo
                .find_commit(oid)
                .map_err(|e| DomainError::Git(e.to_string()))?;
            commits.push(to_domain_commit(&repo, &commit)?);
        }
        Ok(commits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::git::test_support::{commit_file, init_repo, tag};
    use crate::domain::package::Package;
    use crate::domain::ports::CommitSource;

    fn package() -> Package {
        Package { name: "app".into(), path: ".".into(), current_version: "1.0.0".into() }
    }

    #[test]
    fn lists_only_commits_after_the_last_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        let released = commit_file(&repo, "a.txt", "1", "feat: released");
        tag(&repo, "v1.0.0", released);
        commit_file(&repo, "b.txt", "1", "fix: after release");

        let source = GitCommitSource::new(dir.path().to_path_buf(), "v".into());
        let commits = source.commits_since_release(&package()).unwrap();

        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].message.trim(), "fix: after release");
        assert!(commits[0].changed_paths.contains(&"b.txt".to_string()));
    }

    #[test]
    fn lists_the_whole_history_when_there_is_no_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        commit_file(&repo, "a.txt", "1", "feat: first");
        commit_file(&repo, "b.txt", "1", "feat: second");

        let source = GitCommitSource::new(dir.path().to_path_buf(), "v".into());
        let commits = source.commits_since_release(&package()).unwrap();

        assert_eq!(commits.len(), 2);
    }
}
