# Native Zed UI Proposal

Gitzed can ship useful Git intelligence today through slash commands and MCP, but a complete GitLens-style experience needs additional Zed extension APIs.

## Required Extension Surfaces

1. Custom panel/tree views
   - Commit graph
   - File history timeline
   - Contributor ownership map
   - Branch cleanup dashboard

2. Editor decorations
   - Inline blame annotations beyond current-line blame
   - Churn/risk indicators in gutters
   - Clickable line-level commit links

3. Hover providers
   - Rich commit details on blame hover
   - Previous revision preview
   - Remote commit/file/PR/issue links

4. Status bar contributions
   - Current-line author and age
   - Branch health and stale warning

5. Context menu contributions
   - Explain selected lines
   - Open commit on remote
   - Blame previous revision
   - Generate changelog from selected range

6. URI/deep-link command handling
   - Jump from generated markdown links into a commit graph
   - Focus file timeline entries

## Performance Requirements

- Window large commit graphs instead of loading full history into UI state.
- Cache parsed logs and blame output by repo root, HEAD, file path, mtime, command, and args hash.
- Stream or paginate operations over 5,000 commits.
- Keep initial UI render under one second for medium repositories.

## Compatibility Strategy

The current CLI/core should remain the source of truth. Native Zed UI code should consume structured results from `gitzed-core` or the sidecar, so slash commands, MCP tools, and future panels stay behaviorally consistent.
