use std::path::Path;

use anyhow::{bail, Context as _, Result};
use clap::{Parser as ClapParser, Subcommand};

use crate::adapters::changelog::tera_renderer::TeraRenderer;
use crate::adapters::git::executor::GitReleaseExecutor;
use crate::adapters::git::source::GitCommitSource;
use crate::adapters::git::workspace::GitWorkspaceProvider;
use crate::adapters::parser::{resolve_bricks, ComposedParser};
use crate::adapters::version::calver_scheme::{CalVerScheme, DEFAULT_FORMAT};
use crate::adapters::version::semver_scheme::SemverScheme;
use crate::adapters::version::system_clock::SystemClock;
use crate::config::Config;
use crate::core::planner::plan_release;
use crate::domain::package::ReleasePlan;
use crate::domain::ports::{
    ChangelogRenderer, CommitSource, ExecuteOptions, Parser, ReleaseExecutor, VersionScheme,
    WorkspaceProvider,
};

#[derive(ClapParser)]
#[command(name = "unduler", version, about = "An unopinionated release engine")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Compute and print the next version and a changelog preview. Read-only.
    Preview,
    /// Apply the release: write changelog, commit and tag.
    Release {
        /// Compute everything but apply no side effect.
        #[arg(long)]
        dry_run: bool,
        /// Write files but do not commit or tag.
        #[arg(long)]
        no_git: bool,
    },
    /// Render the changelog for the pending release without changing any version.
    Changelog,
    /// Create a starter unduler.toml in the current directory.
    Init,
}

const CONFIG_FILE: &str = "unduler.toml";

const STARTER_CONFIG: &str = r#"[project]
tag_prefix = "v"

[parser]
preset = "conventional-commits"

[versioning]
scheme = "semver"

[changelog]
template = "keep-a-changelog"
output = "CHANGELOG.md"
"#;

/// Selected adapters for a run, wired from the configuration.
struct Pipeline {
    workspace: Box<dyn WorkspaceProvider>,
    source: Box<dyn CommitSource>,
    parser: Box<dyn Parser>,
    scheme: Box<dyn VersionScheme>,
    renderer: Box<dyn ChangelogRenderer>,
    executor: GitReleaseExecutor,
}

fn build_pipeline(repo_path: &Path, config: &Config) -> Result<Pipeline> {
    if config.changelog.template != "keep-a-changelog" {
        bail!(
            "unsupported changelog template '{}'; sub-project A supports 'keep-a-changelog'",
            config.changelog.template
        );
    }

    let scheme: Box<dyn VersionScheme> = match config.versioning.scheme.as_str() {
        "semver" => Box::new(SemverScheme),
        "calver" => {
            let format = config.versioning.format.as_deref().unwrap_or(DEFAULT_FORMAT);
            Box::new(CalVerScheme::new(format, Box::new(SystemClock))?)
        }
        other => bail!(
            "unsupported versioning scheme '{other}'; supported schemes: 'semver', 'calver'"
        ),
    };

    let prefix = config.project.tag_prefix.clone();
    Ok(Pipeline {
        workspace: Box::new(GitWorkspaceProvider::new(repo_path.to_path_buf(), prefix.clone())),
        source: Box::new(GitCommitSource::new(repo_path.to_path_buf(), prefix.clone())),
        parser: build_parser(config)?,
        scheme,
        renderer: Box::new(TeraRenderer::with_default_template()?),
        executor: GitReleaseExecutor::new(
            repo_path.to_path_buf(),
            prefix,
            repo_path.join(&config.changelog.output),
        ),
    })
}

/// Build the parser from the configuration by resolving preset or bricks.
fn build_parser(config: &Config) -> Result<Box<dyn Parser>> {
    let bricks = resolve_bricks(
        config.parser.preset.as_deref(),
        config.parser.bricks.as_deref(),
        &config.parser.gitmoji,
    )?;
    Ok(Box::new(ComposedParser::new(bricks)))
}

/// Compute the single-package release plan.
fn compute_plan(pipeline: &Pipeline) -> Result<ReleasePlan> {
    let packages = pipeline.workspace.discover()?;
    let package = packages
        .into_iter()
        .next()
        .context("no package discovered in the repository")?;
    let commits = pipeline.source.commits_since_release(&package)?;
    let release = plan_release(&package, &commits, pipeline.parser.as_ref(), pipeline.scheme.as_ref())?;
    Ok(ReleasePlan { releases: vec![release] })
}

fn load_config(repo_path: &Path) -> Result<Config> {
    let path = repo_path.join(CONFIG_FILE);
    if path.exists() {
        Config::load(&path).with_context(|| format!("reading {}", path.display()))
    } else {
        Ok(Config::default())
    }
}

pub fn run() -> Result<()> {
    let cli = Cli::parse();
    let repo_path = std::env::current_dir()?;

    match cli.command {
        Command::Init => {
            let path = repo_path.join(CONFIG_FILE);
            if path.exists() {
                bail!("{} already exists", path.display());
            }
            std::fs::write(&path, STARTER_CONFIG)?;
            println!("Created {}", path.display());
            Ok(())
        }
        Command::Preview => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            let release = &plan.releases[0];
            println!(
                "{}: {} -> {}",
                release.package.name, release.package.current_version, release.next_version
            );
            println!();
            println!("{}", pipeline.renderer.render(&plan)?);
            Ok(())
        }
        Command::Changelog => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            println!("{}", pipeline.renderer.render(&plan)?);
            Ok(())
        }
        Command::Release { dry_run, no_git } => {
            let config = load_config(&repo_path)?;
            let pipeline = build_pipeline(&repo_path, &config)?;
            let plan = compute_plan(&pipeline)?;
            if plan.is_empty() {
                println!("Nothing to release.");
                return Ok(());
            }
            let section = pipeline.renderer.render(&plan)?;
            let options = ExecuteOptions { dry_run, no_git };
            pipeline.executor.execute(&plan, &section, options)?;
            let release = &plan.releases[0];
            if dry_run {
                println!("[dry run] would release {}", release.next_version);
            } else {
                println!("Released {}", release.next_version);
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::path::Path;

    fn config_with(scheme: &str, format: Option<&str>) -> Config {
        let mut config = Config::default();
        config.versioning.scheme = scheme.to_string();
        config.versioning.format = format.map(|s| s.to_string());
        config
    }

    #[test]
    fn an_unknown_scheme_is_rejected() {
        assert!(build_pipeline(Path::new("."), &config_with("mercurial", None)).is_err());
    }

    #[test]
    fn calver_with_an_invalid_format_is_rejected() {
        assert!(build_pipeline(Path::new("."), &config_with("calver", Some("YYY"))).is_err());
    }

    #[test]
    fn calver_with_the_default_format_builds() {
        assert!(build_pipeline(Path::new("."), &config_with("calver", None)).is_ok());
    }

    #[test]
    fn semver_still_builds() {
        assert!(build_pipeline(Path::new("."), &config_with("semver", None)).is_ok());
    }
}
