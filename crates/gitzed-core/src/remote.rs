use crate::GitRunner;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize)]
pub enum Provider {
    GitHub,
    GitLab,
    Bitbucket,
    AzureDevOps,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct RemoteInfo {
    pub name: String,
    pub url: Option<String>,
    pub provider: Provider,
    pub web_base: Option<String>,
    pub default_branch: Option<String>,
}

impl RemoteInfo {
    pub fn commit_url(&self, sha: &str) -> Option<String> {
        Some(match self.provider {
            Provider::GitHub => format!("{}/commit/{}", self.web_base.as_ref()?, sha),
            Provider::GitLab => format!("{}/-/commit/{}", self.web_base.as_ref()?, sha),
            Provider::Bitbucket => format!("{}/commits/{}", self.web_base.as_ref()?, sha),
            Provider::AzureDevOps => format!("{}/commit/{}", self.web_base.as_ref()?, sha),
            Provider::Unknown => return None,
        })
    }

    pub fn file_url(&self, sha: &str, path: &str, line: Option<u32>) -> Option<String> {
        let encoded_path = path.trim_start_matches('/');
        let base = self.web_base.as_ref()?;
        let url = match self.provider {
            Provider::GitHub => format!("{base}/blob/{sha}/{encoded_path}"),
            Provider::GitLab => format!("{base}/-/blob/{sha}/{encoded_path}"),
            Provider::Bitbucket => format!("{base}/src/{sha}/{encoded_path}"),
            Provider::AzureDevOps => {
                format!("{base}?path={encoded_path}&version=GC{sha}")
            }
            Provider::Unknown => return None,
        };

        Some(match (self.provider.clone(), line) {
            (Provider::GitLab, Some(line)) => format!("{url}#L{line}"),
            (Provider::GitHub | Provider::Bitbucket, Some(line)) => format!("{url}#L{line}"),
            _ => url,
        })
    }

    pub fn pr_search_url(&self, sha_or_text: &str) -> Option<String> {
        let base = self.web_base.as_ref()?;
        Some(match self.provider {
            Provider::GitHub => format!("{base}/pulls?q={sha_or_text}+is%3Apr"),
            Provider::GitLab => format!("{base}/-/merge_requests?scope=all&search={sha_or_text}"),
            Provider::Bitbucket => format!("{base}/pull-requests?search={sha_or_text}"),
            Provider::AzureDevOps => format!("{base}/pullrequests?_a=mine&search={sha_or_text}"),
            Provider::Unknown => return None,
        })
    }
}

pub fn detect(git: &GitRunner) -> RemoteInfo {
    let url = git
        .run(&["remote", "get-url", "origin"])
        .ok()
        .map(|url| url.trim().to_string())
        .filter(|url| !url.is_empty());

    let default_branch = git
        .run(&["symbolic-ref", "refs/remotes/origin/HEAD", "--short"])
        .ok()
        .and_then(|branch| branch.trim().strip_prefix("origin/").map(str::to_string))
        .or_else(|| Some("main".to_string()));

    let (provider, web_base) = url
        .as_ref()
        .and_then(|url| parse_remote(url))
        .unwrap_or((Provider::Unknown, None));

    RemoteInfo {
        name: "origin".to_string(),
        url,
        provider,
        web_base,
        default_branch,
    }
}

pub fn parse_remote(url: &str) -> Option<(Provider, Option<String>)> {
    let normalized = normalize_git_url(url)?;
    let provider = if normalized.contains("github.com/") {
        Provider::GitHub
    } else if normalized.contains("gitlab.com/") {
        Provider::GitLab
    } else if normalized.contains("bitbucket.org/") {
        Provider::Bitbucket
    } else if normalized.contains("dev.azure.com/") || normalized.contains("visualstudio.com/") {
        Provider::AzureDevOps
    } else {
        Provider::Unknown
    };
    Some((provider, Some(normalized)))
}

fn normalize_git_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches(".git");
    if let Some(rest) = trimmed.strip_prefix("git@") {
        let (host, path) = rest.split_once(':')?;
        return Some(format!("https://{host}/{}", path.trim_start_matches('/')));
    }
    if let Some(rest) = trimmed.strip_prefix("ssh://git@") {
        let (host, path) = rest.split_once('/')?;
        return Some(format!("https://{host}/{path}"));
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_common_urls() {
        assert_eq!(
            normalize_git_url("git@github.com:owner/repo.git").as_deref(),
            Some("https://github.com/owner/repo")
        );
        assert_eq!(
            normalize_git_url("https://gitlab.com/owner/repo.git").as_deref(),
            Some("https://gitlab.com/owner/repo")
        );
    }
}
