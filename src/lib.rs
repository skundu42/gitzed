use zed_extension_api::{
    self as zed, process::Command, SlashCommand, SlashCommandOutput, Worktree,
};

struct GitzedExtension;

impl zed::Extension for GitzedExtension {
    fn new() -> Self {
        Self
    }

    fn run_slash_command(
        &self,
        command: SlashCommand,
        args: Vec<String>,
        worktree: Option<&Worktree>,
    ) -> Result<SlashCommandOutput, String> {
        let worktree = worktree.ok_or_else(|| "Gitzed needs an open Zed worktree".to_string())?;
        let repo = repo_root(worktree)?;
        let output = match command.name.as_str() {
            "gitzed-github" => run_cli(&repo, &["github-dashboard"], &args)?,
            "gitzed-discover" => run_cli(&repo, &["discover"], &args)?,
            "gitzed-file" => run_cli(&repo, &["explain-file"], &args)?,
            "gitzed-commit" => run_cli(&repo, &["explain-commit"], &args)?,
            "gitzed-blame" => run_cli(&repo, &["blame-range"], &args)?,
            "gitzed-related" => run_cli(&repo, &["related-commits"], &args)?,
            "gitzed-previous" => run_cli(&repo, &["previous-version"], &args)?,
            "gitzed-timeline" => run_cli(&repo, &["file-timeline"], &args)?,
            "gitzed-changelog" => run_cli(&repo, &["changelog"], &args)?,
            "gitzed-contributors" => run_cli(&repo, &["contributor-map"], &args)?,
            "gitzed-risky" => run_cli(&repo, &["risky-files"], &args)?,
            "gitzed-branches" => run_cli(&repo, &["branch-summary"], &args)?,
            "gitzed-remote" => run_cli(&repo, &["remote-context"], &args)?,
            "gitzed-ai-file" => run_cli(&repo, &["ai-explain-file"], &args)?,
            "gitzed-ai-commit" => run_cli(&repo, &["ai-explain-commit"], &args)?,
            name => return Err(format!("unknown Gitzed slash command: {name}")),
        };

        Ok(SlashCommandOutput {
            text: output,
            sections: vec![],
        })
    }

    fn context_server_command(
        &mut self,
        _context_server_id: &zed::ContextServerId,
        _project: &zed::Project,
    ) -> zed::Result<zed::Command> {
        Ok(zed::Command {
            command: "gitzed".to_string(),
            args: vec!["mcp-server".to_string()],
            env: vec![],
        })
    }
}

fn repo_root(worktree: &Worktree) -> Result<String, String> {
    let root = worktree.root_path();
    let mut command =
        Command::new("git").args(["-C", root.as_str(), "rev-parse", "--show-toplevel"]);
    let output = command.output()?;
    if output.status != Some(0) {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn run_cli(repo: &str, prefix: &[&str], args: &[String]) -> Result<String, String> {
    let mut cli_args = vec!["-C".to_string(), repo.to_string()];
    cli_args.extend(prefix.iter().map(|arg| (*arg).to_string()));
    cli_args.extend(args.iter().cloned());

    let mut command = Command::new("gitzed").args(cli_args);
    let output = command.output()?;
    if output.status != Some(0) {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            return Err("gitzed command failed without stderr".to_string());
        }
        return Err(stderr);
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

zed::register_extension!(GitzedExtension);
