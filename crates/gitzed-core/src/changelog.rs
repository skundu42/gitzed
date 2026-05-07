use serde::Serialize;

use crate::{contains_keyword, remote::RemoteInfo, GitRunner, Result};

#[derive(Clone, Debug, Serialize)]
pub struct Changelog {
    pub range: String,
    pub entries: Vec<ChangelogEntry>,
    pub contributors: Vec<String>,
    pub breaking_changes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ChangelogEntry {
    pub sha: String,
    pub author: String,
    pub summary: String,
    pub kind: ChangeKind,
    pub remote_url: Option<String>,
    pub issue_refs: Vec<String>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum ChangeKind {
    Feature,
    Fix,
    Refactor,
    Docs,
    Test,
    Chore,
    Breaking,
    Other,
}

pub fn generate(git: &GitRunner, range: &str, remote: &RemoteInfo) -> Result<Changelog> {
    let output = git.run(&[
        "log",
        "--date=short",
        "--format=%H%x1f%an%x1f%s%x1f%b",
        range,
    ])?;
    let mut entries = Vec::new();
    let mut contributors = Vec::new();
    let mut breaking_changes = Vec::new();

    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        let mut parts = line.splitn(4, '\x1f');
        let sha = parts.next().unwrap_or_default().to_string();
        let author = parts.next().unwrap_or_default().to_string();
        let summary = parts.next().unwrap_or_default().to_string();
        let body = parts.next().unwrap_or_default().to_string();
        if !contributors.iter().any(|name| name == &author) {
            contributors.push(author.clone());
        }

        let combined = format!("{summary}\n{body}");
        let kind = classify(&combined);
        if kind == ChangeKind::Breaking
            || contains_keyword(&combined, &["breaking change".into(), "!:".into()])
        {
            breaking_changes.push(format!("{} {}", short(&sha), summary));
        }
        entries.push(ChangelogEntry {
            remote_url: remote.commit_url(&sha),
            issue_refs: issue_refs(&combined),
            sha,
            author,
            summary,
            kind,
        });
    }

    entries.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.summary.cmp(&b.summary)));
    contributors.sort();
    Ok(Changelog {
        range: range.to_string(),
        entries,
        contributors,
        breaking_changes,
    })
}

fn classify(message: &str) -> ChangeKind {
    let lower = message.to_ascii_lowercase();
    if lower.contains("breaking change") || lower.contains("!:") {
        ChangeKind::Breaking
    } else if lower.starts_with("feat") || lower.contains(" add ") || lower.contains("new ") {
        ChangeKind::Feature
    } else if lower.starts_with("fix") || lower.contains("bug") || lower.contains("hotfix") {
        ChangeKind::Fix
    } else if lower.starts_with("refactor") || lower.contains("refactor") {
        ChangeKind::Refactor
    } else if lower.starts_with("docs") || lower.contains("readme") {
        ChangeKind::Docs
    } else if lower.starts_with("test") || lower.contains("test") {
        ChangeKind::Test
    } else if lower.starts_with("chore") || lower.starts_with("build") || lower.starts_with("ci") {
        ChangeKind::Chore
    } else {
        ChangeKind::Other
    }
}

fn issue_refs(message: &str) -> Vec<String> {
    message
        .split_whitespace()
        .filter_map(|token| {
            let token = token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '#');
            if token.starts_with('#') && token[1..].chars().all(|ch| ch.is_ascii_digit()) {
                Some(token.to_string())
            } else {
                None
            }
        })
        .collect()
}

fn short(sha: &str) -> String {
    sha.chars().take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_conventional_commits() {
        assert_eq!(classify("feat: add thing"), ChangeKind::Feature);
        assert_eq!(classify("fix: bug"), ChangeKind::Fix);
        assert_eq!(classify("feat!: replace API"), ChangeKind::Breaking);
    }
}
