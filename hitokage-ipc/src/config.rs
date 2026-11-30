use std::path::PathBuf;

pub const CONFIG_HOME_ENV: &str = "HITOKAGE_CONFIG_HOME";

/// Resolve the config directory: `HITOKAGE_CONFIG_HOME` if set, else
/// `~/.config/hitokage`.
pub fn config_dir() -> PathBuf {
  if let Some(dir) = std::env::var_os(CONFIG_HOME_ENV) {
    if !dir.is_empty() {
      return PathBuf::from(dir);
    }
  }

  let mut path = dirs::home_dir().expect("Could not find home directory");
  path.push(".config/hitokage");
  path
}

pub fn get_asset(name: impl AsRef<str>) -> PathBuf {
  let mut base = config_dir();
  base.push(name.as_ref());
  base
}
