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
