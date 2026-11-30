use anyhow::{anyhow, Context, Result};
use hitokage_ipc::{Command, Response};
use interprocess::local_socket::traits::Stream as _;
use interprocess::local_socket::{GenericNamespaced, Stream, ToNsName};
use std::io::{BufRead, BufReader, IsTerminal, Write};

pub fn is_running() -> bool {
  connect().is_ok()
}

fn connect() -> Result<Stream> {
  let name = hitokage_ipc::SOCKET_NAME
    .to_ns_name::<GenericNamespaced>()
    .context("failed to build socket name")?;
  Stream::connect(name).context("could not connect to hitokage control socket")
}

pub fn send(command: &Command) -> Result<Response> {
  let stream = connect().map_err(|e| anyhow!("{e}\n\nIs hitokage running? Start it with `hitokagec start`."))?;
  let mut conn = BufReader::new(stream);

  let mut payload = serde_json::to_string(command)?;
  payload.push('\n');
  conn
    .get_mut()
    .write_all(payload.as_bytes())
    .context("failed to write command to hitokage")?;

  let mut line = String::new();
  conn
    .read_line(&mut line)
    .context("failed to read response from hitokage")?;

  if line.trim().is_empty() {
    return Err(anyhow!("hitokage closed the connection without responding"));
  }

  serde_json::from_str(line.trim()).context("failed to parse response from hitokage")
}

pub fn stream_log(follow: bool) -> Result<()> {
  let stream = connect().map_err(|e| anyhow!("{e}\n\nIs hitokage running? Start it with `hitokagec start`."))?;
  let mut conn = BufReader::new(stream);

  let mut payload = serde_json::to_string(&Command::Log { follow })?;
  payload.push('\n');
  conn
    .get_mut()
    .write_all(payload.as_bytes())
    .context("failed to write command to hitokage")?;
  conn.get_mut().flush().ok();

  let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();

  let mut line = String::new();
  loop {
    line.clear();
    let read = conn
      .read_line(&mut line)
      .context("failed to read log stream from hitokage")?;
    if read == 0 {
      break;
    }
    match serde_json::from_str::<Response>(line.trim()).context("failed to parse log frame from hitokage")? {
      Response::LogLine(text) => {
        if color {
          println!("{text}");
        } else {
          println!("{}", strip_ansi(&text));
        }
      }
      Response::Error(message) => return Err(anyhow!("hitokage reported an error: {message}")),
      _ => {}
    }
  }

  Ok(())
}

fn strip_ansi(s: &str) -> String {
  let mut out = String::with_capacity(s.len());
  let mut chars = s.chars();
  while let Some(c) = chars.next() {
    if c == '\x1b' {
      for n in chars.by_ref() {
        if n == 'm' {
          break;
        }
      }
    } else {
      out.push(c);
    }
  }
  out
}
