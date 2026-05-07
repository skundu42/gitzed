use std::{
    io::{self, Read, Write},
    path::PathBuf,
};

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand};
use gitzed_core::{render, Gitzed};
use serde_json::{json, Value};

#[derive(Debug, Parser)]
#[command(
    name = "gitzed",
    version,
    about = "Deep Git repository intelligence for Zed and the terminal"
)]
struct Cli {
    #[arg(short = 'C', long = "repo", default_value = ".")]
    repo: PathBuf,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    GithubDashboard,
    Discover,
    ExplainFile {
        path: String,
    },
    ExplainCommit {
        sha: String,
    },
    BlameRange {
        path: String,
        start: u32,
        end: u32,
    },
    RelatedCommits {
        path: String,
        start: Option<u32>,
        end: Option<u32>,
    },
    PreviousVersion {
        path: String,
        start: u32,
        end: u32,
    },
    FileTimeline {
        path: String,
    },
    ContributorMap {
        path: Option<String>,
    },
    Changelog {
        range: String,
    },
    RiskyFiles,
    StaleBranches,
    BranchSummary,
    RemoteContext {
        sha: String,
    },
    AiExplainFile {
        path: String,
    },
    AiExplainCommit {
        sha: String,
    },
    AiChangelog {
        range: String,
    },
    Json {
        #[command(subcommand)]
        command: JsonCommands,
    },
    McpServer,
}

#[derive(Debug, Subcommand)]
enum JsonCommands {
    Discover,
    ExplainFile {
        path: String,
    },
    ExplainCommit {
        sha: String,
    },
    BlameRange {
        path: String,
        start: u32,
        end: u32,
    },
    RelatedCommits {
        path: String,
        start: Option<u32>,
        end: Option<u32>,
    },
    PreviousVersion {
        path: String,
        start: u32,
        end: u32,
    },
    FileTimeline {
        path: String,
    },
    ContributorMap {
        path: Option<String>,
    },
    Changelog {
        range: String,
    },
    RiskyFiles,
    BranchSummary,
    RemoteContext {
        sha: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if matches!(cli.command, Commands::McpServer) {
        return mcp::serve();
    }

    let scope = Gitzed::open(cli.repo)?;
    match cli.command {
        Commands::GithubDashboard => println!("{}", github_dashboard(&scope)?),
        Commands::Discover => println!("{}", render::discovery(&scope.discover()?)),
        Commands::ExplainFile { path } => {
            println!("{}", render::file_insight(&scope.explain_file(&path)?))
        }
        Commands::ExplainCommit { sha } => {
            println!("{}", render::commit_detail(&scope.explain_commit(&sha)?))
        }
        Commands::BlameRange { path, start, end } => {
            println!("{}", render::blame(&scope.blame_range(&path, start, end)?))
        }
        Commands::RelatedCommits { path, start, end } => println!(
            "{}",
            render::related_commits(&scope.related_commits(&path, start, end)?)
        ),
        Commands::PreviousVersion { path, start, end } => println!(
            "{}",
            render::previous_version(&scope.previous_version(&path, start, end)?)
        ),
        Commands::FileTimeline { path } => {
            println!("{}", render::timeline(&path, &scope.file_timeline(&path)?))
        }
        Commands::ContributorMap { path } => println!(
            "{}",
            render::contributor_map(&scope.contributor_map(path.as_deref())?)
        ),
        Commands::Changelog { range } => {
            println!("{}", render::changelog(&scope.changelog(&range)?))
        }
        Commands::RiskyFiles => println!("{}", render::risky_files(&scope.risky_files()?)),
        Commands::StaleBranches => println!("{}", render::stale_branches(&scope.stale_branches()?)),
        Commands::BranchSummary => println!("{}", render::branch_summary(&scope.branch_summary()?)),
        Commands::RemoteContext { sha } => {
            println!("{}", render::remote_context(&scope.remote_context(&sha)?))
        }
        Commands::AiExplainFile { path } => {
            let markdown = render::file_insight(&scope.explain_file(&path)?);
            println!("{}", scope.ai_summary(&format!("file {path}"), &markdown)?)
        }
        Commands::AiExplainCommit { sha } => {
            let markdown = render::commit_detail(&scope.explain_commit(&sha)?);
            println!("{}", scope.ai_summary(&format!("commit {sha}"), &markdown)?)
        }
        Commands::AiChangelog { range } => {
            let markdown = render::changelog(&scope.changelog(&range)?);
            println!(
                "{}",
                scope.ai_summary(&format!("changelog {range}"), &markdown)?
            )
        }
        Commands::Json { command } => print_json(&scope, command)?,
        Commands::McpServer => unreachable!(),
    }
    Ok(())
}

fn github_dashboard(scope: &Gitzed) -> Result<String> {
    Ok(render::github_dashboard(
        &scope.discover()?,
        &scope.branch_summary()?,
        &scope.remote_context("HEAD")?,
        &scope.risky_files()?,
        &scope.contributor_map(None)?,
    ))
}

fn print_json(scope: &Gitzed, command: JsonCommands) -> Result<()> {
    let value = match command {
        JsonCommands::Discover => serde_json::to_value(scope.discover()?)?,
        JsonCommands::ExplainFile { path } => serde_json::to_value(scope.explain_file(&path)?)?,
        JsonCommands::ExplainCommit { sha } => serde_json::to_value(scope.explain_commit(&sha)?)?,
        JsonCommands::BlameRange { path, start, end } => {
            serde_json::to_value(scope.blame_range(&path, start, end)?)?
        }
        JsonCommands::RelatedCommits { path, start, end } => {
            serde_json::to_value(scope.related_commits(&path, start, end)?)?
        }
        JsonCommands::PreviousVersion { path, start, end } => {
            serde_json::to_value(scope.previous_version(&path, start, end)?)?
        }
        JsonCommands::FileTimeline { path } => serde_json::to_value(scope.file_timeline(&path)?)?,
        JsonCommands::ContributorMap { path } => {
            serde_json::to_value(scope.contributor_map(path.as_deref())?)?
        }
        JsonCommands::Changelog { range } => serde_json::to_value(scope.changelog(&range)?)?,
        JsonCommands::RiskyFiles => serde_json::to_value(scope.risky_files()?)?,
        JsonCommands::BranchSummary => serde_json::to_value(scope.branch_summary()?)?,
        JsonCommands::RemoteContext { sha } => serde_json::to_value(scope.remote_context(&sha)?)?,
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

mod mcp {
    use super::*;

    pub fn serve() -> Result<()> {
        let mut stdin = io::stdin().lock();
        let mut stdout = io::stdout().lock();
        loop {
            let Some(message) = read_message(&mut stdin)? else {
                break;
            };
            let response = handle_message(message);
            if let Some(response) = response {
                write_message(&mut stdout, &response)?;
            }
        }
        Ok(())
    }

    fn handle_message(message: Value) -> Option<Value> {
        let id = message.get("id").cloned();
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match method {
            "initialize" => id.map(|id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "gitzed", "version": env!("CARGO_PKG_VERSION") }
                    }
                })
            }),
            "notifications/initialized" => None,
            "tools/list" => {
                id.map(|id| json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools() } }))
            }
            "tools/call" => {
                id.map(
                    |id| match call_tool(message.get("params").cloned().unwrap_or_default()) {
                        Ok(text) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": { "content": [{ "type": "text", "text": text }] }
                        }),
                        Err(error) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": { "code": -32000, "message": error.to_string() }
                        }),
                    },
                )
            }
            _ => id.map(|id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("unknown method: {method}") }
                })
            }),
        }
    }

    fn call_tool(params: Value) -> Result<String> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("missing tool name"))?;
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let repo = args.get("repo").and_then(Value::as_str).unwrap_or(".");
        let scope =
            Gitzed::open(repo).with_context(|| format!("opening git repository at {repo}"))?;

        match name {
            "git_github_dashboard" => Ok(github_dashboard(&scope)?),
            "git_discover_repo" => Ok(render::discovery(&scope.discover()?)),
            "git_explain_file" => {
                let path = required_str(&args, "path")?;
                Ok(render::file_insight(&scope.explain_file(path)?))
            }
            "git_explain_commit" => {
                let sha = required_str(&args, "sha")?;
                Ok(render::commit_detail(&scope.explain_commit(sha)?))
            }
            "git_blame_range" => {
                let path = required_str(&args, "path")?;
                let start = required_u32(&args, "start")?;
                let end = required_u32(&args, "end")?;
                Ok(render::blame(&scope.blame_range(path, start, end)?))
            }
            "git_related_commits" => {
                let path = required_str(&args, "path")?;
                let start = optional_u32(&args, "start")?;
                let end = optional_u32(&args, "end")?;
                Ok(render::related_commits(
                    &scope.related_commits(path, start, end)?,
                ))
            }
            "git_previous_version" => {
                let path = required_str(&args, "path")?;
                let start = required_u32(&args, "start")?;
                let end = required_u32(&args, "end")?;
                Ok(render::previous_version(
                    &scope.previous_version(path, start, end)?,
                ))
            }
            "git_generate_changelog" => {
                let range = required_str(&args, "range")?;
                Ok(render::changelog(&scope.changelog(range)?))
            }
            "git_remote_context" => {
                let sha = required_str(&args, "sha")?;
                Ok(render::remote_context(&scope.remote_context(sha)?))
            }
            "git_ai_explain_file" => {
                let path = required_str(&args, "path")?;
                let markdown = render::file_insight(&scope.explain_file(path)?);
                Ok(scope.ai_summary(&format!("file {path}"), &markdown)?)
            }
            "git_ai_explain_commit" => {
                let sha = required_str(&args, "sha")?;
                let markdown = render::commit_detail(&scope.explain_commit(sha)?);
                Ok(scope.ai_summary(&format!("commit {sha}"), &markdown)?)
            }
            "git_find_risky_files" => Ok(render::risky_files(&scope.risky_files()?)),
            "git_branch_summary" => Ok(render::branch_summary(&scope.branch_summary()?)),
            "git_contributor_map" => {
                let path = args.get("path").and_then(Value::as_str);
                Ok(render::contributor_map(&scope.contributor_map(path)?))
            }
            _ => Err(anyhow!("unknown tool: {name}")),
        }
    }

    fn tools() -> Value {
        json!([
            tool(
                "git_github_dashboard",
                "Render a GitHub-focused repository dashboard with links, HEAD context, risk queue, ownership, and branch cleanup",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path") }
                })
            ),
            tool(
                "git_discover_repo",
                "Discover repo root, branch, remotes, dirty state, default branch, and provider details",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path") }
                })
            ),
            tool(
                "git_explain_file",
                "Summarize file history, authorship, churn, risk, and remote links",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "path": string("File path") },
                    "required": ["path"]
                })
            ),
            tool(
                "git_explain_commit",
                "Explain a commit SHA with changed files, refs, remote PR search, and risk notes",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "sha": string("Commit SHA") },
                    "required": ["sha"]
                })
            ),
            tool(
                "git_blame_range",
                "Show authors, commits, dates, messages, and remote links for selected lines",
                json!({
                    "type": "object",
                    "properties": {
                        "repo": string("Repository path"),
                        "path": string("File path"),
                        "start": { "type": "integer", "description": "1-based start line" },
                        "end": { "type": "integer", "description": "1-based end line" }
                    },
                    "required": ["path", "start", "end"]
                })
            ),
            tool(
                "git_related_commits",
                "Find related commits for a file and optional line range",
                json!({
                    "type": "object",
                    "properties": {
                        "repo": string("Repository path"),
                        "path": string("File path"),
                        "start": { "type": "integer", "description": "Optional 1-based start line" },
                        "end": { "type": "integer", "description": "Optional 1-based end line" }
                    },
                    "required": ["path"]
                })
            ),
            tool(
                "git_previous_version",
                "Show the previous parent revision content for selected lines",
                json!({
                    "type": "object",
                    "properties": {
                        "repo": string("Repository path"),
                        "path": string("File path"),
                        "start": { "type": "integer", "description": "1-based start line" },
                        "end": { "type": "integer", "description": "1-based end line" }
                    },
                    "required": ["path", "start", "end"]
                })
            ),
            tool(
                "git_generate_changelog",
                "Generate a grouped markdown changelog for a rev range",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "range": string("Revision range, e.g. main..HEAD") },
                    "required": ["range"]
                })
            ),
            tool(
                "git_remote_context",
                "Look up remote commit, PR, and issue context where provider APIs are supported",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "sha": string("Commit SHA or ref") },
                    "required": ["sha"]
                })
            ),
            tool(
                "git_ai_explain_file",
                "Run the configured AI command over local file-history facts",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "path": string("File path") },
                    "required": ["path"]
                })
            ),
            tool(
                "git_ai_explain_commit",
                "Run the configured AI command over local commit facts",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "sha": string("Commit SHA") },
                    "required": ["sha"]
                })
            ),
            tool(
                "git_find_risky_files",
                "Find high-churn files with many authors and bugfix-like commit history",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path") }
                })
            ),
            tool(
                "git_branch_summary",
                "Summarize current/default branch and stale branches",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path") }
                })
            ),
            tool(
                "git_contributor_map",
                "Map repository or folder areas to likely owners",
                json!({
                    "type": "object",
                    "properties": { "repo": string("Repository path"), "path": string("Optional folder path") }
                })
            )
        ])
    }

    fn tool(name: &str, description: &str, input_schema: Value) -> Value {
        json!({ "name": name, "description": description, "inputSchema": input_schema })
    }

    fn string(description: &str) -> Value {
        json!({ "type": "string", "description": description })
    }

    fn required_str<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
        args.get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("missing required string argument `{name}`"))
    }

    fn required_u32(args: &Value, name: &str) -> Result<u32> {
        let value = args
            .get(name)
            .and_then(Value::as_u64)
            .ok_or_else(|| anyhow!("missing required integer argument `{name}`"))?;
        u32::try_from(value).map_err(|_| anyhow!("argument `{name}` is too large"))
    }

    fn optional_u32(args: &Value, name: &str) -> Result<Option<u32>> {
        let Some(value) = args.get(name).and_then(Value::as_u64) else {
            return Ok(None);
        };
        Ok(Some(
            u32::try_from(value).map_err(|_| anyhow!("argument `{name}` is too large"))?,
        ))
    }

    fn read_message(reader: &mut impl Read) -> Result<Option<Value>> {
        let mut headers = Vec::new();
        let mut byte = [0; 1];
        while !headers.ends_with(b"\r\n\r\n") {
            let read = reader.read(&mut byte)?;
            if read == 0 {
                return Ok(None);
            }
            headers.push(byte[0]);
        }
        let headers = String::from_utf8(headers)?;
        let content_length = headers
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length:"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .ok_or_else(|| anyhow!("missing Content-Length header"))?;

        let mut body = vec![0; content_length];
        reader.read_exact(&mut body)?;
        Ok(Some(serde_json::from_slice(&body)?))
    }

    fn write_message(writer: &mut impl Write, message: &Value) -> Result<()> {
        let body = serde_json::to_vec(message)?;
        write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
        writer.write_all(&body)?;
        writer.flush()?;
        Ok(())
    }
}
