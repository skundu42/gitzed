use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::{
    contains_keyword, engine::Settings, remote::RemoteInfo, short_sha, GitRunner, GitzedError,
    Result,
};

#[derive(Clone, Debug, Serialize)]
pub struct GitCommit {
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_email: String,
    pub date: String,
    pub summary: String,
    pub remote_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileInsight {
    pub path: String,
    pub commit_count: usize,
    pub author_count: usize,
    pub top_authors: Vec<(String, usize)>,
    pub first_commit: Option<GitCommit>,
    pub recent_commits: Vec<GitCommit>,
    pub churn_added: u64,
    pub churn_deleted: u64,
    pub bugfix_commits: usize,
    pub risk_level: String,
    pub remote_file_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileTimelineEntry {
    pub commit: GitCommit,
    pub added: u64,
    pub deleted: u64,
    pub path: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileChange {
    pub path: String,
    pub added: Option<u64>,
    pub deleted: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommitDetail {
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_email: String,
    pub committer: String,
    pub committer_email: String,
    pub date: String,
    pub parents: Vec<String>,
    pub refs: Vec<String>,
    pub message: String,
    pub files: Vec<FileChange>,
    pub risk_notes: Vec<String>,
    pub remote_url: Option<String>,
    pub pr_search_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BlameLine {
    pub line: u32,
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_email: String,
    pub date: String,
    pub summary: String,
    pub content: String,
    pub remote_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RiskyFile {
    pub path: String,
    pub commits: usize,
    pub authors: usize,
    pub bugfix_commits: usize,
    pub added: u64,
    pub deleted: u64,
    pub score: usize,
}

pub fn file_insight(
    git: &GitRunner,
    settings: &Settings,
    path: &str,
    remote: &RemoteInfo,
) -> Result<FileInsight> {
    let timeline = file_timeline(git, settings, path, remote)?;
    let mut authors: HashMap<String, usize> = HashMap::new();
    let mut added = 0;
    let mut deleted = 0;
    let mut bugfix_commits = 0;

    for entry in &timeline {
        *authors.entry(entry.commit.author.clone()).or_default() += 1;
        added += entry.added;
        deleted += entry.deleted;
        if contains_keyword(&entry.commit.summary, &settings.risk_keywords) {
            bugfix_commits += 1;
        }
    }

    let author_count = authors.len();
    let mut top_authors: Vec<_> = authors.into_iter().collect();
    top_authors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_authors.truncate(8);

    let risk_level = risk_level(timeline.len(), top_authors.len(), bugfix_commits);
    let first_commit = timeline.last().map(|entry| entry.commit.clone());
    let recent_commits = timeline
        .iter()
        .take(12)
        .map(|entry| entry.commit.clone())
        .collect();
    let head = git.run(&["rev-parse", "HEAD"]).unwrap_or_default();

    Ok(FileInsight {
        path: path.to_string(),
        commit_count: timeline.len(),
        author_count,
        top_authors,
        first_commit,
        recent_commits,
        churn_added: added,
        churn_deleted: deleted,
        bugfix_commits,
        risk_level,
        remote_file_url: remote.file_url(head.trim(), path, None),
    })
}

pub fn file_timeline(
    git: &GitRunner,
    settings: &Settings,
    path: &str,
    remote: &RemoteInfo,
) -> Result<Vec<FileTimelineEntry>> {
    let max_count = format!("--max-count={}", settings.max_commits);
    let output = git.run(&[
        "log",
        "--follow",
        "--date=short",
        "--numstat",
        &max_count,
        "--format=commit:%H%x1f%h%x1f%an%x1f%ae%x1f%ad%x1f%s",
        "--",
        path,
    ])?;

    let mut entries = Vec::new();
    let mut current: Option<GitCommit> = None;
    for line in output.lines() {
        if let Some(raw) = line.strip_prefix("commit:") {
            if let Some(commit) = current.take() {
                entries.push(FileTimelineEntry {
                    path: path.to_string(),
                    commit,
                    added: 0,
                    deleted: 0,
                });
            }
            current = Some(parse_commit_row(raw, remote)?);
        } else if !line.trim().is_empty() {
            if let Some(last) = current.as_ref() {
                let (added, deleted, file_path) = parse_numstat(line);
                entries.push(FileTimelineEntry {
                    commit: last.clone(),
                    added,
                    deleted,
                    path: file_path.unwrap_or_else(|| path.to_string()),
                });
                current = None;
            }
        }
    }
    if let Some(commit) = current {
        entries.push(FileTimelineEntry {
            path: path.to_string(),
            commit,
            added: 0,
            deleted: 0,
        });
    }

    entries.retain(|entry| {
        !settings
            .ignore_authors
            .iter()
            .any(|author| author.eq_ignore_ascii_case(&entry.commit.author))
            && !is_ignored_path(&entry.path, &settings.ignore_paths)
    });
    Ok(entries)
}

pub fn commit_detail(git: &GitRunner, sha: &str, remote: &RemoteInfo) -> Result<CommitDetail> {
    let metadata = git.run(&[
        "show",
        "-s",
        "--date=iso-strict",
        "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%cn%x1f%ce%x1f%ad%x1f%P%x1f%D%x1f%B",
        sha,
    ])?;
    let mut parts = metadata.trim_end().splitn(10, '\x1f');
    let full_sha = required(parts.next(), "commit sha")?.to_string();
    let short = required(parts.next(), "short sha")?.to_string();
    let author = required(parts.next(), "author")?.to_string();
    let author_email = required(parts.next(), "author email")?.to_string();
    let committer = required(parts.next(), "committer")?.to_string();
    let committer_email = required(parts.next(), "committer email")?.to_string();
    let date = required(parts.next(), "date")?.to_string();
    let parents: Vec<String> = required(parts.next(), "parents")?
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let refs: Vec<String> = required(parts.next(), "refs")?
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect();
    let message = parts.next().unwrap_or_default().trim().to_string();

    let numstat = git.run(&["show", "--numstat", "--format=", sha])?;
    let files: Vec<FileChange> = numstat
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (added, deleted, path) = parse_numstat_optional(line);
            FileChange {
                path: path.unwrap_or_default(),
                added,
                deleted,
            }
        })
        .collect();

    let mut risk_notes = Vec::new();
    if parents.len() > 1 {
        risk_notes
            .push("Merge commit; inspect conflict resolution and merged branch scope.".to_string());
    }
    if files.len() > 20 {
        risk_notes.push(format!(
            "Large change surface: {} files changed.",
            files.len()
        ));
    }
    if contains_keyword(
        &message,
        &["revert".into(), "hotfix".into(), "regression".into()],
    ) {
        risk_notes
            .push("Commit message suggests rollback, hotfix, or regression context.".to_string());
    }
    if files.iter().any(|file| file.path.contains("test")) {
        risk_notes.push(
            "Includes tests; verify they cover changed behavior rather than only snapshots."
                .to_string(),
        );
    } else {
        risk_notes.push("No obvious test files changed.".to_string());
    }

    Ok(CommitDetail {
        sha: full_sha.clone(),
        short_sha: short,
        author,
        author_email,
        committer,
        committer_email,
        date,
        parents,
        refs,
        message,
        files,
        risk_notes,
        remote_url: remote.commit_url(&full_sha),
        pr_search_url: remote.pr_search_url(&full_sha),
    })
}

pub fn blame_range(
    git: &GitRunner,
    path: &str,
    start: u32,
    end: u32,
    remote: &RemoteInfo,
) -> Result<Vec<BlameLine>> {
    if start == 0 || end < start {
        return Err(GitzedError::InvalidInput(
            "line range must be 1-based and end must be >= start".to_string(),
        ));
    }

    let range = format!("{start},{end}");
    let output = git.run(&["blame", "--line-porcelain", "-L", &range, "--", path])?;
    let mut lines = Vec::new();
    let mut current = BlameBuilder::default();

    for raw in output.lines() {
        if raw.starts_with('\t') {
            let content = raw.trim_start_matches('\t').to_string();
            if let (Some(sha), Some(line)) = (current.sha.take(), current.line.take()) {
                lines.push(BlameLine {
                    short_sha: short_sha(&sha),
                    remote_url: remote.file_url(&sha, path, Some(line)),
                    sha,
                    line,
                    author: current
                        .author
                        .take()
                        .unwrap_or_else(|| "Unknown".to_string()),
                    author_email: current.author_email.take().unwrap_or_default(),
                    date: current.date.take().unwrap_or_default(),
                    summary: current.summary.take().unwrap_or_default(),
                    content,
                });
            }
            current = BlameBuilder::default();
            continue;
        }

        if raw.len() >= 40 && raw.as_bytes().get(40) == Some(&b' ') {
            let mut parts = raw.split_whitespace();
            current.sha = parts.next().map(str::to_string);
            let _original_line = parts.next();
            current.line = parts.next().and_then(|value| value.parse().ok());
        } else if let Some(value) = raw.strip_prefix("author ") {
            current.author = Some(value.to_string());
        } else if let Some(value) = raw.strip_prefix("author-mail ") {
            current.author_email = Some(value.trim_matches(['<', '>']).to_string());
        } else if let Some(value) = raw.strip_prefix("author-time ") {
            current.date =
                Some(unix_seconds_to_utc_date(value).unwrap_or_else(|| value.to_string()));
        } else if let Some(value) = raw.strip_prefix("summary ") {
            current.summary = Some(value.to_string());
        }
    }

    Ok(lines)
}

pub fn contributor_map(
    git: &GitRunner,
    settings: &Settings,
    path: Option<&str>,
) -> Result<HashMap<String, Vec<(String, usize)>>> {
    let max_count = format!("--max-count={}", settings.max_commits);
    let mut args = vec!["log", "--numstat", "--format=author:%an", &max_count, "--"];
    if let Some(path) = path {
        args.push(path);
    }
    let output = git.run(&args)?;
    let mut current_author = String::new();
    let mut ownership: HashMap<String, HashMap<String, usize>> = HashMap::new();

    for line in output.lines() {
        if let Some(author) = line.strip_prefix("author:") {
            current_author = author.to_string();
            continue;
        }
        if current_author.is_empty() || line.trim().is_empty() {
            continue;
        }
        let (_, _, file_path) = parse_numstat(line);
        if let Some(file_path) = file_path {
            if is_ignored_path(&file_path, &settings.ignore_paths) {
                continue;
            }
            let area = area_for_path(&file_path);
            *ownership
                .entry(area)
                .or_default()
                .entry(current_author.clone())
                .or_default() += 1;
        }
    }

    let mut result = HashMap::new();
    for (area, authors) in ownership {
        let mut authors: Vec<_> = authors.into_iter().collect();
        authors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        authors.truncate(5);
        result.insert(area, authors);
    }
    Ok(result)
}

pub fn risky_files(git: &GitRunner, settings: &Settings) -> Result<Vec<RiskyFile>> {
    let max_count = format!("--max-count={}", settings.max_commits);
    let output = git.run(&[
        "log",
        "--numstat",
        &max_count,
        "--format=commit:%H%x1f%an%x1f%s",
    ])?;
    let mut current_author = String::new();
    let mut current_summary = String::new();
    let mut files: HashMap<String, FileRiskAccumulator> = HashMap::new();

    for line in output.lines() {
        if let Some(raw) = line.strip_prefix("commit:") {
            let mut parts = raw.splitn(3, '\x1f');
            let _sha = parts.next();
            current_author = parts.next().unwrap_or_default().to_string();
            current_summary = parts.next().unwrap_or_default().to_string();
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let (added, deleted, path) = parse_numstat(line);
        let Some(path) = path else { continue };
        if is_ignored_path(&path, &settings.ignore_paths) {
            continue;
        }
        let acc = files.entry(path).or_default();
        acc.commits += 1;
        acc.authors.insert(current_author.clone());
        acc.added += added;
        acc.deleted += deleted;
        if contains_keyword(&current_summary, &settings.risk_keywords) {
            acc.bugfix_commits += 1;
        }
    }

    let mut risky: Vec<_> = files
        .into_iter()
        .map(|(path, acc)| {
            let authors = acc.authors.len();
            let score = acc.commits
                + authors * 3
                + acc.bugfix_commits * 5
                + ((acc.added + acc.deleted) / 500) as usize;
            RiskyFile {
                path,
                commits: acc.commits,
                authors,
                bugfix_commits: acc.bugfix_commits,
                added: acc.added,
                deleted: acc.deleted,
                score,
            }
        })
        .filter(|file| file.score >= 8)
        .collect();
    risky.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    risky.truncate(25);
    Ok(risky)
}

fn parse_commit_row(raw: &str, remote: &RemoteInfo) -> Result<GitCommit> {
    let mut parts = raw.splitn(6, '\x1f');
    let sha = required(parts.next(), "sha")?.to_string();
    Ok(GitCommit {
        short_sha: parts
            .next()
            .unwrap_or_else(|| &sha[..sha.len().min(8)])
            .to_string(),
        author: required(parts.next(), "author")?.to_string(),
        author_email: parts.next().unwrap_or_default().to_string(),
        date: parts.next().unwrap_or_default().to_string(),
        summary: parts.next().unwrap_or_default().to_string(),
        remote_url: remote.commit_url(&sha),
        sha,
    })
}

fn parse_numstat(line: &str) -> (u64, u64, Option<String>) {
    let (added, deleted, path) = parse_numstat_optional(line);
    (added.unwrap_or(0), deleted.unwrap_or(0), path)
}

fn parse_numstat_optional(line: &str) -> (Option<u64>, Option<u64>, Option<String>) {
    let mut parts = line.split('\t');
    let added = parts.next().and_then(|value| value.parse::<u64>().ok());
    let deleted = parts.next().and_then(|value| value.parse::<u64>().ok());
    let path = parts.next().map(normalize_git_path);
    (added, deleted, path)
}

fn normalize_git_path(path: &str) -> String {
    if let Some((_, to)) = path.split_once(" => ") {
        return to.trim_matches(['{', '}']).to_string();
    }
    path.to_string()
}

fn required<'a>(value: Option<&'a str>, name: &str) -> Result<&'a str> {
    value.ok_or_else(|| GitzedError::InvalidInput(format!("missing {name} in git output")))
}

fn risk_level(commits: usize, authors: usize, bugfix_commits: usize) -> String {
    let score = commits / 10 + authors * 2 + bugfix_commits * 3;
    match score {
        0..=5 => "Low".to_string(),
        6..=14 => "Medium".to_string(),
        15..=30 => "Medium-high".to_string(),
        _ => "High".to_string(),
    }
}

fn is_ignored_path(path: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim_end_matches("**");
        path.starts_with(pattern.trim_start_matches('/'))
    })
}

fn area_for_path(path: &str) -> String {
    let mut parts = path.split('/');
    match (parts.next(), parts.next()) {
        (Some(first), Some(second)) => format!("{first}/{second}"),
        (Some(first), None) => first.to_string(),
        _ => ".".to_string(),
    }
}

fn unix_seconds_to_utc_date(seconds: &str) -> Option<String> {
    let mut days = seconds.parse::<i64>().ok()?.div_euclid(86_400);
    let mut year = 1970;
    loop {
        let year_days = if is_leap_year(year) { 366 } else { 365 };
        if days < year_days {
            break;
        }
        days -= year_days;
        year += 1;
    }

    let month_days = [
        31,
        if is_leap_year(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1;
    for days_in_month in month_days {
        if days < days_in_month {
            break;
        }
        days -= days_in_month;
        month += 1;
    }
    Some(format!("{year:04}-{month:02}-{:02}", days + 1))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

#[derive(Default)]
struct BlameBuilder {
    sha: Option<String>,
    line: Option<u32>,
    author: Option<String>,
    author_email: Option<String>,
    date: Option<String>,
    summary: Option<String>,
}

#[derive(Default)]
struct FileRiskAccumulator {
    commits: usize,
    authors: HashSet<String>,
    bugfix_commits: usize,
    added: u64,
    deleted: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numstat() {
        assert_eq!(
            parse_numstat("12\t3\tsrc/lib.rs"),
            (12, 3, Some("src/lib.rs".to_string()))
        );
        assert_eq!(
            parse_numstat("-\t-\timage.png"),
            (0, 0, Some("image.png".to_string()))
        );
    }

    #[test]
    fn computes_risk_level() {
        assert_eq!(risk_level(1, 1, 0), "Low");
        assert_eq!(risk_level(40, 8, 4), "High");
    }

    #[test]
    fn formats_unix_dates() {
        assert_eq!(unix_seconds_to_utc_date("0").as_deref(), Some("1970-01-01"));
        assert_eq!(
            unix_seconds_to_utc_date("1778168555").as_deref(),
            Some("2026-05-07")
        );
    }
}
