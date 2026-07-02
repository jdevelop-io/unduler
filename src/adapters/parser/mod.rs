pub mod conventional;
pub mod gitmoji;

use std::collections::HashMap;

use crate::config::GitmojiRule;
use crate::domain::change::{BumpLevel, Change};
use crate::domain::commit::Commit;
use crate::domain::error::DomainError;
use crate::domain::ports::Parser;

use conventional::ConventionalBrick;
use gitmoji::GitmojiBrick;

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
    if names.is_empty() {
        return Err(DomainError::Config(
            "parser.bricks must not be empty".to_string(),
        ));
    }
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
        // `Vec<Box<dyn ParserBrick>>` is not `Debug`, so `unwrap_err()` cannot
        // be used here; match on the `Result` directly instead.
        let list = vec!["gitmoji".to_string()];
        let result = resolve_bricks(Some("gitmoji"), Some(&list), &HashMap::new());
        assert!(matches!(result, Err(crate::domain::error::DomainError::Config(_))));
    }

    #[test]
    fn an_unknown_preset_is_an_error() {
        let result = resolve_bricks(Some("nope"), None, &HashMap::new());
        assert!(matches!(result, Err(crate::domain::error::DomainError::Config(_))));
    }

    #[test]
    fn an_unknown_brick_name_is_an_error() {
        let list = vec!["nope".to_string()];
        let result = resolve_bricks(None, Some(&list), &HashMap::new());
        assert!(matches!(result, Err(crate::domain::error::DomainError::Config(_))));
    }

    #[test]
    fn an_empty_brick_list_is_an_error() {
        let list: Vec<String> = vec![];
        let error = resolve_bricks(None, Some(&list), &HashMap::new());
        assert!(matches!(error, Err(crate::domain::error::DomainError::Config(_))));
    }
}
