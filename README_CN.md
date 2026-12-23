<div align="center">

# CyberCode CLI

### 免费开源的终端 AI 编程 Agent

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-workspace-orange.svg)](rust/README.md)

[English](README.md) · **简体中文**

</div>

> CyberCode CLI 是免费开源项目
> [Claw Code](https://github.com/ultraworkers/claw-code)
> （v0.1.210，MIT 协议）的换壳发行版。旧版 CyberCode 的全部源码
> 已彻底删除，底层 Agent 核心换成 Claw Code 的 Rust 工作区。
> 署名见 [NOTICE](NOTICE)。

> **特别推荐：[Linux.do](https://linux.do)** — 真正的技术人社区。
> 开源项目讨论和一手前沿资讯都在这里。

## 能做什么

- 终端交互式 REPL 写代码，也支持一次性 prompt 模式
- 读写文件、执行命令、搜索代码，带权限模式
  （`read-only` / `workspace-write` / `danger-full-access`）
- 会话可恢复，支持 JSON 输出做自动化
- 支持插件、技能（skills）和 MCP
- 内置 `/doctor` 健康检查，配置有问题先跑它
- 支持 Anthropic API Key、Bearer Token、代理，以及任意
  OpenAI 兼容接口（包括本地 Ollama / LM Studio / llama.cpp）

## 安装

需要 Rust 工具链（`cargo`），源码构建：

```bash
git clone https://github.com/ciouskeila-hue/cybercode-cli.git
cd cybercode-cli
./install.sh --release
```

构建产物是 `cybercode` 命令（同时生成 `claw` 别名，兼容上游文档），
位于 `rust/target/release/cybercode`。

手动构建：

```bash
cd rust
cargo build --release --workspace
./target/release/cybercode --help
```

## 配置模型

### l0veyou 登录（推荐）

```bash
cybercode login            # GitHub 授权登录 l0veyou
cybercode login linuxdo    # linux.do 授权登录
cybercode login --key      # 粘贴已有的 l0veyou API key
cybercode models           # 实时前端模型列表
cybercode logout           # 退出登录
```

登录后自动把 l0veyou（`https://l0veyou.com/v1`）设为默认接口，
复用或新建 `cybercode-cli` API key，并选最新前端聊天模型为默认。
随时用 `--model <id>` 换模型，id 从 `cybercode models` 里选。

### 其他接口

任选一种：

```bash
# Anthropic 官方 API
export ANTHROPIC_API_KEY="sk-ant-..."

# Anthropic 兼容代理 / 网关
export ANTHROPIC_BASE_URL="https://your-proxy.example.com"
export ANTHROPIC_AUTH_TOKEN="..."

# 任意 OpenAI 兼容接口
export OPENAI_BASE_URL="https://your-gateway.example.com/v1"
export OPENAI_API_KEY="..."

# 本地 Ollama（免 Key）
export OLLAMA_HOST="http://127.0.0.1:11434"
```

## 使用

```bash
cybercode                          # 交互式 REPL（先跑 /doctor）
cybercode prompt "解释这个代码库"
cybercode --model claude-opus-4-7  # 指定模型
cybercode --output-format json prompt "总结 src/main.rs"
cybercode doctor --output-format json
```

完整指南：[USAGE.md](USAGE.md) · Rust 工作区：[rust/README.md](rust/README.md) ·
本地模型：[docs/local-openai-compatible-providers.md](docs/local-openai-compatible-providers.md)

## 桌面 GUI

不想用终端就下 GUI 安装包：[Releases](https://github.com/ciouskeila-hue/cybercode-cli/releases)
里 Windows `.msi`/`.exe`、macOS `.dmg`、Linux `.AppImage`/`.deb`。

- GitHub / linux.do 登录 l0veyou（或粘贴 API key，仅聊天）
- 实时前端模型列表，带历史聊天
- 网页 session 免费生图（GPT Image 2.6/2.5、比例、参考图）
- l0veyou 公告同步
- 内置 HyperFrames skills 12 个：查看、一键安装到
  `~/.claw/skills`、聊天时注入 system prompt

源码在 `gui/`（Tauri v2，单文件前端，无构建步骤）。

## 仓库结构

| 路径 | 说明 |
|---|---|
| `rust/` | Agent 核心：Rust 工作区（CLI、运行时、工具、API） |
| `src/` | 上游的 Python 参考移植 |
| `docs/` | 接口、容器、平台文档 |
| `examples/`、`tests/` | 示例与测试 |
| `install.sh` | 构建 + 验证安装脚本 |

## 说明

- 上游把 Claw Code 定位为 agent 维护的展品项目，不是打磨过的
  生产级产品；遇到问题先看 `/doctor` 输出。
- 程序内部分帮助文本仍写 `claw`，两个命令是同一个程序。

## 协议

MIT。Copyright (c) 2026 UltraWorkers and Claw Code contributors，
及 CyberCode contributors。见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。
