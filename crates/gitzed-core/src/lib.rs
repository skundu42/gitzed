pub mod branch;
pub mod changelog;
pub mod commit;
pub mod engine;
pub mod remote;
pub mod render;

use std::{path::PathBuf, process::Command};

pub use branch::{BranchSummary, StaleBranch};
pub use changelog::{ChangeKind, Changelog, ChangelogEntry};
pub use commit::{BlameLine, CommitDetail, FileChange, FileInsight, FileTimelineEntry, RiskyFile};
pub use engine::{Gitzed, Settings};
pub use remote::{Provider, RemoteInfo};

#[derive(Debug, thiserror::Error)]
pub enum GitzedError {
    #[error("git command failed: git {args}\n{stderr}")]
    Git { args: String, stderr: String },
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("utf8 error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

pub type Result<T> = std::result::Result<T, GitzedError>;

#[derive(Clone, Debug)]
pub struct GitRunner {
    repo_root: PathBuf,
}

impl GitRunner {
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        Self {
            repo_root: repo_root.into(),
        }
    }

    pub fn repo_root(&self) -> &PathBuf {
        &self.repo_root
    }

    pub fn run(&self, args: &[&str]) -> Result<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.repo_root)
            .args(args)
            .output()?;

        if !output.status.success() {
            return Err(GitzedError::Git {
                args: args.join(" "),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }

        Ok(String::from_utf8(output.stdout)?)
    }

    pub fn repo_root_from(path: impl Into<PathBuf>) -> Result<PathBuf> {
        let path = path.into();
        let output = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args(["rev-parse", "--show-toplevel"])
            .output()?;
        if !output.status.success() {
            return Err(GitzedError::Git {
                args: "rev-parse --show-toplevel".to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(PathBuf::from(String::from_utf8(output.stdout)?.trim()))
    }
}

pub(crate) fn short_sha(sha: &str) -> String {
    sha.chars().take(8).collect()
}

pub(crate) fn contains_keyword(text: &str, keywords: &[String]) -> bool {
    let text = text.to_ascii_lowercase();
    keywords
        .iter()
        .any(|keyword| text.contains(&keyword.to_ascii_lowercase()))
}
