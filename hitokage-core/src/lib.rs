pub mod common;
pub mod components;
pub mod deserializer;
pub mod event;
pub mod flowbox;
pub mod handlebar;
pub mod structs;
pub mod win_utils;

pub trait RelmContainerExtManual: 'static {
  fn container_add<T: glib::object::IsA<gtk4::Widget>>(&self, widget: &T);
}

pub fn get_hitokage_asset(s: impl Into<String>) -> std::path::PathBuf {
  if cfg!(feature = "development") {
    let mut path = std::env::current_dir().unwrap();
    path.push(match std::env::var("HITOKAGE_DEV_USE_EXAMPLE") {
      Ok(v) => match v.as_str() {
        "minimal" => "./examples/minimal/",
        "testbench" => "./examples/testbench/",
        _ => {
          log::error!("Unsupported example: {}", v);
          "./examples/testbench/"
        }
      },
      Err(err) => {
        match err {
          std::env::VarError::NotPresent => (),
          std::env::VarError::NotUnicode(_) => {
            log::error!("Failed to read HITOKAGE_DEV_USE_EXAMPLE: {:?}", err);
          }
        };
        "./examples/testbench/"
      }
    });
    path.push(s.into());
    path
  } else {
    hitokage_ipc::config::get_asset(s.into())
  }
}
