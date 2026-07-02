use crate::domain::change::BumpLevel;
use crate::domain::commit::Commit;
use crate::domain::error::DomainError;
use crate::domain::package::{Package, PackageRelease};
use crate::domain::ports::{Parser, VersionScheme};

/// Compute the release of a single package from its commits. Pure: no side effect.
pub fn plan_release(
    package: &Package,
    commits: &[Commit],
    parser: &dyn Parser,
    scheme: &dyn VersionScheme,
) -> Result<PackageRelease, DomainError> {
    let changes: Vec<_> = commits.iter().map(|c| parser.parse(c)).collect();
    let bump = BumpLevel::aggregate(changes.iter().map(|c| c.bump));
    let next_version = if bump == BumpLevel::None {
        package.current_version.clone()
    } else {
        scheme.next(&package.current_version, bump)?
    };
    Ok(PackageRelease { package: package.clone(), next_version, bump, changes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::{BumpLevel, Change};
    use crate::domain::commit::Commit;
    use crate::domain::package::Package;
    use crate::domain::ports::{Parser, VersionScheme};

    /// A parser that maps a commit message to a fixed bump level, encoded as
    /// the first word of the message ("major", "minor", "patch", anything else).
    struct FakeParser;
    impl Parser for FakeParser {
        fn parse(&self, commit: &Commit) -> Change {
            let bump = match commit.message.split_whitespace().next() {
                Some("major") => BumpLevel::Major,
                Some("minor") => BumpLevel::Minor,
                Some("patch") => BumpLevel::Patch,
                _ => BumpLevel::None,
            };
            Change {
                kind: "test".into(),
                scope: None,
                description: commit.message.clone(),
                breaking: bump == BumpLevel::Major,
                bump,
                references: vec![],
                commit_hash: commit.hash.clone(),
            }
        }
    }

    /// A scheme that appends the bump name, so we can assert it was consulted.
    struct FakeScheme;
    impl VersionScheme for FakeScheme {
        fn next(
            &self,
            current: &str,
            bump: BumpLevel,
        ) -> Result<String, crate::domain::error::DomainError> {
            Ok(format!("{current}+{bump:?}"))
        }
    }

    fn commit(message: &str) -> Commit {
        Commit {
            hash: "h".into(),
            message: message.into(),
            author: "a".into(),
            date: "0".into(),
            changed_paths: vec![],
        }
    }

    fn package() -> Package {
        Package { name: "app".into(), path: ".".into(), current_version: "1.2.3".into() }
    }

    #[test]
    fn aggregates_the_strongest_bump_and_calls_the_scheme() {
        let commits = vec![commit("patch a"), commit("minor b")];
        let release = plan_release(&package(), &commits, &FakeParser, &FakeScheme).unwrap();
        assert_eq!(release.bump, BumpLevel::Minor);
        assert_eq!(release.next_version, "1.2.3+Minor");
        assert_eq!(release.changes.len(), 2);
    }

    #[test]
    fn no_relevant_change_keeps_the_current_version() {
        let commits = vec![commit("docs a")];
        let release = plan_release(&package(), &commits, &FakeParser, &FakeScheme).unwrap();
        assert_eq!(release.bump, BumpLevel::None);
        assert_eq!(release.next_version, "1.2.3");
    }
}
