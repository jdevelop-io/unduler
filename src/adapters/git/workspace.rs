use std::path::PathBuf;

use crate::adapters::git::tags::latest_version_tag;
use crate::domain::error::DomainError;
use crate::domain::package::Package;
use crate::domain::ports::WorkspaceProvider;

/// A workspace provider that treats the whole repository as a single package.
pub struct GitWorkspaceProvider {
    repo_path: PathBuf,
    tag_prefix: String,
}

impl GitWorkspaceProvider {
    pub fn new(repo_path: PathBuf, tag_prefix: String) -> Self {
        Self { repo_path, tag_prefix }
    }
}

impl WorkspaceProvider for GitWorkspaceProvider {
    fn discover(&self) -> Result<Vec<Package>, DomainError> {
        let repo = git2::Repository::open(&self.repo_path)
            .map_err(|e| DomainError::Git(e.to_string()))?;
        let current_version = latest_version_tag(&repo, &self.tag_prefix)?
            .map(|(_, version)| version)
            .unwrap_or_else(|| "0.0.0".to_string());
        let name = self
            .repo_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "package".to_string());
        Ok(vec![Package {
            name,
            path: ".".to_string(),
            current_version,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::git::test_support::{commit_empty, init_repo, tag};
    use crate::domain::ports::WorkspaceProvider;

    #[test]
    fn current_version_is_zero_when_there_is_no_tag() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        let provider = GitWorkspaceProvider::new(dir.path().to_path_buf(), "v".into());
        let packages = provider.discover().unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].current_version, "0.0.0");
    }

    #[test]
    fn current_version_comes_from_the_highest_matching_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = init_repo(dir.path());
        let c1 = commit_empty(&repo, "one");
        tag(&repo, "v1.0.0", c1);
        let c2 = commit_empty(&repo, "two");
        tag(&repo, "v1.2.0", c2);
        let provider = GitWorkspaceProvider::new(dir.path().to_path_buf(), "v".into());
        let packages = provider.discover().unwrap();
        assert_eq!(packages[0].current_version, "1.2.0");
    }
}
