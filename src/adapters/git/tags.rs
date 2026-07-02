use semver::Version;

use crate::domain::error::DomainError;

/// The name and version string of the highest semver tag carrying `prefix`.
pub fn latest_version_tag(
    repo: &git2::Repository,
    prefix: &str,
) -> Result<Option<(String, String)>, DomainError> {
    let tag_names = repo
        .tag_names(None)
        .map_err(|e| DomainError::Git(e.to_string()))?;

    let mut best: Option<(Version, String)> = None;
    for name in tag_names.iter().flatten() {
        let Some(version_part) = name.strip_prefix(prefix) else {
            continue;
        };
        let Ok(version) = Version::parse(version_part) else {
            continue;
        };
        if best.as_ref().map_or(true, |(current, _)| version > *current) {
            best = Some((version, name.to_string()));
        }
    }

    Ok(best.map(|(version, name)| (name, version.to_string())))
}
