pub mod conventional;
pub mod gitmoji;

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
