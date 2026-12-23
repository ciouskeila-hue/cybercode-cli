<div align="center">

# CyberCode CLI

### A free, open-source AI coding agent for your terminal

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-workspace-orange.svg)](rust/README.md)

**English** · [简体中文](README_CN.md)

</div>

> CyberCode CLI is a rebranded distribution of the free, open-source
> [Claw Code](https://github.com/ultraworkers/claw-code) project
> (v0.1.210, MIT License). The previous CyberCode codebase has been
> removed entirely; the agent core is now Claw Code's Rust workspace.
> See [NOTICE](NOTICE) for attribution.

## What it does

- Interactive terminal REPL for coding tasks, plus one-shot prompt mode
- Reads and edits files, runs shell commands, searches code — with
  permission modes (`read-only`, `workspace-write`, `danger-full-access`)
- Sessions you can resume, JSON output for automation
- Plugins, skills, and MCP support
- Built-in `/doctor` health check for setup problems
- Works with Anthropic API keys, bearer tokens, proxies, and any
  OpenAI-compatible endpoint (including local Ollama / LM Studio /
  llama.cpp servers)

## Install

Requires a Rust toolchain (`cargo`). Build from source:

```bash
git clone https://github.com/ciouskeila-hue/cybercode-cli.git
cd cybercode-cli
./install.sh --release
```

This builds the `cybercode` binary (a `claw` alias is also produced
for compatibility with upstream docs) at
`rust/target/release/cybercode`.

Or build manually:

```bash
cd rust
cargo build --release --workspace
./target/release/cybercode --help
```

## Configure

### l0veyou login (recommended)

```bash
cybercode login            # GitHub OAuth login to l0veyou
cybercode login linuxdo    # linux.do OAuth login
cybercode login --key      # paste an existing l0veyou API key
cybercode models           # live frontend model list
cybercode logout
```

Login saves l0veyou (`https://l0veyou.com/v1`) as the default
provider, reuses or creates a `cybercode-cli` API key, and picks the
newest frontend chat model as default. Switch any time with
`--model <id>` from `cybercode models`.

### Other providers

Pick one provider setup:

```bash
# Anthropic API
export ANTHROPIC_API_KEY="sk-ant-..."

# Or an Anthropic-compatible proxy / gateway
export ANTHROPIC_BASE_URL="https://your-proxy.example.com"
export ANTHROPIC_AUTH_TOKEN="..."

# Or any OpenAI-compatible endpoint
export OPENAI_BASE_URL="https://your-gateway.example.com/v1"
export OPENAI_API_KEY="..."

# Or a local Ollama server (no key needed)
export OLLAMA_HOST="http://127.0.0.1:11434"
```

## Use

```bash
cybercode                          # interactive REPL (run /doctor first)
cybercode prompt "explain this codebase"
cybercode --model claude-opus-4-7  # pick a model
cybercode --output-format json prompt "summarize src/main.rs"
cybercode doctor --output-format json
```

Full guide: [USAGE.md](USAGE.md) · Rust workspace: [rust/README.md](rust/README.md) ·
Local providers: [docs/local-openai-compatible-providers.md](docs/local-openai-compatible-providers.md)

## Desktop GUI

Prefer a window over a terminal? Download the GUI installer for your
platform from the [Releases](https://github.com/ciouskeila-hue/cybercode-cli/releases)
page (Windows `.msi`/`.exe`, macOS `.dmg`, Linux `.AppImage`/`.deb`).

- GitHub / linux.do login to l0veyou (or paste an API key for chat only)
- Live frontend model list, chat with history
- Free image generation through your l0veyou web session
  (GPT Image 2.6/2.5, aspect ratio, reference image)
- l0veyou announcements synced in-app
- Built-in HyperFrames skills (12): browse, one-click install to
  `~/.claw/skills`, inject as system prompt while chatting

Source lives in `gui/` (Tauri v2, single-file frontend, no build step).

## Repository layout

| Path | What |
|---|---|
| `rust/` | The agent core: Rust workspace (CLI, runtime, tools, API) |
| `src/` | Python reference port from upstream |
| `docs/` | Provider, container, and platform docs |
| `examples/`, `tests/` | Examples and tests |
| `install.sh` | Build + verify installer |

## Notes

- Upstream describes Claw Code as an agent-managed exhibit rather
  than a polished production product; expect rough edges and check
  `/doctor` output when something misbehaves.
- Some in-app help text still says `claw`; both names run the same
  binary.

## License

MIT. Copyright (c) 2026 UltraWorkers and Claw Code contributors,
and CyberCode contributors. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
