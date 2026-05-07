# Gitzed

Gitzed is a Zed-focused Git intelligence extension and CLI. It answers the repository-history questions that basic Git UI does not:

> Who changed this code, when, why, and what related commits, branches, PRs, or issues explain it?

The current implementation follows two tracks:

- **Track A, available today:** Rust CLI, markdown outputs, Zed slash commands, and an MCP stdio server for Zed Agent.
- **Track B, pending upstream Zed APIs:** native panels, inline hovers, editor decorations, status bar items, context menus, and commit graph UI.

Current Zed extension docs expose slash commands and MCP context servers, and `zed_extension_api::process::Command` can execute local commands when `process:exec` capability is granted. Zed does not currently expose public custom panel/status bar/editor decoration APIs, so the first shippable version is an intelligence engine instead of a full GitLens-style workbench UI.

## Repository Layout

```text
.
├── extension.toml              # Zed extension manifest
├── src/lib.rs                  # Zed WASM wrapper
└── crates
    ├── gitzed-core          # Git parsing, analysis, remote links, markdown rendering
    └── gitzed-cli           # CLI and MCP stdio sidecar
```

## CLI

Build the CLI:

```sh
cargo build -p gitzed
```

Run common commands:

```sh
target/debug/gitzed -C /path/to/repo explain-file src/main.rs
target/debug/gitzed -C /path/to/repo discover
target/debug/gitzed -C /path/to/repo github-dashboard
target/debug/gitzed -C /path/to/repo blame-range src/main.rs 10 30
target/debug/gitzed -C /path/to/repo related-commits src/main.rs 10 30
target/debug/gitzed -C /path/to/repo previous-version src/main.rs 10 30
target/debug/gitzed -C /path/to/repo explain-commit abc123
target/debug/gitzed -C /path/to/repo remote-context abc123
target/debug/gitzed -C /path/to/repo file-timeline src/main.rs
target/debug/gitzed -C /path/to/repo contributor-map src
target/debug/gitzed -C /path/to/repo changelog main..HEAD
target/debug/gitzed -C /path/to/repo ai-explain-file src/main.rs
target/debug/gitzed -C /path/to/repo risky-files
target/debug/gitzed -C /path/to/repo branch-summary
```

JSON output is available under the `json` subcommand:

```sh
target/debug/gitzed -C /path/to/repo json explain-file src/main.rs
```

## Zed Extension

The extension exposes these slash commands in the Agent Panel:

- `/gitzed-file <path>`
- `/gitzed-github`
- `/gitzed-discover`
- `/gitzed-commit <sha>`
- `/gitzed-blame <path> <start> <end>`
- `/gitzed-related <path> [start] [end]`
- `/gitzed-previous <path> <start> <end>`
- `/gitzed-timeline <path>`
- `/gitzed-changelog <range>`
- `/gitzed-contributors [path]`
- `/gitzed-risky`
- `/gitzed-branches`
- `/gitzed-remote <sha>`
- `/gitzed-ai-file <path>`
- `/gitzed-ai-commit <sha>`

The slash-command wrapper invokes `gitzed`, so install or symlink the CLI onto your `PATH` before using the dev extension:

```sh
cargo install --path crates/gitzed-cli
```

Then in Zed, run `zed: install dev extension` and select this repository.

## MCP Tools

The extension registers a `gitzed` context server. The sidecar command is:

```sh
gitzed mcp-server
```

Tools exposed:

- `git_explain_file`
- `git_github_dashboard`
- `git_explain_commit`
- `git_blame_range`
- `git_discover_repo`
- `git_related_commits`
- `git_previous_version`
- `git_generate_changelog`
- `git_remote_context`
- `git_ai_explain_file`
- `git_ai_explain_commit`
- `git_find_risky_files`
- `git_branch_summary`
- `git_contributor_map`

Each tool accepts an optional `repo` argument. If omitted, the MCP server resolves `.` as the repository path.

## Remote Linking

Gitzed detects `origin` and generates unauthenticated links for:

- GitHub commits and files
- GitLab commits and files
- Bitbucket commits and files
- Azure DevOps commit/file-style links where possible

Remote context lookup supports unauthenticated GitHub and GitLab API calls when `curl` is available. Configure `remote_token_env` to name an environment variable containing a GitHub token or GitLab token for higher rate limits and private repositories. Bitbucket and Azure DevOps currently fall back to deterministic generated links.

## GitHub Dashboard

For the richest current Zed UI, use `/gitzed-github` or:

```sh
gitzed -C /path/to/repo github-dashboard
```

This renders a GitHub-focused markdown dashboard with repository links, PR/issue/action shortcuts, HEAD remote context, risky files, ownership hotspots, and stale branch cleanup recommendations. It is designed for the Zed Agent/slash-command markdown surface while native panels and editor decorations remain blocked by public Zed APIs.

## Development

Verify native code:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
```

Verify the Zed WASM wrapper:

```sh
rustup target add wasm32-wasip1
cargo check --target wasm32-wasip1 -p gitzed_zed
```

## Configuration

Gitzed v0.2 reads optional configuration from `.gitzed.json` and `.zed/gitzed.json` in the repository root. Later files override earlier files.

```json
{
  "max_commits": 5000,
  "stale_branch_days": 30,
  "enable_cache": true,
  "cache_dir": ".git/gitzed-cache",
  "risky_file_limit": 25,
  "contributor_area_depth": 2,
  "remote_token_env": "GITHUB_TOKEN",
  "ai_command": ["your-ai-command", "--summarize-git-history"],
  "risk_keywords": ["fix", "bug", "regression", "hotfix", "revert"],
  "ignore_authors": ["dependabot[bot]", "renovate[bot]"],
  "ignore_paths": ["dist/", "node_modules/", "target/"]
}
```

The cache stores expensive read-only Git command output by repo root, `HEAD`, and command arguments. It defaults to `.git/gitzed-cache`.

`ai_command` is intentionally provider-neutral. Gitzed passes markdown facts to the configured command on stdin and prints stdout, so teams can plug in OpenAI, local models, or an internal summarizer without hardcoding secrets in the extension.

## Roadmap

Shipped in v0.2:

- Rename-aware file history with explicit rename events
- Cache-backed expensive Git reads
- Config file support
- Branch ahead/behind summaries
- Stale branch cleanup recommendations
- More precise risky-file scoring and notes

Shipped in v0.4:

- Repository discovery report
- Related commits for file and optional line ranges
- Previous-version preview for selected lines
- Remote context lookup for GitHub and GitLab PR/issue context
- Optional AI summaries through a configured external command
- Expanded MCP tools and Zed slash commands for the new workflows

v0.1:

- File insight
- Commit explanation
- Blame line/range
- File timeline
- Changelog generation
- GitHub/GitLab/Bitbucket/Azure remote links
- Zed slash commands
- MCP tools

Still pending upstream Zed APIs:

- Gitzed panel
- Commit graph
- Rich inline blame hovers
- Visual file history
- Status bar blame+
- Context menu actions
