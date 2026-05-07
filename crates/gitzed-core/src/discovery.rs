use serde::Serialize;

use crate::{
    remote::{self, Provider},
    GitRunner, Result,
};

#[derive(Clone, Debug, Serialize)]
pub struct RepoDiscovery {
    pub repo_root: String,
    pub worktree_path: String,
    pub head: Option<String>,
    pub current_branch: Option<String>,
    pub default_branch: Option<String>,
    pub dirty_state: DirtyState,
    pub remotes: Vec<RemoteSummary>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DirtyState {
    pub clean: bool,
    pub staged: usize,
    pub unstaged: usize,
    pub untracked: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RemoteSummary {
    pub name: String,
    pub url: String,
    pub provider: Provider,
    pub web_base: Option<String>,
}

pub fn discover(git: &GitRunner) -> Result<RepoDiscovery> {
    let remote_info = remote::detect(git);
    let remotes = git
        .run(&["remote", "-v"])?
        .lines()
        .filter_map(parse_remote_line)
        .map(|(name, url)| {
            let parsed = remote::parse_remote(&url);
            RemoteSummary {
                name,
                url,
                provider: parsed
                    .as_ref()
                    .map(|parsed| parsed.0.clone())
                    .unwrap_or(Provider::Unknown),
                web_base: parsed.and_then(|parsed| parsed.1),
            }
        })
        .collect();

    Ok(RepoDiscovery {
        repo_root: git.repo_root().display().to_string(),
        worktree_path: git
            .run(&["rev-parse", "--show-toplevel"])?
            .trim()
            .to_string(),
        head: git
            .run(&["rev-parse", "HEAD"])
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        current_branch: git
            .run(&["branch", "--show-current"])
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        default_branch: remote_info.default_branch,
        dirty_state: dirty_state(git)?,
        remotes,
    })
}

fn dirty_state(git: &GitRunner) -> Result<DirtyState> {
    let output = git.run(&["status", "--porcelain"])?;
    let mut staged = 0;
    let mut unstaged = 0;
    let mut untracked = 0;
    for line in output.lines() {
        if line.starts_with("??") {
            untracked += 1;
            continue;
        }
        let bytes = line.as_bytes();
        if bytes.first().is_some_and(|status| *status != b' ') {
            staged += 1;
        }
        if bytes.get(1).is_some_and(|status| *status != b' ') {
            unstaged += 1;
        }
    }
    Ok(DirtyState {
        clean: staged == 0 && unstaged == 0 && untracked == 0,
        staged,
        unstaged,
        untracked,
    })
}

fn parse_remote_line(line: &str) -> Option<(String, String)> {
    let mut parts = line.split_whitespace();
    let name = parts.next()?.to_string();
    let url = parts.next()?.to_string();
    let kind = parts.next()?;
    (kind == "(fetch)").then_some((name, url))
}
