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
target/debug/gitzed -C /path/to/repo blame-range src/main.rs 10 30
target/debug/gitzed -C /path/to/repo explain-commit abc123
target/debug/gitzed -C /path/to/repo file-timeline src/main.rs
target/debug/gitzed -C /path/to/repo contributor-map src
target/debug/gitzed -C /path/to/repo changelog main..HEAD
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
- `/gitzed-commit <sha>`
- `/gitzed-blame <path> <start> <end>`
- `/gitzed-timeline <path>`
- `/gitzed-changelog <range>`
- `/gitzed-contributors [path]`
- `/gitzed-risky`
- `/gitzed-branches`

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
- `git_explain_commit`
- `git_blame_range`
- `git_generate_changelog`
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

Authenticated PR/issue API lookups are intentionally not part of v0.1. The first version generates deterministic links and issue references from commit messages without storing tokens.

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

## Roadmap

v0.1:

- File insight
- Commit explanation
- Blame line/range
- File timeline
- Changelog generation
- GitHub/GitLab/Bitbucket/Azure remote links
- Zed slash commands
- MCP tools

v0.2:

- Rename-aware history improvements
- Cached blame/log parsing
- Branch ahead/behind summaries
- Better stale branch cleanup recommendations
- More precise risk scoring

v0.3:

- Optional AI summaries layered on local Git facts
- Remote provider API lookups with explicit token settings
- PR and issue context enrichment

v1.0, pending Zed APIs:

- Gitzed panel
- Commit graph
- Rich inline blame hovers
- Visual file history
- Status bar blame+
- Context menu actions
