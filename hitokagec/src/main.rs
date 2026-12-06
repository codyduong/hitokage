mod client;

use anyhow::{anyhow, bail, Result};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use hitokage_ipc::{config, Command as IpcCommand, Response};
use std::io;
use std::process::Command as ProcessCommand;

#[derive(Parser)]
#[command(
  name = "hitokagec",
  version,
  about = "Control and configure a running hitokage status bar",
  propagate_version = true
)]
struct Cli {
  /// Override the configuration directory (sets HITOKAGE_CONFIG_HOME).
  #[arg(long, global = true, value_name = "DIR")]
  config_dir: Option<String>,

  /// Print diagnostic information about what hitokagec is doing. When starting
  /// hitokage, this also leaves the new instance attached to this terminal so
  /// its startup logs are visible.
  #[arg(short, long, global = true)]
  verbose: bool,

  #[command(subcommand)]
  command: Commands,
}

#[derive(Subcommand)]
enum Commands {
  /// Launch a new hitokage instance (detached from this terminal).
  Start {
    /// Start with filesystem hot-reload watching disabled.
    #[arg(long)]
    no_watch: bool,
  },
  /// Gracefully shut the running instance down.
  Stop,
  /// Reload init.lua and styles.css immediately.
  Reload,
  /// Stop the running instance (if any) and start a fresh one.
  Restart {
    /// Start with filesystem hot-reload watching disabled.
    #[arg(long)]
    no_watch: bool,
  },
  /// Print runtime status of the running instance.
  Status,
  /// Toggle filesystem hot-reload watching at runtime.
  Watch {
    #[arg(value_enum)]
    state: Toggle,
  },
  /// Configuration inspection.
  #[command(subcommand)]
  Config(ConfigCommands),
  /// Stream the running instance's log (follows live by default; Ctrl-C to stop).
  Log {
    /// Print the currently buffered log and exit instead of following.
    #[arg(long)]
    once: bool,
  },
  /// Liveness probe.
  Ping,
  /// Generate shell completion scripts.
  Completions {
    #[arg(value_enum)]
    shell: Shell,
  },
}

#[derive(Subcommand)]
enum ConfigCommands {
  /// Print the resolved configuration directory.
  Path,
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
enum Toggle {
  On,
  Off,
}

fn main() {
  if let Err(err) = run() {
    eprintln!("error: {err:#}");
    std::process::exit(1);
  }
}

fn run() -> Result<()> {
  let cli = Cli::parse();
  let verbose = cli.verbose;

  if let Some(dir) = &cli.config_dir {
    vlog(verbose, format!("setting {}={dir}", config::CONFIG_HOME_ENV));
    std::env::set_var(config::CONFIG_HOME_ENV, dir);
  }
  vlog(
    verbose,
    format!("config dir resolved to {}", config::config_dir().display()),
  );

  // The started bar inherits HITOKAGE_INSTANCE, so both sides derive the same pipe name.
  // Only commands that talk to the bar resolve it, so a bad value cannot break the others.
  let socket = || config::InstanceNames::from_env().map(|names| names.control_socket);

  match cli.command {
    Commands::Start { no_watch } => start(&socket()?, no_watch, verbose),
    Commands::Stop => request(&socket()?, IpcCommand::Stop, verbose),
    Commands::Reload => request(&socket()?, IpcCommand::Reload, verbose),
    Commands::Restart { no_watch } => {
      let socket = socket()?;
      if client::is_running(&socket) {
        vlog(verbose, "instance already running; sending stop before restart".into());
        request(&socket, IpcCommand::Stop, verbose)?;
        // let the old instance release the socket and reserved space first
        std::thread::sleep(std::time::Duration::from_millis(1500));
      }
      start(&socket, no_watch, verbose)
    }
    Commands::Status => request(&socket()?, IpcCommand::Status, verbose),
    Commands::Watch { state } => request(&socket()?, IpcCommand::Watch(state == Toggle::On), verbose),
    Commands::Config(ConfigCommands::Path) => {
      println!("{}", config::config_dir().display());
      Ok(())
    }
    Commands::Log { once } => client::stream_log(&socket()?, !once),
    Commands::Ping => request(&socket()?, IpcCommand::Ping, verbose),
    Commands::Completions { shell } => {
      let mut cmd = Cli::command();
      let name = cmd.get_name().to_string();
      clap_complete::generate(shell, &mut cmd, name, &mut io::stdout());
      Ok(())
    }
  }
}

/// Print a diagnostic line to stderr, but only when `--verbose` is set.
fn vlog(verbose: bool, message: String) {
  if verbose {
    eprintln!("hitokagec: {message}");
  }
}

const APP_LOOP_STOPPED: &str = "the bar's app loop has stopped; see hitokagec log";

fn request(socket: &str, command: IpcCommand, verbose: bool) -> Result<()> {
  vlog(
    verbose,
    format!("connecting to control socket {socket} to send {command:?}"),
  );
  let response = client::send(socket, &command)?;
  vlog(verbose, format!("received {response:?}"));
  match response {
    Response::Ok => Ok(()),
    Response::Pong => {
      println!("pong");
      Ok(())
    }
    Response::Text(text) => {
      println!("{text}");
      Ok(())
    }
    Response::Status(status) => {
      println!("pid:                {}", status.pid);
      println!("config_dir:         {}", status.config_dir);
      println!("komorebi_connected: {}", status.komorebi_connected);
      println!("watch_enabled:      {}", status.watch_enabled);
      println!("bar_count:          {}", status.bar_count);
      Ok(())
    }
    Response::Error(message) => Err(anyhow!("hitokage reported an error: {message}")),
    Response::LogLine(_) => Err(anyhow!("unexpected log frame outside of `hitokagec log`")),
    Response::AppLoopStopped if command == IpcCommand::Stop => {
      eprintln!("{APP_LOOP_STOPPED}; ending the hitokage process instead");
      Ok(())
    }
    Response::AppLoopStopped => Err(anyhow!(APP_LOOP_STOPPED)),
  }
}

fn start(socket: &str, no_watch: bool, verbose: bool) -> Result<()> {
  if client::is_running(socket) {
    bail!("hitokage is already running; use `hitokagec restart` to replace it");
  }

  let exe = locate_hitokage()?;
  vlog(verbose, format!("launching {}", exe.display()));
  let mut cmd = ProcessCommand::new(exe);

  if no_watch {
    cmd.env("HITOKAGE_NO_WATCH", "1");
  }

  // Under --verbose, keep the child attached to this terminal so its startup
  // logs (and any panic) are visible. Otherwise it is fully detached and its
  // output is only reachable via `hitokagec log`.
  if verbose {
    cmd
      .stdout(std::process::Stdio::inherit())
      .stderr(std::process::Stdio::inherit());
  } else {
    detach(&mut cmd);
  }

  let mut child = cmd.spawn().map_err(|e| anyhow!("failed to launch hitokage: {e}"))?;
  vlog(verbose, format!("spawned hitokage (pid {})", child.id()));

  // spawn() only reports that the OS created the process, not that it survived
  // startup. Poll briefly so an instance that panics or exits immediately (e.g.
  // a bad init.lua/styles.css) surfaces as an error instead of a false success.
  let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1000);
  while std::time::Instant::now() < deadline {
    match child.try_wait() {
      Ok(Some(status)) => {
        bail!(
          "hitokage exited immediately with {status}. \
           Re-run `hitokagec --verbose start` or check `hitokagec log` for details."
        );
      }
      Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
      Err(e) => {
        vlog(verbose, format!("could not poll hitokage liveness: {e}"));
        break;
      }
    }
  }

  vlog(verbose, "hitokage still alive after startup window".into());
  println!("hitokage started");
  Ok(())
}

fn locate_hitokage() -> Result<std::path::PathBuf> {
  let exe_name = if cfg!(windows) { "hitokage.exe" } else { "hitokage" };

  if let Ok(current) = std::env::current_exe() {
    if let Some(dir) = current.parent() {
      let sibling = dir.join(exe_name);
      if sibling.exists() {
        return Ok(sibling);
      }
    }
  }

  Ok(std::path::PathBuf::from(exe_name))
}

#[cfg(windows)]
fn detach(cmd: &mut ProcessCommand) {
  use std::os::windows::process::CommandExt;
  const DETACHED_PROCESS: u32 = 0x0000_0008;
  const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
  cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(not(windows))]
fn detach(_cmd: &mut ProcessCommand) {}
