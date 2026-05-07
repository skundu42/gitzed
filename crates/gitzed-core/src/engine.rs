use std::{collections::HashMap, fs, path::PathBuf};

use crate::{
    branch::{self, BranchSummary, StaleBranch},
    cache::GitCache,
    changelog::{self, Changelog},
    commit::{
        self, BlameLine, CommitDetail, FileInsight, FileTimelineEntry, PreviousVersion,
        RelatedCommit, RiskyFile,
    },
    discovery::{self, RepoDiscovery},
    remote::{self, RemoteInfo},
    remote_context::{self, RemoteContext},
    GitRunner, Result,
};

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Settings {
    pub max_commits: usize,
    pub stale_branch_days: i64,
    pub risk_keywords: Vec<String>,
    pub ignore_authors: Vec<String>,
    pub ignore_paths: Vec<String>,
    pub enable_cache: bool,
    pub cache_dir: Option<PathBuf>,
    pub risky_file_limit: usize,
    pub contributor_area_depth: usize,
    pub remote_token_env: Option<String>,
    pub ai_command: Option<Vec<String>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_commits: 5000,
            stale_branch_days: 30,
            risk_keywords: vec![
                "fix".into(),
                "bug".into(),
                "regression".into(),
                "hotfix".into(),
                "revert".into(),
            ],
            ignore_authors: vec!["dependabot[bot]".into(), "renovate[bot]".into()],
            ignore_paths: vec!["dist/".into(), "node_modules/".into(), "target/".into()],
            enable_cache: true,
            cache_dir: None,
            risky_file_limit: 25,
            contributor_area_depth: 2,
            remote_token_env: None,
            ai_command: None,
        }
    }
}

impl Settings {
    pub fn load(repo_root: &PathBuf) -> Result<Self> {
        let mut settings = Settings::default();
        for path in [
            repo_root.join(".gitzed.json"),
            repo_root.join(".zed/gitzed.json"),
        ] {
            if !path.exists() {
                continue;
            }
            let value: SettingsFile = serde_json::from_str(&fs::read_to_string(path)?)?;
            settings.apply(value);
        }
        Ok(settings)
    }

    pub fn cache_dir_for(&self, repo_root: &PathBuf) -> PathBuf {
        self.cache_dir
            .clone()
            .unwrap_or_else(|| repo_root.join(".git").join("gitzed-cache"))
    }

    fn apply(&mut self, file: SettingsFile) {
        if let Some(value) = file.max_commits {
            self.max_commits = value;
        }
        if let Some(value) = file.stale_branch_days {
            self.stale_branch_days = value;
        }
        if let Some(value) = file.risk_keywords {
            self.risk_keywords = value;
        }
        if let Some(value) = file.ignore_authors {
            self.ignore_authors = value;
        }
        if let Some(value) = file.ignore_paths {
            self.ignore_paths = value;
        }
        if let Some(value) = file.enable_cache {
            self.enable_cache = value;
        }
        if let Some(value) = file.cache_dir {
            self.cache_dir = Some(value);
        }
        if let Some(value) = file.risky_file_limit {
            self.risky_file_limit = value;
        }
        if let Some(value) = file.contributor_area_depth {
            self.contributor_area_depth = value.max(1);
        }
        if let Some(value) = file.remote_token_env {
            self.remote_token_env = Some(value);
        }
        if let Some(value) = file.ai_command {
            self.ai_command = Some(value);
        }
    }
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
struct SettingsFile {
    max_commits: Option<usize>,
    stale_branch_days: Option<i64>,
    risk_keywords: Option<Vec<String>>,
    ignore_authors: Option<Vec<String>>,
    ignore_paths: Option<Vec<String>>,
    enable_cache: Option<bool>,
    cache_dir: Option<PathBuf>,
    risky_file_limit: Option<usize>,
    contributor_area_depth: Option<usize>,
    remote_token_env: Option<String>,
    ai_command: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct Gitzed {
    git: GitRunner,
    settings: Settings,
}

impl Gitzed {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let root = GitRunner::repo_root_from(path)?;
        let settings = Settings::load(&root)?;
        Self::open_repo_with_settings(root, settings)
    }

    pub fn open_with_settings(path: impl Into<PathBuf>, settings: Settings) -> Result<Self> {
        let root = GitRunner::repo_root_from(path)?;
        Self::open_repo_with_settings(root, settings)
    }

    fn open_repo_with_settings(root: PathBuf, settings: Settings) -> Result<Self> {
        let cache = settings
            .enable_cache
            .then(|| GitCache::new(settings.cache_dir_for(&root)));
        Ok(Self {
            git: GitRunner::new_with_cache(root, cache),
            settings,
        })
    }

    pub fn repo_root(&self) -> &PathBuf {
        self.git.repo_root()
    }

    pub fn remote_info(&self) -> RemoteInfo {
        remote::detect(&self.git)
    }

    pub fn discover(&self) -> Result<RepoDiscovery> {
        discovery::discover(&self.git)
    }

    pub fn explain_file(&self, path: &str) -> Result<FileInsight> {
        commit::file_insight(&self.git, &self.settings, path, &self.remote_info())
    }

    pub fn file_timeline(&self, path: &str) -> Result<Vec<FileTimelineEntry>> {
        commit::file_timeline(&self.git, &self.settings, path, &self.remote_info())
    }

    pub fn explain_commit(&self, sha: &str) -> Result<CommitDetail> {
        commit::commit_detail(&self.git, sha, &self.remote_info())
    }

    pub fn blame_range(&self, path: &str, start: u32, end: u32) -> Result<Vec<BlameLine>> {
        commit::blame_range(&self.git, path, start, end, &self.remote_info())
    }

    pub fn related_commits(
        &self,
        path: &str,
        start: Option<u32>,
        end: Option<u32>,
    ) -> Result<Vec<RelatedCommit>> {
        commit::related_commits(
            &self.git,
            &self.settings,
            path,
            start,
            end,
            &self.remote_info(),
        )
    }

    pub fn previous_version(&self, path: &str, start: u32, end: u32) -> Result<PreviousVersion> {
        commit::previous_version(&self.git, path, start, end, &self.remote_info())
    }

    pub fn contributor_map(
        &self,
        path: Option<&str>,
    ) -> Result<HashMap<String, Vec<(String, usize)>>> {
        commit::contributor_map(&self.git, &self.settings, path)
    }

    pub fn risky_files(&self) -> Result<Vec<RiskyFile>> {
        commit::risky_files(&self.git, &self.settings)
    }

    pub fn stale_branches(&self) -> Result<Vec<StaleBranch>> {
        branch::stale_branches(&self.git, self.settings.stale_branch_days)
    }

    pub fn branch_summary(&self) -> Result<BranchSummary> {
        branch::branch_summary(&self.git, self.settings.stale_branch_days)
    }

    pub fn changelog(&self, range: &str) -> Result<Changelog> {
        changelog::generate(&self.git, range, &self.remote_info())
    }

    pub fn remote_context(&self, sha_or_ref: &str) -> Result<RemoteContext> {
        remote_context::lookup(
            &self.git,
            &self.remote_info(),
            sha_or_ref,
            self.settings.remote_token_env.as_deref(),
        )
    }

    pub fn ai_summary(&self, subject: &str, markdown: &str) -> Result<String> {
        commit::ai_summary(self.settings.ai_command.as_deref(), subject, markdown)
    }
}
