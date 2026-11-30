use std::process::{Command, Output};

fn hitokagec_with_bad_instance(args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_hitokagec"))
    .args(args)
    .env("HITOKAGE_INSTANCE", "bad name")
    .output()
    .expect("run hitokagec")
}

#[test]
fn bad_instance_does_not_break_config_path() {
  let out = hitokagec_with_bad_instance(&["--config-dir", "some-dir", "config", "path"]);
  assert_eq!(out.status.code(), Some(0));
  assert_eq!(String::from_utf8_lossy(&out.stdout), "some-dir\n");
}

#[test]
fn bad_instance_does_not_break_completions() {
  let out = hitokagec_with_bad_instance(&["completions", "bash"]);
  assert_eq!(out.status.code(), Some(0));
  assert!(String::from_utf8_lossy(&out.stdout).contains("_hitokagec()"));
}

#[test]
fn bad_instance_fails_a_command_that_talks_to_the_bar() {
  let out = hitokagec_with_bad_instance(&["status"]);
  assert_eq!(out.status.code(), Some(1));
  assert_eq!(
    String::from_utf8_lossy(&out.stderr),
    "error: HITOKAGE_INSTANCE=\"bad name\" is invalid: use 1 to 64 ASCII letters, digits, '-' or '_'\n"
  );
}
