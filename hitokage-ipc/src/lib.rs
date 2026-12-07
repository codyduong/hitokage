//! Shared, transport-agnostic types for the `hitokagec` -> `hitokage` control
//! channel. Kept free of GUI and window-manager dependencies so the control
//! plane stays window-manager agnostic.

pub mod config;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
  Ping,
  Status,
  ConfigPath,
  Reload,
  Stop,
  Watch(bool),
  Log { follow: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
  Ok,
  Pong,
  Text(String),
  Status(Status),
  Error(String),
  LogLine(String),
  /// The control socket still answers but the bar's app loop no longer takes messages. For `stop`,
  /// the bar ends its process instead.
  AppLoopStopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
  pub pid: u32,
  pub config_dir: String,
  pub komorebi_connected: bool,
  pub watch_enabled: bool,
  pub bar_count: usize,
}
