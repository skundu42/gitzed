use std::{env, process::Command};

use serde::Serialize;
use serde_json::Value;

use crate::{
    remote::{Provider, RemoteInfo},
    GitRunner, Result,
};

#[derive(Clone, Debug, Serialize)]
pub struct RemoteContext {
    pub provider: Provider,
    pub commit: String,
    pub commit_url: Option<String>,
    pub pr_search_url: Option<String>,
    pub pull_requests: Vec<PullRequestReference>,
    pub issues: Vec<IssueReference>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PullRequestReference {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct IssueReference {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub url: String,
}

pub fn lookup(
    git: &GitRunner,
    remote: &RemoteInfo,
    sha_or_ref: &str,
    token_env: Option<&str>,
) -> Result<RemoteContext> {
    let commit = git
        .run(&["rev-parse", sha_or_ref])
        .unwrap_or_else(|_| sha_or_ref.to_string())
        .trim()
        .to_string();
    let message = git
        .run(&["log", "-1", "--format=%B", &commit])
        .unwrap_or_default();
    let mut context = RemoteContext {
        provider: remote.provider.clone(),
        commit_url: remote.commit_url(&commit),
        pr_search_url: remote.pr_search_url(&commit),
        commit: commit.clone(),
        pull_requests: Vec::new(),
        issues: Vec::new(),
        notes: Vec::new(),
    };

    match remote.provider {
        Provider::GitHub => {
            if let Some((owner, repo)) = github_owner_repo(remote) {
                lookup_github(&mut context, &owner, &repo, &commit, &message, token_env);
            } else {
                context
                    .notes
                    .push("Could not parse GitHub owner/repo from remote URL.".to_string());
            }
        }
        Provider::GitLab => {
            if let Some(project) = gitlab_project(remote) {
                lookup_gitlab(&mut context, &project, &commit, &message, token_env);
            } else {
                context
                    .notes
                    .push("Could not parse GitLab project path from remote URL.".to_string());
            }
        }
        Provider::Bitbucket => context.notes.push(
            "Bitbucket API lookup is not implemented yet; use the generated pull request search URL."
                .to_string(),
        ),
        Provider::AzureDevOps => context.notes.push(
            "Azure DevOps API lookup is not implemented yet; use the generated pull request search URL."
                .to_string(),
        ),
        Provider::Unknown => context.notes.push(
            "Remote provider is unknown; only local commit information is available.".to_string(),
        ),
    }

    Ok(context)
}

fn lookup_github(
    context: &mut RemoteContext,
    owner: &str,
    repo: &str,
    commit: &str,
    message: &str,
    token_env: Option<&str>,
) {
    let search = curl_json(
        &format!("https://api.github.com/search/issues?q={commit}+repo:{owner}/{repo}+type:pr"),
        token_env,
        ApiProvider::GitHub,
    );
    if let Some(items) = search
        .as_ref()
        .and_then(|value| value.get("items"))
        .and_then(Value::as_array)
    {
        for item in items.iter().take(5) {
            context.pull_requests.push(PullRequestReference {
                number: item
                    .get("number")
                    .and_then(Value::as_u64)
                    .unwrap_or_default(),
                title: item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                state: item
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                url: item
                    .get("html_url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            });
        }
    } else {
        context.notes.push(
            "GitHub PR API lookup skipped or failed; generated search links are still available."
                .to_string(),
        );
    }

    for number in issue_numbers(message).into_iter().take(10) {
        let issue = curl_json(
            &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}"),
            token_env,
            ApiProvider::GitHub,
        );
        if issue
            .as_ref()
            .is_some_and(|issue| issue.get("pull_request").is_some())
        {
            continue;
        }
        context.issues.push(IssueReference {
            number,
            title: issue
                .as_ref()
                .and_then(|issue| issue.get("title"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Referenced issue #{number}")),
            state: issue
                .as_ref()
                .and_then(|issue| issue.get("state"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            url: issue
                .as_ref()
                .and_then(|issue| issue.get("html_url"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://github.com/{owner}/{repo}/issues/{number}")),
        });
    }
}

fn lookup_gitlab(
    context: &mut RemoteContext,
    project: &str,
    commit: &str,
    message: &str,
    token_env: Option<&str>,
) {
    let encoded_project = percent_encode(project);
    if let Some(mrs) = curl_json(
        &format!(
            "https://gitlab.com/api/v4/projects/{encoded_project}/merge_requests?scope=all&search={commit}"
        ),
        token_env,
        ApiProvider::GitLab,
    )
    .and_then(|value| value.as_array().cloned())
    {
        for mr in mrs.iter().take(5) {
            context.pull_requests.push(PullRequestReference {
                number: mr.get("iid").and_then(Value::as_u64).unwrap_or_default(),
                title: mr
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                state: mr
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                url: mr
                    .get("web_url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            });
        }
    } else {
        context.notes.push("GitLab merge request API lookup skipped or failed; generated search links are still available.".to_string());
    }

    for number in issue_numbers(message).into_iter().take(10) {
        let issue = curl_json(
            &format!("https://gitlab.com/api/v4/projects/{encoded_project}/issues/{number}"),
            token_env,
            ApiProvider::GitLab,
        );
        context.issues.push(IssueReference {
            number,
            title: issue
                .as_ref()
                .and_then(|issue| issue.get("title"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Referenced issue #{number}")),
            state: issue
                .as_ref()
                .and_then(|issue| issue.get("state"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            url: issue
                .as_ref()
                .and_then(|issue| issue.get("web_url"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("https://gitlab.com/{project}/-/issues/{number}")),
        });
    }
}

#[derive(Clone, Copy)]
enum ApiProvider {
    GitHub,
    GitLab,
}

fn curl_json(url: &str, token_env: Option<&str>, provider: ApiProvider) -> Option<Value> {
    let mut command = Command::new("curl");
    command.args(["-fsSL", "-H", "User-Agent: gitzed"]);
    if matches!(provider, ApiProvider::GitHub) {
        command.args(["-H", "Accept: application/vnd.github+json"]);
    }
    if let Some(token) = token_env.and_then(|name| env::var(name).ok()) {
        match provider {
            ApiProvider::GitHub => {
                command.args(["-H", &format!("Authorization: Bearer {token}")]);
            }
            ApiProvider::GitLab => {
                command.args(["-H", &format!("PRIVATE-TOKEN: {token}")]);
            }
        }
    }
    command.arg(url);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn github_owner_repo(remote: &RemoteInfo) -> Option<(String, String)> {
    let base = remote.web_base.as_ref()?;
    let marker = "github.com/";
    let path = base.split_once(marker)?.1;
    let mut parts = path.split('/');
    Some((parts.next()?.to_string(), parts.next()?.to_string()))
}

fn gitlab_project(remote: &RemoteInfo) -> Option<String> {
    let base = remote.web_base.as_ref()?;
    let marker = "gitlab.com/";
    Some(base.split_once(marker)?.1.to_string())
}

fn issue_numbers(message: &str) -> Vec<u64> {
    let mut numbers = Vec::new();
    for token in message.split_whitespace() {
        let token = token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '#');
        if let Some(number) = token.strip_prefix('#').and_then(|value| value.parse().ok()) {
            if !numbers.contains(&number) {
                numbers.push(number);
            }
        }
    }
    numbers
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_issue_numbers() {
        assert_eq!(
            issue_numbers("fixes #12 and refs #12, closes #34"),
            vec![12, 34]
        );
    }

    #[test]
    fn encodes_project_paths() {
        assert_eq!(percent_encode("owner/repo"), "owner%2Frepo");
    }
}
