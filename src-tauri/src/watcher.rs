//! Keeps the UI in sync with the Default Session while the window is visible:
//! follows `wslc events` and, after each burst of events, re-reads the full
//! container and image lists (we never patch state from event payloads).

use crate::{commands, AppState, TRAY_ID};
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};

const DEBOUNCE: Duration = Duration::from_millis(200);
const RETRY: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Watcher(Mutex<Option<JoinHandle<()>>>);

impl Watcher {
    pub fn start(&self, app: AppHandle) {
        let mut slot = self.0.lock().unwrap();
        if slot.is_none() {
            *slot = Some(tauri::async_runtime::spawn(watch(app)));
        }
    }

    pub fn stop(&self) {
        if let Some(task) = self.0.lock().unwrap().take() {
            task.abort(); // drops the events stream, which kills `wslc events`
        }
    }
}

async fn watch(app: AppHandle) {
    let Some(wslc) = app.state::<AppState>().wslc.clone() else { return };
    loop {
        publish(&app).await;
        let mut events = match wslc.events() {
            Ok(s) => s,
            Err(_) => {
                tokio::time::sleep(RETRY).await;
                continue;
            }
        };
        loop {
            if events.next().await.is_none() {
                break; // wslc events exited (e.g. the Session stopped); restart it
            }
            // Debounce: swallow the rest of the burst, then refresh once.
            while let Ok(Some(_)) = tokio::time::timeout(DEBOUNCE, events.next()).await {}
            publish(&app).await;
        }
        tokio::time::sleep(RETRY).await;
    }
}

async fn publish(app: &AppHandle) {
    let snapshot = commands::read_snapshot(&app.state::<AppState>()).await;
    if let Ok(s) = &snapshot {
        let running = s.containers.iter().filter(|c| c.state == wslc::ContainerState::Running).count();
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            let _ = tray.set_tooltip(Some(format!("WSLC Desktop: {running} running")));
        }
    }
    let _ = app.emit("snapshot", snapshot);
}
