use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::domain::error::DomainError;

#[derive(Debug, Clone, Deserialize, Default)]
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

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ParserConfig {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub bricks: Option<Vec<String>>,
    #[serde(default)]
    pub gitmoji: HashMap<String, GitmojiRule>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersioningConfig {
    #[serde(default = "default_versioning_scheme")]
    pub scheme: String,
    #[serde(default)]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChangelogConfig {
    #[serde(default = "default_changelog_template")]
    pub template: String,
    #[serde(default = "default_changelog_output")]
    pub output: String,
}

/// A user override for a single gitmoji entry.
#[derive(Debug, Clone, Deserialize)]
pub struct GitmojiRule {
    pub kind: String,
    /// One of "none", "patch", "minor", "major".
    pub bump: String,
}

fn default_tag_prefix() -> String {
    "v".to_string()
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
impl Default for VersioningConfig {
    fn default() -> Self {
        Self { scheme: default_versioning_scheme(), format: None }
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
impl Config {
    /// Read and parse an `unduler.toml` file.
    pub fn load(path: &Path) -> Result<Config, DomainError> {
        let text = std::fs::read_to_string(path).map_err(|e| DomainError::Io(e.to_string()))?;
        toml::from_str(&text).map_err(|e| DomainError::Io(e.to_string()))
    }
}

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
        assert!(config.parser.preset.is_none());
        assert!(config.parser.bricks.is_none());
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

    #[test]
    fn the_calver_format_is_read() {
        let toml = r#"
            [versioning]
            scheme = "calver"
            format = "YYYY.0M.0D"
        "#;
        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.versioning.scheme, "calver");
        assert_eq!(config.versioning.format.as_deref(), Some("YYYY.0M.0D"));
    }

    #[test]
    fn the_format_defaults_to_none() {
        let config: Config = toml::from_str("").unwrap();
        assert!(config.versioning.format.is_none());
    }
}
