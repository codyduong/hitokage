# CLAUDE.md

Guidance for agentic work in the **hitokage** repository.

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

| Crate | Role |
|-------|------|
| `hitokage` | The bar binary. relm4 `App`, hot-reload orchestration, komorebi + control sockets, GTK setup. |
| `hitokage-core` | Shared GUI logic: components (bar, clock, workspace, weather, …), structs, event bus, Win32 utils. |
| `hitokage-lua` | Builds the Lua runtime/API surface exposed to user `init.lua`. |
| `hitokage-macros` | Proc macros used across the GUI crates. |
| `hitokage-ipc` | **serde-only** shared types: control-channel `Command`/`Response`, config-dir resolution. No GTK/WM deps. |
| `hitokagec` | The control CLI (`clap`). Talks to a running `hitokage` over the control socket. |
| `luahelper` | Helpers for Lua <-> Rust value conversion. |
| `hitokage-lua-lib` | LuaLS type annotations for user configs (not a Rust crate). |

## Build / run

Requires GTK4 dev libraries on the machine — install via
[gvsbuild](https://github.com/wingtk/gvsbuild#development-environment) (see the README).

```sh
cargo run --release                 # run the bar against ~/.config/hitokage
cargo run --features development     # run against the in-repo examples/ configs
cargo build -p hitokagec            # build just the CLI (no GTK toolchain needed)
cargo install --path hitokage       # install the bar
cargo install --path hitokagec      # install the CLI
```

### Type-checking without GTK

`hitokage-ipc` and `hitokagec` **do not** depend on GTK, so they check fast and without the
GTK toolchain:

```sh
cargo check -p hitokage-ipc -p hitokagec
```

Anything touching `hitokage` or `hitokage-core` needs the GTK toolchain present.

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
channel, so there is one reload path, not two.

## `hitokagec` commands

`start`, `stop`, `reload`, `restart`, `status`, `watch <on|off>`, `config path`, `ping`,
`completions <shell>`. Global `--config-dir <DIR>` overrides `HITOKAGE_CONFIG_HOME`.

## Formatting & linting

Rust source is auto-checked after every write by a `PostToolUse` hook in
`.claude/settings.json` (matcher `Edit|Write|MultiEdit`):

- `cargo fmt --all` runs synchronously on any `.rs` write (honors `rustfmt.toml`:
  `max_width = 120`, `tab_spaces = 2`).
- `cargo clippy --workspace` runs asynchronously and only interrupts if it finds a hard
  error, so edits are never blocked on the GTK build.

Run them manually as needed (and before committing):

```sh
cargo fmt --all
cargo clippy --workspace
```

Note: clippy compiles the GTK tree, so its first run is slow; subsequent runs are
incremental.

## Conventions

- **Conventional commits** (`.czrc` → `cz-conventional-changelog`), e.g. `feat:`, `fix:`,
  `docs:`, `refactor:`. Match existing history.
- Builders use [`bon`](https://crates.io/crates/bon).
- Do not add a `Co-Authored-By` trailer to commits.

## Known TODOs

- **Space reservation on non-primary monitors** is unreliable (see `SHAppBarMessage` usage in
  `hitokage-core/src/components/bar.rs`). May be a hitokage bug or a komorebi config
  interaction — lower priority, needs on-device debugging.
