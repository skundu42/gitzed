use serde::Serialize;

use crate::{GitRunner, Result};

#[derive(Clone, Debug, Serialize)]
pub struct StaleBranch {
    pub name: String,
    pub author: String,
    pub date: String,
    pub days_old: i64,
    pub merged: bool,
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
    pub last_commit: String,
    pub recommendation: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BranchSummary {
    pub current_branch: Option<String>,
    pub default_branch: Option<String>,
    pub current_ahead: Option<u32>,
    pub current_behind: Option<u32>,
    pub stale: Vec<StaleBranch>,
}

pub fn branch_summary(git: &GitRunner, stale_days: i64) -> Result<BranchSummary> {
    let current_branch = git
        .run(&["branch", "--show-current"])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let default_branch = default_branch(git);
    let (current_ahead, current_behind) = current_branch
        .as_ref()
        .zip(default_branch.as_ref())
        .map(|(current, default)| ahead_behind(git, default, current))
        .unwrap_or((None, None));
    let stale = stale_branches(git, stale_days)?;

    Ok(BranchSummary {
        current_branch,
        default_branch,
        current_ahead,
        current_behind,
        stale,
    })
}

pub fn stale_branches(git: &GitRunner, stale_days: i64) -> Result<Vec<StaleBranch>> {
    let default = default_branch(git).unwrap_or_else(|| "main".to_string());
    let output = git.run(&[
        "for-each-ref",
        "refs/heads",
        "--format=%(refname:short)%00%(authorname)%00%(committerdate:short)%00%(committerdate:unix)",
    ])?;
    let now = git
        .run(&["log", "-1", "--format=%ct", "HEAD"])
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0);
    let merged = merged_branches(git, &default);

    let mut branches = Vec::new();
    for line in output.lines() {
        let mut parts = line.split('\0');
        let name = parts.next().unwrap_or_default().to_string();
        if name == default || name.is_empty() {
            continue;
        }
        let author = parts.next().unwrap_or_default().to_string();
        let date = parts.next().unwrap_or_default().to_string();
        let timestamp = parts
            .next()
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(now);
        let days_old = ((now - timestamp) / 86_400).max(0);
        if days_old < stale_days {
            continue;
        }
        let (ahead, behind) = ahead_behind(git, &default, &name);
        let last_commit = git
            .run(&["log", "-1", "--format=%h %s", &name])
            .unwrap_or_default()
            .trim()
            .to_string();
        let is_merged = merged.iter().any(|branch| branch == &name);
        branches.push(StaleBranch {
            name: name.clone(),
            author,
            date,
            days_old,
            merged: is_merged,
            ahead,
            behind,
            recommendation: branch_recommendation(is_merged, ahead, behind, days_old),
            last_commit,
        });
    }

    branches.sort_by(|a, b| {
        b.days_old
            .cmp(&a.days_old)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(branches)
}

fn branch_recommendation(
    merged: bool,
    ahead: Option<u32>,
    behind: Option<u32>,
    days_old: i64,
) -> String {
    if merged {
        return "Safe cleanup candidate: branch is merged into the default branch.".to_string();
    }
    match (ahead.unwrap_or(0), behind.unwrap_or(0), days_old) {
        (0, _, _) => "Review then delete: branch has no unique commits versus default.".to_string(),
        (ahead, behind, days) if days >= 90 && behind > 25 => format!(
            "High-stale review: {ahead} unique commits and {behind} commits behind default."
        ),
        (ahead, _, _) => {
            format!("Needs owner review before cleanup: branch has {ahead} unique commits.")
        }
    }
}

fn default_branch(git: &GitRunner) -> Option<String> {
    git.run(&["symbolic-ref", "refs/remotes/origin/HEAD", "--short"])
        .ok()
        .and_then(|value| value.trim().strip_prefix("origin/").map(str::to_string))
        .or_else(|| {
            if git.run(&["rev-parse", "--verify", "main"]).is_ok() {
                Some("main".to_string())
            } else if git.run(&["rev-parse", "--verify", "master"]).is_ok() {
                Some("master".to_string())
            } else {
                None
            }
        })
}

fn merged_branches(git: &GitRunner, default: &str) -> Vec<String> {
    git.run(&["branch", "--merged", default])
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim().trim_start_matches('*').trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

fn ahead_behind(git: &GitRunner, default: &str, branch: &str) -> (Option<u32>, Option<u32>) {
    let range = format!("{default}...{branch}");
    let Ok(output) = git.run(&["rev-list", "--left-right", "--count", &range]) else {
        return (None, None);
    };
    let mut parts = output.split_whitespace();
    let behind = parts.next().and_then(|value| value.parse().ok());
    let ahead = parts.next().and_then(|value| value.parse().ok());
    (ahead, behind)
}
