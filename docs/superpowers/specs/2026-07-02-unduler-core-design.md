# Unduler Core Design (Sub-project A: single-package release pipeline)

- Date: 2026-07-02
- Status: Draft, awaiting review
- Scope of this document: sub-project A of the Unduler minimum viable product

## 1. Context and vision

Existing release tooling (semantic-release, release-please, standard-version and
its maintained fork commit-and-tag-version, git-cliff, changesets) shares one
recurring pain point: it is opinionated. Most tools hardcode a commit
convention (usually Conventional Commits with the Angular preset), a versioning
scheme (usually semantic versioning) and a changelog format. Users whose
convention is not covered are forced to bend their workflow or abandon the tool.

Unduler is a release engine that is deliberately not opinionated. Every decision
that carries an opinion is externalised behind a port and provided by an adapter:

- the commit message convention,
- the versioning scheme,
- the changelog format,
- the way a workspace is split into packages.

Unduler ships useful default adapters, but the user can select a different one,
combine several, or write their own when no adapter covers their convention.

### Positioning

Unduler is a single native binary written in Rust, in the spirit of git-cliff:
fast, language-agnostic with respect to the target project, no runtime
dependency to install. Unlike git-cliff it covers both the next version number
and the changelog, and it exposes a real extensibility model rather than
configuration alone.

### Extensibility model (three tiers)

Extensibility follows a progressive-disclosure ladder, so that the promise "use a
plugin, or write your own if none handles your convention" holds at every level
of effort:

1. Declarative configuration (TOML). Regular-expression rules that map a commit
   to a bump level and a changelog group. Covers the majority of cases and
   requires no code.
2. Embedded script (Rhai). Rhai is a scripting language native to Rust,
   sandboxed, with no external runtime. A plugin is a small `.rhai` file. This
   is the escape hatch when regular expressions are not enough.
3. External process or WebAssembly. Deferred (you are not going to need it yet).
   To be added only if a real need to write a plugin in another language
   emerges.

Tier 1 (declarative) is designed into the port interfaces from the start.
Tier 2 (Rhai) and tier 3 are out of scope for sub-project A and belong to
sub-project B.

## 2. Ubiquitous language and domain model

- Commit: a raw version-control commit. Fields: hash, message, author, date,
  changed file paths.
- Change: the semantic interpretation of a commit for the purpose of a release.
  Fields: kind (for example feat, fix), scope, description, breaking flag, bump
  level, references (issues or tickets), a link back to the originating Commit.
- BumpLevel: an ordered value, none is less than patch is less than minor is
  less than major. Aggregating several bump levels yields the maximum.
- Package: a releasable unit. Fields: name, path, current version, dependencies,
  version scheme. In sub-project A there is exactly one package: the repository
  root.
- ReleasePlan (aggregate root): the computed result before any side effect is
  applied. For each package it holds the current version, the next version, the
  ordered list of Changes and the reason for the bump.
- Changelog: the rendered artefact produced from a ReleasePlan.

The ReleasePlan is the central seam of the design. Computing the plan is pure and
has no side effect, and can be tested through the public interface with in-memory
Commits. Executing the plan (writing files, creating a git tag) is a separate
concern. This separation is a light form of command and query responsibility
segregation and gives a functional core with an imperative shell.

## 3. Architecture: ports and adapters

The full target pipeline, across all sub-projects, is:

```
[WorkspaceProvider] -> [CommitSource] -> [Attribution] -> [Parser]
    -> [VersionScheme] -> ReleasePlan -> [ChangelogRenderer] -> [ReleaseExecutor]
```

| Port              | Responsibility                                                    | Sub-project                                |
|-------------------|-------------------------------------------------------------------|--------------------------------------------|
| WorkspaceProvider | discover packages, current versions, dependency graph             | C (a trivial single-package provider in A) |
| CommitSource      | list commits since the baseline, with changed paths               | A                                          |
| Attribution       | map a commit to the affected package or packages                  | C                                          |
| Parser            | turn a Commit into a Change                                       | A (single parser), B (composable)          |
| VersionScheme     | apply a bump level to the current version to get the next version | A (semver), B (calver)                     |
| ChangelogRenderer | render a ReleasePlan into text                                    | A                                          |
| ReleaseExecutor   | apply the plan: bump manifests, write changelog, commit, tag      | A (git tag), later (GitHub, npm)           |

Every port is an interface (a Rust trait). Adapters are concrete
implementations. The composition root wires the selected adapters together from
the configuration.

## 4. Scope of this document (sub-project A)

Sub-project A delivers one complete vertical slice: a single-package project,
from git history to a created tag and a written changelog. It proves the whole
pipeline end to end with one adapter per port.

In scope for A:

- CommitSource: a git adapter.
- WorkspaceProvider: a single-package provider (the repository root).
- Parser: one built-in Conventional Commits parser. The Parser trait is designed
  to allow composition later (sub-project B), but only one parser ships in A.
- VersionScheme: semantic versioning.
- ChangelogRenderer: a Tera template with one default template.
- ReleaseExecutor: bump the recorded version, write or update the changelog file,
  create a git commit and a git tag.
- Command-line interface: `preview`, `release`, `changelog`, `init`.
- Configuration file: `unduler.toml`.

Out of scope for A (see section 9): composable parsers, gitmoji, calver, the Rhai
escape hatch, monorepo support, GitHub or npm publishing.

## 5. Detailed design of sub-project A

### 5.1 Configuration file

The configuration lives in `unduler.toml` at the repository root. Minimal shape
for sub-project A:

```toml
[project]
# the current version is read from, and written as, a git tag.
tag_prefix = "v"

[parser]
preset = "conventional-commits"

[versioning]
scheme = "semver"

[changelog]
template = "keep-a-changelog"   # a built-in name, or a path to a custom Tera template
output = "CHANGELOG.md"
```

In sub-project A the current version is read exclusively from git tags: the most
recent tag matching the prefix. This tag also defines the release baseline, since
the set of commits considered is the commits since that tag. A version file
strategy is intentionally not part of A; it can be added later without changing
the port, because the version source sits behind the WorkspaceProvider.

### 5.2 CommitSource (git adapter)

Lists commits from the baseline (the last release tag, or the repository root if
there is none) to HEAD. Each Commit carries hash, full message, author, date and
the list of changed paths. The changed paths are collected in A even though
attribution is not used yet, so that the git adapter does not need to change for
sub-project C.

### 5.3 Parser (Conventional Commits)

Parses a Commit message into a Change:

- kind, scope and description are taken from the `type(scope): description`
  header,
- the breaking flag is set from a trailing exclamation mark or a
  `BREAKING CHANGE:` footer,
- the bump level is derived from the kind and the breaking flag through a
  configurable mapping (breaking maps to major, feat maps to minor, fix maps to
  patch, everything else maps to none by default).

The Parser is defined as a trait so that sub-project B can introduce composable
parsers (a gitmoji brick chained with the Conventional Commits parser). In A
there is a single implementation. A commit that the parser cannot classify
produces a Change with a none bump level and is retained for the changelog under
an "other" group, rather than being dropped, so that no history is silently lost.

### 5.4 VersionScheme (semantic versioning)

Applies the aggregated bump level to the current version:

- major increments the major component and resets minor and patch,
- minor increments the minor component and resets patch,
- patch increments the patch component,
- none leaves the version unchanged and signals that there is nothing to
  release.

The VersionScheme is a trait so that calendar versioning can be added in
sub-project B without touching the core.

### 5.5 ReleasePlan

The core service takes the list of Changes and the current version, aggregates
the bump levels (maximum), asks the VersionScheme for the next version, and
returns a ReleasePlan. This computation is pure. If the aggregated bump level is
none, the plan reports that there is nothing to release, and `release` becomes a
no-op that exits cleanly.

### 5.6 ChangelogRenderer (Tera)

Renders the ReleasePlan into text with a Tera template. The default template
follows the Keep a Changelog format (keepachangelog.com): a section per released
version, with entries grouped under the standard headings Added, Changed,
Deprecated, Removed, Fixed and Security, and breaking changes highlighted. The
Conventional Commits kinds are mapped to these headings (for example feat maps to
Added, fix maps to Fixed). A custom Tera template path can be supplied through the
configuration. The renderer produces the changelog section for the new version;
the executor is responsible for prepending it to the existing changelog file.

### 5.7 ReleaseExecutor (git)

Applies a ReleasePlan:

1. prepend the rendered changelog section to the changelog file,
2. create a git commit containing the changelog change,
3. create a git tag for the new version using the configured prefix; this tag is
   the recorded version, so there is no separate version file to write in A.

Every step is skipped when `--dry-run` is set. The executor never pushes to a
remote in sub-project A.

### 5.8 Command-line interface

- `unduler preview`: compute and print the ReleasePlan, including the next
  version and a preview of the changelog. Read-only by nature.
- `unduler release`: execute the plan. Flags: `--dry-run` (compute and print the
  actions without applying them), `--no-git` (write files but do not commit or
  tag).
- `unduler changelog`: render and print or write the changelog without changing
  any version.
- `unduler init`: scaffold an `unduler.toml` with the default adapters.

## 6. Error handling

- A missing `unduler.toml` is not an error: the built-in default adapters apply,
  so Unduler works out of the box. A malformed `unduler.toml` fails fast with a
  clear message. (`unduler init` scaffolds a starter configuration when the user
  wants to customise it.)
- An unparseable commit does not abort the run; it is retained under the "other"
  group with a none bump level.
- A nothing-to-release outcome is a normal, successful exit, not an error.
- Any failure in the executor (for example a git command failure) stops before
  creating the tag, so that a partial release is avoided. The order of executor
  steps is chosen so that the tag, the irreversible step, is last.

## 7. Testing strategy

Test-driven development, classical style, verifying behaviour through the public
interface.

- The functional core (parser, bump aggregation, version scheme, ReleasePlan
  computation) is tested with in-memory Commits and no real git repository.
- Each port has a contract test that every adapter must satisfy.
- The git adapters (CommitSource and ReleaseExecutor) have a small number of
  integration tests that run against a temporary git repository created in a
  test fixture.
- A single end-to-end test exercises `preview` and `release` on a temporary
  repository and asserts the resulting tag and changelog.

## 8. Rust module layout (initial)

The layout follows the ports-and-adapters separation and keeps each module
focused:

- `domain`: Commit, Change, BumpLevel, Package, ReleasePlan, and the port traits.
- `core`: the pure plan computation service.
- `adapters/git`: CommitSource and ReleaseExecutor.
- `adapters/parser`: the Conventional Commits parser.
- `adapters/version`: the semantic versioning scheme.
- `adapters/changelog`: the Tera renderer and default template.
- `config`: parsing of `unduler.toml`.
- `cli`: the command-line interface and the composition root that wires adapters
  from the configuration.

## 9. Out of scope and roadmap

Sub-project A converges toward the full minimum viable product through two
further sub-projects, each with its own specification, plan and implementation:

- Sub-project B, extensibility: composable parsers (an orthogonal gitmoji brick,
  a Conventional Commits brick, and the three pre-wired presets gitmoji,
  conventional-commits and gitmoji-conventional), calendar versioning, and the
  Rhai scripting escape hatch for custom logic on any port.
- Sub-project C, monorepo: a WorkspaceProvider that discovers packages, an
  Attribution port that maps commits to packages by path, per-package release
  plans, and configurable dependency propagation (independent by default, with
  optional linked or fixed grouping and internal dependency bumping).

## 10. Resolved decisions

- Version source for A: git tags only. A version file strategy is deferred and
  can be added later behind the WorkspaceProvider without breaking the port.
- Default changelog template: the Keep a Changelog format
  (keepachangelog.com), with Conventional Commits kinds mapped to its standard
  headings.
- Read-only command name: `preview`. It is the clearest for the broadest
  audience, carries no jargon, and does not collide with the `--version` flag the
  way a `version` command would.
