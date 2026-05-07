use std::{
    collections::{HashMap, HashSet},
    io::Write,
    process::{Command, Stdio},
};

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
    pub rename_count: usize,
    pub rename_history: Vec<RenameEvent>,
    pub risk_notes: Vec<String>,
    pub remote_file_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileTimelineEntry {
    pub commit: GitCommit,
    pub added: u64,
    pub deleted: u64,
    pub path: String,
    pub previous_path: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RenameEvent {
    pub commit: GitCommit,
    pub from: String,
    pub to: String,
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
    pub risk_level: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RelatedCommit {
    pub commit: GitCommit,
    pub reason: String,
    pub touched_path: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct PreviousVersion {
    pub path: String,
    pub start: u32,
    pub end: u32,
    pub blamed_commit: String,
    pub parent_commit: Option<String>,
    pub previous_content: Option<String>,
    pub remote_url: Option<String>,
    pub note: Option<String>,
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

    let risk_level = risk_level(timeline.len(), author_count, bugfix_commits);
    let rename_history = rename_history(git, settings, path, remote)?;
    let risk_notes = file_risk_notes(
        timeline.len(),
        author_count,
        bugfix_commits,
        &rename_history,
    );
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
        rename_count: rename_history.len(),
        rename_history,
        risk_notes,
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
                    previous_path: None,
                });
            }
            current = Some(parse_commit_row(raw, remote)?);
        } else if !line.trim().is_empty() {
            if let Some(last) = current.as_ref() {
                let (added, deleted, file_path, previous_path) = parse_numstat_with_rename(line);
                entries.push(FileTimelineEntry {
                    commit: last.clone(),
                    added,
                    deleted,
                    path: file_path.unwrap_or_else(|| path.to_string()),
                    previous_path,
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
            previous_path: None,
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

pub fn rename_history(
    git: &GitRunner,
    settings: &Settings,
    path: &str,
    remote: &RemoteInfo,
) -> Result<Vec<RenameEvent>> {
    let max_count = format!("--max-count={}", settings.max_commits);
    let output = git.run(&[
        "log",
        "--follow",
        "--find-renames",
        "--date=short",
        "--name-status",
        &max_count,
        "--format=commit:%H%x1f%h%x1f%an%x1f%ae%x1f%ad%x1f%s",
        "--",
        path,
    ])?;

    let mut current: Option<GitCommit> = None;
    let mut events = Vec::new();
    for line in output.lines() {
        if let Some(raw) = line.strip_prefix("commit:") {
            current = Some(parse_commit_row(raw, remote)?);
            continue;
        }
        if !line.starts_with('R') {
            continue;
        }
        let mut parts = line.split('\t');
        let _status = parts.next();
        let from = parts.next().unwrap_or_default();
        let to = parts.next().unwrap_or_default();
        if from.is_empty() || to.is_empty() {
            continue;
        }
        if let Some(commit) = current.clone() {
            events.push(RenameEvent {
                commit,
                from: from.to_string(),
                to: to.to_string(),
            });
        }
    }
    Ok(events)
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
            let (added, deleted, path, _) = parse_numstat_optional(line);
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

pub fn related_commits(
    git: &GitRunner,
    settings: &Settings,
    path: &str,
    start: Option<u32>,
    end: Option<u32>,
    remote: &RemoteInfo,
) -> Result<Vec<RelatedCommit>> {
    let mut seen = HashSet::new();
    let mut related = Vec::new();

    if let (Some(start), Some(end)) = (start, end) {
        for line in blame_range(git, path, start, end, remote)? {
            if seen.insert(line.sha.clone()) {
                related.push(RelatedCommit {
                    commit: commit_summary(git, &line.sha, remote)?,
                    reason: format!("currently blamed for line {}", line.line),
                    touched_path: path.to_string(),
                });
            }
        }
    }

    let max_count = format!("--max-count={}", settings.max_commits.min(50));
    let output = git.run(&[
        "log",
        "--date=short",
        "--name-only",
        &max_count,
        "--format=commit:%H%x1f%h%x1f%an%x1f%ae%x1f%ad%x1f%s",
        "--",
        path,
    ])?;
    let mut current: Option<GitCommit> = None;
    for line in output.lines() {
        if let Some(raw) = line.strip_prefix("commit:") {
            current = Some(parse_commit_row(raw, remote)?);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if let Some(commit) = current.take() {
            if seen.insert(commit.sha.clone()) {
                related.push(RelatedCommit {
                    commit,
                    reason: "recent commit touching the same file".to_string(),
                    touched_path: line.to_string(),
                });
            }
        }
        if related.len() >= 25 {
            break;
        }
    }
    Ok(related)
}

pub fn previous_version(
    git: &GitRunner,
    path: &str,
    start: u32,
    end: u32,
    remote: &RemoteInfo,
) -> Result<PreviousVersion> {
    let blamed = blame_range(git, path, start, end, remote)?;
    let Some(first) = blamed.first() else {
        return Ok(PreviousVersion {
            path: path.to_string(),
            start,
            end,
            blamed_commit: String::new(),
            parent_commit: None,
            previous_content: None,
            remote_url: None,
            note: Some("No blame data found for the requested line range.".to_string()),
        });
    };

    let parent = git
        .run(&["rev-parse", &format!("{}^", first.sha)])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let previous_content = parent
        .as_ref()
        .and_then(|parent| git.run(&["show", &format!("{parent}:{path}")]).ok())
        .map(|content| slice_lines(&content, start, end));
    let note = if parent.is_none() {
        Some("The blamed commit has no parent; this is likely the file introduction.".to_string())
    } else if previous_content.is_none() {
        Some("Could not read the same path from the parent commit; the file may have been renamed or created there.".to_string())
    } else {
        None
    };

    Ok(PreviousVersion {
        path: path.to_string(),
        start,
        end,
        blamed_commit: first.sha.clone(),
        parent_commit: parent.clone(),
        previous_content,
        remote_url: parent.and_then(|parent| remote.file_url(&parent, path, Some(start))),
        note,
    })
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
            let area = area_for_path(&file_path, settings.contributor_area_depth);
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
            let notes = risky_file_notes(&acc, authors);
            RiskyFile {
                path,
                commits: acc.commits,
                authors,
                bugfix_commits: acc.bugfix_commits,
                added: acc.added,
                deleted: acc.deleted,
                score,
                risk_level: score_to_risk_level(score).to_string(),
                notes,
            }
        })
        .filter(|file| file.score >= 8)
        .collect();
    risky.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    risky.truncate(settings.risky_file_limit);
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

fn commit_summary(git: &GitRunner, sha: &str, remote: &RemoteInfo) -> Result<GitCommit> {
    let output = git.run(&[
        "show",
        "-s",
        "--date=short",
        "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%ad%x1f%s",
        sha,
    ])?;
    parse_commit_row(output.trim(), remote)
}

pub fn ai_summary(command: Option<&[String]>, subject: &str, markdown: &str) -> Result<String> {
    let Some(command) = command else {
        return Ok(format!(
            "# AI Summary: {subject}\n\nAI summaries are disabled. Configure `ai_command` in `.gitzed.json` with a command that reads markdown facts from stdin and writes a summary to stdout.\n"
        ));
    };
    let Some((program, args)) = command.split_first() else {
        return Err(GitzedError::InvalidInput(
            "`ai_command` must contain at least one program name".to_string(),
        ));
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    {
        let stdin = child.stdin.as_mut().ok_or_else(|| {
            GitzedError::InvalidInput("failed to open ai command stdin".to_string())
        })?;
        stdin.write_all(markdown.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(GitzedError::InvalidInput(format!(
            "ai command failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn slice_lines(content: &str, start: u32, end: u32) -> String {
    content
        .lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let line_no = u32::try_from(index + 1).ok()?;
            (line_no >= start && line_no <= end).then_some(line)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_numstat(line: &str) -> (u64, u64, Option<String>) {
    let (added, deleted, path, _) = parse_numstat_optional(line);
    (added.unwrap_or(0), deleted.unwrap_or(0), path)
}

fn parse_numstat_with_rename(line: &str) -> (u64, u64, Option<String>, Option<String>) {
    let (added, deleted, path, previous_path) = parse_numstat_optional(line);
    (
        added.unwrap_or(0),
        deleted.unwrap_or(0),
        path,
        previous_path,
    )
}

fn parse_numstat_optional(
    line: &str,
) -> (Option<u64>, Option<u64>, Option<String>, Option<String>) {
    let mut parts = line.split('\t');
    let added = parts.next().and_then(|value| value.parse::<u64>().ok());
    let deleted = parts.next().and_then(|value| value.parse::<u64>().ok());
    let raw_path = parts.next();
    let (path, previous_path) = raw_path
        .map(normalize_git_path)
        .map(|parsed| (Some(parsed.0), parsed.1))
        .unwrap_or((None, None));
    (added, deleted, path, previous_path)
}

fn normalize_git_path(path: &str) -> (String, Option<String>) {
    if let Some((from, to)) = expand_rename_path(path) {
        return (to, Some(from));
    }
    (path.to_string(), None)
}

fn expand_rename_path(path: &str) -> Option<(String, String)> {
    if let (Some(open), Some(close)) = (path.find('{'), path.find('}')) {
        let prefix = &path[..open];
        let suffix = &path[close + 1..];
        let inside = &path[open + 1..close];
        let (from, to) = inside.split_once(" => ")?;
        return Some((
            format!("{prefix}{from}{suffix}"),
            format!("{prefix}{to}{suffix}"),
        ));
    }

    let (from, to) = path.split_once(" => ")?;
    Some((from.to_string(), to.to_string()))
}

fn required<'a>(value: Option<&'a str>, name: &str) -> Result<&'a str> {
    value.ok_or_else(|| GitzedError::InvalidInput(format!("missing {name} in git output")))
}

fn risk_level(commits: usize, authors: usize, bugfix_commits: usize) -> String {
    let score = commits / 10 + authors * 2 + bugfix_commits * 3;
    score_to_risk_level(score).to_string()
}

fn score_to_risk_level(score: usize) -> &'static str {
    match score {
        0..=5 => "Low",
        6..=14 => "Medium",
        15..=30 => "Medium-high",
        _ => "High",
    }
}

fn is_ignored_path(path: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| {
        let pattern = pattern.trim_end_matches("**");
        path.starts_with(pattern.trim_start_matches('/'))
    })
}

fn area_for_path(path: &str, depth: usize) -> String {
    let parts: Vec<_> = path.split('/').take(depth.max(1)).collect();
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn file_risk_notes(
    commits: usize,
    authors: usize,
    bugfix_commits: usize,
    rename_history: &[RenameEvent],
) -> Vec<String> {
    let mut notes = Vec::new();
    if commits >= 50 {
        notes.push("High commit count; inspect recent edits before refactors.".to_string());
    }
    if authors >= 8 {
        notes.push("Many authors touched this file; ownership may be diffuse.".to_string());
    }
    if bugfix_commits >= 5 {
        notes.push("Several bugfix-like commits; check regression history.".to_string());
    }
    if !rename_history.is_empty() {
        notes.push(
            "File has rename history; use timeline when searching older changes.".to_string(),
        );
    }
    if notes.is_empty() {
        notes.push("No major file-level risk signals from the configured heuristics.".to_string());
    }
    notes
}

fn risky_file_notes(acc: &FileRiskAccumulator, authors: usize) -> Vec<String> {
    let mut notes = Vec::new();
    if acc.commits >= 20 {
        notes.push("high churn".to_string());
    }
    if authors >= 5 {
        notes.push("many authors".to_string());
    }
    if acc.bugfix_commits >= 3 {
        notes.push("bugfix cluster".to_string());
    }
    if acc.added + acc.deleted >= 2_000 {
        notes.push("large line movement".to_string());
    }
    notes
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
    fn expands_rename_paths() {
        assert_eq!(
            expand_rename_path("src/{old.rs => main.rs}"),
            Some(("src/old.rs".to_string(), "src/main.rs".to_string()))
        );
        assert_eq!(
            expand_rename_path("old.rs => main.rs"),
            Some(("old.rs".to_string(), "main.rs".to_string()))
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
