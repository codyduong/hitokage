use anyhow::Result;
use hitokage_core::components::app::AppMsg;
use hitokage_core::event::EventNotif;
use komorebi_client::send_message;
use komorebi_client::SocketMessage;
use std::io::BufReader;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(crate) static KOMOREBI_CONNECTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn start(
  sender: relm4::ComponentSender<crate::App>,
) -> Result<std::thread::JoinHandle<Result<(), anyhow::Error>>, anyhow::Error> {
  let listener = komorebi_client::subscribe(&crate::instance().komorebi_subscriber)?;
  KOMOREBI_CONNECTED.store(true, Ordering::SeqCst);

  Ok(std::thread::spawn(move || -> Result<()> {
    for client in listener.incoming() {
      match client {
        Ok(subscription) => {
          let mut buffer = Vec::new();
          let mut reader = BufReader::new(subscription);

          // this is when we know a shutdown has been sent
          if matches!(reader.read_to_end(&mut buffer), Ok(0)) {
            log::debug!("Komorebi shutdown");
            KOMOREBI_CONNECTED.store(false, Ordering::SeqCst);
            // keep trying to reconnect to komorebi
            while komorebi_client::send_message(&SocketMessage::AddSubscriberSocket(
              crate::instance().komorebi_subscriber.clone(),
            ))
            .is_err()
            {
              log::debug!("Attempting to reconnect to komorebi");
              std::thread::sleep(Duration::from_secs(1));
            }
            KOMOREBI_CONNECTED.store(true, Ordering::SeqCst);
          }

          if let Ok(notification) =
            // serde_json::from_str::<komorebi_client::Notification>(&String::from_utf8(buffer).unwrap())
            serde_json::from_str::<EventNotif>(&String::from_utf8(buffer).unwrap())
          {
            sender.input(AppMsg::Komorebi(notification));
          }
        }
        Err(error) => {
          log::error!("Failed to get komorebi event subscription: {error}");
        }
      }
    }

    Ok(())
  }))
}

pub(crate) fn shutdown() -> Result<()> {
  KOMOREBI_CONNECTED.store(false, Ordering::SeqCst);
  send_message(&komorebi_client::SocketMessage::RemoveSubscriberSocket(
    crate::instance().komorebi_subscriber.clone(),
  ))?;
  Ok(())
}
