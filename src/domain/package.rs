use crate::domain::change::{BumpLevel, Change};

/// A releasable unit. In sub-project A there is exactly one: the repository root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub path: String,
    /// Scheme-agnostic version string, interpreted by the selected VersionScheme.
    pub current_version: String,
}

/// The planned release of a single package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRelease {
    pub package: Package,
    pub next_version: String,
    pub bump: BumpLevel,
    pub changes: Vec<Change>,
}

/// The computed result of a release, before any side effect is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasePlan {
    pub releases: Vec<PackageRelease>,
}

impl ReleasePlan {
    /// True when there is nothing to release across every package.
    pub fn is_empty(&self) -> bool {
        self.releases.iter().all(|r| r.bump == BumpLevel::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::BumpLevel;

    fn package() -> Package {
        Package { name: "app".into(), path: ".".into(), current_version: "1.0.0".into() }
    }

    #[test]
    fn plan_is_empty_when_every_release_bump_is_none() {
        let plan = ReleasePlan {
            releases: vec![PackageRelease {
                package: package(),
                next_version: "1.0.0".into(),
                bump: BumpLevel::None,
                changes: vec![],
            }],
        };
        assert!(plan.is_empty());
    }

    #[test]
    fn plan_is_not_empty_when_a_release_bumps() {
        let plan = ReleasePlan {
            releases: vec![PackageRelease {
                package: package(),
                next_version: "1.1.0".into(),
                bump: BumpLevel::Minor,
                changes: vec![],
            }],
        };
        assert!(!plan.is_empty());
    }
}
