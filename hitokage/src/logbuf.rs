use log::{Level, LevelFilter, Log, Metadata, Record};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

const CAPACITY: usize = 1000;

fn color_enabled() -> bool {
  static ENABLED: OnceLock<bool> = OnceLock::new();
  *ENABLED.get_or_init(|| std::env::var_os("NO_COLOR").is_none())
}

fn level_ansi(level: Level) -> &'static str {
  match level {
    Level::Error => "\x1b[31m",
    Level::Warn => "\x1b[33m",
    Level::Info => "\x1b[32m",
    Level::Debug => "\x1b[36m",
    Level::Trace => "\x1b[90m",
  }
}

struct State {
  buffer: VecDeque<String>,
  subscribers: Vec<Sender<String>>,
}

static STATE: Mutex<State> = Mutex::new(State {
  buffer: VecDeque::new(),
  subscribers: Vec::new(),
});

fn push(line: String) {
  let mut state = STATE.lock().unwrap();
  if state.buffer.len() >= CAPACITY {
    state.buffer.pop_front();
  }
  state.buffer.push_back(line.clone());
  state.subscribers.retain(|tx| tx.send(line.clone()).is_ok());
}

pub(crate) fn backlog() -> Vec<String> {
  STATE.lock().unwrap().buffer.iter().cloned().collect()
}

pub(crate) fn subscribe() -> (Vec<String>, Receiver<String>) {
  let (tx, rx) = channel();
  let mut state = STATE.lock().unwrap();
  let backlog = state.buffer.iter().cloned().collect();
  state.subscribers.push(tx);
  (backlog, rx)
}

struct CaptureLogger;

static LOGGER: CaptureLogger = CaptureLogger;

impl CaptureLogger {
  fn max_for(metadata: &Metadata) -> LevelFilter {
    if metadata.target().starts_with("handlebars") {
      LevelFilter::Warn
    } else {
      LevelFilter::Trace
    }
  }
}

impl Log for CaptureLogger {
  fn enabled(&self, metadata: &Metadata) -> bool {
    metadata.level() <= Self::max_for(metadata)
  }

  fn log(&self, record: &Record) {
    if !self.enabled(record.metadata()) {
      return;
    }
    let level = record.level();
    let level_field = format!("{level:<5}");
    let level_field = if color_enabled() {
      format!("\x1b[1m{}{level_field}\x1b[0m", level_ansi(level))
    } else {
      level_field
    };
    let line = format!(
      "{} {} [{}] {}",
      chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
      level_field,
      record.target(),
      record.args()
    );
    let _ = writeln!(std::io::stderr(), "{line}");
    push(line);
  }

  fn flush(&self) {}
}

pub(crate) fn init() {
  log::set_max_level(LevelFilter::Trace);
  let _ = log::set_logger(&LOGGER);
}
