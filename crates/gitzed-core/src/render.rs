use std::collections::HashMap;

use crate::{
    branch::{BranchSummary, StaleBranch},
    changelog::{ChangeKind, Changelog},
    commit::{BlameLine, CommitDetail, FileInsight, FileTimelineEntry, RiskyFile},
};

pub fn file_insight(insight: &FileInsight) -> String {
    let mut out = format!("# Gitzed: {}\n\n", insight.path);
    out.push_str("## Overview\n");
    out.push_str(&format!(
        "- Commits touching file: {}\n",
        insight.commit_count
    ));
    out.push_str(&format!("- Authors: {}\n", insight.author_count));
    if let Some((author, count)) = insight.top_authors.first() {
        out.push_str(&format!("- Top author: {author} ({count} commits)\n"));
    }
    out.push_str(&format!(
        "- Churn: +{} / -{}\n",
        insight.churn_added, insight.churn_deleted
    ));
    out.push_str(&format!(
        "- Bugfix-like commits: {}\n",
        insight.bugfix_commits
    ));
    out.push_str(&format!("- Risk level: {}\n", insight.risk_level));
    if let Some(url) = &insight.remote_file_url {
        out.push_str(&format!("- Remote file: {url}\n"));
    }

    if let Some(first) = &insight.first_commit {
        out.push_str("\n## First Seen\n");
        out.push_str(&format_commit_line(
            first.short_sha.as_str(),
            &first.date,
            &first.author,
            &first.summary,
            first.remote_url.as_deref(),
        ));
    }

    out.push_str("\n## Recent Important Changes\n");
    for commit in &insight.recent_commits {
        out.push_str(&format_commit_line(
            &commit.short_sha,
            &commit.date,
            &commit.author,
            &commit.summary,
            commit.remote_url.as_deref(),
        ));
    }

    out.push_str("\n## Top Authors\n");
    for (author, count) in &insight.top_authors {
        out.push_str(&format!("- {author}: {count} commits\n"));
    }

    out
}

pub fn commit_detail(commit: &CommitDetail) -> String {
    let mut out = format!("# Commit {}\n\n", commit.short_sha);
    out.push_str("## Summary\n");
    out.push_str(&format!(
        "- Author: {} <{}>\n",
        commit.author, commit.author_email
    ));
    out.push_str(&format!(
        "- Committer: {} <{}>\n",
        commit.committer, commit.committer_email
    ));
    out.push_str(&format!("- Date: {}\n", commit.date));
    if !commit.parents.is_empty() {
        out.push_str(&format!("- Parents: {}\n", commit.parents.join(", ")));
    }
    if !commit.refs.is_empty() {
        out.push_str(&format!("- Refs: {}\n", commit.refs.join(", ")));
    }
    if let Some(url) = &commit.remote_url {
        out.push_str(&format!("- Remote: {url}\n"));
    }
    if let Some(url) = &commit.pr_search_url {
        out.push_str(&format!("- PR search: {url}\n"));
    }

    out.push_str("\n## Message\n");
    out.push_str(commit.message.trim());
    out.push('\n');

    out.push_str("\n## Files Changed\n");
    for file in &commit.files {
        let stat = match (file.added, file.deleted) {
            (Some(a), Some(d)) => format!("+{a} / -{d}"),
            _ => "binary".to_string(),
        };
        out.push_str(&format!("- {} ({})\n", file.path, stat));
    }

    out.push_str("\n## Risk Notes\n");
    for note in &commit.risk_notes {
        out.push_str(&format!("- {note}\n"));
    }
    out
}

pub fn blame(lines: &[BlameLine]) -> String {
    let mut out = "# Gitzed: Blame Range\n\n".to_string();
    for line in lines {
        out.push_str(&format!(
            "- L{} `{}` {} — {} ({})\n",
            line.line, line.short_sha, line.author, line.summary, line.date
        ));
        if let Some(url) = &line.remote_url {
            out.push_str(&format!("  Remote: {url}\n"));
        }
        out.push_str(&format!("  `{}`\n", line.content.trim()));
    }
    out
}

pub fn timeline(path: &str, entries: &[FileTimelineEntry]) -> String {
    let mut out = format!("# Gitzed Timeline: {path}\n\n");
    for entry in entries {
        out.push_str(&format_commit_line(
            &entry.commit.short_sha,
            &entry.commit.date,
            &entry.commit.author,
            &format!(
                "{} (+{} / -{})",
                entry.commit.summary, entry.added, entry.deleted
            ),
            entry.commit.remote_url.as_deref(),
        ));
    }
    out
}

pub fn changelog(changelog: &Changelog) -> String {
    let mut out = format!("# Changelog: {}\n\n", changelog.range);
    for kind in [
        ChangeKind::Breaking,
        ChangeKind::Feature,
        ChangeKind::Fix,
        ChangeKind::Refactor,
        ChangeKind::Docs,
        ChangeKind::Test,
        ChangeKind::Chore,
        ChangeKind::Other,
    ] {
        let entries: Vec<_> = changelog
            .entries
            .iter()
            .filter(|entry| entry.kind == kind)
            .collect();
        if entries.is_empty() {
            continue;
        }
        out.push_str(&format!("## {:?}\n", kind));
        for entry in entries {
            let refs = if entry.issue_refs.is_empty() {
                String::new()
            } else {
                format!(" ({})", entry.issue_refs.join(", "))
            };
            if let Some(url) = &entry.remote_url {
                out.push_str(&format!(
                    "- [{}]({}) {}{}\n",
                    short(&entry.sha),
                    url,
                    entry.summary,
                    refs
                ));
            } else {
                out.push_str(&format!(
                    "- `{}` {}{}\n",
                    short(&entry.sha),
                    entry.summary,
                    refs
                ));
            }
        }
        out.push('\n');
    }

    if !changelog.breaking_changes.is_empty() {
        out.push_str("## Breaking Changes Guess\n");
        for change in &changelog.breaking_changes {
            out.push_str(&format!("- {change}\n"));
        }
        out.push('\n');
    }

    out.push_str("## Contributors\n");
    for contributor in &changelog.contributors {
        out.push_str(&format!("- {contributor}\n"));
    }
    out
}

pub fn contributor_map(map: &HashMap<String, Vec<(String, usize)>>) -> String {
    let mut areas: Vec<_> = map.iter().collect();
    areas.sort_by(|a, b| a.0.cmp(b.0));
    let mut out = "# Gitzed: Contributor Map\n\n".to_string();
    for (area, authors) in areas {
        out.push_str(&format!("## {area}\n"));
        for (author, count) in authors {
            out.push_str(&format!("- {author}: {count} touches\n"));
        }
        out.push('\n');
    }
    out
}

pub fn risky_files(files: &[RiskyFile]) -> String {
    let mut out = "# Gitzed: Risky Files\n\n".to_string();
    for file in files {
        out.push_str(&format!(
            "- `{}` score {}: {} commits, {} authors, {} bugfix-like commits, +{} / -{}\n",
            file.path,
            file.score,
            file.commits,
            file.authors,
            file.bugfix_commits,
            file.added,
            file.deleted
        ));
    }
    out
}

pub fn branch_summary(summary: &BranchSummary) -> String {
    let mut out = "# Gitzed: Branch Summary\n\n".to_string();
    if let Some(branch) = &summary.current_branch {
        out.push_str(&format!("- Current branch: {branch}\n"));
    }
    if let Some(branch) = &summary.default_branch {
        out.push_str(&format!("- Default branch: {branch}\n"));
    }
    out.push_str("\n");
    out.push_str(&stale_branches(&summary.stale));
    out
}

pub fn stale_branches(branches: &[StaleBranch]) -> String {
    let mut out = "## Stale Branches\n".to_string();
    if branches.is_empty() {
        out.push_str("- No stale branches found with the configured threshold.\n");
        return out;
    }
    for branch in branches {
        let status = if branch.merged { "merged" } else { "unmerged" };
        let ahead = branch
            .ahead
            .map(|value| value.to_string())
            .unwrap_or_else(|| "?".to_string());
        let behind = branch
            .behind
            .map(|value| value.to_string())
            .unwrap_or_else(|| "?".to_string());
        out.push_str(&format!(
            "- `{}`: {} days old, {}, ahead {}, behind {}, last by {} on {}\n",
            branch.name, branch.days_old, status, ahead, behind, branch.author, branch.date
        ));
    }
    out
}

fn format_commit_line(
    short: &str,
    date: &str,
    author: &str,
    summary: &str,
    url: Option<&str>,
) -> String {
    match url {
        Some(url) => format!("- [`{short}`]({url}) {date} {author} — {summary}\n"),
        None => format!("- `{short}` {date} {author} — {summary}\n"),
    }
}

fn short(sha: &str) -> String {
    sha.chars().take(8).collect()
}
