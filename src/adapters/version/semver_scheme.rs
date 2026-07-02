use semver::{BuildMetadata, Prerelease, Version};

use crate::domain::change::BumpLevel;
use crate::domain::error::DomainError;
use crate::domain::ports::VersionScheme;

/// Semantic versioning (semver.org).
pub struct SemverScheme;

impl VersionScheme for SemverScheme {
    fn next(&self, current: &str, bump: BumpLevel) -> Result<String, DomainError> {
        let mut version = Version::parse(current)
            .map_err(|e| DomainError::InvalidVersion(current.to_string(), e.to_string()))?;
        match bump {
            BumpLevel::Major => {
                version.major += 1;
                version.minor = 0;
                version.patch = 0;
            }
            BumpLevel::Minor => {
                version.minor += 1;
                version.patch = 0;
            }
            BumpLevel::Patch => {
                version.patch += 1;
            }
            BumpLevel::None => return Ok(version.to_string()),
        }
        version.pre = Prerelease::EMPTY;
        version.build = BuildMetadata::EMPTY;
        Ok(version.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::BumpLevel;
    use crate::domain::ports::VersionScheme;

    #[test]
    fn major_resets_minor_and_patch() {
        assert_eq!(SemverScheme.next("1.4.2", BumpLevel::Major).unwrap(), "2.0.0");
    }

    #[test]
    fn minor_resets_patch() {
        assert_eq!(SemverScheme.next("1.4.2", BumpLevel::Minor).unwrap(), "1.5.0");
    }

    #[test]
    fn patch_increments_patch() {
        assert_eq!(SemverScheme.next("1.4.2", BumpLevel::Patch).unwrap(), "1.4.3");
    }

    #[test]
    fn none_keeps_the_version() {
        assert_eq!(SemverScheme.next("1.4.2", BumpLevel::None).unwrap(), "1.4.2");
    }

    #[test]
    fn an_invalid_version_is_an_error() {
        assert!(SemverScheme.next("not-a-version", BumpLevel::Patch).is_err());
    }
}
