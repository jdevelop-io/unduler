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
