# AGENTS.md

Guidance for anyone, human or agent, working in the **hitokage** repository. Every coding
agent reads this file; `CLAUDE.md` imports it.

## What this is

*hitokage* (日と影) is a configurable status bar for **Windows**, written in Rust with the
[relm4](https://github.com/Relm4/Relm4) GTK4 GUI library. It is primarily used alongside the
[komorebi](https://github.com/LGUG2Z/komorebi) tiling window manager but also works as a
standalone taskbar replacement. It is configured with **Lua** (`init.lua`) and **CSS**
(`styles.css`).

> Runtime is Windows-only: the codebase depends heavily on Win32 APIs (`windows` crate),
> `gdk4-win32`, `SHAppBarMessage`, named pipes, etc. Non-Windows targets do not build/run.
> Keep cross-platform code (e.g. `hitokagec`, `hitokage-ipc`) `cfg`-gated where it touches
> platform specifics, but do not expect the GUI to run off Windows.

## Workspace layout

| Crate | Role | Needs GTK |
|-------|------|-----------|
| `hitokage` | The bar binary. relm4 `App`, hot-reload orchestration, komorebi + control sockets, GTK setup. | yes |
| `hitokage-core` | Shared GUI logic: components (bar, clock, workspace, weather, …), structs, event bus, Win32 utils. | yes |
| `hitokage-lua` | Builds the Lua runtime/API surface exposed to user `init.lua`. | yes |
| `hitokage-macros` | Proc macros used across the GUI crates. | no |
| `hitokage-ipc` | **serde-only** shared types: control-channel `Command`/`Response`, config-dir resolution. No GTK/WM deps. | no |
| `hitokagec` | The control CLI (`clap`). Talks to a running `hitokage` over the control socket. | no |
| `luahelper` | Helpers for Lua <-> Rust value conversion. | no |
| `hitokage-lua-lib` | LuaLS type annotations for user configs (not a Rust crate). Hand-written; keep in sync with `hitokage-lua`. | no |

## Build / run

### Toolchain and dev tools

The recommended setup is [mise](https://mise.jdx.dev) (2026.7.14 or newer). With mise and
the MSVC build tools (Visual Studio Build Tools, "Desktop development with C++") installed:

```sh
mise install     # Rust, GTK, lefthook, gitleaks, StyLua, lua-language-server, Python, git-ai
mise run setup   # installs the git hooks and the docs' Python dependencies
mise run docs    # builds the docs site into site/, as CI does (Lua API types included)
```

mise is optional. Without it, install these yourself at the versions `mise.toml` pins:

- **Rust:** pinned in `rust-toolchain.toml` (rustup reads it; run `rustup toolchain install`).
- **GTK4:** gvsbuild `2026.10.0` (GTK 4.24.1), the version the gtk-rs 0.11 bindings target
  (`gdk4` feature `v4_24`). Unzip the
  [release](https://github.com/wingtk/gvsbuild/releases/tag/2026.10.0), put its `bin` on
  `PATH`, and point `PKG_CONFIG_PATH` at `lib/pkgconfig` and `LIB` at `lib`.
- **lefthook, StyLua, lua-language-server, Python:** only for the hooks, Lua formatting and
  the docs build.

```sh
cargo run --release                 # run the bar against ~/.config/hitokage
cargo run --features development     # run against the in-repo examples/ configs
cargo build -p hitokagec            # build just the CLI (no GTK toolchain needed)
cargo install --path hitokage       # install the bar
cargo install --path hitokagec      # install the CLI
```

`hitokage/build.rs` copies the GTK DLLs next to the built executable so a foreign DLL on
`PATH` (e.g. another program's `iconv.dll`) is never loaded. `cargo install` does not carry
them; copy the GTK `bin/*.dll` next to the installed `hitokage.exe` yourself.

### Type-checking without GTK

```sh
cargo check -p hitokage-ipc -p hitokagec
```

Anything touching `hitokage`, `hitokage-core` or `hitokage-lua` needs the GTK toolchain.

### Verifying a change on the real bar

Run the smoke test. It builds, then drives a real bar through `hitokagec` (start, `status`,
`reload` N times, `status`, `stop`) against each example and fails on a dead instance, a panic
in the bar's stderr, or `panic`/`fatal` in `hitokagec log`:

```sh
mise run smoke               # 3 reloads, examples/minimal and examples/testbench
mise run smoke 5 minimal     # [reloads] [example...]
```

Without mise, build with `cargo build -p hitokage -p hitokagec` and run
`bash scripts/smoke.sh` from Git Bash. The bar's output for each example is kept in
`target/smoke/<example>.log`.

The smoke bar runs as instance `smoke` (`HITOKAGE_INSTANCE`, see "Environment variables"), so
it never reaches your daily bar's control pipe or its komorebi events. The screen, the reserved
work area and komorebi are still shared by every bar on the machine, so the script first takes
the machine's single test slot, `%LOCALAPPDATA%\hitokage\test-slot.lock`. A second run does not
wait: it exits with an error naming the PID that holds the slot. A slot whose PID is dead, or that
has had no PID file for 60 seconds, is reclaimed. The script runs only in Git Bash or MSYS2 bash:
it reads its Windows PID from `/proc/$$/winpid` and checks the holder's with `tasklist`.

To drive a bar by hand, pick your own instance name and keep the same variable for every
`hitokagec` call. This does not take the test slot (PowerShell):

```powershell
$env:HITOKAGE_INSTANCE = "dev"
$env:HITOKAGE_CONFIG_HOME = "examples/minimal"   # or examples/testbench
target/debug/hitokagec --verbose start
target/debug/hitokagec status
target/debug/hitokagec reload
target/debug/hitokagec log --once
target/debug/hitokagec stop
```

`hitokagec` launches the `hitokage.exe` next to itself, so this tests your build. `--verbose`
keeps the bar's stdout and stderr on your terminal; without it the bar is started detached and
its stderr may not reach you. Watch stderr: a panic on a worker thread reaches only stderr, not
`hitokagec log`.

## Configuration resolution

The configuration directory (holding `init.lua` and `styles.css`) is resolved by
`hitokage_ipc::config::config_dir()`, used by both binaries so they always agree:

1. `HITOKAGE_CONFIG_HOME` env var, if set — points directly at the config directory.
2. Otherwise `~/.config/hitokage`.

`hitokage-core::get_hitokage_asset` delegates here for release builds; under the
`development` feature it instead points at `./examples/…` (selected by `HITOKAGE_DEV_USE_EXAMPLE`
= `minimal` | `testbench`).

### Environment variables

| Variable | Used by | Effect |
|----------|---------|--------|
| `HITOKAGE_CONFIG_HOME` | both | Override the config directory. |
| `HITOKAGE_NO_WATCH` | `hitokage` | If set, start with filesystem hot-reload watching disabled. |
| `HITOKAGE_INSTANCE` | both | Name a separate instance: suffixes the control pipe, the komorebi subscriber and the GTK app id (`hitokagec-<name>.sock`, `hitokage-<name>.sock`, `com.example.hitokage_<name>`). Unset or empty keeps the default names. Resolved by `hitokage_ipc::config::InstanceNames`. |
| `HITOKAGE_DEV_USE_EXAMPLE` | `hitokage` (dev feature) | Choose which `examples/` config to load. |

## Architecture: two independent IPC channels

Keep these separate — conflating them couples the control plane to a specific WM.

1. **Event channel** (`hitokage/src/socket.rs`, inbound): the tiling manager pushes state to
   the bar. Currently komorebi-specific (`komorebi-client`, `hitokage.sock`). This is the layer
   that would grow a per-WM backend abstraction if other window managers are supported.
2. **Control channel** (`hitokage/src/control.rs` server ↔ `hitokagec/src/client.rs` client,
   outbound): `hitokagec` controls the bar. Transport is the cross-platform
   [`interprocess`](https://crates.io/crates/interprocess) local socket (named pipe
   `hitokagec.sock` on Windows). Protocol is JSON `Command`/`Response` from `hitokage-ipc`.
   **This channel is WM-agnostic and must not depend on `komorebi-client`.**

Control commands are dispatched into the relm4 `App` as `AppMsg::Control*` messages. Imperative
reload reuses the same reload machinery as the filesystem watcher via a shared `ReloadSource`
channel, so there is one reload path, not two. `hitokagec log` is served from the control
socket thread, not the `App`, so it works while the GUI is wedged.

## `hitokagec` commands

`start`, `stop`, `reload`, `restart`, `status`, `watch <on|off>`, `log [--once]`, `config path`,
`ping`, `completions <shell>`. Global `--config-dir <DIR>` overrides `HITOKAGE_CONFIG_HOME`;
global `--verbose` prints diagnostics and keeps a started instance attached to the terminal.

## Gates

CI is the only hard gate. Every PR runs the build job (`cargo fmt --check`, `check`, `clippy`,
`cargo test --workspace`, a release build and the MSI) when Rust, Lua or the build workflow
change; StyLua on Lua changes; the attribution trailer check on every commit; and a gitleaks
scan of the whole history (`mise run secrets` runs the same scan locally).

Local hooks run through [lefthook](https://github.com/evilmartians/lefthook); install them once
per clone with `lefthook install` (or `mise run setup`).

| Hook | Runs |
|------|------|
| `pre-commit` | `cargo fmt --all -- --check` on staged `.rs` files |
| `pre-push` | `cargo clippy --workspace` (compiles the GTK tree, so it is slow the first time) |
| `commit-msg` | `scripts/check-commit-trailers.sh`: attribution trailer format (see below) |

Fix formatting with `cargo fmt --all` (`rustfmt.toml`: `max_width = 120`, `tab_spaces = 2`).
Lua is formatted with StyLua 2.0.2, the version CI pins; older or Lua 5.1-only builds cannot
parse the configs' `goto` labels.

## Attribution

The human who directs and accepts a change is its git author; agents never commit under their
own identity. Mark agent work with one trailer per tool:

| The agent wrote… | Trailer |
|------------------|---------|
| essentially all of the commit | `Generated-by: <tool>:<model>` |
| part of the commit | `Assisted-by: <tool>:<model>` |
| nothing beyond mechanical changes (formatting, renames, autocomplete) | none |

- `<tool>` is the tool that made the edit, as its maker names it: `Claude Code`, `Cursor`,
  `Kiro`, `Codex`, `Copilot`, `Gemini CLI`, `Aider`, and so on. Name the tool, not the model's
  vendor: the same Claude model can run in Claude Code, Cursor or Kiro.
- `<model>` is the model id the tool actually ran on, e.g. `claude-opus-5-5` or `gpt-5`, or
  `unknown` when it cannot be known.

So Claude Code running Claude Opus 5.5 writes `Generated-by: Claude Code:claude-opus-5-5`,
and Cursor running the same model writes `Generated-by: Cursor:claude-opus-5-5`. Never list
an AI as `Co-authored-by`. `scripts/check-commit-trailers.sh` enforces the format, one trailer
per tool, and no AI or bot co-authors, locally (commit-msg hook) and on every PR commit in CI.
It cannot detect a missing trailer, so adding it is on you.

The same applies to what an agent writes on GitHub: an issue, a PR description or a comment
that an agent wrote or substantially drafted ends with the same line, after a `---` rule:

```markdown
---
Generated-by: Claude Code:claude-opus-5-5
```

Anything without that line reads as written by a person.

Line-level attribution comes from [git-ai](https://github.com/git-ai-project/git-ai) where it
is installed. It is optional for contributors; commits without it simply carry no line data.

## Working in this repo

- **Conventional commits** (`.czrc` → `cz-conventional-changelog`), e.g. `feat:`, `fix:`,
  `docs:`, `refactor:`. Match existing history. PRs are merged by rebase, so every commit
  message lands on `master` as written.
- Builders use [`bon`](https://crates.io/crates/bon).
- Issues labelled `human-exercise` are reserved for the maintainer to write by hand. Agents
  must not implement them; reviewing or giving hints is fine.
- Rationale goes in commit messages, PR descriptions and issues. Do not add decision logs.

### Defects: record the root cause

Every bug that reached `master` gets a short root-cause analysis, whoever finds it. Put it in
the bug's issue and in the fix's PR body. Scale the depth to the bug: an obvious one takes a
line per field, a regression or a repeat gets a real trace. Over time these show where defects
come from and which checks are missing, including whether agent-written code is a growing
source.

```markdown
**Root cause**
- Introduced: <sha> (#<PR>), <YYYY-MM-DD>, <human | Tool:model | unknown>
- When: <latent | regression | fix-induced>
- How: <copy-paste | unchecked input | logic | missing case | API misuse | dependency | other: …>
- Escaped because: <the check that would have caught it, and why it did not>
```

- **Introduced.** Find the commit with `git log -L <start>,<end>:<file>`, `git blame -w -C -C`
  (`-C` follows code copied from other lines) or `git log -S`. Blame shows the last touch, so
  step past renames, refactors and formatting to the commit that introduced the behavior. Take
  the author from the commit's `Generated-by` or `Assisted-by` trailer (see Attribution). A commit
  without a trailer is `human`. The earlier agent work that landed in #67 carries
  `Claude Code:unknown`.
- **When.** `latent`: wrong since the feature landed. `regression`: a later change broke working
  code. `fix-induced`: a bug fix broke it.
- **How.** `unchecked input` is an `unwrap`, `expect` or `panic!` on data from outside the
  process: komorebi, Win32, the user's Lua or CSS.
- **Escaped because.** Name the missing check (a unit test, a type, a clippy lint, review),
  not only the person.
- Write `unknown` rather than guess. When the same `How` keeps coming back, propose a
  deterministic check (a lint, a test) rather than a reminder in this file.

Example (#119): `GetItemHeight` sends `item_width`.

- Introduced: 45bc263, 2024-07-17, human.
- When: latent.
- How: probably copy-paste. The `GetItemWidth` arm, added in the same commit, has the same body.
- Escaped because: nothing tests the Lua getters.

### Working in parallel

- One git worktree per agent, each with its own `target/`. Never share `CARGO_TARGET_DIR`:
  `hitokagec start` launches the `hitokage.exe` beside it, so a shared target dir runs another
  agent's build.
- Dependency bumps happen on one branch at a time. Resolve `Cargo.lock` conflicts by taking the
  base version and re-running `cargo update -p <crate>`; never hand-merge it.
- Live tests on the real bar are one at a time per machine: `scripts/smoke.sh` takes the test
  slot (see "Verifying a change"). Drive a bar by hand only under your own `HITOKAGE_INSTANCE`.

## Known TODOs

- **Space reservation on non-primary monitors** is unreliable (see `SHAppBarMessage` usage in
  `hitokage-core/src/components/bar.rs`). May be a hitokage bug or a komorebi config
  interaction — lower priority, needs on-device debugging.
