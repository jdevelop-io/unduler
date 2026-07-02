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
