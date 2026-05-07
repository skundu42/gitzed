# Gitzed Sidecar Packaging

The Zed extension wrapper is WASM, but the Git intelligence engine runs as the native `gitzed` sidecar. That keeps expensive Git work, API calls, and optional AI commands outside the extension sandbox.

## Development Install

```sh
cargo install --path crates/gitzed-cli
```

Then install this repository as a Zed dev extension.

## Release Packaging Plan

For a published extension, ship platform-specific `gitzed` binaries from GitHub Releases:

- `gitzed-aarch64-apple-darwin.tar.gz`
- `gitzed-x86_64-apple-darwin.tar.gz`
- `gitzed-x86_64-unknown-linux-gnu.tar.gz`
- `gitzed-aarch64-unknown-linux-gnu.tar.gz`
- `gitzed-x86_64-pc-windows-msvc.zip`

The extension should later download the matching binary in `context_server_command` if `gitzed` is not already on `PATH`. That requires adding a `download_file` capability for the release host and checksum verification before execution.

## Security Requirements

- Verify SHA-256 checksums before running downloaded binaries.
- Never store provider tokens in extension files.
- Read remote API tokens only from environment variables named by `remote_token_env`.
- Keep AI integration as an external command so secrets stay with the user’s chosen tool.

## Current State

v0.4 expects `gitzed` to already be available on `PATH`. This is suitable for local development and source installs. Automatic sidecar download is intentionally left for the publishing pass because it needs final repository URLs and release checksums.
