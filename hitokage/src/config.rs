use crate::{App, LuaCoroutineMessage};
use bon::bon;
use gtk4::{style_context_add_provider_for_display, style_context_remove_provider_for_display, ApplicationWindow};
use hitokage_core::event::CONFIG_UPDATE;
use mlua::LuaSerdeExt;
use relm4::ComponentSender;
use std::{
  fs::File,
  io::Read,
  path::PathBuf,
  sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
    Arc, Condvar, Mutex,
  },
  thread,
  time::{Duration, Instant},
};

#[derive(Clone)]
pub(crate) struct RuntimeHandle {
  cancel: Arc<AtomicBool>,
  done: Arc<(Mutex<bool>, Condvar)>,
}

pub(crate) type CancelSlot = Arc<Mutex<Option<RuntimeHandle>>>;

const PREV_EXIT_TIMEOUT: Duration = Duration::from_secs(5);

pub fn load_content(path: Option<PathBuf>) -> String {
  let mut contents = String::new();

  if let Some(path) = path {
    let mut file = File::open(path.clone()).unwrap();
    file.read_to_string(&mut contents).unwrap();
  }

  let prepend = include_str!("./lua/prepend.lua");
  let append = include_str!("./lua/append.lua");

  prepend.to_owned() + "\n" + &contents + "\n" + append
}

const CANCEL_MESSAGE: &str = "hitokage: lua runtime cancelled";

#[derive(Clone)]
pub(crate) struct LuaRuntime {
  lua: mlua::Lua,
  sender: ComponentSender<App>,
  file_path: PathBuf,
  cancel_current: CancelSlot,
  preventer_called: Arc<AtomicBool>,
  is_stopped: Arc<AtomicBool>,
  file_last_checked_at: Arc<Mutex<Instant>>,
  tx: Sender<bool>,
}

#[bon]
impl LuaRuntime {
  #[allow(clippy::too_many_arguments)]
  #[builder]
  pub(crate) fn new(
    lua: mlua::Lua,
    sender: ComponentSender<App>,
    file_path: PathBuf,
    cancel_current: CancelSlot,
    preventer_called: Arc<AtomicBool>,
    is_stopped: Arc<AtomicBool>,
    file_last_checked_at: Arc<Mutex<Instant>>,
    tx: Sender<bool>,
  ) -> Self {
    Self {
      lua,
      sender,
      file_path,
      cancel_current,
      preventer_called,
      is_stopped,
      file_last_checked_at,
      tx,
    }
  }

  pub(crate) fn start_runtime(self) {
    thread::spawn(move || -> anyhow::Result<(), mlua::Error> {
      let cancel = Arc::new(AtomicBool::new(false));
      let done = Arc::new((Mutex::new(false), Condvar::new()));
      let handle = RuntimeHandle {
        cancel: Arc::clone(&cancel),
        done: Arc::clone(&done),
      };

      let prev = self.cancel_current.lock().unwrap().replace(handle);
      if let Some(prev) = prev {
        prev.cancel.store(true, Ordering::SeqCst);

        let (lock, cvar) = &*prev.done;
        let mut finished = lock.lock().unwrap();
        while !*finished {
          let (guard, timeout) = cvar.wait_timeout(finished, PREV_EXIT_TIMEOUT).unwrap();
          finished = guard;
          if timeout.timed_out() {
            log::error!("Previous lua runtime did not exit within timeout; proceeding anyway");
            break;
          }
        }
      }

      let lua = hitokage_lua::make(self.lua.clone(), self.sender.clone()).unwrap();

      let globals = lua.globals();

      let preventer_fn = lua.create_function({
        let preventer_called = Arc::clone(&self.preventer_called);
        move |_, ()| {
          preventer_called.store(true, Ordering::SeqCst);
          Ok(())
        }
      })?;

      globals.set("_not_deadlocked", preventer_fn)?;

      let func_or_err = lua.load(load_content(Some(self.file_path.clone()))).into_function();

      // if we failed to create a coroutine default to an empty script
      let coroutine = lua
        .create_thread({
          match func_or_err {
            Ok(func) => func,
            Err(err) => {
              log::error!("There was an error loading your user script: {:?}", err);
              log::info!("Falling back to an empty script. Waiting for user script fixes");
              lua
                .load(load_content(None))
                .into_function()
                .expect("Internal script error when falling back to empty user script")
            }
          }
        })
        .expect("Failed to create a lua thread");

      // file-watcher is injected through a hook to ensure we are polling it through other means as well
      coroutine.set_hook(mlua::HookTriggers::new().every_nth_instruction(500), {
        let file_last_checked_at = Arc::clone(&self.file_last_checked_at);
        let cancel = Arc::clone(&cancel);
        let tx_clone = self.tx.clone();
        move |lua, _| {
          if cancel.load(Ordering::SeqCst) {
            return Err(mlua::Error::runtime(CANCEL_MESSAGE));
          }

          let valid_status = matches!(lua.current_thread().status(), mlua::ThreadStatus::Resumable);
          let mut guard = file_last_checked_at.lock().unwrap();
          // skip if we havent passed enough time, or we aren't invalid status
          // @codyduong this is super fragile, we can double run this on accident, instead use a different method to check
          if ((*guard).elapsed() <= Duration::from_millis(250)) || valid_status {
            drop(guard);
            return Ok(mlua::VmState::Continue);
          }

          let mut update_guard = CONFIG_UPDATE.write();
          if *update_guard {
            *update_guard = false;
            drop(update_guard);

            // reload not possible, force runtime CANCEL_MESSAGE
            cancel.store(true, Ordering::SeqCst);
            let _ = tx_clone.send(false);
            return Err(mlua::Error::runtime(CANCEL_MESSAGE));
          }

          *guard = Instant::now();
          drop(guard);

          Ok(mlua::VmState::Continue)
        }
      });

      let result = loop {
        if cancel.load(Ordering::SeqCst) {
          break Ok(());
        }

        let time = Instant::now();
        match coroutine.resume::<mlua::Value>(()) {
          Ok(value) => match value {
            mlua::Value::Nil => (),
            mlua::Value::Boolean(_) => (),
            mlua::Value::UserData(_) => (),
            mlua::Value::LightUserData(_) => (),
            _ => {
              let props: mlua::Result<LuaCoroutineMessage> = lua.from_value(value.clone());

              match props {
                Ok(msg) => match msg {
                  LuaCoroutineMessage::Suspend => {
                    log::info!("Received suspend from lua coroutine");
                    self.is_stopped.store(true, Ordering::SeqCst);
                    break Ok(());
                  }
                  LuaCoroutineMessage::Reload => {
                    log::info!("Received reload from lua coroutine");
                    let mut sswg = CONFIG_UPDATE.write();
                    *sswg = false;
                    let user_script = load_content(Some(self.file_path.clone()));
                    let result = lua.load(user_script).into_function();
                    drop(sswg);
                    match result {
                      Ok(func) => {
                        let _ = coroutine.reset(func);
                        self.tx.send(true).unwrap(); // safe reload success
                      }
                      Err(_) => {
                        // no need to handle the error since we will attempt to start again
                        // which will indicate the error
                        self.tx.send(false).unwrap();
                      }
                    }
                  }
                },
                Err(err) => {
                  log::error!("Received unknown coroutine return, {:?}, {:?}", err, value);
                  self.is_stopped.store(true, Ordering::SeqCst);
                  break Err(err);
                }
              }
            }
          },
          Err(mlua::Error::CoroutineUnresumable) => {
            self.is_stopped.store(true, Ordering::SeqCst);
            break Ok(());
          }
          Err(err) => {
            // A cancel abort surfaces here as the runtime error we raised in the hook.
            // Exit quietly and leave is_stopped alone -- main owns restarting us.
            if cancel.load(Ordering::SeqCst) {
              break Ok(());
            }
            log::error!("Lua error: {:?}", err);
            self.is_stopped.store(true, Ordering::SeqCst);
            break Err(err);
          }
        }
        if time.elapsed() <= Duration::from_millis(100) {
          std::thread::sleep(Duration::from_millis(100) - time.elapsed())
        }
      };

      // Relinquish the active slot if we still own it (a newer runtime may have already
      // claimed it, in which case leave its handle untouched).
      {
        let mut slot = self.cancel_current.lock().unwrap();
        if slot
          .as_ref()
          .is_some_and(|current| Arc::ptr_eq(&current.cancel, &cancel))
        {
          *slot = None;
        }
      }

      // Signal any runtime waiting on us that we have fully exited and released the VM.
      let (lock, cvar) = &*done;
      *lock.lock().unwrap() = true;
      cvar.notify_all();

      result
    });
  }
}

pub(crate) fn create_watcher_handle(
  preventer_called: Arc<AtomicBool>,
  is_stopped: Arc<AtomicBool>,
  input_sender: relm4::Sender<hitokage_core::components::app::AppMsg>,
) -> std::thread::JoinHandle<()> {
  std::thread::spawn(move || {
    let mut start_time = Instant::now();

    loop {
      let is_stopped = is_stopped.load(Ordering::SeqCst);

      if is_stopped {
        // this should never happen given that in prepend.lua we have a dispatch loop
        // unless we have crashed the lua runtime or CTRL+C the progrma. in any case
        // shutdown all bars
        log::debug!("Lua execution finished, stopping lua watcher");
        input_sender
          .send(hitokage_core::components::app::AppMsg::DestroyActual)
          .unwrap();
        break;
      }

      let overrun = start_time.elapsed() >= Duration::from_secs(5);

      if overrun {
        log::error!(
          "There was a possible infinite loop or deadlock detected in your hitokage.lua! Did you mean to use hitokage.dispatch()? "
        ); //@codyduong add a link to user-end docs
        start_time = Instant::now();
      }

      let called = preventer_called.load(Ordering::SeqCst);

      if called {
        preventer_called.store(true, Ordering::SeqCst);
        start_time = Instant::now();
      };

      std::thread::sleep(Duration::from_millis(100));
    }
  })
}

pub fn reload_css_provider(
  root: &ApplicationWindow,
  css_file_path: &PathBuf,
  old_provider: &gtk4::CssProvider,
) -> gtk4::CssProvider {
  let provider = gtk4::CssProvider::new();
  let css_file = gdk4::gio::File::for_path(css_file_path);
  provider.load_from_file(&css_file);

  let display = gtk4::prelude::WidgetExt::display(root);

  style_context_remove_provider_for_display(&display, old_provider);

  style_context_add_provider_for_display(&display, &provider, 500);
  provider
}
