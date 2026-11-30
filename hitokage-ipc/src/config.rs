use std::ffi::OsString;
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

pub const INSTANCE_ENV: &str = "HITOKAGE_INSTANCE";

const MAX_INSTANCE_LEN: usize = 64;

/// The OS-level names one hitokage instance claims. Instances with different
/// names never share a control pipe, komorebi events or a GTK application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceNames {
  /// Control pipe that `hitokagec` connects to.
  pub control_socket: String,
  /// Subscriber socket name registered with komorebi.
  pub komorebi_subscriber: String,
  /// GTK application id.
  pub app_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidInstance(String);

impl std::fmt::Display for InvalidInstance {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(
      f,
      "{INSTANCE_ENV}={:?} is invalid: use 1 to {MAX_INSTANCE_LEN} ASCII letters, digits, '-' or '_'",
      self.0
    )
  }
}

impl std::error::Error for InvalidInstance {}

impl InstanceNames {
  /// Names for `instance`. `None` or an empty string gives the default
  /// instance's names, the same names hitokage used before instances existed.
  pub fn for_instance(instance: Option<&str>) -> Result<Self, InvalidInstance> {
    match instance {
      None | Some("") => Ok(Self {
        control_socket: "hitokagec.sock".into(),
        komorebi_subscriber: "hitokage.sock".into(),
        app_id: "com.example.hitokage".into(),
      }),
      Some(id) => {
        let valid =
          id.len() <= MAX_INSTANCE_LEN && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !valid {
          return Err(InvalidInstance(id.into()));
        }
        // GLib recommends '_' over '-' in application ids.
        Ok(Self {
          control_socket: format!("hitokagec-{id}.sock"),
          komorebi_subscriber: format!("hitokage-{id}.sock"),
          app_id: format!("com.example.hitokage_{id}"),
        })
      }
    }
  }

  /// Names for the instance that `HITOKAGE_INSTANCE` selects.
  pub fn from_env() -> Result<Self, InvalidInstance> {
    Self::from_env_value(std::env::var_os(INSTANCE_ENV))
  }

  /// Names for a raw `HITOKAGE_INSTANCE` value, as `std::env::var_os` returns it.
  pub fn from_env_value(value: Option<OsString>) -> Result<Self, InvalidInstance> {
    match value {
      None => Self::for_instance(None),
      Some(value) => match value.to_str() {
        Some(id) => Self::for_instance(Some(id)),
        None => Err(InvalidInstance(value.to_string_lossy().into_owned())),
      },
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unset_or_empty_instance_keeps_the_default_names() {
    let expected = InstanceNames {
      control_socket: "hitokagec.sock".into(),
      komorebi_subscriber: "hitokage.sock".into(),
      app_id: "com.example.hitokage".into(),
    };
    assert_eq!(InstanceNames::for_instance(None), Ok(expected.clone()));
    assert_eq!(InstanceNames::for_instance(Some("")), Ok(expected));
  }

  #[test]
  fn set_instance_suffixes_every_name() {
    assert_eq!(
      InstanceNames::for_instance(Some("smoke-2_b")),
      Ok(InstanceNames {
        control_socket: "hitokagec-smoke-2_b.sock".into(),
        komorebi_subscriber: "hitokage-smoke-2_b.sock".into(),
        app_id: "com.example.hitokage_smoke-2_b".into(),
      })
    );
  }

  #[test]
  fn instance_may_start_with_a_digit() {
    assert_eq!(
      InstanceNames::for_instance(Some("1")).map(|n| n.app_id),
      Ok("com.example.hitokage_1".to_string())
    );
  }

  #[test]
  fn longest_valid_instance_is_accepted() {
    let id = "x".repeat(64);
    assert_eq!(
      InstanceNames::for_instance(Some(&id)).map(|n| n.control_socket),
      Ok(format!("hitokagec-{id}.sock"))
    );
  }

  #[test]
  fn invalid_instance_is_rejected() {
    let too_long = "x".repeat(65);
    for bad in ["a b", "a.b", "a/b", "a\\b", "\u{e9}", too_long.as_str()] {
      assert_eq!(
        InstanceNames::for_instance(Some(bad)),
        Err(InvalidInstance(bad.to_string())),
        "{bad:?} should be rejected"
      );
    }
  }

  #[test]
  fn env_value_unset_or_empty_keeps_the_default_names() {
    let expected = InstanceNames {
      control_socket: "hitokagec.sock".into(),
      komorebi_subscriber: "hitokage.sock".into(),
      app_id: "com.example.hitokage".into(),
    };
    assert_eq!(InstanceNames::from_env_value(None), Ok(expected.clone()));
    assert_eq!(InstanceNames::from_env_value(Some(OsString::new())), Ok(expected));
  }

  #[test]
  fn env_value_valid_suffixes_every_name() {
    assert_eq!(
      InstanceNames::from_env_value(Some(OsString::from("smoke"))),
      Ok(InstanceNames {
        control_socket: "hitokagec-smoke.sock".into(),
        komorebi_subscriber: "hitokage-smoke.sock".into(),
        app_id: "com.example.hitokage_smoke".into(),
      })
    );
  }

  #[test]
  fn env_value_invalid_is_rejected() {
    assert_eq!(
      InstanceNames::from_env_value(Some(OsString::from("bad name"))),
      Err(InvalidInstance("bad name".to_string()))
    );
  }

  #[cfg(windows)]
  #[test]
  fn env_value_not_unicode_is_rejected() {
    use std::os::windows::ffi::OsStringExt;
    // 'a' followed by an unpaired high surrogate
    let value = OsString::from_wide(&[0x61, 0xD800]);
    assert_eq!(
      InstanceNames::from_env_value(Some(value)).unwrap_err().to_string(),
      "HITOKAGE_INSTANCE=\"a\u{FFFD}\" is invalid: use 1 to 64 ASCII letters, digits, '-' or '_'"
    );
  }

  #[test]
  fn invalid_instance_error_names_the_variable_and_the_rule() {
    assert_eq!(
      InstanceNames::for_instance(Some("a b")).unwrap_err().to_string(),
      "HITOKAGE_INSTANCE=\"a b\" is invalid: use 1 to 64 ASCII letters, digits, '-' or '_'"
    );
  }
}
