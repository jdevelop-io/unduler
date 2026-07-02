use std::path::{Path, PathBuf};

use crate::domain::error::DomainError;
use crate::domain::package::ReleasePlan;
use crate::domain::ports::{ExecuteOptions, ReleaseExecutor};

/// Applies a release: write changelog, commit, tag.
pub struct GitReleaseExecutor {
    repo_path: PathBuf,
    tag_prefix: String,
    changelog_path: PathBuf,
}

impl GitReleaseExecutor {
    pub fn new(repo_path: PathBuf, tag_prefix: String, changelog_path: PathBuf) -> Self {
        Self { repo_path, tag_prefix, changelog_path }
    }
}

/// Prepend `section` to the file at `path`, creating the file when absent.
fn prepend_to_file(path: &Path, section: &str) -> Result<(), DomainError> {
    let existing = match std::fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(DomainError::Io(e.to_string())),
    };
    let combined =
        if existing.is_empty() { section.to_string() } else { format!("{section}\n{existing}") };
    std::fs::write(path, combined).map_err(|e| DomainError::Io(e.to_string()))
}

impl ReleaseExecutor for GitReleaseExecutor {
    fn execute(
        &self,
        plan: &ReleasePlan,
        changelog_section: &str,
        options: ExecuteOptions,
    ) -> Result<(), DomainError> {
        if plan.is_empty() || options.dry_run {
            return Ok(());
        }

        prepend_to_file(&self.changelog_path, changelog_section)?;

        if options.no_git {
            return Ok(());
        }

        let release = plan
            .releases
            .first()
            .ok_or_else(|| DomainError::Git("release plan has no package".to_string()))?;
        let version = &release.next_version;

        let repo =
            git2::Repository::open(&self.repo_path).map_err(|e| DomainError::Git(e.to_string()))?;

        // Stage the changelog file relative to the working directory.
        let changelog_relative =
            self.changelog_path.strip_prefix(&self.repo_path).unwrap_or(&self.changelog_path);
        let mut index = repo.index().map_err(|e| DomainError::Git(e.to_string()))?;
        index.add_path(changelog_relative).map_err(|e| DomainError::Git(e.to_string()))?;
        index.write().map_err(|e| DomainError::Git(e.to_string()))?;
        let tree_id = index.write_tree().map_err(|e| DomainError::Git(e.to_string()))?;
        let tree = repo.find_tree(tree_id).map_err(|e| DomainError::Git(e.to_string()))?;

        let signature = repo
            .signature()
            .or_else(|_| git2::Signature::now("unduler", "unduler@localhost"))
            .map_err(|e| DomainError::Git(e.to_string()))?;

        let parent = repo
            .head()
            .ok()
            .and_then(|h| h.target())
            .map(|oid| repo.find_commit(oid))
            .transpose()
            .map_err(|e| DomainError::Git(e.to_string()))?;
        let parents: Vec<&git2::Commit> = parent.iter().collect();

        let message = format!("chore(release): {version}");
        let commit_oid = repo
            .commit(Some("HEAD"), &signature, &signature, &message, &tree, &parents)
            .map_err(|e| DomainError::Git(e.to_string()))?;

        // Tag last: an earlier failure never leaves a tag behind.
        let tag_name = format!("{}{}", self.tag_prefix, version);
        let object =
            repo.find_object(commit_oid, None).map_err(|e| DomainError::Git(e.to_string()))?;
        repo.tag_lightweight(&tag_name, &object, false)
            .map_err(|e| DomainError::Git(e.to_string()))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::git::test_support::{commit_file, init_repo};
    use crate::domain::change::BumpLevel;
    use crate::domain::package::{Package, PackageRelease, ReleasePlan};
    use crate::domain::ports::{ExecuteOptions, ReleaseExecutor};

    fn plan() -> ReleasePlan {
        ReleasePlan {
            releases: vec![PackageRelease {
                package: Package {
                    name: "app".into(),
                    path: ".".into(),
                    current_version: "1.0.0".into(),
                },
                next_version: "1.1.0".into(),
                bump: BumpLevel::Minor,
                changes: vec![],
            }],
        }
    }

    #[test]
    fn dry_run_writes_nothing_and_creates_no_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        commit_file(&repo, "seed.txt", "1", "chore: seed");

        let executor = GitReleaseExecutor::new(
            dir.path().to_path_buf(),
            "v".into(),
            dir.path().join("CHANGELOG.md"),
        );
        let options = ExecuteOptions { dry_run: true, no_git: false };
        executor.execute(&plan(), "## [1.1.0]\n", options).unwrap();

        assert!(!dir.path().join("CHANGELOG.md").exists());
        assert!(repo.revparse_single("v1.1.0").is_err());
    }

    #[test]
    fn release_writes_changelog_commits_and_tags() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        commit_file(&repo, "seed.txt", "1", "chore: seed");

        let executor = GitReleaseExecutor::new(
            dir.path().to_path_buf(),
            "v".into(),
            dir.path().join("CHANGELOG.md"),
        );
        let options = ExecuteOptions::default();
        executor.execute(&plan(), "## [1.1.0]\n\n### Added\n- a feature\n", options).unwrap();

        let contents = std::fs::read_to_string(dir.path().join("CHANGELOG.md")).unwrap();
        assert!(contents.contains("## [1.1.0]"));
        assert!(repo.revparse_single("v1.1.0").is_ok());
    }

    #[test]
    fn no_git_writes_changelog_but_creates_no_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        commit_file(&repo, "seed.txt", "1", "chore: seed");

        let executor = GitReleaseExecutor::new(
            dir.path().to_path_buf(),
            "v".into(),
            dir.path().join("CHANGELOG.md"),
        );
        let options = ExecuteOptions { dry_run: false, no_git: true };
        executor.execute(&plan(), "## [1.1.0]\n", options).unwrap();

        assert!(dir.path().join("CHANGELOG.md").exists());
        assert!(repo.revparse_single("v1.1.0").is_err());
    }

    #[test]
    fn release_prepends_before_existing_changelog() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        commit_file(&repo, "seed.txt", "1", "chore: seed");

        let changelog_path = dir.path().join("CHANGELOG.md");
        std::fs::write(&changelog_path, "## [0.9.0]\n\n### Added\n- old thing\n").unwrap();

        let executor =
            GitReleaseExecutor::new(dir.path().to_path_buf(), "v".into(), changelog_path.clone());
        let options = ExecuteOptions::default();
        executor.execute(&plan(), "## [1.1.0]\n\n### Added\n- new thing\n", options).unwrap();

        let contents = std::fs::read_to_string(&changelog_path).unwrap();
        let new_index = contents.find("## [1.1.0]").expect("new section missing");
        let old_index = contents.find("## [0.9.0]").expect("old section missing");
        assert!(new_index < old_index);
    }
}
