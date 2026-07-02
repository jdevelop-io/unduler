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

#[cfg(test)]
mod tests {
    use crate::domain::change::BumpLevel;
    use crate::domain::commit::Commit;
    use crate::domain::ports::Parser;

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
