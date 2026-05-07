use std::collections::HashMap;

use crate::{
    branch::{BranchSummary, StaleBranch},
    changelog::{ChangeKind, Changelog},
    commit::{
        BlameLine, CommitDetail, FileInsight, FileTimelineEntry, PreviousVersion, RelatedCommit,
        RiskyFile,
    },
    discovery::RepoDiscovery,
    remote::Provider,
    remote_context::RemoteContext,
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
    out.push_str(&format!("- Rename events: {}\n", insight.rename_count));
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

    if !insight.rename_history.is_empty() {
        out.push_str("\n## Rename History\n");
        for event in &insight.rename_history {
            out.push_str(&format!(
                "- `{}` {} -> {} ({}, {})\n",
                event.commit.short_sha,
                event.from,
                event.to,
                event.commit.author,
                event.commit.date
            ));
        }
    }

    out.push_str("\n## Risk Notes\n");
    for note in &insight.risk_notes {
        out.push_str(&format!("- {note}\n"));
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
        let rename = entry
            .previous_path
            .as_ref()
            .map(|from| format!(" renamed from {from}"))
            .unwrap_or_default();
        out.push_str(&format_commit_line(
            &entry.commit.short_sha,
            &entry.commit.date,
            &entry.commit.author,
            &format!(
                "{} (+{} / -{}){}",
                entry.commit.summary, entry.added, entry.deleted, rename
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
        let notes = if file.notes.is_empty() {
            String::new()
        } else {
            format!(" [{}]", file.notes.join(", "))
        };
        out.push_str(&format!(
            "- `{}` {} score {}: {} commits, {} authors, {} bugfix-like commits, +{} / -{}{}\n",
            file.path,
            file.risk_level,
            file.score,
            file.commits,
            file.authors,
            file.bugfix_commits,
            file.added,
            file.deleted,
            notes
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
    if let Some(ahead) = summary.current_ahead {
        out.push_str(&format!("- Current branch ahead: {ahead}\n"));
    }
    if let Some(behind) = summary.current_behind {
        out.push_str(&format!("- Current branch behind: {behind}\n"));
    }
    out.push_str("\n");
    out.push_str(&stale_branches(&summary.stale));
    out
}

pub fn discovery(discovery: &RepoDiscovery) -> String {
    let mut out = "# Gitzed: Repository Discovery\n\n".to_string();
    out.push_str(&format!("- Repo root: `{}`\n", discovery.repo_root));
    out.push_str(&format!("- Worktree: `{}`\n", discovery.worktree_path));
    if let Some(head) = &discovery.head {
        out.push_str(&format!("- HEAD: `{}`\n", short(head)));
    }
    if let Some(branch) = &discovery.current_branch {
        out.push_str(&format!("- Current branch: `{branch}`\n"));
    }
    if let Some(branch) = &discovery.default_branch {
        out.push_str(&format!("- Default branch: `{branch}`\n"));
    }
    out.push_str(&format!(
        "- Dirty state: {} (staged {}, unstaged {}, untracked {})\n",
        if discovery.dirty_state.clean {
            "clean"
        } else {
            "dirty"
        },
        discovery.dirty_state.staged,
        discovery.dirty_state.unstaged,
        discovery.dirty_state.untracked
    ));
    out.push_str("\n## Remotes\n");
    for remote in &discovery.remotes {
        out.push_str(&format!(
            "- `{}` {:?}: {}{}\n",
            remote.name,
            remote.provider,
            remote.url,
            remote
                .web_base
                .as_ref()
                .map(|base| format!(" ({base})"))
                .unwrap_or_default()
        ));
    }
    out
}

pub fn related_commits(commits: &[RelatedCommit]) -> String {
    let mut out = "# Gitzed: Related Commits\n\n".to_string();
    if commits.is_empty() {
        out.push_str("- No related commits found.\n");
        return out;
    }
    for related in commits {
        out.push_str(&format_commit_line(
            &related.commit.short_sha,
            &related.commit.date,
            &related.commit.author,
            &format!(
                "{} [{}: {}]",
                related.commit.summary, related.reason, related.touched_path
            ),
            related.commit.remote_url.as_deref(),
        ));
    }
    out
}

pub fn previous_version(version: &PreviousVersion) -> String {
    let mut out = format!(
        "# Gitzed: Previous Version\n\n- File: `{}`\n- Range: {}-{}\n- Blamed commit: `{}`\n",
        version.path,
        version.start,
        version.end,
        short(&version.blamed_commit)
    );
    if let Some(parent) = &version.parent_commit {
        out.push_str(&format!("- Parent commit: `{}`\n", short(parent)));
    }
    if let Some(url) = &version.remote_url {
        out.push_str(&format!("- Remote parent file: {url}\n"));
    }
    if let Some(note) = &version.note {
        out.push_str(&format!("- Note: {note}\n"));
    }
    if let Some(content) = &version.previous_content {
        out.push_str("\n## Previous Content\n\n```text\n");
        out.push_str(content);
        out.push_str("\n```\n");
    }
    out
}

pub fn remote_context(context: &RemoteContext) -> String {
    let mut out = format!(
        "# Gitzed: Remote Context\n\n- Provider: {:?}\n",
        context.provider
    );
    out.push_str(&format!("- Commit: `{}`\n", short(&context.commit)));
    if let Some(url) = &context.commit_url {
        out.push_str(&format!("- Commit URL: {url}\n"));
    }
    if let Some(url) = &context.pr_search_url {
        out.push_str(&format!("- PR search: {url}\n"));
    }
    out.push_str("\n## Pull Requests\n");
    if context.pull_requests.is_empty() {
        out.push_str("- No pull requests found by API lookup.\n");
    }
    for pr in &context.pull_requests {
        out.push_str(&format!(
            "- #{} {} ({}) {}\n",
            pr.number, pr.title, pr.state, pr.url
        ));
    }
    out.push_str("\n## Issues\n");
    if context.issues.is_empty() {
        out.push_str("- No issues found by API lookup.\n");
    }
    for issue in &context.issues {
        out.push_str(&format!(
            "- #{} {} ({}) {}\n",
            issue.number, issue.title, issue.state, issue.url
        ));
    }
    if !context.notes.is_empty() {
        out.push_str("\n## Notes\n");
        for note in &context.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }
    out
}

pub fn github_dashboard(
    discovery: &RepoDiscovery,
    branch: &BranchSummary,
    context: &RemoteContext,
    risky: &[RiskyFile],
    contributors: &HashMap<String, Vec<(String, usize)>>,
) -> String {
    let github_remote = discovery
        .remotes
        .iter()
        .find(|remote| remote.provider == Provider::GitHub);
    let Some(remote) = github_remote else {
        let mut out = "# Gitzed GitHub Dashboard\n\n".to_string();
        out.push_str("This repository does not have a GitHub `origin` remote. Run `/gitzed-discover` for detected remotes.\n");
        return out;
    };
    let base = remote.web_base.as_deref().unwrap_or_default();
    let current_branch = discovery.current_branch.as_deref().unwrap_or("HEAD");
    let default_branch = discovery.default_branch.as_deref().unwrap_or("main");

    let mut out = "# Gitzed GitHub Dashboard\n\n".to_string();
    out.push_str("## Repository\n");
    out.push_str(&format!("- Repository: [{base}]({base})\n"));
    out.push_str(&format!("- Current branch: `{current_branch}`\n"));
    out.push_str(&format!("- Default branch: `{default_branch}`\n"));
    out.push_str(&format!(
        "- Working tree: {} (staged {}, unstaged {}, untracked {})\n",
        if discovery.dirty_state.clean {
            "clean"
        } else {
            "dirty"
        },
        discovery.dirty_state.staged,
        discovery.dirty_state.unstaged,
        discovery.dirty_state.untracked
    ));
    if let Some(ahead) = branch.current_ahead {
        out.push_str(&format!("- Ahead: {ahead}\n"));
    }
    if let Some(behind) = branch.current_behind {
        out.push_str(&format!("- Behind: {behind}\n"));
    }

    out.push_str("\n## GitHub Actions\n");
    out.push_str(&format!("- [Open repository]({base})\n"));
    out.push_str(&format!("- [Pull requests]({base}/pulls)\n"));
    out.push_str(&format!("- [Issues]({base}/issues)\n"));
    out.push_str(&format!("- [Actions]({base}/actions)\n"));
    out.push_str(&format!("- [Compare `{default_branch}`...`{current_branch}`]({base}/compare/{default_branch}...{current_branch})\n"));
    out.push_str(&format!(
        "- [Create PR]({base}/compare/{default_branch}...{current_branch}?expand=1)\n"
    ));

    out.push_str("\n## HEAD Context\n");
    if let Some(url) = &context.commit_url {
        out.push_str(&format!(
            "- Commit: [{}]({})\n",
            short(&context.commit),
            url
        ));
    } else {
        out.push_str(&format!("- Commit: `{}`\n", short(&context.commit)));
    }
    if let Some(url) = &context.pr_search_url {
        out.push_str(&format!("- Related PR search: {url}\n"));
    }
    if context.pull_requests.is_empty() {
        out.push_str("- Pull requests: none found by API lookup\n");
    } else {
        for pr in &context.pull_requests {
            out.push_str(&format!(
                "- PR #{}: [{}]({}) ({})\n",
                pr.number, pr.title, pr.url, pr.state
            ));
        }
    }
    if !context.issues.is_empty() {
        out.push_str("\n## Referenced Issues\n");
        for issue in &context.issues {
            out.push_str(&format!(
                "- #{}: [{}]({}) ({})\n",
                issue.number, issue.title, issue.url, issue.state
            ));
        }
    }

    out.push_str("\n## Review Risk Queue\n");
    if risky.is_empty() {
        out.push_str("- No risky files found with current thresholds.\n");
    }
    for file in risky.iter().take(8) {
        out.push_str(&format!(
            "- [`{}`]({}/blob/{}/{}) {} score {}: {} commits, {} authors, {} bugfix-like commits\n",
            file.path,
            base,
            current_branch,
            file.path,
            file.risk_level,
            file.score,
            file.commits,
            file.authors,
            file.bugfix_commits
        ));
    }

    out.push_str("\n## Ownership Hotspots\n");
    let mut areas: Vec<_> = contributors.iter().collect();
    areas.sort_by(|a, b| a.0.cmp(b.0));
    for (area, authors) in areas.into_iter().take(8) {
        let owners = authors
            .iter()
            .take(3)
            .map(|(author, count)| format!("{author} ({count})"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("- `{area}`: {owners}\n"));
    }

    out.push_str("\n## Branch Cleanup\n");
    if branch.stale.is_empty() {
        out.push_str("- No stale local branches found.\n");
    }
    for stale in branch.stale.iter().take(5) {
        out.push_str(&format!(
            "- `{}`: {} days old. {}\n",
            stale.name, stale.days_old, stale.recommendation
        ));
    }

    if !context.notes.is_empty() {
        out.push_str("\n## Notes\n");
        for note in &context.notes {
            out.push_str(&format!("- {note}\n"));
        }
    }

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
        if !branch.last_commit.is_empty() {
            out.push_str(&format!("  Last commit: {}\n", branch.last_commit));
        }
        out.push_str(&format!("  Recommendation: {}\n", branch.recommendation));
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
