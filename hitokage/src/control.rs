//! Control-channel server for `hitokagec`, independent of the komorebi event
//! socket in [`crate::socket`].

use anyhow::Result;
use gtk4::prelude::*;
use hitokage_core::components::app::AppMsg;
use hitokage_ipc::{Command, Response};
use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, ToNsName};
use std::io::{BufRead, BufReader, Write};

pub(crate) fn start(sender: relm4::Sender<AppMsg>) -> Result<std::thread::JoinHandle<()>> {
  let socket_name = &crate::instance().control_socket;
  let name = socket_name.as_str().to_ns_name::<GenericNamespaced>()?;
  let listener = ListenerOptions::new().name(name).create_sync()?;

  log::info!("hitokagec control socket listening on {socket_name}");

  Ok(std::thread::spawn(move || {
    for conn in listener.incoming() {
      match conn {
        Ok(stream) => {
          let sender = sender.clone();
          std::thread::spawn(move || {
            if let Err(err) = handle(stream, &sender) {
              log::warn!("control connection error: {err}");
            }
          });
        }
        Err(err) => log::warn!("control accept error: {err}"),
      }
    }
  }))
}

fn handle(stream: Stream, sender: &relm4::Sender<AppMsg>) -> Result<()> {
  let mut conn = BufReader::new(stream);

  let mut line = String::new();
  conn.read_line(&mut line)?;

  match serde_json::from_str::<Command>(line.trim()) {
    Ok(Command::Log { follow }) => stream_log(conn, follow),
    Ok(command) => {
      let stop = command == Command::Stop;
      let response = dispatch(command, sender);
      let written = write_response(conn.get_mut(), &response);
      if stop && response == Response::AppLoopStopped {
        end_process_without_app();
      }
      written
    }
    Err(err) => write_response(conn.get_mut(), &Response::Error(format!("malformed command: {err}"))),
  }
}

fn write_response(w: &mut impl Write, response: &Response) -> Result<()> {
  let mut payload = serde_json::to_string(response)?;
  payload.push('\n');
  w.write_all(payload.as_bytes())?;
  w.flush()?;
  Ok(())
}

fn stream_log(mut conn: BufReader<Stream>, follow: bool) -> Result<()> {
  let w = conn.get_mut();

  if follow {
    let (backlog, rx) = crate::logbuf::subscribe();
    for line in backlog {
      write_response(w, &Response::LogLine(line))?;
    }
    for line in rx {
      if write_response(w, &Response::LogLine(line)).is_err() {
        break;
      }
    }
  } else {
    for line in crate::logbuf::backlog() {
      write_response(w, &Response::LogLine(line))?;
    }
  }

  Ok(())
}

fn dispatch(command: Command, sender: &relm4::Sender<AppMsg>) -> Response {
  match command {
    Command::Ping => Response::Pong,
    Command::ConfigPath => Response::Text(hitokage_ipc::config::config_dir().display().to_string()),
    Command::Reload => forward(sender, AppMsg::ControlReload),
    Command::Stop => forward(sender, AppMsg::ControlStop),
    Command::Watch(enabled) => forward(sender, AppMsg::ControlSetWatch(enabled)),
    Command::Log { .. } => Response::Error("log streaming is handled out of band".into()),
    Command::Status => {
      let (tx, rx) = relm4::tokio::sync::oneshot::channel();
      if sender.send(AppMsg::ControlStatus(tx)).is_err() {
        return Response::AppLoopStopped;
      }
      match rx.blocking_recv() {
        Ok(status) => Response::Status(status),
        Err(_) => Response::Error("failed to collect status from hitokage".into()),
      }
    }
  }
}

fn forward(sender: &relm4::Sender<AppMsg>, msg: AppMsg) -> Response {
  match sender.send(msg) {
    Ok(()) => Response::Ok,
    Err(_) => Response::AppLoopStopped,
  }
}

// The App that normally tears the bars down is gone, but the GTK main loop still runs the bar
// windows. Destroying them on that loop sends ABM_REMOVE, so the reserved screen space is released
// before the application quits.
fn end_process_without_app() {
  log::warn!("Stop requested while the app loop is stopped; ending the process");
  crate::cleanup();
  glib::MainContext::default().invoke(|| {
    for window in gtk4::Window::list_toplevels() {
      if let Ok(window) = window.downcast::<gtk4::Window>() {
        window.destroy();
      }
    }
    relm4::main_application().quit();
  });
}
