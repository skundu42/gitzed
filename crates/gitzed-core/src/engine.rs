use std::{collections::HashMap, path::PathBuf};

use crate::{
    branch::{self, BranchSummary, StaleBranch},
    changelog::{self, Changelog},
    commit::{self, BlameLine, CommitDetail, FileInsight, FileTimelineEntry, RiskyFile},
    remote::{self, RemoteInfo},
    GitRunner, Result,
};

#[derive(Clone, Debug)]
pub struct Settings {
    pub max_commits: usize,
    pub stale_branch_days: i64,
    pub risk_keywords: Vec<String>,
    pub ignore_authors: Vec<String>,
    pub ignore_paths: Vec<String>,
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
        }
    }
}

#[derive(Clone, Debug)]
pub struct Gitzed {
    git: GitRunner,
    settings: Settings,
}

impl Gitzed {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        Self::open_with_settings(path, Settings::default())
    }

    pub fn open_with_settings(path: impl Into<PathBuf>, settings: Settings) -> Result<Self> {
        let root = GitRunner::repo_root_from(path)?;
        Ok(Self {
            git: GitRunner::new(root),
            settings,
        })
    }

    pub fn repo_root(&self) -> &PathBuf {
        self.git.repo_root()
    }

    pub fn remote_info(&self) -> RemoteInfo {
        remote::detect(&self.git)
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
}
