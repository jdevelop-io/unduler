# Composable Parsers (Sub-project B1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user compose orthogonal parsing bricks and select one of three presets (`conventional-commits`, `gitmoji`, `gitmoji-conventional`) so that a leading gitmoji can drive the change kind and bump level.

**Architecture:** Introduce a `ParserBrick` refining a shared `ParseContext` (remaining header text plus an accumulating `Change`). A `ComposedParser` folds bricks in order and implements the existing `Parser` port. The Conventional Commits parser becomes a brick; a new gitmoji brick reads a leading emoji. Refinement rules are enforced centrally: structural fields (kind, scope, description) follow last-brick-wins, while bump is monotonic and breaking is a logical OR. The composition root resolves preset or bricks into a `ComposedParser`.

**Tech Stack:** Rust 2021, `regex`, `serde`/`toml` (config), `thiserror` (`DomainError`). Ports and adapters layout already in place.

## Global Constraints

- Rust edition 2021, `rust-version = "1.74"`.
- No new crate dependencies. Emoji detection is done with the standard library only.
- The `domain` layer stays free of `serde`, `regex` and any third-party parsing concern. `ParserBrick`, `ParseContext`, `ComposedParser` and the gitmoji brick all live under `src/adapters/parser/`.
- The `Parser` port (`fn parse(&self, commit: &Commit) -> Change`) and the `Change` model do not change.
- The Parser port invariant holds: parsing a commit never fails. An unrecognised commit stays kind `"other"` with a `None` bump.
- Configuration errors fail fast with a clear message listing valid values.
- Commit messages follow gitmoji + Conventional Commits: `<emoji> <type>(<scope>): <summary>`. Write all content in English, no em-dashes.

---

## File Structure

- `src/adapters/parser/mod.rs` — MODIFY. Add `ParserBrick`, `ParseContext`, `ComposedParser`, and the resolution functions (`resolve_bricks`, `expand_preset`, `build_brick`). Declare the `gitmoji` submodule.
- `src/adapters/parser/conventional.rs` — MODIFY. Replace `ConventionalCommitsParser` (a `Parser`) with `ConventionalBrick` (a `ParserBrick`).
- `src/adapters/parser/gitmoji.rs` — CREATE. `GitmojiBrick`, its built-in table, emoji matching, override merging.
- `src/config/mod.rs` — MODIFY. `ParserConfig` gains `preset: Option<String>`, `bricks: Option<Vec<String>>`, `gitmoji: HashMap<String, GitmojiRule>`; add the `GitmojiRule` type.
- `src/domain/error.rs` — MODIFY. Add a `Config(String)` variant.
- `src/cli/mod.rs` — MODIFY. Replace the parser branch of `build_pipeline` with a `build_parser` that calls `resolve_bricks`.
- `tests/e2e.rs` — MODIFY. Add an end-to-end case exercising the `gitmoji` preset.

---

### Task 1: The refining pipeline (ParserBrick, ParseContext, ComposedParser)

Introduce the composition engine with its refinement helpers. No real brick yet: the tests use inline fake bricks. This locks the seeding, folding order, description fallback, monotonic bump and OR-breaking behaviour.

**Files:**
- Modify: `src/adapters/parser/mod.rs`
- Test: `src/adapters/parser/mod.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `crate::domain::change::{BumpLevel, Change}`, `crate::domain::commit::Commit`, `crate::domain::ports::Parser`.
- Produces:
  - `pub struct ParseContext<'a> { pub commit: &'a Commit, pub header: String, pub change: Change }`
  - `impl ParseContext<'_>` methods: `set_kind(impl Into<String>)`, `set_scope(Option<String>)` (ignores `None`), `set_description(impl Into<String>)`, `raise_bump(BumpLevel)` (monotonic max), `mark_breaking()`, `add_reference(String)`.
  - `pub trait ParserBrick { fn refine(&self, ctx: &mut ParseContext); }`
  - `pub struct ComposedParser` with `pub fn new(bricks: Vec<Box<dyn ParserBrick>>) -> Self` and `impl Parser for ComposedParser`.

- [ ] **Step 1: Write the failing test**

Add to the top of `src/adapters/parser/mod.rs`, keeping the existing `pub mod conventional;` line:

```rust
pub mod conventional;

use crate::domain::change::{BumpLevel, Change};
use crate::domain::commit::Commit;
use crate::domain::ports::Parser;

/// Working state threaded through the brick pipeline.
pub struct ParseContext<'a> {
    pub commit: &'a Commit,
    /// The header text still to be interpreted. Seeded with the first line.
    pub header: String,
    /// The accumulating result.
    pub change: Change,
}

impl ParseContext<'_> {
    pub fn set_kind(&mut self, kind: impl Into<String>) {
        self.change.kind = kind.into();
    }

    /// Overwrite the scope only when the brick actually has one.
    pub fn set_scope(&mut self, scope: Option<String>) {
        if scope.is_some() {
            self.change.scope = scope;
        }
    }

    pub fn set_description(&mut self, description: impl Into<String>) {
        self.change.description = description.into();
    }

    /// Bump is monotonic: a brick may raise it, never lower it.
    pub fn raise_bump(&mut self, bump: BumpLevel) {
        self.change.bump = self.change.bump.max(bump);
    }

    /// Breaking is a logical OR: once true it never returns to false.
    pub fn mark_breaking(&mut self) {
        self.change.breaking = true;
    }

    pub fn add_reference(&mut self, reference: String) {
        self.change.references.push(reference);
    }
}

/// One orthogonal interpretation rule. Consumes what it understands,
/// refines the change, and leaves the rest for the next brick.
pub trait ParserBrick {
    fn refine(&self, ctx: &mut ParseContext);
}

/// Folds a list of bricks over a commit to produce a single change.
pub struct ComposedParser {
    bricks: Vec<Box<dyn ParserBrick>>,
}

impl ComposedParser {
    pub fn new(bricks: Vec<Box<dyn ParserBrick>>) -> Self {
        Self { bricks }
    }
}

impl Parser for ComposedParser {
    fn parse(&self, commit: &Commit) -> Change {
        let first_line = commit.message.lines().next().unwrap_or("").trim();
        let mut ctx = ParseContext {
            commit,
            header: first_line.to_string(),
            change: Change {
                kind: "other".to_string(),
                scope: None,
                description: String::new(),
                breaking: false,
                bump: BumpLevel::None,
                references: vec![],
                commit_hash: commit.hash.clone(),
            },
        };
        for brick in &self.bricks {
            brick.refine(&mut ctx);
        }
        // No brick set a description: fall back to the remaining header,
        // so that no history is silently lost.
        if ctx.change.description.is_empty() {
            ctx.change.description = ctx.header.trim().to_string();
        }
        ctx.change
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::change::{BumpLevel, Change};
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

    /// A brick that raises the bump to a fixed level and sets a kind.
    struct FixedBrick {
        kind: &'static str,
        bump: BumpLevel,
        breaking: bool,
    }

    impl ParserBrick for FixedBrick {
        fn refine(&self, ctx: &mut ParseContext) {
            ctx.set_kind(self.kind);
            ctx.raise_bump(self.bump);
            if self.breaking {
                ctx.mark_breaking();
            }
        }
    }

    #[test]
    fn empty_pipeline_yields_other_with_the_first_line_as_description() {
        let parser = ComposedParser::new(vec![]);
        let change = parser.parse(&commit("just some words"));
        assert_eq!(change.kind, "other");
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.description, "just some words");
    }

    #[test]
    fn a_later_brick_cannot_lower_the_bump() {
        // Major first, then a brick asking for minor: the bump stays major.
        let parser = ComposedParser::new(vec![
            Box::new(FixedBrick { kind: "x", bump: BumpLevel::Major, breaking: true }),
            Box::new(FixedBrick { kind: "feat", bump: BumpLevel::Minor, breaking: false }),
        ]);
        let change = parser.parse(&commit("anything"));
        assert_eq!(change.bump, BumpLevel::Major);
        assert!(change.breaking, "breaking must not be cleared by a later brick");
        assert_eq!(change.kind, "feat", "structural fields follow last brick wins");
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib adapters::parser::tests`
Expected: FAIL to compile at first (types not yet in place) then, once the block above is saved, the tests compile and pass. If you are doing strict red-green, temporarily stub `ComposedParser::parse` to `todo!()` and confirm the two tests FAIL, then restore the body above.

- [ ] **Step 3: Confirm the implementation is in place**

The code in Step 1 is the implementation. No further code needed for this task.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --lib adapters::parser::tests`
Expected: PASS (2 tests). Then run `cargo clippy --all-targets` and expect no warnings.

- [ ] **Step 5: Commit**

```bash
git add src/adapters/parser/mod.rs
git commit -m "✨ feat(parser): add refining brick pipeline"
```

---

### Task 2: Refactor the Conventional Commits parser into a brick

Replace `ConventionalCommitsParser` (a `Parser`) with `ConventionalBrick` (a `ParserBrick`). Its regular expression and semantics are unchanged; only the shape changes. Rewire the composition root so the single conventional brick keeps today's behaviour.

**Files:**
- Modify: `src/adapters/parser/conventional.rs`
- Modify: `src/cli/mod.rs:8` (import) and `src/cli/mod.rs` (`build_pipeline` parser field)
- Test: `src/adapters/parser/conventional.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `super::{ParseContext, ParserBrick}`, `crate::domain::change::BumpLevel`.
- Produces: `pub struct ConventionalBrick { header: Regex }` with `pub fn new() -> Self`, `impl Default`, and `impl ParserBrick for ConventionalBrick`. `ConventionalCommitsParser` is removed.

- [ ] **Step 1: Write the failing test**

Replace the entire contents of `src/adapters/parser/conventional.rs` with:

```rust
use regex::Regex;

use crate::domain::change::BumpLevel;

use super::{ParseContext, ParserBrick};

/// Parses messages that follow the Conventional Commits specification.
pub struct ConventionalBrick {
    header: Regex,
}

impl ConventionalBrick {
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

impl Default for ConventionalBrick {
    fn default() -> Self {
        Self::new()
    }
}

impl ParserBrick for ConventionalBrick {
    fn refine(&self, ctx: &mut ParseContext) {
        let has_breaking_footer = ctx.commit.message.contains("BREAKING CHANGE:")
            || ctx.commit.message.contains("BREAKING-CHANGE:");

        // Parse against a copy so we can mutate ctx.change afterwards.
        let header = ctx.header.clone();
        if let Some(caps) = self.header.captures(&header) {
            let kind = caps.name("kind").unwrap().as_str().to_string();
            let scope = caps.name("scope").map(|m| m.as_str().to_string());
            let breaking = caps.name("breaking").is_some() || has_breaking_footer;
            let description = caps.name("desc").unwrap().as_str().trim().to_string();
            let bump = Self::bump_for(&kind, breaking);

            ctx.set_kind(kind);
            ctx.set_scope(scope);
            ctx.set_description(description);
            ctx.raise_bump(bump);
            if breaking {
                ctx.mark_breaking();
            }
        }
        // No match: leave the context untouched for other bricks or the fallback.
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::change::BumpLevel;
    use crate::domain::commit::Commit;
    use crate::domain::ports::Parser;

    use super::super::ComposedParser;
    use super::*;

    fn commit(message: &str) -> Commit {
        Commit {
            hash: "abc".into(),
            message: message.into(),
            author: "a".into(),
            date: "0".into(),
            changed_paths: vec![],
        }
    }

    /// The conventional brick behind the public Parser seam.
    fn parser() -> ComposedParser {
        ComposedParser::new(vec![Box::new(ConventionalBrick::new())])
    }

    #[test]
    fn feat_is_a_minor_change_with_scope() {
        let change = parser().parse(&commit("feat(auth): add login"));
        assert_eq!(change.kind, "feat");
        assert_eq!(change.scope.as_deref(), Some("auth"));
        assert_eq!(change.description, "add login");
        assert_eq!(change.bump, BumpLevel::Minor);
        assert!(!change.breaking);
    }

    #[test]
    fn fix_is_a_patch_change() {
        let change = parser().parse(&commit("fix: correct rounding"));
        assert_eq!(change.bump, BumpLevel::Patch);
    }

    #[test]
    fn bang_marks_a_breaking_major_change() {
        let change = parser().parse(&commit("feat(api)!: drop v1"));
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
    }

    #[test]
    fn breaking_change_footer_marks_a_major_change() {
        let message = "feat: new engine\n\nBREAKING CHANGE: config format changed";
        let change = parser().parse(&commit(message));
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
    }

    #[test]
    fn chore_is_a_none_bump() {
        let change = parser().parse(&commit("chore: tidy up"));
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.kind, "chore");
    }

    #[test]
    fn unrecognised_message_becomes_other_with_none_bump() {
        let change = parser().parse(&commit("just some words"));
        assert_eq!(change.kind, "other");
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.description, "just some words");
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --lib adapters::parser::conventional`
Expected: FAIL to compile, because `src/cli/mod.rs` still imports and constructs the removed `ConventionalCommitsParser`. Fix in Step 3.

- [ ] **Step 3: Rewire the composition root**

In `src/cli/mod.rs`, change the import on line 8 from:

```rust
use crate::adapters::parser::conventional::ConventionalCommitsParser;
```

to:

```rust
use crate::adapters::parser::conventional::ConventionalBrick;
use crate::adapters::parser::ComposedParser;
```

Then, inside `build_pipeline`, change the parser field of the returned `Pipeline` from:

```rust
        parser: Box::new(ConventionalCommitsParser::new()),
```

to:

```rust
        parser: Box::new(ComposedParser::new(vec![Box::new(ConventionalBrick::new())])),
```

Leave the existing `preset != "conventional-commits"` guard exactly as it is; it is replaced in Task 5.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test --lib adapters::parser`
Expected: PASS (all conventional tests plus Task 1 tests). Then `cargo test` and expect the full suite green, and `cargo clippy --all-targets` clean.

- [ ] **Step 5: Commit**

```bash
git add src/adapters/parser/conventional.rs src/cli/mod.rs
git commit -m "♻️ refactor(parser): turn the conventional parser into a brick"
```

---

### Task 3: The gitmoji brick with a built-in table

Add `GitmojiBrick`. It reads a leading emoji (Unicode form or `:shortcode:`), strips it from the header, and sets kind and bump from a built-in table. A lone `💥` marks breaking without setting a kind. An unknown Unicode emoji is stripped but sets nothing.

**Files:**
- Create: `src/adapters/parser/gitmoji.rs`
- Modify: `src/adapters/parser/mod.rs` (declare `pub mod gitmoji;`)
- Test: `src/adapters/parser/gitmoji.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `super::{ParseContext, ParserBrick}`, `crate::domain::change::BumpLevel`.
- Produces: `pub struct GitmojiBrick` with `pub fn new() -> Self`, `impl Default`, `impl ParserBrick`. Private `struct GitmojiEntry { kind: Option<String>, bump: BumpLevel, breaking: bool }`, private `fn default_table() -> HashMap<String, GitmojiEntry>`, private method `fn match_leading(&self, header: &str) -> Option<(usize, String)>`.

- [ ] **Step 1: Add the module declaration**

At the top of `src/adapters/parser/mod.rs`, add a second module line next to `pub mod conventional;`:

```rust
pub mod conventional;
pub mod gitmoji;
```

- [ ] **Step 2: Write the failing test and the implementation**

Create `src/adapters/parser/gitmoji.rs` with:

```rust
use std::collections::HashMap;

use crate::domain::change::BumpLevel;

use super::{ParseContext, ParserBrick};

/// One row of the gitmoji table.
struct GitmojiEntry {
    /// The Conventional Commits kind to set, or `None` to leave the kind alone.
    kind: Option<String>,
    bump: BumpLevel,
    breaking: bool,
}

impl GitmojiEntry {
    fn new(kind: Option<&str>, bump: BumpLevel, breaking: bool) -> Self {
        Self { kind: kind.map(|k| k.to_string()), bump, breaking }
    }
}

/// Reads a leading gitmoji and maps it to a kind and a bump level.
pub struct GitmojiBrick {
    table: HashMap<String, GitmojiEntry>,
}

impl GitmojiBrick {
    pub fn new() -> Self {
        Self { table: Self::default_table() }
    }

    /// The built-in table, keyed by both the Unicode emoji and its shortcode.
    /// Faithful to gitmoji.dev for the entries that affect a release.
    fn default_table() -> HashMap<String, GitmojiEntry> {
        let mut t: HashMap<String, GitmojiEntry> = HashMap::new();
        let mut insert = |keys: &[&str], kind: Option<&str>, bump: BumpLevel, breaking: bool| {
            for key in keys {
                t.insert((*key).to_string(), GitmojiEntry::new(kind, bump, breaking));
            }
        };
        insert(&["✨", ":sparkles:"], Some("feat"), BumpLevel::Minor, false);
        insert(&["🐛", ":bug:"], Some("fix"), BumpLevel::Patch, false);
        insert(&["🚑", "🚑️", ":ambulance:"], Some("fix"), BumpLevel::Patch, false);
        insert(&["💥", ":boom:"], None, BumpLevel::Major, true);
        insert(&["⚡", "⚡️", ":zap:"], Some("perf"), BumpLevel::Patch, false);
        insert(&["🔥", ":fire:"], Some("remove"), BumpLevel::Patch, false);
        insert(&["📝", ":memo:"], Some("docs"), BumpLevel::None, false);
        insert(&["♻", "♻️", ":recycle:"], Some("refactor"), BumpLevel::None, false);
        insert(&["🎨", ":art:"], Some("style"), BumpLevel::None, false);
        insert(&["✅", ":white_check_mark:"], Some("test"), BumpLevel::None, false);
        insert(&["🔧", ":wrench:"], Some("chore"), BumpLevel::None, false);
        t
    }

    /// If the header starts with a known shortcode or any Unicode emoji run,
    /// return its byte length and the matched token. A leading `:word:` that is
    /// not a known shortcode is left in place (it is not treated as an emoji).
    fn match_leading(&self, header: &str) -> Option<(usize, String)> {
        if header.starts_with(':') {
            // Shortcode form: :name:
            let end = header[1..].find(':').map(|i| i + 2)?; // include both colons
            let token = &header[..end];
            if self.table.contains_key(token) {
                return Some((end, token.to_string()));
            }
            return None;
        }
        // Unicode form: leading run of non-ASCII scalar values up to the first
        // ASCII character (a space or the start of a conventional header).
        let mut end = 0;
        for (i, ch) in header.char_indices() {
            if ch.is_ascii() {
                break;
            }
            end = i + ch.len_utf8();
        }
        if end == 0 {
            None
        } else {
            Some((end, header[..end].to_string()))
        }
    }
}

impl Default for GitmojiBrick {
    fn default() -> Self {
        Self::new()
    }
}

impl ParserBrick for GitmojiBrick {
    fn refine(&self, ctx: &mut ParseContext) {
        if let Some((len, token)) = self.match_leading(&ctx.header) {
            // Strip the emoji (known or unknown) so it never pollutes the
            // description or blocks the conventional brick.
            ctx.header = ctx.header[len..].trim_start().to_string();
            if let Some(entry) = self.table.get(&token) {
                if let Some(kind) = &entry.kind {
                    ctx.set_kind(kind.clone());
                }
                ctx.raise_bump(entry.bump);
                if entry.breaking {
                    ctx.mark_breaking();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::change::BumpLevel;
    use crate::domain::commit::Commit;
    use crate::domain::ports::Parser;

    use super::super::ComposedParser;
    use super::*;

    fn commit(message: &str) -> Commit {
        Commit {
            hash: "abc".into(),
            message: message.into(),
            author: "a".into(),
            date: "0".into(),
            changed_paths: vec![],
        }
    }

    fn parser() -> ComposedParser {
        ComposedParser::new(vec![Box::new(GitmojiBrick::new())])
    }

    #[test]
    fn sparkles_is_a_feat_minor_and_the_emoji_is_stripped() {
        let change = parser().parse(&commit("✨ add login"));
        assert_eq!(change.kind, "feat");
        assert_eq!(change.bump, BumpLevel::Minor);
        assert_eq!(change.description, "add login");
    }

    #[test]
    fn the_shortcode_form_is_recognised() {
        let change = parser().parse(&commit(":sparkles: add login"));
        assert_eq!(change.kind, "feat");
        assert_eq!(change.bump, BumpLevel::Minor);
        assert_eq!(change.description, "add login");
    }

    #[test]
    fn bug_is_a_fix_patch() {
        let change = parser().parse(&commit("🐛 correct rounding"));
        assert_eq!(change.kind, "fix");
        assert_eq!(change.bump, BumpLevel::Patch);
    }

    #[test]
    fn a_lone_boom_is_breaking_major_other() {
        let change = parser().parse(&commit("💥 optimize hot path"));
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
        assert_eq!(change.kind, "other");
        assert_eq!(change.description, "optimize hot path");
    }

    #[test]
    fn an_unknown_emoji_is_stripped_but_sets_nothing() {
        let change = parser().parse(&commit("🦄 something unusual"));
        assert_eq!(change.kind, "other");
        assert_eq!(change.bump, BumpLevel::None);
        assert_eq!(change.description, "something unusual");
    }

    #[test]
    fn a_header_without_an_emoji_is_left_untouched() {
        let change = parser().parse(&commit("feat: add login"));
        // No gitmoji brick effect: description falls back to the full header.
        assert_eq!(change.kind, "other");
        assert_eq!(change.description, "feat: add login");
    }
}
```

- [ ] **Step 3: Run tests to verify they pass**

Run: `cargo test --lib adapters::parser::gitmoji`
Expected: PASS (6 tests).

- [ ] **Step 4: Confirm the whole suite and lints**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: full suite green, no clippy warnings.

- [ ] **Step 5: Commit**

```bash
git add src/adapters/parser/mod.rs src/adapters/parser/gitmoji.rs
git commit -m "✨ feat(parser): add gitmoji brick with a built-in table"
```

---

### Task 4: Overridable gitmoji table from configuration

Add a `Config(String)` error variant, the `GitmojiRule` config type, and `GitmojiBrick::with_overrides`, which merges user entries on top of the built-in table and parses the bump level from a string.

**Files:**
- Modify: `src/domain/error.rs`
- Modify: `src/config/mod.rs` (add `GitmojiRule`)
- Modify: `src/adapters/parser/gitmoji.rs` (add `with_overrides`, `parse_bump`)
- Test: `src/adapters/parser/gitmoji.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `crate::config::GitmojiRule`, `crate::domain::error::DomainError`.
- Produces:
  - `DomainError::Config(String)`.
  - `pub struct GitmojiRule { pub kind: String, pub bump: String }` in `config`, deriving `Debug, Clone, Deserialize`.
  - `impl GitmojiBrick { pub fn with_overrides(overrides: &HashMap<String, GitmojiRule>) -> Result<Self, DomainError> }`.

- [ ] **Step 1: Add the error variant**

In `src/domain/error.rs`, add a variant to `DomainError`:

```rust
    #[error("configuration error: {0}")]
    Config(String),
```

Place it after the `Io` variant, before the closing brace.

- [ ] **Step 2: Add the config type**

In `src/config/mod.rs`, add after the existing `ChangelogConfig` struct (the field on `ParserConfig` is added in Task 5; only the type is added here):

```rust
/// A user override for a single gitmoji entry.
#[derive(Debug, Clone, Deserialize)]
pub struct GitmojiRule {
    pub kind: String,
    /// One of "none", "patch", "minor", "major".
    pub bump: String,
}
```

- [ ] **Step 3: Write the failing test**

Add these tests to the `tests` module in `src/adapters/parser/gitmoji.rs`:

```rust
    #[test]
    fn an_override_adds_a_new_emoji() {
        use crate::config::GitmojiRule;
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(
            "🚀".to_string(),
            GitmojiRule { kind: "deploy".into(), bump: "patch".into() },
        );
        let brick = GitmojiBrick::with_overrides(&overrides).unwrap();
        let parser = ComposedParser::new(vec![Box::new(brick)]);
        let change = parser.parse(&commit("🚀 ship it"));
        assert_eq!(change.kind, "deploy");
        assert_eq!(change.bump, BumpLevel::Patch);
    }

    #[test]
    fn an_override_redefines_a_built_in_emoji() {
        use crate::config::GitmojiRule;
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(
            "🐛".to_string(),
            GitmojiRule { kind: "bugfix".into(), bump: "minor".into() },
        );
        let brick = GitmojiBrick::with_overrides(&overrides).unwrap();
        let parser = ComposedParser::new(vec![Box::new(brick)]);
        let change = parser.parse(&commit("🐛 correct rounding"));
        assert_eq!(change.kind, "bugfix");
        assert_eq!(change.bump, BumpLevel::Minor);
    }

    #[test]
    fn a_malformed_bump_level_is_a_config_error() {
        use crate::config::GitmojiRule;
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(
            "🚀".to_string(),
            GitmojiRule { kind: "deploy".into(), bump: "huge".into() },
        );
        let error = GitmojiBrick::with_overrides(&overrides).unwrap_err();
        assert!(matches!(error, crate::domain::error::DomainError::Config(_)));
    }
```

- [ ] **Step 4: Run the test to verify it fails**

Run: `cargo test --lib adapters::parser::gitmoji`
Expected: FAIL to compile, `with_overrides` not found.

- [ ] **Step 5: Implement `with_overrides` and `parse_bump`**

In `src/adapters/parser/gitmoji.rs`, add these imports at the top:

```rust
use crate::config::GitmojiRule;
use crate::domain::error::DomainError;
```

Then add to `impl GitmojiBrick`, next to `new`:

```rust
    /// Build the brick from the built-in table with user overrides merged on
    /// top, per emoji. Fails if an override carries an unknown bump level.
    pub fn with_overrides(overrides: &HashMap<String, GitmojiRule>) -> Result<Self, DomainError> {
        let mut table = Self::default_table();
        for (emoji, rule) in overrides {
            let bump = parse_bump(&rule.bump)?;
            table.insert(
                emoji.clone(),
                GitmojiEntry::new(Some(&rule.kind), bump, bump == BumpLevel::Major),
            );
        }
        Ok(Self { table })
    }
```

And add this free function at the bottom of the file, before the `tests` module:

```rust
fn parse_bump(raw: &str) -> Result<BumpLevel, DomainError> {
    match raw {
        "none" => Ok(BumpLevel::None),
        "patch" => Ok(BumpLevel::Patch),
        "minor" => Ok(BumpLevel::Minor),
        "major" => Ok(BumpLevel::Major),
        other => Err(DomainError::Config(format!(
            "unknown bump level '{other}'; valid values are none, patch, minor, major"
        ))),
    }
}
```

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cargo test --lib adapters::parser::gitmoji`
Expected: PASS (9 tests). Then `cargo clippy --all-targets` clean.

- [ ] **Step 7: Commit**

```bash
git add src/domain/error.rs src/config/mod.rs src/adapters/parser/gitmoji.rs
git commit -m "✨ feat(parser): merge gitmoji table overrides from config"
```

---

### Task 5: Configuration surface, brick resolution and wiring

Make `ParserConfig` carry `preset: Option<String>`, `bricks: Option<Vec<String>>` and the `gitmoji` override map. Add `resolve_bricks` (with `expand_preset` and `build_brick`) and wire `build_parser` into the composition root, replacing the old preset guard.

**Files:**
- Modify: `src/config/mod.rs` (`ParserConfig`, remove `default_parser_preset` and its `Default` impl, update tests)
- Modify: `src/adapters/parser/mod.rs` (add `resolve_bricks`, `expand_preset`, `build_brick`, and resolution tests)
- Modify: `src/cli/mod.rs` (`build_parser`, replace the parser guard, imports)
- Test: `src/config/mod.rs` and `src/adapters/parser/mod.rs` (inline `#[cfg(test)]`)

**Interfaces:**
- Consumes: `crate::config::{ParserConfig, GitmojiRule}`, `super::conventional::ConventionalBrick`, `super::gitmoji::GitmojiBrick`, `crate::domain::error::DomainError`.
- Produces:
  - `ParserConfig { preset: Option<String>, bricks: Option<Vec<String>>, gitmoji: HashMap<String, GitmojiRule> }`, deriving `Debug, Clone, Deserialize, Default`.
  - `pub fn resolve_bricks(preset: Option<&str>, bricks: Option<&[String]>, gitmoji_overrides: &HashMap<String, GitmojiRule>) -> Result<Vec<Box<dyn ParserBrick>>, DomainError>`.

- [ ] **Step 1: Update `ParserConfig` and its tests**

In `src/config/mod.rs`, add the import at the top:

```rust
use std::collections::HashMap;
```

Replace the `ParserConfig` struct:

```rust
#[derive(Debug, Clone, Deserialize)]
pub struct ParserConfig {
    #[serde(default = "default_parser_preset")]
    pub preset: String,
}
```

with:

```rust
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ParserConfig {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub bricks: Option<Vec<String>>,
    #[serde(default)]
    pub gitmoji: HashMap<String, GitmojiRule>,
}
```

Delete the now-unused `default_parser_preset` function and the manual `impl Default for ParserConfig` block.

Update the config test `defaults_apply_to_a_minimal_file`: replace the line

```rust
        assert_eq!(config.parser.preset, "conventional-commits");
```

with:

```rust
        assert!(config.parser.preset.is_none());
        assert!(config.parser.bricks.is_none());
```

- [ ] **Step 2: Write the failing resolution tests**

Add a resolution test module at the bottom of `src/adapters/parser/mod.rs`, inside the existing `#[cfg(test)] mod tests { ... }` block, after the Task 1 tests:

```rust
    use crate::config::GitmojiRule;
    use std::collections::HashMap;

    fn parse_first_line(bricks: Vec<Box<dyn ParserBrick>>, message: &str) -> Change {
        ComposedParser::new(bricks).parse(&commit(message))
    }

    #[test]
    fn default_resolution_is_conventional() {
        let bricks = resolve_bricks(None, None, &HashMap::new()).unwrap();
        let change = parse_first_line(bricks, "feat: add login");
        assert_eq!(change.kind, "feat");
        assert_eq!(change.bump, BumpLevel::Minor);
    }

    #[test]
    fn gitmoji_conventional_preset_keeps_the_stronger_bump() {
        let bricks =
            resolve_bricks(Some("gitmoji-conventional"), None, &HashMap::new()).unwrap();
        // 💥 says major, feat says minor: the release stays major.
        let change = parse_first_line(bricks, "💥 feat: drop v1");
        assert_eq!(change.kind, "feat");
        assert!(change.breaking);
        assert_eq!(change.bump, BumpLevel::Major);
        assert_eq!(change.description, "drop v1");
    }

    #[test]
    fn a_custom_brick_list_is_honoured() {
        let list = vec!["gitmoji".to_string(), "conventional-commits".to_string()];
        let bricks = resolve_bricks(None, Some(&list), &HashMap::new()).unwrap();
        let change = parse_first_line(bricks, "✨ feat(auth): add login");
        assert_eq!(change.kind, "feat");
        assert_eq!(change.scope.as_deref(), Some("auth"));
        assert_eq!(change.description, "add login");
    }

    #[test]
    fn setting_both_preset_and_bricks_is_an_error() {
        let list = vec!["gitmoji".to_string()];
        let error =
            resolve_bricks(Some("gitmoji"), Some(&list), &HashMap::new()).unwrap_err();
        assert!(matches!(error, crate::domain::error::DomainError::Config(_)));
    }

    #[test]
    fn an_unknown_preset_is_an_error() {
        let error = resolve_bricks(Some("nope"), None, &HashMap::new()).unwrap_err();
        assert!(matches!(error, crate::domain::error::DomainError::Config(_)));
    }

    #[test]
    fn an_unknown_brick_name_is_an_error() {
        let list = vec!["nope".to_string()];
        let error = resolve_bricks(None, Some(&list), &HashMap::new()).unwrap_err();
        assert!(matches!(error, crate::domain::error::DomainError::Config(_)));
    }
```

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test --lib adapters::parser::tests`
Expected: FAIL to compile, `resolve_bricks` not found.

- [ ] **Step 4: Implement resolution**

In `src/adapters/parser/mod.rs`, add the imports needed near the top (below the existing `use` lines):

```rust
use std::collections::HashMap;

use crate::config::GitmojiRule;
use crate::domain::error::DomainError;

use conventional::ConventionalBrick;
use gitmoji::GitmojiBrick;
```

Then add these functions after the `impl Parser for ComposedParser` block:

```rust
/// Resolve a preset name or an explicit brick list into an ordered list of
/// bricks. Presets are pure aliases for brick lists. Setting both a preset and
/// a brick list, or naming an unknown preset or brick, is a configuration error.
pub fn resolve_bricks(
    preset: Option<&str>,
    bricks: Option<&[String]>,
    gitmoji_overrides: &HashMap<String, GitmojiRule>,
) -> Result<Vec<Box<dyn ParserBrick>>, DomainError> {
    let names = match (preset, bricks) {
        (Some(_), Some(_)) => {
            return Err(DomainError::Config(
                "set either parser.preset or parser.bricks, not both".to_string(),
            ))
        }
        (Some(preset), None) => expand_preset(preset)?,
        (None, Some(bricks)) => bricks.to_vec(),
        (None, None) => expand_preset("conventional-commits")?,
    };
    names
        .iter()
        .map(|name| build_brick(name, gitmoji_overrides))
        .collect()
}

fn expand_preset(preset: &str) -> Result<Vec<String>, DomainError> {
    match preset {
        "conventional-commits" => Ok(vec!["conventional-commits".to_string()]),
        "gitmoji" => Ok(vec!["gitmoji".to_string()]),
        "gitmoji-conventional" => {
            Ok(vec!["gitmoji".to_string(), "conventional-commits".to_string()])
        }
        other => Err(DomainError::Config(format!(
            "unknown parser preset '{other}'; valid presets are \
             conventional-commits, gitmoji, gitmoji-conventional"
        ))),
    }
}

fn build_brick(
    name: &str,
    gitmoji_overrides: &HashMap<String, GitmojiRule>,
) -> Result<Box<dyn ParserBrick>, DomainError> {
    match name {
        "conventional-commits" => Ok(Box::new(ConventionalBrick::new())),
        "gitmoji" => Ok(Box::new(GitmojiBrick::with_overrides(gitmoji_overrides)?)),
        other => Err(DomainError::Config(format!(
            "unknown parser brick '{other}'; valid bricks are \
             conventional-commits, gitmoji"
        ))),
    }
}
```

- [ ] **Step 5: Wire the composition root**

In `src/cli/mod.rs`, adjust the imports from Task 2 so the parser imports read:

```rust
use crate::adapters::parser::{resolve_bricks, ComposedParser};
```

(Remove the `use crate::adapters::parser::conventional::ConventionalBrick;` line; the brick is now constructed inside `resolve_bricks`.)

In `build_pipeline`, delete the entire `if config.parser.preset != "conventional-commits" { bail!(...) }` block. Leave the `scheme` and `template` guards untouched. Then change the parser field from:

```rust
        parser: Box::new(ComposedParser::new(vec![Box::new(ConventionalBrick::new())])),
```

to:

```rust
        parser: build_parser(config)?,
```

Add this helper function to `src/cli/mod.rs`, next to `build_pipeline`:

```rust
/// Build the parser from the configuration by resolving preset or bricks.
fn build_parser(config: &Config) -> Result<Box<dyn Parser>> {
    let bricks = resolve_bricks(
        config.parser.preset.as_deref(),
        config.parser.bricks.as_deref(),
        &config.parser.gitmoji,
    )?;
    Ok(Box::new(ComposedParser::new(bricks)))
}
```

Note: `resolve_bricks` returns `Result<_, DomainError>`; the `?` converts it into `anyhow::Error` automatically because `DomainError` implements `std::error::Error`. `ComposedParser` is still needed in `cli`, so keep it in the import above.

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cargo test`
Expected: full suite green (config tests, resolution tests, brick tests, existing e2e). Then `cargo clippy --all-targets` clean and `cargo build` clean.

- [ ] **Step 7: Commit**

```bash
git add src/config/mod.rs src/adapters/parser/mod.rs src/cli/mod.rs
git commit -m "✨ feat(parser): resolve presets and brick lists from config"
```

---

### Task 6: End-to-end gitmoji release

Prove the whole new path from a `gitmoji` preset to the next version and changelog, on a temporary repository, with a pure gitmoji commit that carries no conventional type. This is what distinguishes B1: the emoji alone drives the bump.

**Files:**
- Modify: `tests/e2e.rs`

**Interfaces:**
- Consumes: the compiled `unduler` binary and the `[parser] preset = "gitmoji"` configuration.

- [ ] **Step 1: Write the failing test**

Add to `tests/e2e.rs`:

```rust
#[test]
fn preview_uses_the_gitmoji_preset() {
    let dir = tempfile::tempdir().unwrap();
    run_git(dir.path(), &["init", "-q"]);
    run_git(dir.path(), &["config", "user.email", "tester@example.com"]);
    run_git(dir.path(), &["config", "user.name", "Tester"]);

    std::fs::write(
        dir.path().join("unduler.toml"),
        "[parser]\npreset = \"gitmoji\"\n",
    )
    .unwrap();

    std::fs::write(dir.path().join("README.md"), "seed").unwrap();
    run_git(dir.path(), &["add", "."]);
    run_git(dir.path(), &["commit", "-q", "-m", "🔧 initial setup"]);
    run_git(dir.path(), &["tag", "v1.0.0"]);

    std::fs::write(dir.path().join("feature.txt"), "x").unwrap();
    run_git(dir.path(), &["add", "."]);
    // Pure gitmoji: no conventional type. The ✨ alone must drive the minor bump.
    run_git(dir.path(), &["commit", "-q", "-m", "✨ add a feature"]);

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("preview")
        .assert()
        .success()
        .stdout(predicate::str::contains("1.0.0 -> 1.1.0"))
        .stdout(predicate::str::contains("### Added"));
}
```

- [ ] **Step 2: Run the test to verify it passes**

Run: `cargo test --test e2e preview_uses_the_gitmoji_preset`
Expected: PASS. The `✨` maps to `feat`, which the semver scheme turns into a minor bump (1.1.0) and the Keep a Changelog renderer groups under `### Added`.

- [ ] **Step 3: Run the whole suite**

Run: `cargo test` then `cargo clippy --all-targets`
Expected: full suite green, no clippy warnings.

- [ ] **Step 4: Commit**

```bash
git add tests/e2e.rs
git commit -m "✅ test(e2e): release driven by the gitmoji preset"
```

---

## Notes for the implementer

- The changelog renderer is unchanged. Because the gitmoji brick emits Conventional Commits kinds (`feat`, `fix`, ...), the existing kind-to-heading mapping applies. The `🔥 -> remove` kind is not a standard Conventional Commits kind and will fall into the renderer's catch-all group; this matches the known behaviour from sub-project A and is out of scope here.
- Emoji detection uses the standard library only. The Unicode branch treats any leading run of non-ASCII scalar values (up to the first ASCII character) as an emoji token. This is intentional in the gitmoji presets, where a leading emoji is the user's chosen convention.
- Some emojis have a variation-selector form (for example `⚡️` versus `⚡`). The default table registers both forms for the affected entries.
- Keep the `scheme` and `template` guards in `build_pipeline`. Calendar versioning is sub-project B2; alternative templates are out of scope for B1.
