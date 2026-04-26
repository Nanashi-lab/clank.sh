# clank.sh Project Info

This file is a practical project reference for humans and agents working in this repository. It intentionally avoids the `.opencode/`, `.planning/`, `.git/`, and `target/` implementation caches and focuses on the actual Rust project, CI, docs, and development-facing commands.

## Project Summary

`clank.sh` is an AI-native, bash-compatible shell built on Brush and designed to run as both a native Rust binary and a `wasm32-wasip2` WebAssembly component. It replaces Unix process execution with an internal synthetic process model, owns the transcript as the model context window, exposes every capability as a command, and keeps authorization, manifests, package installation, AI tool use, VFS, job control, and prompt execution inside one coherent shell runtime.

## Command Reference

### One-Time Setup

```bash
rustup target add wasm32-wasip2
rustup component add rustfmt clippy
```

Install `wasmtime` separately if WASM runs/tests are needed.

### Daily Checks

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```

Use `</dev/null` for tests until prompt-user tests are hardened.

### Native

```bash
cargo build -p clank
cargo run -p clank
cargo run -p clank -- -c 'echo hello'
cargo run -p clank --no-default-features < script.sh
```

### WASM

```bash
cargo clippy --target wasm32-wasip2 --no-default-features -- -D warnings
cargo test --workspace --target wasm32-wasip2 --no-default-features
cargo build -p clank --target wasm32-wasip2 --no-default-features
wasmtime run --dir . target/wasm32-wasip2/debug/clank.wasm -- -c 'echo hello'
```

### Useful Commands

```bash
cargo test -p clank-core
cargo test -p clank-core test_name
cargo run -p clank -- -c 'echo one; echo two; jobs'
cargo run -p clank -- -c 'echo start
pwd
echo done'
cargo run -p clank -- -c 'pwd; ls; echo hello'
cargo run -p clank -- -c 'echo hello; context show'
cargo run -p clank -- -c 'ps; cat /proc/self/status'
cargo run -p clank -- -c 'type echo; which echo; man echo'
cargo run -p clank -- -c 'grease list'
cargo run -p clank -- -c 'model list'
```

AI calls require provider configuration and relevant API secrets. Do not commit `.env` or local provider credentials.

## Current Todo List

This is the current cleanup list. Keep it practical and update it as issues are found.

- [ ] Fix Cargo Clippy Errors.
- [ ] Restore and keep the `wasm32-wasip2` build green.
- [ ] Add tests for `.env` loading behavior.
- [ ] Review model list behavior and replace the current rough method with a better implementation if needed.
- [ ] Review token handling end-to-end, including what is set, where it is stored, and how it reaches providers.
- [ ] Finish debug instrumentation throughout the setup path.
- [ ] Verify non-Anthropic providers, especially OpenAI and OpenRouter.
- [ ] Inspect the actual system prompt passed to providers and ensure it matches intended installed-command/tool state.
- [ ] Add focused tests covering provider configuration, token handling, system prompt generation, and provider selection.
- [ ] Fix the `ask "something"` confusion where prior command context can be treated as an action instead of the user asking clank.sh.
- [ ] Triage remaining Phase 7 AI integration gaps.
- [ ] Audit command help text and manifest output for user-facing consistency.
- [ ] Audit authorization prompts for clear allow/confirm/sudo-only behavior.
- [ ] Audit transcript redaction paths for secrets, provider tokens, process listings, logs, and history.
- [ ] Confirm package installation rollback leaves no partial commands visible on PATH.
- [ ] Confirm installed prompt commands appear in completion and AI tool definitions immediately after install.
- [ ] Confirm interactive alias persistence does not duplicate or corrupt profile content.
- [ ] Confirm job control commands behave predictably for running, stopped, pending, and zombie processes.
- [ ] Confirm `context show`, `context trim`, `context summarize`, and `context clear` remain coherent after long sessions.
- [ ] Decide whether examples belong in README, `dev-docs/`, or a separate examples directory.
- [ ] Review ignored local files and make sure secrets are not documented or committed.

## Project Tree

This tree lists the actual project files and directories that matter for development. It skips `.opencode/`, `.planning/`, `.git/`, `target/`, and local secret files.

```text
.
|-- .cargo/
|   `-- config.toml                      # Configures wasmtime as the runner for wasm32-wasip2.
|-- .github/
|   `-- workflows/
|       `-- ci.yml                       # CI checks formatting, clippy, native tests, native build, WASM tests, WASM build, and smoke runs.
|-- dev-docs/
|   |-- research/example.md              # Example research artifact with required frontmatter.
|   |-- designs/proposed/example.md      # Example proposed design artifact.
|   |-- designs/approved/example.md      # Example approved design artifact.
|   |-- issues/open/example.md           # Example open issue artifact.
|   |-- issues/closed/example.md         # Example closed issue artifact.
|   |-- plans/proposed/example.md        # Example proposed implementation plan.
|   |-- plans/approved/example.md        # Example approved implementation plan.
|   `-- plans/done/example.md            # Example completed implementation plan.
|-- crates/
|   |-- clank/                           # Binary crate for the `clank` executable.
|   |   |-- Cargo.toml                    # Binary package metadata and feature flags.
|   |   `-- src/main.rs                  # CLI entrypoint, runtime setup, `-c` execution, interactive loop, and stdin fallback.
|   |-- clank-core/                      # Core shell construction, execution wrapper, platform runtime, and completion.
|   |   |-- Cargo.toml                    # Core crate dependencies and interactive feature forwarding.
|   |   |-- src/lib.rs                    # Public core API exports.
|   |   |-- src/shell.rs                  # Shell creation, options, PATH setup, auth init, prompt/profile helpers.
|   |   |-- src/execution.rs              # Command execution wrapper with PID tracking, audit logging, transcript integration, and exec semantics.
|   |   |-- src/completion.rs             # Manifest-driven completion engine.
|   |   `-- src/platform.rs               # Native/WASM tokio runtime construction seam.
|   |-- clank-builtins/                  # Builtin and core utility command implementations.
|   |   |-- Cargo.toml                    # Builtin crate dependencies and interactive feature flag.
|   |   |-- src/lib.rs                    # Builtin registration and shared exports.
|   |   |-- src/ask_cmd.rs                # `ask` command, provider invocation, tool use loop, and REPL support.
|   |   |-- src/bg_cmd.rs                 # `bg` job-control command.
|   |   |-- src/cat_cmd.rs                # `cat` implementation over VFS.
|   |   |-- src/cd_cmd.rs                 # `cd` implementation integrated with VFS and shell state.
|   |   |-- src/clank_cmd.rs              # `clank` meta command.
|   |   |-- src/context_cmd.rs            # `context` transcript inspection, trimming, summarization, and clearing.
|   |   |-- src/cp_cmd.rs                 # `cp` implementation over VFS.
|   |   |-- src/env_cmd.rs                # `env` implementation with secret-name filtering.
|   |   |-- src/export_cmd.rs             # `export` and `export --secret` handling.
|   |   |-- src/fg_cmd.rs                 # `fg` job-control command.
|   |   |-- src/file_cmd.rs               # `file` utility implementation.
|   |   |-- src/find_cmd.rs               # `find` utility implementation over VFS.
|   |   |-- src/grep_cmd.rs               # `grep` utility implementation.
|   |   |-- src/grease_cmd.rs             # `grease` package-manager command surface.
|   |   |-- src/head_cmd.rs               # `head` utility implementation.
|   |   |-- src/history_cmd.rs            # Shell history command.
|   |   |-- src/jobs_cmd.rs               # Job listing and shared job selector resolution.
|   |   |-- src/kill_cmd.rs               # Synthetic process cancellation/termination command.
|   |   |-- src/ls_cmd.rs                 # `ls` implementation over VFS.
|   |   |-- src/man_cmd.rs                # `man` command backed by manifest help.
|   |   |-- src/mkdir_cmd.rs              # `mkdir` implementation over VFS.
|   |   |-- src/model_cmd.rs              # `model` provider/model configuration command.
|   |   |-- src/mv_cmd.rs                 # `mv` implementation over VFS.
|   |   |-- src/prompt_user_cmd.rs        # `prompt-user` interactive/human-input command.
|   |   |-- src/ps_cmd.rs                 # `ps` command over synthetic process table.
|   |   |-- src/rm_cmd.rs                 # `rm` implementation over VFS.
|   |   |-- src/sleep_cmd.rs              # Async `sleep` implementation.
|   |   |-- src/sort_cmd.rs               # `sort` utility implementation.
|   |   |-- src/stat_cmd.rs               # `stat` utility implementation over VFS metadata.
|   |   |-- src/stubs.rs                  # Stub command helpers for planned/placeholder commands.
|   |   |-- src/tail_cmd.rs               # `tail` utility implementation.
|   |   |-- src/tee_cmd.rs                # `tee` utility implementation.
|   |   |-- src/touch_cmd.rs              # `touch` implementation over VFS.
|   |   |-- src/type_cmd.rs               # `type` command backed by manifest/registry resolution.
|   |   |-- src/uniq_cmd.rs               # `uniq` utility implementation.
|   |   |-- src/unset_cmd.rs              # `unset` implementation with secret-store integration.
|   |   |-- src/vfs_helpers.rs            # Shared VFS helper functions for builtins.
|   |   |-- src/wait_cmd.rs               # `wait` command for synthetic processes/jobs.
|   |   |-- src/wc_cmd.rs                 # `wc` utility implementation.
|   |   `-- src/which_cmd.rs              # `which` command backed by command resolution.
|   |-- clank-ai/                        # AI provider configuration, HTTP, streaming, prompts, display, and tool use.
|   |   |-- Cargo.toml                    # AI crate dependencies with native reqwest and WASM wasi-http-client split.
|   |   |-- src/lib.rs                    # Public AI API exports.
|   |   |-- src/aliases.rs                # Provider/model alias handling.
|   |   |-- src/config.rs                 # Model/provider configuration loading and storage.
|   |   |-- src/display.rs                # User-facing AI output formatting.
|   |   |-- src/global.rs                 # Global AI configuration/state access.
|   |   |-- src/prompt.rs                 # System prompt construction.
|   |   |-- src/types.rs                  # Shared AI request, response, message, and tool-use types.
|   |   |-- src/http_client/mod.rs        # HTTP client trait and shared module interface.
|   |   |-- src/http_client/native.rs     # Native HTTP client backed by reqwest.
|   |   |-- src/http_client/wasm.rs       # WASM HTTP client backed by wasi-http-client.
|   |   |-- src/provider/mod.rs           # Provider trait and provider module exports.
|   |   |-- src/provider/anthropic.rs     # Anthropic provider request/response mapping.
|   |   |-- src/provider/openai.rs        # OpenAI provider request/response mapping.
|   |   |-- src/provider/openrouter.rs    # OpenRouter provider request/response mapping.
|   |   |-- src/streaming/mod.rs          # Streaming module exports.
|   |   |-- src/streaming/sse.rs          # Server-sent-events parser.
|   |   |-- src/tool_use/mod.rs           # Tool-use module exports.
|   |   |-- src/tool_use/definitions.rs   # Command manifest to provider tool-definition conversion.
|   |   `-- src/tool_use/execution.rs     # AI-requested subprocess/tool execution.
|   |-- clank-auth/                      # Authorization, confirmations, redaction, and secret storage.
|   |   |-- Cargo.toml                    # Auth crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public auth API exports.
|   |   |-- src/confirmation.rs           # Confirmation request and response handling.
|   |   |-- src/global.rs                 # Global authorization and secret state.
|   |   |-- src/policy.rs                 # Authorization policy types and evaluation.
|   |   |-- src/redaction_rules.rs        # Redaction rule definitions and application.
|   |   `-- src/secrets.rs                # Secret store for sensitive environment variables.
|   |-- clank-grease/                    # Package registry, config, trust, and install metadata support.
|   |   |-- Cargo.toml                    # Grease crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public grease API and package data types.
|   |   |-- src/config.rs                 # Grease config and registry source loading.
|   |   |-- src/registry.rs               # Registry package lookup and source handling.
|   |   `-- src/trust.rs                  # Capability approval and trust decisions.
|   |-- clank-manifest/                  # Command manifest model, registry, help, and man-page rendering.
|   |   |-- Cargo.toml                    # Manifest crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public manifest API exports.
|   |   |-- src/global.rs                 # Global manifest registry access.
|   |   |-- src/help.rs                   # Help text generation from manifests.
|   |   |-- src/man.rs                    # Man-page style rendering from manifests.
|   |   |-- src/manifest.rs               # Manifest schema and command metadata types.
|   |   |-- src/provider.rs               # Trait for commands that provide manifests.
|   |   `-- src/registry.rs               # Manifest registry and lookup behavior.
|   |-- clank-process/                   # Synthetic process table, PIDs, scopes, states, and exit codes.
|   |   |-- Cargo.toml                    # Process crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public process API exports.
|   |   |-- src/exit_code.rs              # Shell exit-code model.
|   |   |-- src/global.rs                 # Global process table setup and access.
|   |   |-- src/pid.rs                    # PID type and allocation helpers.
|   |   |-- src/process.rs                # Process entries, state, kind, and lifecycle behavior.
|   |   |-- src/scope.rs                  # Execution scope modeling.
|   |   `-- src/table.rs                  # Shared process table operations.
|   |-- clank-prompts/                   # Prompt specification parsing, derivation, templates, and runtime argument handling.
|   |   |-- Cargo.toml                    # Prompts crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public prompt API exports.
|   |   |-- src/derive.rs                 # Derives installed artifacts from prompt specs.
|   |   |-- src/runtime.rs                # Runtime argument and missing-argument resolution.
|   |   |-- src/spec.rs                   # Prompt markdown/frontmatter parser and schema validation.
|   |   `-- src/template.rs               # Template variable extraction and substitution.
|   |-- clank-transcript/                # Transcript entries, display, redaction filter, global transcript, summary, and compaction model.
|   |   |-- Cargo.toml                    # Transcript crate metadata and dependencies.
|   |   |-- src/lib.rs                    # Public transcript API exports.
|   |   |-- src/display.rs                # Transcript display formatting.
|   |   |-- src/entry.rs                  # Transcript entry types.
|   |   |-- src/filter.rs                 # Redaction filter trait and filtering behavior.
|   |   |-- src/global.rs                 # Global transcript setup and access.
|   |   |-- src/summary.rs                # Transcript summary entry/model helpers.
|   |   `-- src/transcript.rs             # Sliding-window transcript storage and compaction.
|   `-- clank-vfs/                       # Virtual filesystem, /proc, /dev, logs, passthrough, metadata, and errors.
|       |-- Cargo.toml                    # VFS crate metadata and dependencies.
|       |-- src/lib.rs                    # Public VFS API exports.
|       |-- src/dev_fs.rs                 # `/dev` virtual nodes.
|       |-- src/error.rs                  # VFS error types.
|       |-- src/global.rs                 # Global VFS setup and access.
|       |-- src/log_fs.rs                 # Virtual log filesystem nodes.
|       |-- src/metadata.rs               # VFS metadata model.
|       |-- src/node.rs                   # VFS node types.
|       |-- src/passthrough.rs            # Native passthrough filesystem support.
|       |-- src/proc_fs.rs                # `/proc` virtual process and clank system nodes.
|       `-- src/vfs.rs                   # Core virtual filesystem operations.
|-- .gitignore                           # Git ignore rules.
|-- AGENTS.md                            # Agent workflow and project documentation rules.
|-- Cargo.lock                           # Locked dependency graph for reproducible builds.
|-- Cargo.toml                           # Workspace definition for all crates under `crates/*`.
|-- INFO.md                              # This practical project reference.
|-- LICENSE                              # MIT license text.
`-- README.md                            # Product vision, architecture, constraints, glossary, and long-form design documentation.
```

## Rough 10-Step Build History

1. Embedded Brush as the bash-compatible parser/interpreter foundation and proved native plus `wasm32-wasip2` compilation.
2. Replaced real process assumptions with a synthetic async process table, PIDs, process states, and command lifecycle tracking.
3. Added the virtual filesystem with Linux-like paths, `/proc`, `/dev`, passthrough storage, and log-backed nodes.
4. Made the transcript a shell-owned sliding-window value and wired command I/O into context inspection and compaction.
5. Added secret storage, redaction, audit protection, authorization policy, and confirmation/sudo-only execution gates.
6. Built command manifests and standard builtins so commands expose metadata for help, completion, authorization, and AI tools.
7. Integrated AI providers, HTTP clients, system prompt generation, tool definitions, tool execution, and the `ask` command.
8. Added `prompt-user` and `ask repl` so AI flows can ask humans questions and run isolated conversational sessions.
9. Added job control and the interactive layer with background jobs, `fg`, `bg`, `wait`, `kill`, history, aliases, and completion.
10. Added the prompt system and `grease` package manager so markdown prompts install as commands and become AI-callable tools.

## Notes For Future Work

Use `README.md` for product intent and architecture, `AGENTS.md` for agent workflow rules, and this file for day-to-day commands plus cleanup tracking. Keep this file practical: if a command changes, update the command here; if a crate is added, add it to the tree; if a cleanup item appears, add it to the todo list.
