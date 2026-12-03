//! Keeps the UI in sync with the Default Session while the window is visible.
//!
//! - Session Stopped: poll `wslc info` (which never starts the Session) until it runs.
//!   We never start the Session ourselves; only the user's "Start session" does.
//! - Session Running: follow `wslc events` and, after each burst of events, re-read
//!   the full container and image lists (we never patch state from event payloads).
//!   `wslc events` exits when the Session is terminated, which sends us back to
//!   checking the Session State.

use crate::{commands, AppState, TRAY_ID};
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use wslc::SessionState;

const DEBOUNCE: Duration = Duration::from_millis(200);
const POLL_STOPPED: Duration = Duration::from_secs(2);
const RETRY: Duration = Duration::from_secs(3);
const SETTLE: Duration = Duration::from_secs(2);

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

    /// Re-checks the Session State right away (after the user starts or stops it).
    pub fn restart(&self, app: AppHandle) {
        self.stop();
        self.start(app);
    }
}

async fn watch(app: AppHandle) {
    let Some(wslc) = app.state::<AppState>().wslc.clone() else { return };
    let mut last_state = None;
    loop {
        let state = match wslc.session_state().await {
            Ok(s) => s,
            Err(_) => {
                tokio::time::sleep(RETRY).await;
                continue;
            }
        };
        if last_state != Some(state) {
            publish_state(&app, state);
            last_state = Some(state);
        }
        if state == SessionState::Stopped {
            tokio::time::sleep(POLL_STOPPED).await;
            continue;
        }

        publish_snapshot(&app).await;
        // Same reason: don't let `wslc events` revive a Session that stopped meanwhile.
        if !matches!(wslc.session_state().await, Ok(SessionState::Running)) {
            continue;
        }
        let Ok(mut events) = wslc.events() else {
            tokio::time::sleep(RETRY).await;
            continue;
        };
        while events.next().await.is_some() {
            // Debounce: swallow the rest of the burst, then refresh once.
            while let Ok(Some(_)) = tokio::time::timeout(DEBOUNCE, events.next()).await {}
            publish_snapshot(&app).await;
        }
        // `wslc events` exited, most likely because the Session is being terminated.
        // Give the terminate time to finish so we read Stopped, not a dying Session
        // that our next list call would bring back.
        tokio::time::sleep(SETTLE).await;
    }
}

fn publish_state(app: &AppHandle, state: SessionState) {
    if state == SessionState::Stopped {
        set_tooltip(app, "WSLC Desktop: session stopped".into());
    }
    let _ = app.emit("session-state", state);
}

async fn publish_snapshot(app: &AppHandle) {
    let snapshot = commands::read_snapshot(&app.state::<AppState>()).await;
    if let Ok(s) = &snapshot {
        let running = s.containers.iter().filter(|c| c.state == wslc::ContainerState::Running).count();
        set_tooltip(app, format!("WSLC Desktop: {running} running"));
    }
    let _ = app.emit("snapshot", snapshot);
}

fn set_tooltip(app: &AppHandle, text: String) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(text));
    }
}
