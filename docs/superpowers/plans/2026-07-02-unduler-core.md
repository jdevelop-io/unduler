# Unduler Core (Sub-project A) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the single-package release pipeline of Unduler: from git history to a computed next version, a rendered changelog, a commit and a tag, driven by a `preview` / `release` / `changelog` / `init` command-line interface.

**Architecture:** Ports and adapters. A pure functional core computes a `ReleasePlan` from parsed commits with no side effect. Adapters behind traits provide git access, Conventional Commits parsing, semantic versioning, Keep a Changelog rendering, and the release execution (write changelog, commit, tag). A composition root in the command-line interface wires the selected adapters from `unduler.toml`.

**Tech Stack:** Rust (edition 2021), clap (command-line interface), serde and toml (configuration), git2 (git access via libgit2), semver (versioning), tera (changelog templating), regex (commit parsing), thiserror (domain errors), anyhow (binary error reporting). Tests use tempfile, assert_cmd and predicates.

## Global Constraints

- Rust edition 2021; toolchain 1.74 or newer (local toolchain is 1.94).
- Single native binary; no network access at runtime.
- All source, comments and documentation in English. No em-dashes. No abbreviations where the full word is natural.
- Commit messages follow gitmoji plus Conventional Commits: `<emoji> <type>(<scope>): <summary>`.
- No Claude attribution anywhere (no co-author trailer, no generated-with line).
- Domain layer stays free of infrastructure crates: `domain` and `core` must not depend on `git2`, `tera`, `clap` or `toml`. Versions are represented as scheme-agnostic strings in the domain; only the semantic versioning adapter depends on the `semver` crate.

---

## File Structure

```
Cargo.toml
src/
  main.rs                              # thin entry point, calls unduler::cli::run()
  lib.rs                               # module declarations, re-exports
  domain/
    mod.rs                             # re-exports
    commit.rs                          # Commit
    change.rs                          # BumpLevel, Change
    package.rs                         # Package, PackageRelease, ReleasePlan
    ports.rs                           # trait definitions, ExecuteOptions
    error.rs                           # DomainError
  core/
    mod.rs
    planner.rs                         # plan_release (pure)
  adapters/
    mod.rs
    parser/
      mod.rs
      conventional.rs                  # ConventionalCommitsParser
    version/
      mod.rs
      semver_scheme.rs                 # SemverScheme
    git/
      mod.rs
      tags.rs                          # latest_version_tag helper
      workspace.rs                     # GitWorkspaceProvider
      source.rs                        # GitCommitSource
      executor.rs                      # GitReleaseExecutor
    changelog/
      mod.rs
      tera_renderer.rs                 # TeraRenderer
      templates/
        keep_a_changelog.tera          # default template
  config/
    mod.rs                             # Config structs and loader
  cli/
    mod.rs                             # clap definitions, run(), composition root
tests/
  e2e.rs                               # end-to-end via assert_cmd
```

Each file owns one responsibility. Domain data and ports live under `domain`. The pure computation lives under `core`. Every infrastructure concern is an adapter under `adapters`, one submodule per port.

---

## Task 1: Project skeleton

**Files:**
- Create: `Cargo.toml`
- Create: `src/main.rs`
- Create: `src/lib.rs`
- Create: `.gitignore`

**Interfaces:**
- Consumes: nothing.
- Produces: crate `unduler` with a library target and a binary target; `unduler::cli::run() -> anyhow::Result<()>` is referenced by `main.rs` but only added in Task 12, so for now `main.rs` prints a placeholder line. `lib.rs` starts empty of modules.

- [ ] **Step 1: Write `Cargo.toml`**

```toml
[package]
name = "unduler"
version = "0.0.0"
edition = "2021"
rust-version = "1.74"
description = "An unopinionated release engine: next version number and changelog, driven by pluggable adapters."
license = "MIT"

[lib]
name = "unduler"
path = "src/lib.rs"

[[bin]]
name = "unduler"
path = "src/main.rs"

[dependencies]
clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
toml = "0.8"
git2 = "0.19"
semver = "1"
tera = "1"
regex = "1"
thiserror = "1"
anyhow = "1"

[dev-dependencies]
tempfile = "3"
assert_cmd = "2"
predicates = "3"
```

- [ ] **Step 2: Write `src/lib.rs`**

```rust
//! Unduler: an unopinionated release engine.
//!
//! Modules are added by later tasks. The pipeline is ports and adapters:
//! `domain` holds the model and the port traits, `core` holds the pure
//! computation, and `adapters` holds the infrastructure implementations.
```

- [ ] **Step 3: Write `src/main.rs`**

```rust
fn main() {
    // Replaced in Task 12 by a call to unduler::cli::run().
    println!("unduler: not wired yet");
}
```

- [ ] **Step 4: Write `.gitignore`**

```gitignore
/target
```

- [ ] **Step 5: Verify the crate builds**

Run: `cargo build`
Expected: compiles with no error (warnings about unused dependencies are acceptable at this stage).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/main.rs src/lib.rs .gitignore
git commit -m "🎉 chore(project): scaffold unduler crate"
```

---

## Task 2: BumpLevel and aggregation

**Files:**
- Create: `src/domain/change.rs`
- Create: `src/domain/mod.rs`
- Modify: `src/lib.rs` (add `pub mod domain;`)
- Test: inline `#[cfg(test)]` module in `src/domain/change.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `enum BumpLevel { None, Patch, Minor, Major }` deriving `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord`. Ordering follows declaration order, so `None < Patch < Minor < Major`.
  - `BumpLevel::aggregate(levels: impl IntoIterator<Item = BumpLevel>) -> BumpLevel` returns the maximum, or `None` when empty.

- [ ] **Step 1: Write the failing test**

In `src/domain/change.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_returns_the_highest_level() {
        let levels = [BumpLevel::Patch, BumpLevel::Major, BumpLevel::Minor];
        assert_eq!(BumpLevel::aggregate(levels), BumpLevel::Major);
    }

    #[test]
    fn aggregate_of_empty_is_none() {
        let levels: [BumpLevel; 0] = [];
        assert_eq!(BumpLevel::aggregate(levels), BumpLevel::None);
    }

    #[test]
    fn ordering_is_none_patch_minor_major() {
        assert!(BumpLevel::None < BumpLevel::Patch);
        assert!(BumpLevel::Patch < BumpLevel::Minor);
        assert!(BumpLevel::Minor < BumpLevel::Major);
    }
}
```

- [ ] **Step 2: Add the module wiring so the test can compile**

In `src/domain/mod.rs`:

```rust
pub mod change;
```

In `src/lib.rs` add at the end:

```rust
pub mod domain;
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib domain::change`
Expected: FAIL, `cannot find type BumpLevel` / `no function aggregate`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/domain/change.rs` (above the test module):

```rust
/// The magnitude of a version change. Ordered: None < Patch < Minor < Major.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

impl BumpLevel {
    /// Aggregate several bump levels into the strongest one. Empty yields `None`.
    pub fn aggregate(levels: impl IntoIterator<Item = BumpLevel>) -> BumpLevel {
        levels.into_iter().max().unwrap_or(BumpLevel::None)
    }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib domain::change`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git add src/domain/change.rs src/domain/mod.rs src/lib.rs
git commit -m "✨ feat(domain): add BumpLevel with ordering and aggregation"
```

---

## Task 3: Domain model and ports

**Files:**
- Create: `src/domain/commit.rs`
- Create: `src/domain/package.rs`
- Create: `src/domain/error.rs`
- Create: `src/domain/ports.rs`
- Modify: `src/domain/change.rs` (add the `Change` struct)
- Modify: `src/domain/mod.rs` (declare and re-export the new modules)
- Test: inline tests in `src/domain/package.rs`

**Interfaces:**
- Consumes: `BumpLevel` from Task 2.
- Produces:
  - `struct Commit { hash: String, message: String, author: String, date: String, changed_paths: Vec<String> }`.
  - `struct Change { kind: String, scope: Option<String>, description: String, breaking: bool, bump: BumpLevel, references: Vec<String>, commit_hash: String }`.
  - `struct Package { name: String, path: String, current_version: String }`.
  - `struct PackageRelease { package: Package, next_version: String, bump: BumpLevel, changes: Vec<Change> }`.
  - `struct ReleasePlan { releases: Vec<PackageRelease> }` with `ReleasePlan::is_empty(&self) -> bool` (true when every release has `BumpLevel::None`).
  - `enum DomainError` (thiserror) with variants `InvalidVersion(String, String)`, `Git(String)`, `Render(String)`, `Io(String)`.
  - `struct ExecuteOptions { dry_run: bool, no_git: bool }` deriving `Debug, Clone, Copy, Default`.
  - Traits: `WorkspaceProvider`, `CommitSource`, `Parser`, `VersionScheme`, `ChangelogRenderer`, `ReleaseExecutor` (exact signatures below).

- [ ] **Step 1: Write the failing test**

In `src/domain/package.rs`:

```rust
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
```

- [ ] **Step 2: Write `src/domain/commit.rs`**

```rust
/// A raw version-control commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub message: String,
    pub author: String,
    /// Commit time as Unix epoch seconds, stored as a string to keep the
    /// domain free of any date library.
    pub date: String,
    pub changed_paths: Vec<String>,
}
```

- [ ] **Step 3: Add `Change` to `src/domain/change.rs`**

Above the `#[cfg(test)]` module, after the `BumpLevel` code:

```rust
/// The semantic interpretation of a commit for the purpose of a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: String,
    pub scope: Option<String>,
    pub description: String,
    pub breaking: bool,
    pub bump: BumpLevel,
    pub references: Vec<String>,
    pub commit_hash: String,
}
```

- [ ] **Step 4: Write `src/domain/package.rs`**

Above the test module:

```rust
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
```

- [ ] **Step 5: Write `src/domain/error.rs`**

```rust
/// Errors raised inside the domain and its adapters.
#[derive(Debug, thiserror::Error)]
pub enum DomainError {
    #[error("invalid version '{0}': {1}")]
    InvalidVersion(String, String),
    #[error("git error: {0}")]
    Git(String),
    #[error("render error: {0}")]
    Render(String),
    #[error("io error: {0}")]
    Io(String),
}
```

- [ ] **Step 6: Write `src/domain/ports.rs`**

```rust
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
```

- [ ] **Step 7: Update `src/domain/mod.rs`**

```rust
pub mod change;
pub mod commit;
pub mod error;
pub mod package;
pub mod ports;
```

- [ ] **Step 8: Run test to verify it passes**

Run: `cargo test --lib domain`
Expected: PASS. If the compiler reports unused imports in `ports.rs`, that is acceptable until Task 4 consumes them.

- [ ] **Step 9: Commit**

```bash
git add src/domain
git commit -m "✨ feat(domain): add model types and port traits"
```

---

## Task 4: Core planner

**Files:**
- Create: `src/core/planner.rs`
- Create: `src/core/mod.rs`
- Modify: `src/lib.rs` (add `pub mod core;`)
- Test: inline tests in `src/core/planner.rs` with in-memory fakes

**Interfaces:**
- Consumes: `Commit`, `Change`, `BumpLevel`, `Package`, `PackageRelease`, `Parser`, `VersionScheme`, `DomainError`.
- Produces: `plan_release(package: &Package, commits: &[Commit], parser: &dyn Parser, scheme: &dyn VersionScheme) -> Result<PackageRelease, DomainError>`. It parses each commit, aggregates the bump levels, and asks the scheme for the next version. When the aggregate is `None`, the next version equals the current version and the scheme is not called.

- [ ] **Step 1: Write the failing test**

In `src/core/planner.rs`:

```rust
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
        fn next(&self, current: &str, bump: BumpLevel) -> Result<String, crate::domain::error::DomainError> {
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
```

- [ ] **Step 2: Add module wiring**

In `src/core/mod.rs`:

```rust
pub mod planner;
```

In `src/lib.rs` add:

```rust
pub mod core;
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib core::planner`
Expected: FAIL, `cannot find function plan_release`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/core/planner.rs`:

```rust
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
    Ok(PackageRelease {
        package: package.clone(),
        next_version,
        bump,
        changes,
    })
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib core::planner`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add src/core src/lib.rs
git commit -m "✨ feat(core): compute a package release from commits"
```

---

## Task 5: Semantic versioning scheme

**Files:**
- Create: `src/adapters/version/semver_scheme.rs`
- Create: `src/adapters/version/mod.rs`
- Create: `src/adapters/mod.rs`
- Modify: `src/lib.rs` (add `pub mod adapters;`)
- Test: inline tests in `src/adapters/version/semver_scheme.rs`

**Interfaces:**
- Consumes: `VersionScheme`, `BumpLevel`, `DomainError`.
- Produces: `struct SemverScheme;` implementing `VersionScheme`. `SemverScheme::next` parses the current version with the `semver` crate, applies the bump, and resets lower components and any pre-release or build metadata.

- [ ] **Step 1: Write the failing test**

In `src/adapters/version/semver_scheme.rs`:

```rust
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
```

- [ ] **Step 2: Add module wiring**

In `src/adapters/version/mod.rs`:

```rust
pub mod semver_scheme;
```

In `src/adapters/mod.rs`:

```rust
pub mod version;
```

In `src/lib.rs` add:

```rust
pub mod adapters;
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib adapters::version`
Expected: FAIL, `cannot find type SemverScheme`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/adapters/version/semver_scheme.rs`:

```rust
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
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib adapters::version`
Expected: PASS (5 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/version src/adapters/mod.rs src/lib.rs
git commit -m "✨ feat(version): add semantic versioning scheme"
```

---

## Task 6: Conventional Commits parser

**Files:**
- Create: `src/adapters/parser/conventional.rs`
- Create: `src/adapters/parser/mod.rs`
- Modify: `src/adapters/mod.rs` (add `pub mod parser;`)
- Test: inline tests in `src/adapters/parser/conventional.rs`

**Interfaces:**
- Consumes: `Parser`, `Commit`, `Change`, `BumpLevel`.
- Produces: `struct ConventionalCommitsParser { header: regex::Regex }` with `ConventionalCommitsParser::new() -> Self`, implementing `Parser`. Mapping: a trailing `!` or a `BREAKING CHANGE:` / `BREAKING-CHANGE:` footer implies major; `feat` implies minor; `fix` implies patch; any other kind implies `None`. An unrecognised header yields a change of kind `other` with bump `None`, keeping the first line as the description so no history is lost.

- [ ] **Step 1: Write the failing test**

In `src/adapters/parser/conventional.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::BumpLevel;
    use crate::domain::commit::Commit;
    use crate::domain::ports::Parser;

    fn commit(message: &str) -> Commit {
        Commit {
            hash: "abc".into(),
            message: message.into(),
            author: "a".into(),
            date: "0".into(),
            changed_paths: vec![],
        }
    }

    #[test]
    fn feat_is_a_minor_change_with_scope() {
        let change = ConventionalCommitsParser::new().parse(&commit("feat(auth): add login"));
        assert_eq!(change.kind, "feat");
        assert_eq!(change.scope.as_deref(), Some("auth"));
        assert_eq!(change.description, "add login");
        assert_eq!(change.bump, BumpLevel::Minor);
        assert!(!change.breaking);
    }

    #[test]
    fn fix_is_a_patch_change() {
        let change = ConventionalCommitsParser::new().parse(&commit("fix: correct rounding"));
        assert_eq!(change.bump, BumpLevel::Patch);
    }

    #[test]
    fn bang_marks_a_breaking_major_change() {
        let change = ConventionalCommitsParser::new().parse(&commit("feat(api)!: drop v1"));
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
    }

    #[test]
    fn breaking_change_footer_marks_a_major_change() {
        let message = "feat: new engine\n\nBREAKING CHANGE: config format changed";
        let change = ConventionalCommitsParser::new().parse(&commit(message));
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
    }

    #[test]
    fn chore_is_a_none_bump() {
        let change = ConventionalCommitsParser::new().parse(&commit("chore: tidy up"));
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.kind, "chore");
    }

    #[test]
    fn unrecognised_message_becomes_other_with_none_bump() {
        let change = ConventionalCommitsParser::new().parse(&commit("just some words"));
        assert_eq!(change.kind, "other");
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.description, "just some words");
    }
}
```

- [ ] **Step 2: Add module wiring**

In `src/adapters/parser/mod.rs`:

```rust
pub mod conventional;
```

In `src/adapters/mod.rs` add:

```rust
pub mod parser;
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib adapters::parser`
Expected: FAIL, `cannot find type ConventionalCommitsParser`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/adapters/parser/conventional.rs`:

```rust
use regex::Regex;

use crate::domain::change::{BumpLevel, Change};
use crate::domain::commit::Commit;
use crate::domain::ports::Parser;

/// Parses messages that follow the Conventional Commits specification.
pub struct ConventionalCommitsParser {
    header: Regex,
}

impl ConventionalCommitsParser {
    pub fn new() -> Self {
        // type, optional (scope), optional !, colon, description.
        let header = Regex::new(
            r"^(?P<kind>[a-zA-Z]+)(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<desc>.+)$",
        )
        .expect("the header pattern is a valid regular expression");
        Self { header }
    }

    fn bump_for(kind: &str, breaking: bool) -> BumpLevel {
        if breaking {
            return BumpLevel::Major;
        }
        match kind {
            "feat" => BumpLevel::Minor,
            "fix" => BumpLevel::Patch,
            _ => BumpLevel::None,
        }
    }
}

impl Default for ConventionalCommitsParser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser for ConventionalCommitsParser {
    fn parse(&self, commit: &Commit) -> Change {
        let first_line = commit.message.lines().next().unwrap_or("").trim();
        let has_breaking_footer = commit.message.contains("BREAKING CHANGE:")
            || commit.message.contains("BREAKING-CHANGE:");

        if let Some(caps) = self.header.captures(first_line) {
            let kind = caps.name("kind").unwrap().as_str().to_string();
            let scope = caps.name("scope").map(|m| m.as_str().to_string());
            let breaking = caps.name("breaking").is_some() || has_breaking_footer;
            let description = caps.name("desc").unwrap().as_str().trim().to_string();
            let bump = Self::bump_for(&kind, breaking);
            return Change {
                kind,
                scope,
                description,
                breaking,
                bump,
                references: vec![],
                commit_hash: commit.hash.clone(),
            };
        }

        Change {
            kind: "other".to_string(),
            scope: None,
            description: first_line.to_string(),
            breaking: false,
            bump: BumpLevel::None,
            references: vec![],
            commit_hash: commit.hash.clone(),
        }
    }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib adapters::parser`
Expected: PASS (6 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/parser src/adapters/mod.rs
git commit -m "✨ feat(parser): add Conventional Commits parser"
```

---

## Task 7: Git tag helper and workspace provider

**Files:**
- Create: `src/adapters/git/tags.rs`
- Create: `src/adapters/git/workspace.rs`
- Create: `src/adapters/git/mod.rs`
- Modify: `src/adapters/mod.rs` (add `pub mod git;`)
- Test: inline tests in `src/adapters/git/workspace.rs` using a temporary repository

**Interfaces:**
- Consumes: `WorkspaceProvider`, `Package`, `DomainError`, `git2`.
- Produces:
  - `latest_version_tag(repo: &git2::Repository, prefix: &str) -> Result<Option<(String, String)>, DomainError>` returning the tag name and version string of the highest semver-parsable tag whose name starts with `prefix`.
  - `struct GitWorkspaceProvider { repo_path: std::path::PathBuf, tag_prefix: String }` with `GitWorkspaceProvider::new(repo_path, tag_prefix)`, implementing `WorkspaceProvider`. `discover` returns a single `Package` named after the repository directory, path `"."`, current version from the latest tag or `"0.0.0"` when there is none.

- [ ] **Step 1: Write the failing test**

In `src/adapters/git/workspace.rs`. This test also exercises `latest_version_tag`. Add a small helper to create commits and tags:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ports::WorkspaceProvider;
    use std::path::Path;

    /// Create an empty commit and return its object id.
    fn commit_empty(repo: &git2::Repository, message: &str) -> git2::Oid {
        let sig = git2::Signature::now("Tester", "tester@example.com").unwrap();
        let tree_id = {
            let mut index = repo.index().unwrap();
            index.write_tree().unwrap()
        };
        let tree = repo.find_tree(tree_id).unwrap();
        let parent = repo.head().ok().and_then(|h| h.target()).map(|oid| repo.find_commit(oid).unwrap());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents).unwrap()
    }

    fn tag_lightweight(repo: &git2::Repository, name: &str, oid: git2::Oid) {
        let obj = repo.find_object(oid, None).unwrap();
        repo.tag_lightweight(name, &obj, false).unwrap();
    }

    fn init_repo(path: &Path) -> git2::Repository {
        git2::Repository::init(path).unwrap()
    }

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
        tag_lightweight(&repo, "v1.0.0", c1);
        let c2 = commit_empty(&repo, "two");
        tag_lightweight(&repo, "v1.2.0", c2);
        let provider = GitWorkspaceProvider::new(dir.path().to_path_buf(), "v".into());
        let packages = provider.discover().unwrap();
        assert_eq!(packages[0].current_version, "1.2.0");
    }
}
```

- [ ] **Step 2: Write `src/adapters/git/tags.rs`**

```rust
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
```

- [ ] **Step 3: Write `src/adapters/git/workspace.rs`**

Above the test module:

```rust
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
```

- [ ] **Step 4: Write `src/adapters/git/mod.rs`**

```rust
pub mod tags;
pub mod workspace;
```

In `src/adapters/mod.rs` add:

```rust
pub mod git;
```

- [ ] **Step 5: Run test to verify it fails, then passes**

Run: `cargo test --lib adapters::git::workspace`
Expected first run (before Steps 2 and 3 exist): FAIL. After implementing: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/git src/adapters/mod.rs
git commit -m "✨ feat(git): resolve current version from tags"
```

---

## Task 8: Git commit source

**Files:**
- Create: `src/adapters/git/source.rs`
- Modify: `src/adapters/git/mod.rs` (add `pub mod source;`)
- Test: inline tests in `src/adapters/git/source.rs` using a temporary repository

**Interfaces:**
- Consumes: `CommitSource`, `Commit`, `Package`, `DomainError`, `latest_version_tag`, `git2`.
- Produces: `struct GitCommitSource { repo_path: std::path::PathBuf, tag_prefix: String }` with `GitCommitSource::new(repo_path, tag_prefix)`, implementing `CommitSource`. `commits_since_release` walks from `HEAD` back to (but excluding) the commit pointed to by the latest version tag, or the entire history when there is no such tag. Each `Commit` carries the changed paths of that commit versus its first parent.

- [ ] **Step 1: Write the failing test**

In `src/adapters/git/source.rs` (reuse the same commit and tag helpers as Task 7; duplicate them in this test module so it is self-contained):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::package::Package;
    use crate::domain::ports::CommitSource;

    fn sig() -> git2::Signature<'static> {
        git2::Signature::now("Tester", "tester@example.com").unwrap()
    }

    /// Commit a single file with the given content, staged into the index.
    fn commit_file(repo: &git2::Repository, path: &str, content: &str, message: &str) -> git2::Oid {
        let workdir = repo.workdir().unwrap();
        std::fs::write(workdir.join(path), content).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(path)).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = sig();
        let parent = repo.head().ok().and_then(|h| h.target()).map(|oid| repo.find_commit(oid).unwrap());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &parents).unwrap()
    }

    fn tag(repo: &git2::Repository, name: &str, oid: git2::Oid) {
        let obj = repo.find_object(oid, None).unwrap();
        repo.tag_lightweight(name, &obj, false).unwrap();
    }

    fn package() -> Package {
        Package { name: "app".into(), path: ".".into(), current_version: "1.0.0".into() }
    }

    #[test]
    fn lists_only_commits_after_the_last_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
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
        let repo = git2::Repository::init(dir.path()).unwrap();
        commit_file(&repo, "a.txt", "1", "feat: first");
        commit_file(&repo, "b.txt", "1", "feat: second");

        let source = GitCommitSource::new(dir.path().to_path_buf(), "v".into());
        let commits = source.commits_since_release(&package()).unwrap();

        assert_eq!(commits.len(), 2);
    }
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --lib adapters::git::source`
Expected: FAIL, `cannot find type GitCommitSource`.

- [ ] **Step 3: Write minimal implementation**

At the top of `src/adapters/git/source.rs`:

```rust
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
```

- [ ] **Step 4: Add module wiring**

In `src/adapters/git/mod.rs` add:

```rust
pub mod source;
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib adapters::git::source`
Expected: PASS (2 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/git/source.rs src/adapters/git/mod.rs
git commit -m "✨ feat(git): list commits since the last release tag"
```

---

## Task 9: Changelog renderer

**Files:**
- Create: `src/adapters/changelog/tera_renderer.rs`
- Create: `src/adapters/changelog/mod.rs`
- Create: `src/adapters/changelog/templates/keep_a_changelog.tera`
- Modify: `src/adapters/mod.rs` (add `pub mod changelog;`)
- Test: inline tests in `src/adapters/changelog/tera_renderer.rs`

**Interfaces:**
- Consumes: `ChangelogRenderer`, `ReleasePlan`, `PackageRelease`, `Change`, `DomainError`, `tera`, `serde`.
- Produces: `struct TeraRenderer { tera: tera::Tera }` with `TeraRenderer::with_default_template() -> Result<Self, DomainError>` and `TeraRenderer::with_template_string(template: &str) -> Result<Self, DomainError>`, implementing `ChangelogRenderer`. It renders the first release of the plan (sub-project A is single-package). Changes are grouped under Keep a Changelog headings: `feat` maps to Added, `fix` maps to Fixed, everything else maps to Changed. Breaking entries are flagged. The template name registered internally is `"changelog"`.

- [ ] **Step 1: Write the default template**

`src/adapters/changelog/templates/keep_a_changelog.tera`:

```tera
## [{{ version }}]
{% for group in groups %}
### {{ group.heading }}
{% for entry in group.entries %}
- {% if entry.breaking %}**BREAKING** {% endif %}{% if entry.scope %}**{{ entry.scope }}:** {% endif %}{{ entry.description }}
{%- endfor %}
{% endfor %}
```

- [ ] **Step 2: Write the failing test**

In `src/adapters/changelog/tera_renderer.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::{BumpLevel, Change};
    use crate::domain::package::{Package, PackageRelease, ReleasePlan};
    use crate::domain::ports::ChangelogRenderer;

    fn change(kind: &str, scope: Option<&str>, description: &str, breaking: bool) -> Change {
        Change {
            kind: kind.into(),
            scope: scope.map(|s| s.into()),
            description: description.into(),
            breaking,
            bump: BumpLevel::Minor,
            references: vec![],
            commit_hash: "h".into(),
        }
    }

    fn plan(changes: Vec<Change>) -> ReleasePlan {
        ReleasePlan {
            releases: vec![PackageRelease {
                package: Package { name: "app".into(), path: ".".into(), current_version: "1.0.0".into() },
                next_version: "1.1.0".into(),
                bump: BumpLevel::Minor,
                changes,
            }],
        }
    }

    #[test]
    fn renders_version_heading_and_grouped_entries() {
        let renderer = TeraRenderer::with_default_template().unwrap();
        let output = renderer
            .render(&plan(vec![
                change("feat", Some("auth"), "add login", false),
                change("fix", None, "correct rounding", false),
            ]))
            .unwrap();

        assert!(output.contains("## [1.1.0]"));
        assert!(output.contains("### Added"));
        assert!(output.contains("**auth:** add login"));
        assert!(output.contains("### Fixed"));
        assert!(output.contains("correct rounding"));
    }

    #[test]
    fn flags_breaking_entries() {
        let renderer = TeraRenderer::with_default_template().unwrap();
        let output = renderer
            .render(&plan(vec![change("feat", None, "drop v1", true)]))
            .unwrap();
        assert!(output.contains("**BREAKING**"));
    }
}
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib adapters::changelog`
Expected: FAIL, `cannot find type TeraRenderer`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/adapters/changelog/tera_renderer.rs`:

```rust
use serde::Serialize;
use tera::{Context, Tera};

use crate::domain::change::Change;
use crate::domain::error::DomainError;
use crate::domain::package::ReleasePlan;
use crate::domain::ports::ChangelogRenderer;

const DEFAULT_TEMPLATE: &str = include_str!("templates/keep_a_changelog.tera");
const TEMPLATE_NAME: &str = "changelog";

#[derive(Serialize)]
struct Entry {
    scope: Option<String>,
    description: String,
    breaking: bool,
}

#[derive(Serialize)]
struct Group {
    heading: String,
    entries: Vec<Entry>,
}

/// Renders changelogs with a Tera template, defaulting to the Keep a Changelog format.
pub struct TeraRenderer {
    tera: Tera,
}

impl TeraRenderer {
    pub fn with_default_template() -> Result<Self, DomainError> {
        Self::with_template_string(DEFAULT_TEMPLATE)
    }

    pub fn with_template_string(template: &str) -> Result<Self, DomainError> {
        let mut tera = Tera::default();
        tera.add_raw_template(TEMPLATE_NAME, template)
            .map_err(|e| DomainError::Render(e.to_string()))?;
        Ok(Self { tera })
    }

    fn heading_for(change: &Change) -> &'static str {
        match change.kind.as_str() {
            "feat" => "Added",
            "fix" => "Fixed",
            _ => "Changed",
        }
    }

    fn group(changes: &[Change]) -> Vec<Group> {
        // Preserve a stable heading order.
        let order = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"];
        let mut groups: Vec<Group> = order
            .iter()
            .map(|h| Group { heading: (*h).to_string(), entries: vec![] })
            .collect();

        for change in changes {
            let heading = Self::heading_for(change);
            if let Some(group) = groups.iter_mut().find(|g| g.heading == heading) {
                group.entries.push(Entry {
                    scope: change.scope.clone(),
                    description: change.description.clone(),
                    breaking: change.breaking,
                });
            }
        }

        groups.retain(|g| !g.entries.is_empty());
        groups
    }
}

impl ChangelogRenderer for TeraRenderer {
    fn render(&self, plan: &ReleasePlan) -> Result<String, DomainError> {
        let release = plan
            .releases
            .first()
            .ok_or_else(|| DomainError::Render("release plan has no package".to_string()))?;

        let mut context = Context::new();
        context.insert("version", &release.next_version);
        context.insert("groups", &Self::group(&release.changes));

        self.tera
            .render(TEMPLATE_NAME, &context)
            .map_err(|e| DomainError::Render(e.to_string()))
    }
}
```

- [ ] **Step 5: Add module wiring**

In `src/adapters/changelog/mod.rs`:

```rust
pub mod tera_renderer;
```

In `src/adapters/mod.rs` add:

```rust
pub mod changelog;
```

- [ ] **Step 6: Run test to verify it passes**

Run: `cargo test --lib adapters::changelog`
Expected: PASS (2 tests).

- [ ] **Step 7: Commit**

```bash
git add src/adapters/changelog src/adapters/mod.rs
git commit -m "✨ feat(changelog): render Keep a Changelog output with Tera"
```

---

## Task 10: Git release executor

**Files:**
- Create: `src/adapters/git/executor.rs`
- Modify: `src/adapters/git/mod.rs` (add `pub mod executor;`)
- Test: inline tests in `src/adapters/git/executor.rs` using a temporary repository

**Interfaces:**
- Consumes: `ReleaseExecutor`, `ExecuteOptions`, `ReleasePlan`, `DomainError`, `git2`.
- Produces: `struct GitReleaseExecutor { repo_path: std::path::PathBuf, tag_prefix: String, changelog_path: std::path::PathBuf }` with `GitReleaseExecutor::new(repo_path, tag_prefix, changelog_path)`, implementing `ReleaseExecutor`. `execute` does nothing when the plan is empty or `dry_run` is set. Otherwise it prepends the changelog section to the changelog file; then, unless `no_git` is set, it stages the changelog, creates a commit `chore(release): <version>`, and creates a lightweight tag `<prefix><version>` on that commit. The tag is created last so a partial run never leaves a tag.

- [ ] **Step 1: Write the failing test**

In `src/adapters/git/executor.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::BumpLevel;
    use crate::domain::package::{Package, PackageRelease, ReleasePlan};
    use crate::domain::ports::{ExecuteOptions, ReleaseExecutor};

    fn sig() -> git2::Signature<'static> {
        git2::Signature::now("Tester", "tester@example.com").unwrap()
    }

    fn commit_file(repo: &git2::Repository, path: &str, content: &str, message: &str) -> git2::Oid {
        let workdir = repo.workdir().unwrap();
        std::fs::write(workdir.join(path), content).unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(std::path::Path::new(path)).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let signature = sig();
        let parent = repo.head().ok().and_then(|h| h.target()).map(|oid| repo.find_commit(oid).unwrap());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &signature, &signature, message, &tree, &parents).unwrap()
    }

    fn plan() -> ReleasePlan {
        ReleasePlan {
            releases: vec![PackageRelease {
                package: Package { name: "app".into(), path: ".".into(), current_version: "1.0.0".into() },
                next_version: "1.1.0".into(),
                bump: BumpLevel::Minor,
                changes: vec![],
            }],
        }
    }

    #[test]
    fn dry_run_writes_nothing_and_creates_no_tag() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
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
        let repo = git2::Repository::init(dir.path()).unwrap();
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
        let repo = git2::Repository::init(dir.path()).unwrap();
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
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --lib adapters::git::executor`
Expected: FAIL, `cannot find type GitReleaseExecutor`.

- [ ] **Step 3: Write minimal implementation**

At the top of `src/adapters/git/executor.rs`:

```rust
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
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let combined = if existing.is_empty() {
        section.to_string()
    } else {
        format!("{section}\n{existing}")
    };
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

        let repo = git2::Repository::open(&self.repo_path)
            .map_err(|e| DomainError::Git(e.to_string()))?;

        // Stage the changelog file relative to the working directory.
        let changelog_relative = self
            .changelog_path
            .strip_prefix(&self.repo_path)
            .unwrap_or(&self.changelog_path);
        let mut index = repo.index().map_err(|e| DomainError::Git(e.to_string()))?;
        index
            .add_path(changelog_relative)
            .map_err(|e| DomainError::Git(e.to_string()))?;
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
        let object = repo
            .find_object(commit_oid, None)
            .map_err(|e| DomainError::Git(e.to_string()))?;
        repo.tag_lightweight(&tag_name, &object, false)
            .map_err(|e| DomainError::Git(e.to_string()))?;

        Ok(())
    }
}
```

- [ ] **Step 4: Add module wiring**

In `src/adapters/git/mod.rs` add:

```rust
pub mod executor;
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib adapters::git::executor`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/git/executor.rs src/adapters/git/mod.rs
git commit -m "✨ feat(git): write changelog, commit and tag on release"
```

---

## Task 11: Configuration

**Files:**
- Create: `src/config/mod.rs`
- Modify: `src/lib.rs` (add `pub mod config;`)
- Test: inline tests in `src/config/mod.rs`

**Interfaces:**
- Consumes: `serde`, `toml`, `DomainError`.
- Produces:
  - `struct Config { project: ProjectConfig, parser: ParserConfig, versioning: VersioningConfig, changelog: ChangelogConfig }` deriving `Debug, Clone, Deserialize`, with `#[serde(default)]` on every section.
  - `struct ProjectConfig { tag_prefix: String }` (default `"v"`).
  - `struct ParserConfig { preset: String }` (default `"conventional-commits"`).
  - `struct VersioningConfig { scheme: String }` (default `"semver"`).
  - `struct ChangelogConfig { template: String, output: String }` (defaults `"keep-a-changelog"` and `"CHANGELOG.md"`).
  - `Config::load(path: &std::path::Path) -> Result<Config, DomainError>` reading and parsing a TOML file.
  - `Config::default() -> Config`.

- [ ] **Step 1: Write the failing test**

In `src/config/mod.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_to_a_minimal_file() {
        let toml = r#"
            [project]
            tag_prefix = "release-"
        "#;
        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.project.tag_prefix, "release-");
        assert_eq!(config.parser.preset, "conventional-commits");
        assert_eq!(config.versioning.scheme, "semver");
        assert_eq!(config.changelog.template, "keep-a-changelog");
        assert_eq!(config.changelog.output, "CHANGELOG.md");
    }

    #[test]
    fn an_empty_document_is_all_defaults() {
        let config: Config = toml::from_str("").unwrap();
        assert_eq!(config.project.tag_prefix, "v");
    }

    #[test]
    fn load_reads_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unduler.toml");
        std::fs::write(&path, "[changelog]\noutput = \"HISTORY.md\"\n").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.changelog.output, "HISTORY.md");
    }
}
```

- [ ] **Step 2: Add module wiring**

In `src/lib.rs` add:

```rust
pub mod config;
```

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --lib config`
Expected: FAIL, `cannot find type Config`.

- [ ] **Step 4: Write minimal implementation**

At the top of `src/config/mod.rs`:

```rust
use std::path::Path;

use serde::Deserialize;

use crate::domain::error::DomainError;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub project: ProjectConfig,
    #[serde(default)]
    pub parser: ParserConfig,
    #[serde(default)]
    pub versioning: VersioningConfig,
    #[serde(default)]
    pub changelog: ChangelogConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_tag_prefix")]
    pub tag_prefix: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParserConfig {
    #[serde(default = "default_parser_preset")]
    pub preset: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersioningConfig {
    #[serde(default = "default_versioning_scheme")]
    pub scheme: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChangelogConfig {
    #[serde(default = "default_changelog_template")]
    pub template: String,
    #[serde(default = "default_changelog_output")]
    pub output: String,
}

fn default_tag_prefix() -> String {
    "v".to_string()
}
fn default_parser_preset() -> String {
    "conventional-commits".to_string()
}
fn default_versioning_scheme() -> String {
    "semver".to_string()
}
fn default_changelog_template() -> String {
    "keep-a-changelog".to_string()
}
fn default_changelog_output() -> String {
    "CHANGELOG.md".to_string()
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self { tag_prefix: default_tag_prefix() }
    }
}
impl Default for ParserConfig {
    fn default() -> Self {
        Self { preset: default_parser_preset() }
    }
}
impl Default for VersioningConfig {
    fn default() -> Self {
        Self { scheme: default_versioning_scheme() }
    }
}
impl Default for ChangelogConfig {
    fn default() -> Self {
        Self {
            template: default_changelog_template(),
            output: default_changelog_output(),
        }
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            project: ProjectConfig::default(),
            parser: ParserConfig::default(),
            versioning: VersioningConfig::default(),
            changelog: ChangelogConfig::default(),
        }
    }
}

impl Config {
    /// Read and parse an `unduler.toml` file.
    pub fn load(path: &Path) -> Result<Config, DomainError> {
        let text = std::fs::read_to_string(path).map_err(|e| DomainError::Io(e.to_string()))?;
        toml::from_str(&text).map_err(|e| DomainError::Io(e.to_string()))
    }
}
```

- [ ] **Step 5: Run test to verify it passes**

Run: `cargo test --lib config`
Expected: PASS (3 tests).

- [ ] **Step 6: Commit**

```bash
git add src/config src/lib.rs
git commit -m "✨ feat(config): load unduler.toml with defaults"
```

---

## Task 12: Command-line interface, composition root, and end-to-end test

**Files:**
- Create: `src/cli/mod.rs`
- Modify: `src/main.rs` (call `unduler::cli::run()`)
- Modify: `src/lib.rs` (add `pub mod cli;`)
- Test: `tests/e2e.rs`

**Interfaces:**
- Consumes: every adapter and the planner, plus `Config`.
- Produces: `unduler::cli::run() -> anyhow::Result<()>`. Subcommands: `preview`, `release` (flags `--dry-run`, `--no-git`), `changelog`, `init`. The composition root selects adapters from the configuration; sub-project A supports `preset = "conventional-commits"`, `scheme = "semver"`, `template = "keep-a-changelog"`, and errors clearly on any other value.

- [ ] **Step 1: Write the composition root and command-line interface**

`src/cli/mod.rs`:

```rust
use std::path::{Path, PathBuf};

use anyhow::{bail, Context as _, Result};
use clap::{Parser as ClapParser, Subcommand};

use crate::adapters::changelog::tera_renderer::TeraRenderer;
use crate::adapters::git::executor::GitReleaseExecutor;
use crate::adapters::git::source::GitCommitSource;
use crate::adapters::git::workspace::GitWorkspaceProvider;
use crate::adapters::parser::conventional::ConventionalCommitsParser;
use crate::adapters::version::semver_scheme::SemverScheme;
use crate::config::Config;
use crate::core::planner::plan_release;
use crate::domain::package::ReleasePlan;
use crate::domain::ports::{
    ChangelogRenderer, CommitSource, ExecuteOptions, Parser, ReleaseExecutor, VersionScheme,
    WorkspaceProvider,
};

#[derive(ClapParser)]
#[command(name = "unduler", version, about = "An unopinionated release engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compute and print the next version and a changelog preview. Read-only.
    Preview,
    /// Apply the release: write changelog, commit and tag.
    Release {
        /// Compute everything but apply no side effect.
        #[arg(long)]
        dry_run: bool,
        /// Write files but do not commit or tag.
        #[arg(long)]
        no_git: bool,
    },
    /// Render the changelog for the pending release without changing any version.
    Changelog,
    /// Create a starter unduler.toml in the current directory.
    Init,
}

const CONFIG_FILE: &str = "unduler.toml";

const STARTER_CONFIG: &str = r#"[project]
tag_prefix = "v"

[parser]
preset = "conventional-commits"

[versioning]
scheme = "semver"

[changelog]
template = "keep-a-changelog"
output = "CHANGELOG.md"
"#;

/// Selected adapters for a run, wired from the configuration.
struct Pipeline {
    workspace: Box<dyn WorkspaceProvider>,
    source: Box<dyn CommitSource>,
    parser: Box<dyn Parser>,
    scheme: Box<dyn VersionScheme>,
    renderer: Box<dyn ChangelogRenderer>,
    executor: GitReleaseExecutor,
}

fn build_pipeline(repo_path: &Path, config: &Config) -> Result<Pipeline> {
    if config.parser.preset != "conventional-commits" {
        bail!(
            "unsupported parser preset '{}'; sub-project A supports 'conventional-commits'",
            config.parser.preset
        );
    }
    if config.versioning.scheme != "semver" {
        bail!(
            "unsupported versioning scheme '{}'; sub-project A supports 'semver'",
            config.versioning.scheme
        );
    }
    if config.changelog.template != "keep-a-changelog" {
        bail!(
            "unsupported changelog template '{}'; sub-project A supports 'keep-a-changelog'",
            config.changelog.template
        );
    }

    let prefix = config.project.tag_prefix.clone();
    Ok(Pipeline {
        workspace: Box::new(GitWorkspaceProvider::new(repo_path.to_path_buf(), prefix.clone())),
        source: Box::new(GitCommitSource::new(repo_path.to_path_buf(), prefix.clone())),
        parser: Box::new(ConventionalCommitsParser::new()),
        scheme: Box::new(SemverScheme),
        renderer: Box::new(TeraRenderer::with_default_template()?),
        executor: GitReleaseExecutor::new(
            repo_path.to_path_buf(),
            prefix,
            repo_path.join(&config.changelog.output),
        ),
    })
}

/// Compute the single-package release plan.
fn compute_plan(pipeline: &Pipeline) -> Result<ReleasePlan> {
    let packages = pipeline.workspace.discover()?;
    let package = packages
        .into_iter()
        .next()
        .context("no package discovered in the repository")?;
    let commits = pipeline.source.commits_since_release(&package)?;
    let release = plan_release(&package, &commits, pipeline.parser.as_ref(), pipeline.scheme.as_ref())?;
    Ok(ReleasePlan { releases: vec![release] })
}

fn load_config(repo_path: &Path) -> Result<Config> {
    let path = repo_path.join(CONFIG_FILE);
    if path.exists() {
        Config::load(&path).with_context(|| format!("reading {}", path.display()))
    } else {
        Ok(Config::default())
    }
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    let repo_path = std::env::current_dir()?;

    match cli.command {
        Command::Init => {
            let path = repo_path.join(CONFIG_FILE);
            if path.exists() {
                bail!("{} already exists", path.display());
            }
            std::fs::write(&path, STARTER_CONFIG)?;
            println!("Created {}", path.display());
            Ok(())
        }
        Command::Preview => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            let release = &plan.releases[0];
            println!(
                "{}: {} -> {}",
                release.package.name, release.package.current_version, release.next_version
            );
            println!();
            println!("{}", pipeline.renderer.render(&plan)?);
            Ok(())
        }
        Command::Changelog => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            println!("{}", pipeline.renderer.render(&plan)?);
            Ok(())
        }
        Command::Release { dry_run, no_git } => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            let section = pipeline.renderer.render(&plan)?;
            let options = ExecuteOptions { dry_run, no_git };
            pipeline.executor.execute(&plan, &section, options)?;
            let release = &plan.releases[0];
            if dry_run {
                println!("[dry run] would release {}", release.next_version);
            } else {
                println!("Released {}", release.next_version);
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 2: Wire the module and the binary**

In `src/lib.rs` add:

```rust
pub mod cli;
```

Replace `src/main.rs` with:

```rust
fn main() -> anyhow::Result<()> {
    unduler::cli::run()
}
```

- [ ] **Step 3: Build to verify everything compiles**

Run: `cargo build`
Expected: compiles with no error.

- [ ] **Step 4: Write the end-to-end test**

`tests/e2e.rs`:

```rust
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
```

- [ ] **Step 5: Run the whole test suite**

Run: `cargo test`
Expected: PASS, all unit tests and both end-to-end tests.

- [ ] **Step 6: Manual smoke check (optional but recommended)**

Run inside a scratch git repository with at least one `feat:` commit since the last tag:

```bash
cargo run -- preview
```

Expected: prints the next version and a Keep a Changelog preview.

- [ ] **Step 7: Commit**

```bash
git add src/cli src/main.rs src/lib.rs tests/e2e.rs
git commit -m "✨ feat(cli): wire preview, release, changelog and init commands"
```

---

## Self-Review

**1. Spec coverage** (against `docs/superpowers/specs/2026-07-02-unduler-core-design.md`):

- Configuration file `unduler.toml`, git-tag version source, tag prefix: Task 11, Task 7.
- CommitSource git adapter with changed paths: Task 8.
- Single-package WorkspaceProvider: Task 7.
- Conventional Commits parser, unparseable to "other": Task 6.
- Semantic versioning scheme: Task 5.
- ReleasePlan pure computation and nothing-to-release outcome: Task 4, handled in the command-line interface in Task 12.
- Keep a Changelog Tera renderer: Task 9.
- ReleaseExecutor with changelog write, commit, tag, tag-last ordering, dry-run: Task 10.
- Command-line interface `preview`, `release` (`--dry-run`, `--no-git`), `changelog`, `init`: Task 12.
- Error handling: missing config falls back to defaults (Task 12); malformed config errors (Task 11); unparseable commit retained (Task 6); nothing-to-release is a clean exit (Task 12).
- Testing strategy: pure core with fakes (Task 4), adapters with temporary repositories (Tasks 7, 8, 10), end-to-end (Task 12).

All spec sections map to a task.

**2. Placeholder scan:** No "TBD", "TODO", or "add error handling" placeholders. Every code step contains complete code.

**3. Type consistency check:**
- `plan_release` signature is identical in Task 4 (definition) and Task 12 (call).
- `TeraRenderer::with_default_template` and `render` match between Task 9 and Task 12.
- `GitWorkspaceProvider::new`, `GitCommitSource::new`, `GitReleaseExecutor::new` signatures match between their tasks and Task 12.
- `ExecuteOptions { dry_run, no_git }` fields match between Task 3, Task 10, and Task 12.
- `ReleasePlan { releases: Vec<PackageRelease> }` and `PackageRelease` fields are consistent across Tasks 3, 4, 9, 10, 12.
- `Config` and its sections match between Task 11 and Task 12.

No inconsistencies found.

---

## Execution Handoff

Plan complete. Two execution options are offered after this document is committed.
