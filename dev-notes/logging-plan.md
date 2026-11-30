# hitokage logging + `hitokagec log` — implementation plan

## Already shipped (stopgap, in-memory)
A custom `log::Log` impl (`hitokage/src/logbuf.rs`) replaced `simple_logger`. It tees every
record to stderr and into a bounded ring buffer (1000 lines). `hitokagec log` streams that
buffer over the control socket:
- `hitokagec log`        → follow live (backlog first, then new lines; Ctrl-C to stop)
- `hitokagec log --once` → dump current buffer and exit

Served off the control-socket thread (thread-per-connection), **not** the relm4 `App`, so it
keeps working while the GUI is wedged. Wire protocol: `Command::Log { follow }` →
`Response::LogLine(String)` frames.

Limitation this leaves open: the buffer **dies with the process**, so it can't do post-mortem
of a crash/exit. That is what the disk sink below is for.

## Remaining: persistent disk sink
Goal: survive process death/restart (the original "always keep the last crash"), OS-agnostic,
bounded storage, removed on uninstall.

### Important: do NOT adopt `flexi_logger`
The earlier draft said swap `simple_logger` → `flexi_logger`. That is now obsolete — we already
have our own logger, and `log` allows only one global logger. Instead **extend the existing
`CaptureLogger` with a file sink**. Disk is just a third, independent sink:

```
format line ─┬─> stderr        (existing)
             ├─> ring buffer    (existing — live streaming)
             └─> file append    (new — persistent)
```

**Buffer logic is unchanged.** Keep both sinks — they're complementary: the buffer is the live
tail (works during a wedge, no IO); the file is the persistent history (survives death). No
interaction between them.

### 1. Log location — OS-agnostic resolver in `hitokage-ipc`
Add alongside `config_dir()` (GTK-free so `hitokagec` can locate logs without the GUI):

```rust
pub const LOG_HOME_ENV: &str = "HITOKAGE_LOG_HOME";
pub const LOG_KEEP_ENV: &str  = "HITOKAGE_LOG_KEEP"; // default 5

pub fn log_dir() -> PathBuf {
  if let Some(dir) = std::env::var_os(LOG_HOME_ENV) { if !dir.is_empty() { return dir.into(); } }
  // dirs::data_local_dir():
  //   Windows -> %LOCALAPPDATA%   (AppData\Local — correct non-roaming spot for logs)
  //   macOS   -> ~/Library/Application Support
  //   Linux   -> ~/.local/share
  let mut p = dirs::data_local_dir().expect("no local data dir");
  p.push("hitokage");
  p.push("logs");
  p
}
```
Use `data_local_dir()` = `%LOCALAPPDATA%` (AppData\Local), NOT `config_dir()` =
`%APPDATA%\Roaming` — logs should not roam. `dirs` is already a dependency.

### 2. File sink + rotation (hand-rolled, in `logbuf`)
- On `logbuf::init()`: resolve `log_dir()`, create it, open one timestamped file per run
  (e.g. `hitokage_2026-08-28_14-03-22_<pid>.log`) behind a `Mutex<BufWriter<File>>`.
- In `CaptureLogger::log()`: after stderr + buffer, append the line to the file writer and
  flush (or flush on a cadence).
- Retention: on startup, list `hitokage_*.log`, sort by mtime, delete all but the newest
  N (`HITOKAGE_LOG_KEEP`, default 5). ~40 lines total; no new crates.
- Each run = its own file, so the last pre-crash run is naturally retained.

### 3. `hitokagec log` for a DEAD instance
The live path (running instance) already streams the buffer. Extend the command so that when
no instance is running, it falls back to reading `hitokage_ipc::log_dir()` directly:
- running  → stream buffer over socket (already done)
- not running → read/tail the newest log file client-side
Possible added flags for the file path: `--path` (print log dir/current file), `--list`
(list retained runs). `-n/--lines N` for one-shot limiting if wanted (note `--once` already
exists; keep `-n` for line count only).

### 4. Cleanup on uninstall (WiX — `wix/main.wxs`) — fiddliest piece, defer last
Runtime-generated files aren't tracked by MSI and the path is per-user dynamic. Use
WixUtilExtension:
- On install, write the resolved log dir to a per-user registry value
  (e.g. `HKCU\Software\hitokage\LogDir`).
- `util:RemoveFolderEx` with a `RegistrySearch` on that value + `On="uninstall"` to remove
  the folder recursively. Requires referencing `WixUtilExtension`.

### 5. Config knob
Retention N via `HITOKAGE_LOG_KEEP` (default 5), resolved in `hitokage-ipc` so both binaries
agree. Env (not init.lua) because logging inits before the Lua runtime loads.

## Touch points (remaining work only)
| File | Change |
|------|--------|
| `hitokage-ipc` | `log_dir()`, `LOG_HOME_ENV`, `LOG_KEEP_ENV`, keep-count resolver |
| `hitokage/src/logbuf.rs` | add file sink + per-run file + startup retention prune |
| `hitokagec/src/{main,client}.rs` | dead-instance file fallback + `--path`/`--list` |
| `wix/main.wxs` | registry value for log dir + `util:RemoveFolderEx` on uninstall |
| `README.md`, `CLAUDE.md` | document `hitokagec log`, env vars, log location |

Note: `simple_logger` is still listed in `hitokage-core` / `hitokage-lua` manifests but unused
(only the binary inits a logger) — remove those + the workspace dep when convenient.

## Suggested sequencing
1. `log_dir()` + keep resolver in `hitokage-ipc` (fast, no GTK).
2. File sink + rotation in `logbuf` (buffer untouched).
3. Dead-instance file fallback in `hitokagec log`.
4. WiX uninstall cleanup (last).

## Cross-platform note
`data_local_dir()`, the hand-rolled sink, and the `interprocess` socket are all cross-platform,
fitting the future macOS/Linux goal. Only the WiX step is Windows-specific (other platforms use
their own packaging/cleanup conventions).
