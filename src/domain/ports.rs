use crate::domain::change::{BumpLevel, Change};
use crate::domain::commit::Commit;
use crate::domain::error::DomainError;
use crate::domain::package::{Package, ReleasePlan};

/// Options controlling how a release is executed.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExecuteOptions {
    /// Compute everything but apply no side effect.
    pub dry_run: bool,
    /// Write files but do not create a commit or a tag.
    pub no_git: bool,
}

/// Discovers the packages of a workspace and their current versions.
pub trait WorkspaceProvider {
    fn discover(&self) -> Result<Vec<Package>, DomainError>;
}

/// Lists the commits released since the package's last release.
pub trait CommitSource {
    fn commits_since_release(&self, package: &Package) -> Result<Vec<Commit>, DomainError>;
}

/// Turns a commit into a semantic change. Never fails: an unrecognised commit
/// becomes a change of kind "other" with a `None` bump level.
pub trait Parser {
    fn parse(&self, commit: &Commit) -> Change;
}

/// Applies a bump level to a current version, producing the next version.
pub trait VersionScheme {
    fn next(&self, current: &str, bump: BumpLevel) -> Result<String, DomainError>;
}

/// Renders a release plan into changelog text.
pub trait ChangelogRenderer {
    fn render(&self, plan: &ReleasePlan) -> Result<String, DomainError>;
}

/// Applies a release plan: write changelog, commit, tag.
pub trait ReleaseExecutor {
    fn execute(
        &self,
        plan: &ReleasePlan,
        changelog_section: &str,
        options: ExecuteOptions,
    ) -> Result<(), DomainError>;
}

/// A civil date in the proleptic Gregorian calendar, interpreted as UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
}

/// Supplies the current calendar date. Injected into date-driven schemes.
pub trait Clock {
    fn today(&self) -> Result<CalendarDate, DomainError>;
}
