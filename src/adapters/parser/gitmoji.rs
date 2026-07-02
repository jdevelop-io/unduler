use std::collections::HashMap;

use crate::config::GitmojiRule;
use crate::domain::change::BumpLevel;
use crate::domain::error::DomainError;

use super::{ParseContext, ParserBrick};

/// One row of the gitmoji table.
#[derive(Debug)]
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
#[derive(Debug)]
pub struct GitmojiBrick {
    table: HashMap<String, GitmojiEntry>,
}

impl GitmojiBrick {
    pub fn new() -> Self {
        Self { table: Self::default_table() }
    }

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
        if let Some(rest) = header.strip_prefix(':') {
            // Shortcode form: :name:
            let end = rest.find(':').map(|i| i + 2)?; // include both colons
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
}
